use sai_sync::{NewDomainEvent, PgSyncRepository, append_event};
use sqlx::{PgPool, postgres::PgPoolOptions};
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
    let discarded_count: i64 =
        sqlx::query_scalar("SELECT COUNT(*) FROM domain_events WHERE event_id = $1")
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
    assert!(
        restarted_repository
            .process_next(&consumer)
            .await
            .unwrap()
            .is_none()
    );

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

    // A checkpoint receipt must contain the hash of its immutable source
    // envelope. A structurally valid receipt with a corrupt hash must fail closed.
    let hash_aggregate = Uuid::new_v4();
    let hash_consumer = format!("sync-hash-test-{}", Uuid::new_v4());
    let mut tx = pool.begin().await.unwrap();
    let hash_event = append_event(&mut tx, event(hash_aggregate, 1))
        .await
        .unwrap();
    tx.commit().await.unwrap();
    sqlx::query(
        "INSERT INTO sync_consumer_inbox (consumer_name, event_id, aggregate_type, aggregate_id, aggregate_version, payload_hash) VALUES ($1, $2, $3, $4, 1, $5)",
    )
    .bind(&hash_consumer)
    .bind(hash_event.event_id)
    .bind(&hash_event.aggregate_type)
    .bind(hash_aggregate)
    .bind(vec![0_u8; 32])
    .execute(&pool)
    .await
    .unwrap();
    sqlx::query(
        "INSERT INTO sync_consumer_checkpoints (consumer_name, aggregate_type, aggregate_id, last_version, last_event_id) VALUES ($1, $2, $3, 1, $4)",
    )
    .bind(&hash_consumer)
    .bind(&hash_event.aggregate_type)
    .bind(hash_aggregate)
    .bind(hash_event.event_id)
    .execute(&pool)
    .await
    .unwrap();
    let corrupt_hash_result = restarted_repository.process_next(&hash_consumer).await;
    assert!(corrupt_hash_result.is_err());
    let hash_pending: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM domain_events e LEFT JOIN sync_consumer_inbox i ON i.consumer_name = $1 AND i.event_id = e.event_id WHERE e.aggregate_type = $2 AND e.aggregate_id = $3 AND i.event_id IS NULL",
    )
    .bind(&hash_consumer)
    .bind(&hash_event.aggregate_type)
    .bind(hash_aggregate)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(hash_pending, 0);

    // Simulate a failure after the inbox insert but before checkpoint commit.
    // The transaction must roll back both writes so a later retry is safe.
    let failure_aggregate = Uuid::new_v4();
    let failure_consumer = format!("sync-failure-test-{}", Uuid::new_v4());
    let mut tx = pool.begin().await.unwrap();
    append_event(&mut tx, event(failure_aggregate, 1))
        .await
        .unwrap();
    tx.commit().await.unwrap();

    sqlx::query(
        r#"CREATE FUNCTION sai_test_reject_checkpoint_advance()
           RETURNS TRIGGER AS $$
           BEGIN
               IF NEW.consumer_name LIKE 'sync-failure-test-%' THEN
                   RAISE EXCEPTION 'injected checkpoint failure';
               END IF;
               RETURN NEW;
           END;
           $$ LANGUAGE plpgsql"#,
    )
    .execute(&pool)
    .await
    .unwrap();
    sqlx::query(
        r#"CREATE TRIGGER sai_test_checkpoint_failure
           BEFORE INSERT OR UPDATE ON sync_consumer_checkpoints
           FOR EACH ROW EXECUTE FUNCTION sai_test_reject_checkpoint_advance()"#,
    )
    .execute(&pool)
    .await
    .unwrap();

    let failed = restarted_repository.process_next(&failure_consumer).await;
    assert!(failed.is_err());
    let receipts_after_failure: i64 =
        sqlx::query_scalar("SELECT COUNT(*) FROM sync_consumer_inbox WHERE consumer_name = $1")
            .bind(&failure_consumer)
            .fetch_one(&pool)
            .await
            .unwrap();
    let checkpoints_after_failure: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM sync_consumer_checkpoints WHERE consumer_name = $1",
    )
    .bind(&failure_consumer)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(receipts_after_failure, 0);
    assert_eq!(checkpoints_after_failure, 0);

    sqlx::query("DROP TRIGGER sai_test_checkpoint_failure ON sync_consumer_checkpoints")
        .execute(&pool)
        .await
        .unwrap();
    sqlx::query("DROP FUNCTION sai_test_reject_checkpoint_advance()")
        .execute(&pool)
        .await
        .unwrap();

    let recovered = restarted_repository
        .process_next(&failure_consumer)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(recovered.aggregate_version, 1);
    let recovered_receipts: i64 =
        sqlx::query_scalar("SELECT COUNT(*) FROM sync_consumer_inbox WHERE consumer_name = $1")
            .bind(&failure_consumer)
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(recovered_receipts, 1);

    // A checkpoint must not be trusted if its inbox history has a gap.
    // Model a restore/manual-write error that leaves only version 2 receipted
    // while the checkpoint claims that versions 1 and 2 were both processed.
    let checkpoint_gap_aggregate = Uuid::new_v4();
    let checkpoint_gap_consumer = format!("sync-checkpoint-gap-{}", Uuid::new_v4());
    let mut tx = pool.begin().await.unwrap();
    append_event(&mut tx, event(checkpoint_gap_aggregate, 1))
        .await
        .unwrap();
    let second_checkpoint_event = append_event(&mut tx, event(checkpoint_gap_aggregate, 2))
        .await
        .unwrap();
    tx.commit().await.unwrap();
    let second_payload_hash = vec![0_u8; 32];
    sqlx::query(
        "INSERT INTO sync_consumer_inbox (consumer_name, event_id, aggregate_type, aggregate_id, aggregate_version, payload_hash) VALUES ($1, $2, $3, $4, 2, $5)",
    )
    .bind(&checkpoint_gap_consumer)
    .bind(second_checkpoint_event.event_id)
    .bind(&second_checkpoint_event.aggregate_type)
    .bind(checkpoint_gap_aggregate)
    .bind(second_payload_hash)
    .execute(&pool)
    .await
    .unwrap();
    sqlx::query(
        "INSERT INTO sync_consumer_checkpoints (consumer_name, aggregate_type, aggregate_id, last_version, last_event_id) VALUES ($1, $2, $3, 2, $4)",
    )
    .bind(&checkpoint_gap_consumer)
    .bind(&second_checkpoint_event.aggregate_type)
    .bind(checkpoint_gap_aggregate)
    .bind(second_checkpoint_event.event_id)
    .execute(&pool)
    .await
    .unwrap();
    let rejected_checkpoint = restarted_repository
        .process_next(&checkpoint_gap_consumer)
        .await;
    assert!(rejected_checkpoint.is_err());
    let skipped_first_receipts: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM sync_consumer_inbox WHERE consumer_name = $1 AND aggregate_id = $2 AND aggregate_version = 1",
    )
    .bind(&checkpoint_gap_consumer)
    .bind(checkpoint_gap_aggregate)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(skipped_first_receipts, 0);

    // A sufficiently old unprocessed event must surface as a stalled consumer.
    let mut tx = pool.begin().await.unwrap();
    let aged_event = append_event(&mut tx, event(Uuid::new_v4(), 1))
        .await
        .unwrap();
    tx.commit().await.unwrap();
    // Temporarily remove the append-only guard so the test can age this event.
    // The hash trigger remains active and recomputes the integrity digest.
    let mut age_event_tx = pool.begin().await.unwrap();
    sqlx::query("DROP TRIGGER domain_events_immutable ON domain_events")
        .execute(&mut *age_event_tx)
        .await
        .unwrap();
    sqlx::query(
        "UPDATE domain_events SET occurred_at = clock_timestamp() - INTERVAL '2 minutes' WHERE event_id = $1",
    )
    .bind(aged_event.event_id)
    .execute(&mut *age_event_tx)
    .await
    .unwrap();
    sqlx::query(
        "UPDATE domain_events SET event_hash = domain_event_integrity_hash(event_id, aggregate_type, aggregate_id, aggregate_version, event_type, schema_version, occurred_at, actor_kind, actor_id, causation_id, correlation_id, payload) WHERE event_id = $1",
    )
    .bind(aged_event.event_id)
    .execute(&mut *age_event_tx)
    .await
    .unwrap();
    sqlx::query(
        "CREATE TRIGGER domain_events_immutable BEFORE UPDATE OR DELETE ON domain_events FOR EACH ROW EXECUTE FUNCTION prevent_domain_event_change()",
    )
    .execute(&mut *age_event_tx)
    .await
    .unwrap();
    age_event_tx.commit().await.unwrap();
    let status = restarted_repository
        .status(&failure_consumer)
        .await
        .unwrap();
    assert!(status.pending_events > 0);
    assert!(status.pending_age_seconds.unwrap_or_default() >= 60);
    assert!(status.oldest_pending_at.is_some());
    assert!(status.stalled);

    // Deliberately model a corrupted stream whose first persisted event is
    // version 2. The status query must expose it instead of reporting only lag.
    let broken_aggregate = Uuid::new_v4();
    sqlx::query(
        "INSERT INTO domain_event_streams (aggregate_type, aggregate_id, current_version) VALUES ('sync_integrity_test', $1, 2)",
    )
    .bind(broken_aggregate)
    .execute(&pool)
    .await
    .unwrap();
    sqlx::query(
        "INSERT INTO domain_events (event_id, aggregate_type, aggregate_id, aggregate_version, event_type, schema_version, actor_kind, payload) VALUES ($1, 'sync_integrity_test', $2, 2, 'sync.integrity_test', 1, 'system', '{}'::jsonb)",
    )
    .bind(Uuid::new_v4())
    .bind(broken_aggregate)
    .execute(&pool)
    .await
    .unwrap();
    let integrity_status = restarted_repository
        .status(&failure_consumer)
        .await
        .unwrap();
    assert!(integrity_status.integrity_issues >= 1);
    let affected_streams = integrity_status.integrity_streams.as_array().unwrap();
    assert!(affected_streams.iter().any(|stream| {
        stream["aggregate_type"] == "sync_integrity_test"
            && stream["aggregate_id"] == broken_aggregate.to_string()
            && stream["issue"] == "stream_version_mismatch"
            && stream["current_version"] == 2
            && stream["event_count"] == 1
            && stream["first_event_version"] == 2
            && stream["last_event_version"] == 2
    }));

    // A contiguous immutable history can safely reconstruct missing stream
    // metadata. The recovery itself must append an actor-attributed event.
    let repair_aggregate = Uuid::new_v4();
    for version in 1..=2 {
        sqlx::query(
            "INSERT INTO domain_events (event_id, aggregate_type, aggregate_id, aggregate_version, event_type, schema_version, actor_kind, payload) VALUES ($1, 'sync_repair_test', $2, $3, 'sync.repair_test', 1, 'system', '{}'::jsonb)",
        )
        .bind(Uuid::new_v4())
        .bind(repair_aggregate)
        .bind(version)
        .execute(&pool)
        .await
        .unwrap();
    }
    // Recovery must reject a contiguous event sequence if an administrator
    // bypassed the append-only trigger and changed an event envelope.
    let tampered_aggregate = Uuid::new_v4();
    for version in 1..=2 {
        sqlx::query(
            "INSERT INTO domain_events (event_id, aggregate_type, aggregate_id, aggregate_version, event_type, schema_version, actor_kind, payload) VALUES ($1, 'aaa_sync_tamper_test', $2, $3, 'sync.tamper_test', 1, 'system', '{}'::jsonb)",
        )
        .bind(Uuid::new_v4())
        .bind(tampered_aggregate)
        .bind(version)
        .execute(&pool)
        .await
        .unwrap();
    }
    sqlx::query("DROP TRIGGER domain_events_immutable ON domain_events")
        .execute(&pool)
        .await
        .unwrap();
    sqlx::query(
        "UPDATE domain_events SET payload = '{\"tampered\": true}'::jsonb WHERE aggregate_type = 'aaa_sync_tamper_test' AND aggregate_id = $1 AND aggregate_version = 2",
    )
    .bind(tampered_aggregate)
    .execute(&pool)
    .await
    .unwrap();
    sqlx::query(
        "CREATE TRIGGER domain_events_immutable BEFORE UPDATE OR DELETE ON domain_events FOR EACH ROW EXECUTE FUNCTION prevent_domain_event_change()",
    )
    .execute(&pool)
    .await
    .unwrap();
    let tampered_status = restarted_repository
        .status(&failure_consumer)
        .await
        .unwrap();
    assert!(tampered_status.integrity_issues > 0);
    assert!(
        tampered_status
            .integrity_streams
            .as_array()
            .unwrap()
            .iter()
            .any(|stream| {
                stream["aggregate_type"] == "aaa_sync_tamper_test"
                    && stream["aggregate_id"] == tampered_aggregate.to_string()
                    && stream["issue"] == "event_hash_mismatch"
                    && stream["event_count"] == 1
                    && stream["first_event_version"] == 2
                    && stream["last_event_version"] == 2
            })
    );
    let tampered_recovery = restarted_repository
        .repair_stream_metadata(
            "aaa_sync_tamper_test",
            tampered_aggregate,
            None,
            "Reject recovery when an event envelope hash is invalid",
            Uuid::new_v4(),
        )
        .await;
    assert!(tampered_recovery.is_err());

    let recovery_actor = Uuid::new_v4();
    sqlx::query(
        r#"CREATE FUNCTION sai_test_reject_sync_recovery()
           RETURNS TRIGGER AS $$
           BEGIN
             IF NEW.event_type = 'sync.stream_metadata_repaired' THEN
               RAISE EXCEPTION 'injected recovery audit failure';
             END IF;
             RETURN NEW;
           END;
           $$ LANGUAGE plpgsql"#,
    )
    .execute(&pool)
    .await
    .unwrap();
    sqlx::query(
        "CREATE TRIGGER sai_test_reject_sync_recovery BEFORE INSERT ON domain_events FOR EACH ROW EXECUTE FUNCTION sai_test_reject_sync_recovery()",
    )
    .execute(&pool)
    .await
    .unwrap();
    let failed_repair = restarted_repository
        .repair_stream_metadata(
            "sync_repair_test",
            repair_aggregate,
            None,
            "Restore stream metadata after verified contiguous history",
            recovery_actor,
        )
        .await;
    assert!(failed_repair.is_err());
    let rolled_back_stream: Option<i64> = sqlx::query_scalar(
        "SELECT current_version FROM domain_event_streams WHERE aggregate_type = 'sync_repair_test' AND aggregate_id = $1",
    )
    .bind(repair_aggregate)
    .fetch_optional(&pool)
    .await
    .unwrap();
    assert_eq!(rolled_back_stream, None);
    let rolled_back_recovery_events: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM domain_events WHERE event_type = 'sync.stream_metadata_repaired' AND aggregate_type = 'sync.recovery' AND payload->>'target_aggregate_id' = $1",
    )
    .bind(repair_aggregate.to_string())
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(rolled_back_recovery_events, 0);
    sqlx::query("DROP TRIGGER sai_test_reject_sync_recovery ON domain_events")
        .execute(&pool)
        .await
        .unwrap();
    sqlx::query("DROP FUNCTION sai_test_reject_sync_recovery()")
        .execute(&pool)
        .await
        .unwrap();

    let repaired = restarted_repository
        .repair_stream_metadata(
            "sync_repair_test",
            repair_aggregate,
            None,
            "Restore stream metadata after verified contiguous history",
            recovery_actor,
        )
        .await
        .unwrap();
    assert_eq!(repaired.previous_version, None);
    assert_eq!(repaired.restored_version, 2);
    let repair_event_actor: Option<Uuid> = sqlx::query_scalar(
        "SELECT actor_id FROM domain_events WHERE event_id = $1 AND event_type = 'sync.stream_metadata_repaired'",
    )
    .bind(repaired.recovery_event_id)
    .fetch_optional(&pool)
    .await
    .unwrap();
    assert_eq!(repair_event_actor, Some(recovery_actor));
    let stale_repair = restarted_repository
        .repair_stream_metadata(
            "sync_repair_test",
            repair_aggregate,
            None,
            "Reject a stale expected stream version",
            recovery_actor,
        )
        .await;
    assert!(stale_repair.is_err());

    let unsafe_repair = restarted_repository
        .repair_stream_metadata(
            "sync_integrity_test",
            broken_aggregate,
            Some(2),
            "Attempt repair of a stream with a missing version",
            recovery_actor,
        )
        .await;
    assert!(unsafe_repair.is_err());

    // The total issue count must include every broken stream even though
    // the API intentionally returns only the first 20 diagnostic records.
    for _ in 0..21 {
        let limited_aggregate = Uuid::new_v4();
        sqlx::query(
            "INSERT INTO domain_event_streams (aggregate_type, aggregate_id, current_version) VALUES ('sync_limit_test', $1, 2)",
        )
        .bind(limited_aggregate)
        .execute(&pool)
        .await
        .unwrap();
        sqlx::query(
            "INSERT INTO domain_events (event_id, aggregate_type, aggregate_id, aggregate_version, event_type, schema_version, actor_kind, payload) VALUES ($1, 'sync_limit_test', $2, 2, 'sync.limit_test', 1, 'system', '{}'::jsonb)",
        )
        .bind(Uuid::new_v4())
        .bind(limited_aggregate)
        .execute(&pool)
        .await
        .unwrap();
    }
    let limited_status = restarted_repository
        .status(&failure_consumer)
        .await
        .unwrap();
    assert!(limited_status.integrity_issues >= 21);
    assert_eq!(
        limited_status.integrity_streams.as_array().unwrap().len(),
        20
    );
    assert!(
        limited_status.integrity_issues
            > limited_status.integrity_streams.as_array().unwrap().len() as i64
    );

    let orphan_aggregate = Uuid::new_v4();
    sqlx::query(
        "INSERT INTO domain_events (event_id, aggregate_type, aggregate_id, aggregate_version, event_type, schema_version, actor_kind, payload) VALUES ($1, 'sync_orphan_test', $2, 1, 'sync.orphan_test', 1, 'system', '{}'::jsonb)",
    )
    .bind(Uuid::new_v4())
    .bind(orphan_aggregate)
    .execute(&pool)
    .await
    .unwrap();
    let orphan_status = restarted_repository
        .status(&failure_consumer)
        .await
        .unwrap();
    assert!(
        orphan_status
            .integrity_streams
            .as_array()
            .unwrap()
            .iter()
            .any(|stream| {
                stream["aggregate_type"] == "sync_orphan_test"
                    && stream["aggregate_id"] == orphan_aggregate.to_string()
                    && stream["issue"] == "orphaned_event_stream"
                    && stream["current_version"].is_null()
                    && stream["event_count"] == 1
            })
    );

    pool.close().await;
}
