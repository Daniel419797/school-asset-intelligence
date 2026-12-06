use sai_sync::{append_event, NewDomainEvent, PgSyncRepository};
use sqlx::{postgres::PgPoolOptions, PgPool};
use uuid::Uuid;

async fn test_pool() -> Option<PgPool> {
    let database_url = std::env::var("SAI_TEST_DATABASE_URL").ok()?;
    let pool = PgPoolOptions::new()
        .max_connections(12)
        .connect(&database_url)
        .await
        .expect("connect to SAI_TEST_DATABASE_URL");
    sqlx::migrate!("../migrations")
        .run(&pool)
        .await
        .expect("apply database migrations");
    Some(pool)
}

fn event(aggregate_id: Uuid, sequence: usize) -> NewDomainEvent {
    NewDomainEvent {
        aggregate_type: "sync_integration_test".into(),
        aggregate_id,
        event_type: "sync.integration_test".into(),
        schema_version: 1,
        actor_kind: "system".into(),
        actor_id: None,
        causation_id: None,
        correlation_id: Some(aggregate_id),
        payload: serde_json::json!({ "sequence": sequence }),
    }
}

#[tokio::test]
async fn outbox_rollback_ordering_and_consumer_checkpoint_are_atomic() {
    let Some(pool) = test_pool().await else {
        eprintln!("skipping PostgreSQL sync integration test: SAI_TEST_DATABASE_URL is not set");
        return;
    };
    let repository = PgSyncRepository::from_pool(pool.clone());
    let aggregate_id = Uuid::new_v4();
    let consumer = format!("sync-test-{}", Uuid::new_v4());

    // An event appended inside a transaction must disappear if its domain
    // transaction rolls back.
    let mut rolled_back = pool.begin().await.unwrap();
    let discarded = append_event(&mut rolled_back, event(aggregate_id, 0))
        .await
        .unwrap();
    rolled_back.rollback().await.unwrap();
    let discarded_count: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM domain_events WHERE event_id = $1",
    )
    .bind(discarded.event_id)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(discarded_count, 0);

    // Concurrent writers to one aggregate must receive a gap-free, monotonic
    // version sequence, even when transactions commit in a different order.
    let mut writers = tokio::task::JoinSet::new();
    for sequence in 1..=8 {
        let pool = pool.clone();
        writers.spawn(async move {
            let mut tx = pool.begin().await.unwrap();
            let stored = append_event(&mut tx, event(aggregate_id, sequence))
                .await
                .unwrap();
            tx.commit().await.unwrap();
            stored.aggregate_version
        });
    }
    let mut versions = Vec::new();
    while let Some(result) = writers.join_next().await {
        versions.push(result.unwrap());
    }
    versions.sort_unstable();
    assert_eq!(versions, (1_i64..=8).collect::<Vec<_>>());

    // Two server instances sharing a consumer must not acknowledge the same
    // event twice or advance a stream out of order. The advisory lock serializes
    // each consumer while per-aggregate checkpoints enforce monotonic progress.
    let mut consumers = tokio::task::JoinSet::new();
    for _ in 0..2 {
        let repository = repository.clone();
        let consumer = consumer.clone();
        consumers.spawn(async move {
            for _ in 0..32 {
                let _ = repository.process_next(&consumer).await.unwrap();
            }
        });
    }
    while let Some(result) = consumers.join_next().await {
        result.unwrap();
    }

    // Repeated polling after acknowledgement must not create duplicate receipts.
    for _ in 0..8 {
        let _ = repository.process_next(&consumer).await.unwrap();
    }

    let acknowledged: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM sync_consumer_inbox WHERE consumer_name = $1 AND aggregate_type = 'sync_integration_test' AND aggregate_id = $2",
    )
    .bind(&consumer)
    .bind(aggregate_id)
    .fetch_one(&pool)
    .await
    .unwrap();
    let checkpoint: Option<i64> = sqlx::query_scalar(
        "SELECT last_version FROM sync_consumer_checkpoints WHERE consumer_name = $1 AND aggregate_type = 'sync_integration_test' AND aggregate_id = $2",
    )
    .bind(&consumer)
    .bind(aggregate_id)
    .fetch_optional(&pool)
    .await
    .unwrap();

    assert_eq!(acknowledged, 8);
    assert_eq!(checkpoint, Some(8));

    // Append another contiguous segment, acknowledge its first event, then
    // recreate the repository and connection pool. The same consumer must
    // resume at version 10 without replaying version 9 or losing its checkpoint.
    for sequence in 9..=11 {
        let mut tx = pool.begin().await.unwrap();
        append_event(&mut tx, event(aggregate_id, sequence))
            .await
            .unwrap();
        tx.commit().await.unwrap();
    }
    let resumed = repository.process_next(&consumer).await.unwrap().unwrap();
    assert_eq!(resumed.aggregate_version, 9);

    drop(repository);
    pool.close().await;

    let pool = test_pool().await.expect("PostgreSQL pool after restart");
    let restarted_repository = PgSyncRepository::from_pool(pool.clone());
    let resumed = restarted_repository
        .process_next(&consumer)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(resumed.aggregate_version, 10);
    let resumed = restarted_repository
        .process_next(&consumer)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(resumed.aggregate_version, 11);
    assert!(restarted_repository
        .process_next(&consumer)
        .await
        .unwrap()
        .is_none());

    let final_checkpoint: Option<i64> = sqlx::query_scalar(
        "SELECT last_version FROM sync_consumer_checkpoints WHERE consumer_name = $1 AND aggregate_type = 'sync_integration_test' AND aggregate_id = $2",
    )
    .bind(&consumer)
    .bind(aggregate_id)
    .fetch_optional(&pool)
    .await
    .unwrap();
    let final_receipts: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM sync_consumer_inbox WHERE consumer_name = $1 AND aggregate_type = 'sync_integration_test' AND aggregate_id = $2",
    )
    .bind(&consumer)
    .bind(aggregate_id)
    .fetch_one(&pool)
    .await
    .unwrap();

    assert_eq!(final_checkpoint, Some(11));
    assert_eq!(final_receipts, 11);

    // Database constraints must reject receipts/checkpoints that point at a
    // real event UUID but claim a different aggregate envelope.
    let final_event_id: Uuid = sqlx::query_scalar(
        "SELECT event_id FROM domain_events WHERE aggregate_type = 'sync_integration_test' AND aggregate_id = $1 AND aggregate_version = 11",
    )
    .bind(aggregate_id)
    .fetch_one(&pool)
    .await
    .unwrap();
    let mismatched_aggregate = Uuid::new_v4();
    let invalid_receipt = sqlx::query(
        "INSERT INTO sync_consumer_inbox (consumer_name, event_id, aggregate_type, aggregate_id, aggregate_version, payload_hash) VALUES ($1, $2, 'sync_integration_test', $3, 11, $4)",
    )
    .bind(&consumer)
    .bind(final_event_id)
    .bind(mismatched_aggregate)
    .bind(vec![0_u8; 32])
    .execute(&pool)
    .await;
    assert!(invalid_receipt.is_err());

    let invalid_checkpoint = sqlx::query(
        "INSERT INTO sync_consumer_checkpoints (consumer_name, aggregate_type, aggregate_id, last_version, last_event_id) VALUES ($1, 'sync_integration_test', $2, 11, $3)",
    )
    .bind(&consumer)
    .bind(mismatched_aggregate)
    .bind(final_event_id)
    .execute(&pool)
    .await;
    assert!(invalid_checkpoint.is_err());

    pool.close().await;
}
