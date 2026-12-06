//! Transactional domain-event outbox and durable consumer inbox.
//!
//! Events are appended in the same PostgreSQL transaction as their domain
//! changes. Consumers process each aggregate in version order. The inbox and
//! checkpoint commit atomically, providing exactly-once database effects for
//! a consumer while transport remains at-least-once.

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use sqlx::{FromRow, PgPool, Postgres, Transaction, postgres::PgPoolOptions};
use uuid::Uuid;

#[derive(Debug, thiserror::Error)]
pub enum SyncError {
    #[error("invalid synchronization input: {0}")]
    Validation(String),
    #[error("database operation failed: {0}")]
    Database(#[from] sqlx::Error),
    #[error("database migration failed: {0}")]
    Migration(#[from] sqlx::migrate::MigrateError),
    #[error("event serialization failed: {0}")]
    Serialization(#[from] serde_json::Error),
}

#[derive(Debug, Clone)]
pub struct NewDomainEvent {
    pub aggregate_type: String,
    pub aggregate_id: Uuid,
    pub event_type: String,
    pub schema_version: i32,
    pub actor_kind: String,
    pub actor_id: Option<Uuid>,
    pub causation_id: Option<Uuid>,
    pub correlation_id: Option<Uuid>,
    pub payload: serde_json::Value,
}

#[derive(Debug, Clone, Serialize, Deserialize, FromRow)]
pub struct DomainEvent {
    pub event_id: Uuid,
    pub aggregate_type: String,
    pub aggregate_id: Uuid,
    pub aggregate_version: i64,
    pub event_type: String,
    pub schema_version: i32,
    pub occurred_at: DateTime<Utc>,
    pub actor_kind: String,
    pub actor_id: Option<Uuid>,
    pub causation_id: Option<Uuid>,
    pub correlation_id: Option<Uuid>,
    pub payload: serde_json::Value,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StreamRecoveryResult {
    pub aggregate_type: String,
    pub aggregate_id: Uuid,
    pub previous_version: Option<i64>,
    pub restored_version: i64,
    pub recovery_event_id: Uuid,
}

#[derive(Debug, Clone, Serialize, FromRow)]
pub struct SyncStatus {
    pub pending_events: i64,
    pub archived_events: i64,
    pub aggregate_streams: i64,
    pub consumer_checkpoints: i64,
    pub last_processed_at: Option<DateTime<Utc>>,
    pub oldest_pending_at: Option<DateTime<Utc>>,
    pub pending_age_seconds: Option<i64>,
    pub stalled: bool,
    pub integrity_issues: i64,
    pub integrity_streams: serde_json::Value,
}

#[derive(Clone)]
pub struct PgSyncRepository {
    pool: PgPool,
}

impl PgSyncRepository {
    pub async fn connect(database_url: &str) -> Result<Self, SyncError> {
        let pool = PgPoolOptions::new()
            .max_connections(5)
            .connect(database_url)
            .await?;
        sqlx::migrate!("../migrations").run(&pool).await?;
        Ok(Self { pool })
    }

    pub fn from_pool(pool: PgPool) -> Self {
        Self { pool }
    }

    /// Process one event for a named consumer. The consumer-wide advisory lock
    /// serializes checkpoint advancement; aggregate versions preserve ordering.
    /// The inbox receipt and checkpoint update share one transaction.
    pub async fn process_next(
        &self,
        consumer_name: &str,
    ) -> Result<Option<DomainEvent>, SyncError> {
        validate_consumer_name(consumer_name)?;
        let mut tx = self.pool.begin().await?;
        let lock_key = advisory_key(consumer_name);
        let acquired: bool = sqlx::query_scalar("SELECT pg_try_advisory_xact_lock($1)")
            .bind(lock_key)
            .fetch_one(&mut *tx)
            .await?;
        if !acquired {
            tx.rollback().await?;
            return Ok(None);
        }

        // A checkpoint is only a safe resume position when the consumer inbox
        // proves a complete receipt sequence from version 1 through that
        // position and includes the exact event referenced by the checkpoint.
        // Fail closed instead of allowing a damaged checkpoint to skip events.
        let inconsistent_checkpoint: Option<(String, Uuid, i64)> = sqlx::query_as(
            r#"SELECT c.aggregate_type, c.aggregate_id, c.last_version
               FROM sync_consumer_checkpoints c
               LEFT JOIN sync_consumer_inbox i
                 ON i.consumer_name = c.consumer_name
                AND i.aggregate_type = c.aggregate_type
                AND i.aggregate_id = c.aggregate_id
               WHERE c.consumer_name = $1
               GROUP BY c.aggregate_type, c.aggregate_id, c.last_version, c.last_event_id
               HAVING COUNT(i.event_id) <> c.last_version
                   OR COALESCE(MIN(i.aggregate_version), 0) <> 1
                   OR COALESCE(MAX(i.aggregate_version), 0) <> c.last_version
                   OR NOT BOOL_OR(i.event_id = c.last_event_id
                                  AND i.aggregate_version = c.last_version)
               LIMIT 1"#,
        )
        .bind(consumer_name)
        .fetch_optional(&mut *tx)
        .await?;
        if let Some((aggregate_type, aggregate_id, last_version)) = inconsistent_checkpoint {
            return Err(SyncError::Validation(format!(
                "consumer checkpoint is inconsistent for {aggregate_type}/{aggregate_id} at version {last_version}; investigate before resuming"
            )));
        }

        // Verify the payload hash at every checkpoint's resume boundary. This
        // keeps the steady-state check bounded to one receipt per aggregate,
        // rather than rescanning the consumer's unbounded historical inbox.
        let checkpoint_receipts = sqlx::query(
            r#"SELECT e.event_id, e.aggregate_type, e.aggregate_id,
                      e.aggregate_version, e.event_type, e.schema_version,
                      e.occurred_at, e.actor_kind, e.actor_id, e.causation_id,
                      e.correlation_id, e.payload, i.payload_hash
               FROM sync_consumer_checkpoints c
               JOIN sync_consumer_inbox i
                 ON i.consumer_name = c.consumer_name
                AND i.aggregate_type = c.aggregate_type
                AND i.aggregate_id = c.aggregate_id
                AND i.aggregate_version = c.last_version
                AND i.event_id = c.last_event_id
               JOIN domain_events e ON e.event_id = i.event_id
               WHERE c.consumer_name = $1"#,
        )
        .bind(consumer_name)
        .fetch_all(&mut *tx)
        .await?;
        for row in checkpoint_receipts {
            use sqlx::Row;
            let event = DomainEvent {
                event_id: row.try_get("event_id")?,
                aggregate_type: row.try_get("aggregate_type")?,
                aggregate_id: row.try_get("aggregate_id")?,
                aggregate_version: row.try_get("aggregate_version")?,
                event_type: row.try_get("event_type")?,
                schema_version: row.try_get("schema_version")?,
                occurred_at: row.try_get("occurred_at")?,
                actor_kind: row.try_get("actor_kind")?,
                actor_id: row.try_get("actor_id")?,
                causation_id: row.try_get("causation_id")?,
                correlation_id: row.try_get("correlation_id")?,
                payload: row.try_get("payload")?,
            };
            let stored_hash: Vec<u8> = row.try_get("payload_hash")?;
            let expected_hash = Sha256::digest(serde_json::to_vec(&event)?);
            if stored_hash.as_slice() != expected_hash.as_slice() {
                return Err(SyncError::Validation(format!(
                    "consumer inbox payload hash mismatch for {}/{}/{}; investigate before resuming",
                    event.aggregate_type, event.aggregate_id, event.aggregate_version
                )));
            }
        }

        let event = sqlx::query_as::<_, DomainEvent>(
            r#"SELECT e.event_id, e.aggregate_type, e.aggregate_id,
                      e.aggregate_version, e.event_type, e.schema_version,
                      e.occurred_at, e.actor_kind, e.actor_id, e.causation_id,
                      e.correlation_id, e.payload
               FROM domain_events e
               LEFT JOIN sync_consumer_checkpoints c
                 ON c.consumer_name = $1
                AND c.aggregate_type = e.aggregate_type
                AND c.aggregate_id = e.aggregate_id
               WHERE e.aggregate_version = COALESCE(c.last_version, 0) + 1
               ORDER BY e.occurred_at, e.event_id
               LIMIT 1
               FOR UPDATE OF e SKIP LOCKED"#,
        )
        .bind(consumer_name)
        .fetch_optional(&mut *tx)
        .await?;

        let Some(event) = event else {
            tx.commit().await?;
            return Ok(None);
        };

        let payload_hash = Sha256::digest(serde_json::to_vec(&event)?).to_vec();
        sqlx::query(
            r#"INSERT INTO sync_consumer_inbox
               (consumer_name, event_id, aggregate_type, aggregate_id,
                aggregate_version, payload_hash)
               VALUES ($1, $2, $3, $4, $5, $6)"#,
        )
        .bind(consumer_name)
        .bind(event.event_id)
        .bind(&event.aggregate_type)
        .bind(event.aggregate_id)
        .bind(event.aggregate_version)
        .bind(payload_hash)
        .execute(&mut *tx)
        .await?;

        sqlx::query(
            r#"INSERT INTO sync_consumer_checkpoints
               (consumer_name, aggregate_type, aggregate_id, last_version, last_event_id, updated_at)
               VALUES ($1, $2, $3, $4, $5, clock_timestamp())
               ON CONFLICT (consumer_name, aggregate_type, aggregate_id)
               DO UPDATE SET last_version = EXCLUDED.last_version,
                             last_event_id = EXCLUDED.last_event_id,
                             updated_at = EXCLUDED.updated_at
               WHERE sync_consumer_checkpoints.last_version + 1 = EXCLUDED.last_version"#
        )
        .bind(consumer_name)
        .bind(&event.aggregate_type)
        .bind(event.aggregate_id)
        .bind(event.aggregate_version)
        .bind(event.event_id)
        .execute(&mut *tx)
        .await?;
        let checkpoint_updated = sqlx::query(
            "SELECT 1 WHERE EXISTS (SELECT 1 FROM sync_consumer_checkpoints WHERE consumer_name = $1 AND aggregate_type = $2 AND aggregate_id = $3 AND last_version = $4 AND last_event_id = $5)"
        )
        .bind(consumer_name)
        .bind(&event.aggregate_type)
        .bind(event.aggregate_id)
        .bind(event.aggregate_version)
        .bind(event.event_id)
        .fetch_optional(&mut *tx)
        .await?
        .is_some();
        if !checkpoint_updated {
            return Err(SyncError::Validation(
                "consumer checkpoint did not advance to the processed event".into(),
            ));
        }

        tx.commit().await?;
        Ok(Some(event))
    }

    /// Rebuild only stream metadata when the immutable event history proves a
    /// complete sequence from version 1 through N. Event rows and consumer
    /// receipts are never changed or discarded.
    pub async fn repair_stream_metadata(
        &self,
        aggregate_type: &str,
        aggregate_id: Uuid,
        expected_current_version: Option<i64>,
        reason: &str,
        actor_id: Uuid,
    ) -> Result<StreamRecoveryResult, SyncError> {
        let aggregate_type = aggregate_type.trim();
        let reason = reason.trim();
        if aggregate_type.is_empty() || aggregate_type.len() > 80 {
            return Err(SyncError::Validation(
                "aggregate type must be 1-80 characters".into(),
            ));
        }
        if reason.len() < 10 || reason.len() > 1000 {
            return Err(SyncError::Validation(
                "recovery reason must be 10-1000 characters".into(),
            ));
        }

        let mut tx = self.pool.begin().await?;
        let lock_material = format!("{aggregate_type}:{aggregate_id}");
        let lock_key = advisory_key(&lock_material);
        sqlx::query("SELECT pg_advisory_xact_lock($1)")
            .bind(lock_key)
            .execute(&mut *tx)
            .await?;

        let (previous_version, event_count, first_version, last_version): (
            Option<i64>,
            i64,
            Option<i64>,
            Option<i64>,
        ) = sqlx::query_as(
            r#"SELECT
                     (SELECT current_version FROM domain_event_streams
                      WHERE aggregate_type = $1 AND aggregate_id = $2),
                     COUNT(*)::bigint, MIN(aggregate_version), MAX(aggregate_version)
                   FROM domain_events
                   WHERE aggregate_type = $1 AND aggregate_id = $2"#,
        )
        .bind(aggregate_type)
        .bind(aggregate_id)
        .fetch_one(&mut *tx)
        .await?;

        if previous_version != expected_current_version {
            return Err(SyncError::Validation("stream metadata changed since it was inspected; refresh diagnostics before retrying".into()));
        }
        let Some(restored_version) = last_version else {
            return Err(SyncError::Validation("no immutable events exist for this aggregate; automatic metadata recovery is unsafe".into()));
        };
        if event_count <= 0 || first_version != Some(1) || restored_version != event_count {
            return Err(SyncError::Validation("event history contains a version gap or invalid range; automatic metadata recovery is unsafe".into()));
        }

        // Contiguous version numbers are not sufficient proof of integrity:
        // verify every persisted envelope against its database-computed hash
        // before using the history to reconstruct stream metadata.
        let hash_mismatches: i64 = sqlx::query_scalar(
            r#"SELECT COUNT(*)::bigint
               FROM domain_events
               WHERE aggregate_type = $1 AND aggregate_id = $2
                 AND event_hash <> domain_event_integrity_hash(
                     event_id, aggregate_type, aggregate_id, aggregate_version,
                     event_type, schema_version, occurred_at, actor_kind,
                     actor_id, causation_id, correlation_id, payload
                 )"#,
        )
        .bind(aggregate_type)
        .bind(aggregate_id)
        .fetch_one(&mut *tx)
        .await?;
        if hash_mismatches > 0 {
            return Err(SyncError::Validation(format!(
                "event history contains {hash_mismatches} integrity hash mismatch(es); automatic metadata recovery is unsafe"
            )));
        }

        if previous_version == Some(restored_version) {
            return Err(SyncError::Validation(
                "stream metadata already matches the immutable event history".into(),
            ));
        }

        sqlx::query(
            r#"INSERT INTO domain_event_streams (aggregate_type, aggregate_id, current_version)
               VALUES ($1, $2, $3)
               ON CONFLICT (aggregate_type, aggregate_id)
               DO UPDATE SET current_version = EXCLUDED.current_version"#,
        )
        .bind(aggregate_type)
        .bind(aggregate_id)
        .bind(restored_version)
        .execute(&mut *tx)
        .await?;

        let recovery_event = append_event(
            &mut tx,
            NewDomainEvent {
                aggregate_type: "sync.recovery".into(),
                aggregate_id,
                event_type: "sync.stream_metadata_repaired".into(),
                schema_version: 1,
                actor_kind: "staff".into(),
                actor_id: Some(actor_id),
                causation_id: None,
                correlation_id: Some(aggregate_id),
                payload: serde_json::json!({
                    "target_aggregate_type": aggregate_type,
                    "target_aggregate_id": aggregate_id,
                    "previous_version": previous_version,
                    "restored_version": restored_version,
                    "event_count": event_count,
                    "reason": reason
                }),
            },
        )
        .await?;

        tx.commit().await?;
        Ok(StreamRecoveryResult {
            aggregate_type: aggregate_type.to_string(),
            aggregate_id,
            previous_version,
            restored_version,
            recovery_event_id: recovery_event.event_id,
        })
    }

    pub async fn status(&self, consumer_name: &str) -> Result<SyncStatus, SyncError> {
        validate_consumer_name(consumer_name)?;
        Ok(sqlx::query_as::<_, SyncStatus>(
            r#"WITH pending AS (
                 SELECT MIN(e.occurred_at) AS oldest_pending_at
                 FROM domain_events e
                 LEFT JOIN sync_consumer_inbox i
                   ON i.event_id = e.event_id AND i.consumer_name = $1
                 WHERE i.event_id IS NULL
               ), broken_streams AS (
                 SELECT s.aggregate_type, s.aggregate_id, s.current_version,
                        COUNT(e.event_id)::bigint AS event_count,
                        MIN(e.aggregate_version) AS first_event_version,
                        MAX(e.aggregate_version) AS last_event_version,
                        'stream_version_mismatch'::text AS issue
                 FROM domain_event_streams s
                 LEFT JOIN domain_events e
                   ON e.aggregate_type = s.aggregate_type
                  AND e.aggregate_id = s.aggregate_id
                 GROUP BY s.aggregate_type, s.aggregate_id, s.current_version
                 HAVING COUNT(e.event_id) <> s.current_version
                     OR COALESCE(MIN(e.aggregate_version), 0) <> 1
                     OR COALESCE(MAX(e.aggregate_version), 0) <> s.current_version
                 UNION ALL
                 SELECT e.aggregate_type, e.aggregate_id, NULL::bigint,
                        COUNT(e.event_id)::bigint,
                        MIN(e.aggregate_version), MAX(e.aggregate_version),
                        'orphaned_event_stream'::text
                 FROM domain_events e
                 LEFT JOIN domain_event_streams s
                   ON s.aggregate_type = e.aggregate_type
                  AND s.aggregate_id = e.aggregate_id
                 WHERE s.aggregate_id IS NULL
                 GROUP BY e.aggregate_type, e.aggregate_id
                 UNION ALL
                 SELECT e.aggregate_type, e.aggregate_id, s.current_version,
                        COUNT(*) FILTER (
                          WHERE e.event_hash <> domain_event_integrity_hash(
                            e.event_id, e.aggregate_type, e.aggregate_id,
                            e.aggregate_version, e.event_type, e.schema_version,
                            e.occurred_at, e.actor_kind, e.actor_id,
                            e.causation_id, e.correlation_id, e.payload
                          )
                        )::bigint AS event_count,
                        MIN(e.aggregate_version) FILTER (
                          WHERE e.event_hash <> domain_event_integrity_hash(
                            e.event_id, e.aggregate_type, e.aggregate_id,
                            e.aggregate_version, e.event_type, e.schema_version,
                            e.occurred_at, e.actor_kind, e.actor_id,
                            e.causation_id, e.correlation_id, e.payload
                          )
                        ) AS first_event_version,
                        MAX(e.aggregate_version) FILTER (
                          WHERE e.event_hash <> domain_event_integrity_hash(
                            e.event_id, e.aggregate_type, e.aggregate_id,
                            e.aggregate_version, e.event_type, e.schema_version,
                            e.occurred_at, e.actor_kind, e.actor_id,
                            e.causation_id, e.correlation_id, e.payload
                          )
                        ) AS last_event_version,
                        'event_hash_mismatch'::text AS issue
                 FROM domain_events e
                 LEFT JOIN domain_event_streams s
                   ON s.aggregate_type = e.aggregate_type
                  AND s.aggregate_id = e.aggregate_id
                 GROUP BY e.aggregate_type, e.aggregate_id, s.current_version
                 HAVING COUNT(*) FILTER (
                   WHERE e.event_hash <> domain_event_integrity_hash(
                     e.event_id, e.aggregate_type, e.aggregate_id,
                     e.aggregate_version, e.event_type, e.schema_version,
                     e.occurred_at, e.actor_kind, e.actor_id,
                     e.causation_id, e.correlation_id, e.payload
                   )
                 ) > 0
               ), integrity AS (
                 SELECT
                   (SELECT COUNT(*) FROM broken_streams)::bigint AS integrity_issues,
                   COALESCE(
                     (SELECT jsonb_agg(jsonb_build_object(
                       'aggregate_type', aggregate_type,
                       'aggregate_id', aggregate_id,
                       'issue', issue,
                       'current_version', current_version,
                       'event_count', event_count,
                       'first_event_version', first_event_version,
                       'last_event_version', last_event_version
                     ) ORDER BY aggregate_type, aggregate_id)
                      FROM (SELECT * FROM broken_streams ORDER BY (issue = 'orphaned_event_stream') DESC, (issue = 'event_hash_mismatch') DESC, aggregate_type, aggregate_id LIMIT 20) limited_broken_streams),
                     '[]'::jsonb
                   ) AS integrity_streams
               ), lag AS (
                 SELECT oldest_pending_at,
                        CASE WHEN oldest_pending_at IS NULL THEN NULL
                             ELSE GREATEST(0, EXTRACT(EPOCH FROM (clock_timestamp() - oldest_pending_at))::bigint)
                        END AS pending_age_seconds
                 FROM pending
               )
               SELECT
                 (SELECT COUNT(*) FROM domain_events e
                   LEFT JOIN sync_consumer_inbox i
                     ON i.event_id = e.event_id AND i.consumer_name = $1
                   WHERE i.event_id IS NULL)::bigint AS pending_events,
                 (SELECT COUNT(*) FROM sync_consumer_inbox WHERE consumer_name = $1)::bigint AS archived_events,
                 (SELECT COUNT(*) FROM domain_event_streams)::bigint AS aggregate_streams,
                 (SELECT COUNT(*) FROM sync_consumer_checkpoints WHERE consumer_name = $1)::bigint AS consumer_checkpoints,
                 (SELECT MAX(processed_at) FROM sync_consumer_inbox WHERE consumer_name = $1) AS last_processed_at,
                 lag.oldest_pending_at,
                 lag.pending_age_seconds,
                 COALESCE(lag.pending_age_seconds >= 60, false) AS stalled,
                 integrity.integrity_issues,
                 integrity.integrity_streams
               FROM lag CROSS JOIN integrity"#
        )
        .bind(consumer_name)
        .fetch_one(&self.pool)
        .await?)
    }
}

/// Append an event inside the caller's domain transaction. Aggregate versions
/// are allocated under a row lock, so concurrent writes to one aggregate cannot
/// publish out-of-order versions.
pub async fn append_event(
    tx: &mut Transaction<'_, Postgres>,
    event: NewDomainEvent,
) -> Result<DomainEvent, sqlx::Error> {
    let aggregate_type = event.aggregate_type.trim();
    let lock_key = advisory_key(&format!("{aggregate_type}:{}", event.aggregate_id));
    sqlx::query("SELECT pg_advisory_xact_lock($1)")
        .bind(lock_key)
        .execute(&mut **tx)
        .await?;

    let version: i64 = sqlx::query_scalar(
        r#"INSERT INTO domain_event_streams (aggregate_type, aggregate_id, current_version)
           VALUES ($1, $2, 1)
           ON CONFLICT (aggregate_type, aggregate_id)
           DO UPDATE SET current_version = domain_event_streams.current_version + 1
           RETURNING current_version"#,
    )
    .bind(aggregate_type)
    .bind(event.aggregate_id)
    .fetch_one(&mut **tx)
    .await?;

    let stored = sqlx::query_as::<_, DomainEvent>(
        r#"INSERT INTO domain_events
           (event_id, aggregate_type, aggregate_id, aggregate_version,
            event_type, schema_version, actor_kind, actor_id,
            causation_id, correlation_id, payload)
           VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11)
           RETURNING event_id, aggregate_type, aggregate_id, aggregate_version,
                     event_type, schema_version, occurred_at, actor_kind, actor_id,
                     causation_id, correlation_id, payload"#,
    )
    .bind(Uuid::new_v4())
    .bind(event.aggregate_type.trim())
    .bind(event.aggregate_id)
    .bind(version)
    .bind(event.event_type.trim())
    .bind(event.schema_version)
    .bind(event.actor_kind)
    .bind(event.actor_id)
    .bind(event.causation_id)
    .bind(event.correlation_id)
    .bind(event.payload)
    .fetch_one(&mut **tx)
    .await?;

    Ok(stored)
}

fn validate_consumer_name(name: &str) -> Result<(), SyncError> {
    if name.trim().is_empty()
        || name.len() > 100
        || !name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-' || b == b'.')
    {
        return Err(SyncError::Validation(
            "consumer name must be 1-100 ASCII letters, digits, '.', '_' or '-'".into(),
        ));
    }
    Ok(())
}

fn advisory_key(name: &str) -> i64 {
    let digest = Sha256::digest(name.as_bytes());
    i64::from_be_bytes(digest[..8].try_into().expect("SHA-256 prefix"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn validates_consumer_names() {
        assert!(validate_consumer_name("local_archive-v1").is_ok());
        assert!(validate_consumer_name("").is_err());
        assert!(validate_consumer_name("remote consumer").is_err());
        assert!(validate_consumer_name(&"x".repeat(101)).is_err());
    }

    #[test]
    fn advisory_key_is_stable() {
        assert_eq!(advisory_key("local_archive"), advisory_key("local_archive"));
        assert_ne!(advisory_key("local_archive"), advisory_key("replica"));
    }
}
