//! Scanner enrollment, scan-run tracking, and idempotent device observations.

use std::time::Duration;

use base64::{Engine as _, engine::general_purpose::URL_SAFE_NO_PAD};
use chrono::{DateTime, Duration as ChronoDuration, Utc};
use rand::{RngCore, rngs::OsRng};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use sqlx::{FromRow, PgPool, postgres::PgPoolOptions};
use uuid::Uuid;

const MAX_BATCH_SIZE: usize = 100;
const MAX_MEMORY_BYTES: i64 = 4_i64 * 1024 * 1024 * 1024 * 1024;
const MAX_STORAGE_BYTES: i64 = 1024_i64 * 1024 * 1024 * 1024 * 1024;

#[derive(Debug, thiserror::Error)]
pub enum DiscoveryError {
    #[error("invalid discovery input: {0}")]
    Validation(String),
    #[error("agent credential is invalid or revoked")]
    Unauthorized,
    #[error("agent was not found")]
    AgentNotFound,
    #[error("inventory asset was not found")]
    AssetNotFound,
    #[error("scan run was not found")]
    ScanNotFound,
    #[error("scan run is already closed")]
    ScanClosed,
    #[error("agent name already exists")]
    DuplicateAgentName,
    #[error("agent or asset is already linked")]
    AlreadyLinked,
    #[error("agent has no active asset link")]
    LinkNotFound,
    #[error("database operation failed: {0}")]
    Database(#[from] sqlx::Error),
    #[error("database migration failed: {0}")]
    Migration(#[from] sqlx::migrate::MigrateError),
    #[error("observation serialization failed: {0}")]
    Serialization(#[from] serde_json::Error),
}

#[derive(Debug, Clone, Serialize, FromRow)]
pub struct AgentSummary {
    pub id: Uuid,
    pub name: String,
    pub department: String,
    pub location: String,
    pub enrolled_by: Uuid,
    pub enrollment_reason: String,
    pub agent_version: Option<String>,
    pub created_at: DateTime<Utc>,
    pub last_seen_at: Option<DateTime<Utc>>,
    pub revoked_at: Option<DateTime<Utc>>,
    pub revoked_by: Option<Uuid>,
    pub revocation_reason: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct AgentEnrollment {
    pub token: String,
    pub agent: AgentSummary,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct AgentEnrollmentInput {
    pub name: String,
    pub department: String,
    pub location: String,
    pub reason: String,
}

#[derive(Debug, Clone, Serialize, FromRow)]
pub struct AgentPrincipal {
    pub id: Uuid,
    pub name: String,
}

#[derive(Debug, Clone, Serialize, FromRow)]
pub struct ScanRun {
    pub id: Uuid,
    pub agent_id: Uuid,
    pub external_run_id: Uuid,
    pub status: String,
    pub started_at: DateTime<Utc>,
    pub completed_at: Option<DateTime<Utc>>,
    pub accepted_count: i32,
    pub duplicate_count: i32,
    pub rejected_count: i32,
}

#[derive(Debug, Clone, Deserialize)]
pub struct CreateScanBatchInput {
    pub name: String,
    pub reason: String,
    pub agent_ids: Vec<Uuid>,
}

#[derive(Debug, Clone, Serialize, FromRow)]
pub struct ScanBatchSummary {
    pub id: Uuid,
    pub name: String,
    pub reason: String,
    pub status: String,
    pub expected_agents: i32,
    pub completed_agents: i32,
    pub failed_agents: i32,
    pub created_by: Uuid,
    pub created_at: DateTime<Utc>,
    pub completed_at: Option<DateTime<Utc>>,
}

#[derive(Debug, Clone, Serialize, FromRow)]
pub struct AgentScanJob {
    pub id: Uuid,
    pub batch_id: Uuid,
    pub agent_id: Uuid,
    pub status: String,
    pub attempts: i32,
    pub lease_expires_at: Option<DateTime<Utc>>,
    pub scan_run_id: Option<Uuid>,
}

#[derive(Debug, Clone, Serialize, FromRow)]
pub struct ClaimedScanJob {
    pub job_id: Uuid,
    pub batch_id: Uuid,
    pub external_run_id: Uuid,
    pub batch_name: String,
}

#[derive(Debug, Clone, Serialize, FromRow)]
pub struct ScanRunSummary {
    pub id: Uuid,
    pub agent_id: Uuid,
    pub agent_name: String,
    pub department: String,
    pub location: String,
    pub status: String,
    pub started_at: DateTime<Utc>,
    pub completed_at: Option<DateTime<Utc>>,
    pub accepted_count: i32,
    pub duplicate_count: i32,
    pub rejected_count: i32,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct ObservationInput {
    pub idempotency_key: Uuid,
    pub observed_at: DateTime<Utc>,
    pub hostname: String,
    pub manufacturer: Option<String>,
    pub model: Option<String>,
    pub os_name: Option<String>,
    pub os_version: Option<String>,
    pub cpu_name: Option<String>,
    pub memory_bytes: i64,
    pub storage_bytes: i64,
}

#[derive(Debug, Clone, Serialize)]
pub struct ObservationRejection {
    pub idempotency_key: Uuid,
    pub reason: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct BatchResult {
    pub accepted: usize,
    pub duplicates: usize,
    pub rejected: usize,
    pub rejections: Vec<ObservationRejection>,
}

#[derive(Debug, Clone, Serialize, FromRow)]
pub struct DeviceObservation {
    pub id: Uuid,
    pub agent_id: Uuid,
    pub scan_run_id: Uuid,
    pub idempotency_key: Uuid,
    pub observed_at: DateTime<Utc>,
    pub hostname: String,
    pub manufacturer: Option<String>,
    pub model: Option<String>,
    pub os_name: Option<String>,
    pub os_version: Option<String>,
    pub cpu_name: Option<String>,
    pub memory_bytes: i64,
    pub storage_bytes: i64,
    #[serde(skip_serializing)]
    pub payload_hash: Vec<u8>,
    pub received_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, FromRow)]
pub struct LatestAgentObservation {
    pub agent_id: Uuid,
    pub agent_name: String,
    pub department: String,
    pub location: String,
    pub observed_at: DateTime<Utc>,
    pub hostname: String,
    pub manufacturer: Option<String>,
    pub model: Option<String>,
    pub os_name: Option<String>,
    pub os_version: Option<String>,
    pub cpu_name: Option<String>,
    pub memory_bytes: i64,
    pub storage_bytes: i64,
    pub last_seen_at: Option<DateTime<Utc>>,
}

#[derive(Debug, Clone, Serialize, FromRow)]
pub struct AgentAssetLink {
    pub agent_id: Uuid,
    pub asset_id: Uuid,
    pub linked_by: Uuid,
    pub reason: String,
    pub linked_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, FromRow)]
pub struct AgentLinkEvent {
    pub id: Uuid,
    pub agent_id: Uuid,
    pub asset_id: Uuid,
    pub actor_staff_id: Uuid,
    pub action: String,
    pub reason: String,
    pub recorded_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, FromRow)]
pub struct LinkedAgentObservation {
    pub asset_id: Uuid,
    pub agent_id: Uuid,
    pub agent_name: String,
    pub observed_at: Option<DateTime<Utc>>,
    pub hostname: Option<String>,
    pub manufacturer: Option<String>,
    pub model: Option<String>,
    pub os_name: Option<String>,
    pub os_version: Option<String>,
    pub cpu_name: Option<String>,
    pub memory_bytes: Option<i64>,
    pub storage_bytes: Option<i64>,
    pub last_seen_at: Option<DateTime<Utc>>,
    pub revoked_at: Option<DateTime<Utc>>,
}

#[derive(Clone)]
pub struct PgDiscoveryRepository {
    pool: PgPool,
}

impl PgDiscoveryRepository {
    pub async fn connect(database_url: &str) -> Result<Self, DiscoveryError> {
        let pool = PgPoolOptions::new()
            .max_connections(10)
            .acquire_timeout(Duration::from_secs(5))
            .connect(database_url)
            .await?;
        sqlx::migrate!("../migrations").run(&pool).await?;
        Ok(Self { pool })
    }

    pub fn from_pool(pool: PgPool) -> Self {
        Self { pool }
    }

    pub async fn enroll_agent(
        &self,
        name: &str,
        department: &str,
        location: &str,
        actor_staff_id: Uuid,
        reason: &str,
    ) -> Result<AgentEnrollment, DiscoveryError> {
        validate_text("agent name", name, 120)?;
        validate_text("department", department, 120)?;
        validate_text("location", location, 120)?;
        validate_text("enrollment reason", reason, 500)?;
        let mut random = [0_u8; 32];
        OsRng.fill_bytes(&mut random);
        let token = URL_SAFE_NO_PAD.encode(random);
        let token_hash = hash_token(&token);
        let id = Uuid::new_v4();
        let mut transaction = self.pool.begin().await?;

        let agent = sqlx::query_as::<_, AgentSummary>(
            r#"INSERT INTO discovery_agents (
                   id, name, department, location, token_hash, enrolled_by, enrollment_reason
               )
               VALUES ($1, $2, $3, $4, $5, $6, $7)
               RETURNING id, name, department, location, enrolled_by, enrollment_reason,
                         agent_version, created_at, last_seen_at, revoked_at, revoked_by,
                         revocation_reason"#,
        )
        .bind(id)
        .bind(name.trim())
        .bind(department.trim())
        .bind(location.trim())
        .bind(token_hash.as_slice())
        .bind(actor_staff_id)
        .bind(reason.trim())
        .fetch_one(&mut *transaction)
        .await
        .map_err(map_duplicate_agent_name)?;

        sai_sync::append_event(
            &mut transaction,
            sai_sync::NewDomainEvent {
                aggregate_type: "agent".into(),
                aggregate_id: id,
                event_type: "discovery.agent_enrolled".into(),
                schema_version: 1,
                actor_kind: "staff".into(),
                actor_id: Some(actor_staff_id),
                causation_id: None,
                correlation_id: Some(id),
                payload: serde_json::to_value(&agent)?,
            },
        )
        .await?;

        transaction.commit().await?;
        Ok(AgentEnrollment { token, agent })
    }

    pub async fn enroll_agents(
        &self,
        requests: &[AgentEnrollmentInput],
        actor_staff_id: Uuid,
    ) -> Result<Vec<AgentEnrollment>, DiscoveryError> {
        if requests.is_empty() || requests.len() > 100 {
            return Err(DiscoveryError::Validation(
                "batch enrollment must contain between 1 and 100 agents".into(),
            ));
        }

        for request in requests {
            validate_text("agent name", &request.name, 120)?;
            validate_text("department", &request.department, 120)?;
            validate_text("location", &request.location, 120)?;
            validate_text("enrollment reason", &request.reason, 500)?;
        }

        let mut transaction = self.pool.begin().await?;
        let mut enrollments = Vec::with_capacity(requests.len());
        for request in requests {
            let mut random = [0_u8; 32];
            OsRng.fill_bytes(&mut random);
            let token = URL_SAFE_NO_PAD.encode(random);
            let token_hash = hash_token(&token);
            let agent = sqlx::query_as::<_, AgentSummary>(
                r#"
                INSERT INTO discovery_agents (
                    id, name, department, location, token_hash, enrolled_by, enrollment_reason
                )
                VALUES ($1, $2, $3, $4, $5, $6, $7)
                RETURNING id, name, department, location, enrolled_by, enrollment_reason, agent_version,
                          created_at, last_seen_at, revoked_at, revoked_by, revocation_reason
                "#,
            )
            .bind(Uuid::new_v4())
            .bind(request.name.trim())
            .bind(request.department.trim())
            .bind(request.location.trim())
            .bind(token_hash.as_slice())
            .bind(actor_staff_id)
            .bind(request.reason.trim())
            .fetch_one(&mut *transaction)
            .await
            .map_err(map_duplicate_agent_name)?;

            sai_sync::append_event(
                &mut transaction,
                sai_sync::NewDomainEvent {
                    aggregate_type: "agent".into(),
                    aggregate_id: agent.id,
                    event_type: "discovery.agent_enrolled".into(),
                    schema_version: 1,
                    actor_kind: "staff".into(),
                    actor_id: Some(actor_staff_id),
                    causation_id: None,
                    correlation_id: Some(agent.id),
                    payload: serde_json::to_value(&agent)?,
                },
            )
            .await?;
            enrollments.push(AgentEnrollment { token, agent });
        }

        transaction.commit().await?;
        Ok(enrollments)
    }

    pub async fn list_agents(&self) -> Result<Vec<AgentSummary>, DiscoveryError> {
        Ok(sqlx::query_as::<_, AgentSummary>(
            r#"
            SELECT id, name, department, location, enrolled_by, enrollment_reason, agent_version,
                   created_at, last_seen_at, revoked_at, revoked_by, revocation_reason
            FROM discovery_agents
            ORDER BY name ASC
            "#,
        )
        .fetch_all(&self.pool)
        .await?)
    }

    pub async fn authenticate_agent(&self, token: &str) -> Result<AgentPrincipal, DiscoveryError> {
        if token.len() < 32 || token.len() > 128 {
            return Err(DiscoveryError::Unauthorized);
        }
        let token_hash = hash_token(token);
        let agent = sqlx::query_as::<_, AgentPrincipal>(
            r#"
            SELECT id, name
            FROM discovery_agents
            WHERE token_hash = $1 AND revoked_at IS NULL
            "#,
        )
        .bind(token_hash.as_slice())
        .fetch_optional(&self.pool)
        .await?
        .ok_or(DiscoveryError::Unauthorized)?;

        let updated = sqlx::query(
            "UPDATE discovery_agents SET last_seen_at = NOW() WHERE id = $1 AND revoked_at IS NULL",
        )
        .bind(agent.id)
        .execute(&self.pool)
        .await?;
        if updated.rows_affected() == 0 {
            return Err(DiscoveryError::Unauthorized);
        }

        Ok(agent)
    }

    pub async fn revoke_agent(
        &self,
        agent_id: Uuid,
        actor_staff_id: Uuid,
        reason: &str,
    ) -> Result<AgentSummary, DiscoveryError> {
        validate_text("revocation reason", reason, 500)?;
        let mut transaction = self.pool.begin().await?;
        let current = sqlx::query_as::<_, AgentSummary>(
            r#"SELECT id, name, department, location, enrolled_by, enrollment_reason,
                      agent_version, created_at, last_seen_at, revoked_at, revoked_by,
                      revocation_reason
               FROM discovery_agents WHERE id = $1 FOR UPDATE"#,
        )
        .bind(agent_id)
        .fetch_optional(&mut *transaction)
        .await?
        .ok_or(DiscoveryError::AgentNotFound)?;

        if current.revoked_at.is_some() {
            transaction.commit().await?;
            return Ok(current);
        }

        let updated = sqlx::query_as::<_, AgentSummary>(
            r#"UPDATE discovery_agents
               SET revoked_at = NOW(), revoked_by = $2, revocation_reason = $3
               WHERE id = $1
               RETURNING id, name, department, location, enrolled_by, enrollment_reason,
                         agent_version, created_at, last_seen_at, revoked_at, revoked_by,
                         revocation_reason"#,
        )
        .bind(agent_id)
        .bind(actor_staff_id)
        .bind(reason.trim())
        .fetch_one(&mut *transaction)
        .await?;

        sai_sync::append_event(
            &mut transaction,
            sai_sync::NewDomainEvent {
                aggregate_type: "agent".into(),
                aggregate_id: agent_id,
                event_type: "discovery.agent_revoked".into(),
                schema_version: 1,
                actor_kind: "staff".into(),
                actor_id: Some(actor_staff_id),
                causation_id: None,
                correlation_id: Some(agent_id),
                payload: serde_json::json!({ "agent": updated, "reason": reason.trim() }),
            },
        )
        .await?;

        transaction.commit().await?;
        Ok(updated)
    }

    pub async fn start_scan(
        &self,
        agent_id: Uuid,
        external_run_id: Uuid,
        started_at: DateTime<Utc>,
    ) -> Result<ScanRun, DiscoveryError> {
        let now = Utc::now();
        if started_at > now + ChronoDuration::minutes(5)
            || started_at < now - ChronoDuration::days(1)
        {
            return Err(DiscoveryError::Validation(
                "scan start time is outside the accepted clock window".into(),
            ));
        }

        let mut transaction = self.pool.begin().await?;
        let inserted = sqlx::query_as::<_, ScanRun>(
            r#"INSERT INTO discovery_scan_runs (id, agent_id, external_run_id, started_at)
               SELECT $1, id, $2, $3
               FROM discovery_agents
               WHERE id = $4 AND revoked_at IS NULL
               ON CONFLICT (agent_id, external_run_id) DO NOTHING
               RETURNING id, agent_id, external_run_id, status, started_at,
                         completed_at, accepted_count, duplicate_count, rejected_count"#,
        )
        .bind(Uuid::new_v4())
        .bind(external_run_id)
        .bind(started_at)
        .bind(agent_id)
        .fetch_optional(&mut *transaction)
        .await?;

        if let Some(scan) = inserted {
            sai_sync::append_event(
                &mut transaction,
                sai_sync::NewDomainEvent {
                    aggregate_type: "scan_run".into(),
                    aggregate_id: scan.id,
                    event_type: "discovery.scan_started".into(),
                    schema_version: 1,
                    actor_kind: "agent".into(),
                    actor_id: Some(agent_id),
                    causation_id: Some(external_run_id),
                    correlation_id: Some(scan.id),
                    payload: serde_json::to_value(&scan)?,
                },
            )
            .await?;
            transaction.commit().await?;
            return Ok(scan);
        }

        let existing = sqlx::query_as::<_, ScanRun>(
            r#"SELECT id, agent_id, external_run_id, status, started_at,
                      completed_at, accepted_count, duplicate_count, rejected_count
               FROM discovery_scan_runs
               WHERE agent_id = $1 AND external_run_id = $2"#,
        )
        .bind(agent_id)
        .bind(external_run_id)
        .fetch_optional(&mut *transaction)
        .await?
        .ok_or(DiscoveryError::Unauthorized)?;
        transaction.commit().await?;
        Ok(existing)
    }

    pub async fn submit_observations(
        &self,
        agent_id: Uuid,
        scan_run_id: Uuid,
        observations: Vec<ObservationInput>,
    ) -> Result<BatchResult, DiscoveryError> {
        if observations.is_empty() || observations.len() > MAX_BATCH_SIZE {
            return Err(DiscoveryError::Validation(format!(
                "batch must contain between 1 and {MAX_BATCH_SIZE} observations"
            )));
        }

        let mut transaction = self.pool.begin().await?;
        let active_agent: Option<Uuid> = sqlx::query_scalar(
            "SELECT id FROM discovery_agents WHERE id = $1 AND revoked_at IS NULL FOR SHARE",
        )
        .bind(agent_id)
        .fetch_optional(&mut *transaction)
        .await?;
        if active_agent.is_none() {
            return Err(DiscoveryError::Unauthorized);
        }

        let scan = sqlx::query_as::<_, ScanRun>(
            r#"
            SELECT id, agent_id, external_run_id, status, started_at,
                   completed_at, accepted_count, duplicate_count, rejected_count
            FROM discovery_scan_runs
            WHERE id = $1 AND agent_id = $2
            FOR UPDATE
            "#,
        )
        .bind(scan_run_id)
        .bind(agent_id)
        .fetch_optional(&mut *transaction)
        .await?
        .ok_or(DiscoveryError::ScanNotFound)?;

        if scan.status != "running" {
            return Err(DiscoveryError::ScanClosed);
        }

        let mut result = BatchResult {
            accepted: 0,
            duplicates: 0,
            rejected: 0,
            rejections: Vec::new(),
        };

        for observation in observations {
            if let Err(reason) = validate_observation(&observation) {
                result.rejected += 1;
                result.rejections.push(ObservationRejection {
                    idempotency_key: observation.idempotency_key,
                    reason,
                });
                continue;
            }

            let payload_hash = Sha256::digest(serde_json::to_vec(&observation)?).to_vec();
            let observation_id = Uuid::new_v4();
            let inserted = sqlx::query(
                r#"
                INSERT INTO device_observations (
                    id, agent_id, scan_run_id, idempotency_key, observed_at,
                    hostname, manufacturer, model, os_name, os_version, cpu_name,
                    memory_bytes, storage_bytes, payload_hash
                )
                VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, $14)
                ON CONFLICT (agent_id, idempotency_key) DO NOTHING
                "#,
            )
            .bind(observation_id)
            .bind(agent_id)
            .bind(scan_run_id)
            .bind(observation.idempotency_key)
            .bind(observation.observed_at)
            .bind(observation.hostname.trim())
            .bind(trim_optional(observation.manufacturer.as_deref()))
            .bind(trim_optional(observation.model.as_deref()))
            .bind(trim_optional(observation.os_name.as_deref()))
            .bind(trim_optional(observation.os_version.as_deref()))
            .bind(trim_optional(observation.cpu_name.as_deref()))
            .bind(observation.memory_bytes)
            .bind(observation.storage_bytes)
            .bind(&payload_hash)
            .execute(&mut *transaction)
            .await?;

            if inserted.rows_affected() == 1 {
                result.accepted += 1;
                sai_sync::append_event(
                    &mut transaction,
                    sai_sync::NewDomainEvent {
                        aggregate_type: "agent_observation".into(),
                        aggregate_id: observation_id,
                        event_type: "discovery.observation_recorded".into(),
                        schema_version: 1,
                        actor_kind: "agent".into(),
                        actor_id: Some(agent_id),
                        causation_id: Some(observation.idempotency_key),
                        correlation_id: Some(scan_run_id),
                        payload: serde_json::json!({
                            "observation_id": observation_id,
                            "agent_id": agent_id,
                            "scan_run_id": scan_run_id,
                            "observation": observation,
                        }),
                    },
                )
                .await?;
            } else {
                let existing_hash: Vec<u8> = sqlx::query_scalar(
                    "SELECT payload_hash FROM device_observations WHERE agent_id = $1 AND idempotency_key = $2",
                )
                .bind(agent_id)
                .bind(observation.idempotency_key)
                .fetch_one(&mut *transaction)
                .await?;
                if existing_hash == payload_hash {
                    result.duplicates += 1;
                } else {
                    result.rejected += 1;
                    result.rejections.push(ObservationRejection {
                        idempotency_key: observation.idempotency_key,
                        reason: "idempotency key was reused with different observation data".into(),
                    });
                }
            }
        }

        sqlx::query(
            r#"
            UPDATE discovery_scan_runs
            SET accepted_count = accepted_count + $2,
                duplicate_count = duplicate_count + $3,
                rejected_count = rejected_count + $4
            WHERE id = $1
            "#,
        )
        .bind(scan_run_id)
        .bind(result.accepted as i32)
        .bind(result.duplicates as i32)
        .bind(result.rejected as i32)
        .execute(&mut *transaction)
        .await?;

        transaction.commit().await?;
        Ok(result)
    }

    pub async fn complete_scan(
        &self,
        agent_id: Uuid,
        scan_run_id: Uuid,
    ) -> Result<ScanRun, DiscoveryError> {
        let mut transaction = self.pool.begin().await?;
        let updated = sqlx::query_as::<_, ScanRun>(
            r#"UPDATE discovery_scan_runs
               SET status = CASE WHEN rejected_count > 0 THEN 'partial' ELSE 'completed' END,
                   completed_at = COALESCE(completed_at, NOW())
               WHERE id = $1 AND agent_id = $2 AND status = 'running'
               RETURNING id, agent_id, external_run_id, status, started_at,
                         completed_at, accepted_count, duplicate_count, rejected_count"#,
        )
        .bind(scan_run_id)
        .bind(agent_id)
        .fetch_optional(&mut *transaction)
        .await?;

        if let Some(scan) = updated {
            sai_sync::append_event(
                &mut transaction,
                sai_sync::NewDomainEvent {
                    aggregate_type: "scan_run".into(),
                    aggregate_id: scan.id,
                    event_type: "discovery.scan_completed".into(),
                    schema_version: 1,
                    actor_kind: "agent".into(),
                    actor_id: Some(agent_id),
                    causation_id: Some(scan.external_run_id),
                    correlation_id: Some(scan.id),
                    payload: serde_json::to_value(&scan)?,
                },
            )
            .await?;
            transaction.commit().await?;
            return Ok(scan);
        }

        let existing = sqlx::query_as::<_, ScanRun>(
            r#"SELECT id, agent_id, external_run_id, status, started_at,
                      completed_at, accepted_count, duplicate_count, rejected_count
               FROM discovery_scan_runs
               WHERE id = $1 AND agent_id = $2"#,
        )
        .bind(scan_run_id)
        .bind(agent_id)
        .fetch_optional(&mut *transaction)
        .await?
        .ok_or(DiscoveryError::ScanNotFound)?;
        transaction.commit().await?;
        Ok(existing)
    }

    pub async fn create_scan_batch(
        &self,
        name: &str,
        reason: &str,
        agent_ids: &[Uuid],
        actor_staff_id: Uuid,
    ) -> Result<ScanBatchSummary, DiscoveryError> {
        validate_text("batch name", name, 120)?;
        validate_text("batch reason", reason, 500)?;
        if agent_ids.is_empty() || agent_ids.len() > 500 {
            return Err(DiscoveryError::Validation(
                "scan batch must target between 1 and 500 agents".into(),
            ));
        }
        let mut unique = std::collections::HashSet::new();
        if agent_ids.iter().any(|id| !unique.insert(*id)) {
            return Err(DiscoveryError::Validation(
                "scan batch contains duplicate agent IDs".into(),
            ));
        }
        let mut tx = self.pool.begin().await?;
        let active_ids: Vec<Uuid> = sqlx::query_scalar(
            "SELECT id FROM discovery_agents WHERE id = ANY($1) AND revoked_at IS NULL FOR SHARE",
        )
        .bind(agent_ids.to_vec())
        .fetch_all(&mut *tx)
        .await?;
        if active_ids.len() != agent_ids.len() {
            return Err(DiscoveryError::Validation(
                "one or more selected agents are missing or revoked".into(),
            ));
        }
        let batch_id = Uuid::new_v4();
        let batch = sqlx::query_as::<_, ScanBatchSummary>(
            r#"INSERT INTO discovery_scan_batches
               (id, name, reason, status, expected_agents, created_by)
               VALUES ($1, $2, $3, 'queued', $4, $5)
               RETURNING id, name, reason, status, expected_agents, completed_agents,
                         failed_agents, created_by, created_at, completed_at"#,
        )
        .bind(batch_id)
        .bind(name.trim())
        .bind(reason.trim())
        .bind(agent_ids.len() as i32)
        .bind(actor_staff_id)
        .fetch_one(&mut *tx)
        .await?;
        for agent_id in agent_ids {
            sqlx::query(
                "INSERT INTO discovery_scan_jobs (id, batch_id, agent_id) VALUES ($1, $2, $3)",
            )
            .bind(Uuid::new_v4())
            .bind(batch_id)
            .bind(agent_id)
            .execute(&mut *tx)
            .await?;
        }
        sai_sync::append_event(
            &mut tx,
            sai_sync::NewDomainEvent {
                aggregate_type: "scan_batch".into(),
                aggregate_id: batch_id,
                event_type: "discovery.scan_batch_created".into(),
                schema_version: 1,
                actor_kind: "staff".into(),
                actor_id: Some(actor_staff_id),
                causation_id: None,
                correlation_id: Some(batch_id),
                payload: serde_json::json!({
                    "batch": batch,
                    "selected_agent_ids": agent_ids,
                }),
            },
        )
        .await?;
        tx.commit().await?;
        Ok(batch)
    }

    pub async fn list_scan_batches(
        &self,
        limit: i64,
    ) -> Result<Vec<ScanBatchSummary>, DiscoveryError> {
        // Reconcile expired jobs before presenting progress. Without this, a batch
        // whose last agent disappeared after its final lease could remain "running"
        // forever if no agent checked in again.
        let mut tx = self.pool.begin().await?;
        let expired_jobs = sqlx::query_as::<_, (Uuid, Uuid, Uuid, i32)>(
            r#"UPDATE discovery_scan_jobs
               SET status = 'failed', completed_at = NOW(), lease_expires_at = NULL
               WHERE status = 'leased' AND lease_expires_at < NOW() AND attempts >= 5
               RETURNING id, batch_id, agent_id, attempts"#,
        )
        .fetch_all(&mut *tx)
        .await?;
        for (job_id, batch_id, agent_id, attempts) in expired_jobs {
            sai_sync::append_event(
                &mut tx,
                sai_sync::NewDomainEvent {
                    aggregate_type: "scan_batch".into(),
                    aggregate_id: batch_id,
                    event_type: "discovery.scan_job_failed".into(),
                    schema_version: 1,
                    actor_kind: "system".into(),
                    actor_id: None,
                    causation_id: Some(job_id),
                    correlation_id: Some(batch_id),
                    payload: serde_json::json!({
                        "job_id": job_id,
                        "agent_id": agent_id,
                        "attempts": attempts,
                        "failure_reason": "lease_expired_max_attempts",
                    }),
                },
            )
            .await?;
        }

        sqlx::query(
            r#"UPDATE discovery_scan_batches b
               SET completed_agents = counts.completed,
                   failed_agents = counts.failed,
                   status = CASE
                     WHEN counts.completed + counts.failed = b.expected_agents
                       THEN CASE WHEN counts.failed = 0 THEN 'completed' ELSE 'partial' END
                     WHEN counts.completed + counts.failed + counts.leased > 0 THEN 'running'
                     ELSE 'queued'
                   END,
                   completed_at = CASE
                     WHEN counts.completed + counts.failed = b.expected_agents
                       THEN COALESCE(b.completed_at, NOW())
                     ELSE NULL
                   END
               FROM (
                 SELECT batch_id,
                   COUNT(*) FILTER (WHERE status = 'completed')::int AS completed,
                   COUNT(*) FILTER (WHERE status = 'failed')::int AS failed,
                   COUNT(*) FILTER (WHERE status = 'leased')::int AS leased
                 FROM discovery_scan_jobs
                 GROUP BY batch_id
               ) counts
               WHERE b.id = counts.batch_id"#,
        )
        .execute(&mut *tx)
        .await?;

        let batches = sqlx::query_as::<_, ScanBatchSummary>(
            r#"SELECT id, name, reason, status, expected_agents, completed_agents, failed_agents,
                      created_by, created_at, completed_at
               FROM discovery_scan_batches ORDER BY created_at DESC LIMIT $1"#,
        )
        .bind(limit.clamp(1, 100))
        .fetch_all(&mut *tx)
        .await?;
        tx.commit().await?;
        Ok(batches)
    }

    pub async fn scan_batch_jobs(
        &self,
        batch_id: Uuid,
    ) -> Result<Vec<AgentScanJob>, DiscoveryError> {
        Ok(sqlx::query_as::<_, AgentScanJob>(
            r#"SELECT id, batch_id, agent_id, status, attempts, lease_expires_at, scan_run_id
               FROM discovery_scan_jobs WHERE batch_id = $1 ORDER BY created_at, id"#,
        )
        .bind(batch_id)
        .fetch_all(&self.pool)
        .await?)
    }

    pub async fn claim_scan_job(
        &self,
        agent_id: Uuid,
    ) -> Result<Option<ClaimedScanJob>, DiscoveryError> {
        let mut tx = self.pool.begin().await?;
        let expired_jobs = sqlx::query_as::<_, (Uuid, Uuid, Uuid, i32)>(
            "UPDATE discovery_scan_jobs SET status = 'failed', completed_at = NOW(), lease_expires_at = NULL WHERE agent_id = $1 AND status = 'leased' AND lease_expires_at < NOW() AND attempts >= 5 RETURNING id, batch_id, agent_id, attempts"
        ).bind(agent_id).fetch_all(&mut *tx).await?;
        for (job_id, batch_id, expired_agent_id, attempts) in expired_jobs {
            sai_sync::append_event(
                &mut tx,
                sai_sync::NewDomainEvent {
                    aggregate_type: "scan_batch".into(),
                    aggregate_id: batch_id,
                    event_type: "discovery.scan_job_failed".into(),
                    schema_version: 1,
                    actor_kind: "system".into(),
                    actor_id: None,
                    causation_id: Some(job_id),
                    correlation_id: Some(batch_id),
                    payload: serde_json::json!({
                        "job_id": job_id,
                        "agent_id": expired_agent_id,
                        "attempts": attempts,
                        "failure_reason": "lease_expired_max_attempts",
                    }),
                },
            )
            .await?;
        }
        sqlx::query(
            r#"UPDATE discovery_scan_batches b
               SET completed_agents = counts.completed, failed_agents = counts.failed,
                   status = CASE WHEN counts.completed + counts.failed = b.expected_agents
                                 THEN CASE WHEN counts.failed = 0 THEN 'completed' ELSE 'partial' END
                                 ELSE b.status END,
                   completed_at = CASE WHEN counts.completed + counts.failed = b.expected_agents THEN NOW() ELSE b.completed_at END
               FROM (SELECT batch_id, COUNT(*) FILTER (WHERE status = 'completed')::int AS completed,
                            COUNT(*) FILTER (WHERE status = 'failed')::int AS failed
                     FROM discovery_scan_jobs GROUP BY batch_id) counts
               WHERE b.id = counts.batch_id"#
        ).execute(&mut *tx).await?;
        match sqlx::query_as::<_, ClaimedScanJob>(
            r#"WITH candidate AS (
                   SELECT j.id
                   FROM discovery_scan_jobs j
                   JOIN discovery_scan_batches b ON b.id = j.batch_id
                   WHERE j.agent_id = $1 AND b.status IN ('queued', 'running')
                     AND (j.status = 'queued' OR (j.status = 'leased' AND j.lease_expires_at < NOW()))
                     AND j.attempts < 5
                   ORDER BY b.created_at, j.created_at
                   FOR UPDATE OF j SKIP LOCKED
                   LIMIT 1
               )
               UPDATE discovery_scan_jobs j
               SET status = 'leased', attempts = attempts + 1,
                   lease_expires_at = NOW() + INTERVAL '3 minutes'
               FROM candidate c, discovery_scan_batches b
               WHERE j.id = c.id AND b.id = j.batch_id
               RETURNING j.id AS job_id, j.batch_id, j.id AS external_run_id, b.name AS batch_name"#,
        )
        .bind(agent_id)
        .fetch_optional(&mut *tx)
        .await?
        {
            Some(job) => {
                sqlx::query(
                    "UPDATE discovery_scan_batches SET status = 'running' WHERE id = $1 AND status = 'queued'",
                )
                .bind(job.batch_id)
                .execute(&mut *tx)
                .await?;
                sai_sync::append_event(
                    &mut tx,
                    sai_sync::NewDomainEvent {
                        aggregate_type: "scan_batch".into(),
                        aggregate_id: job.batch_id,
                        event_type: "discovery.scan_job_leased".into(),
                        schema_version: 1,
                        actor_kind: "agent".into(),
                        actor_id: Some(agent_id),
                        causation_id: Some(job.job_id),
                        correlation_id: Some(job.batch_id),
                        payload: serde_json::to_value(&job)?,
                    },
                )
                .await?;
                tx.commit().await?;
                Ok(Some(job))
            }
            None => {
                tx.commit().await?;
                Ok(None)
            }
        }
    }

    pub async fn complete_scan_job(
        &self,
        agent_id: Uuid,
        job_id: Uuid,
        scan_run_id: Uuid,
        succeeded: bool,
    ) -> Result<AgentScanJob, DiscoveryError> {
        let mut tx = self.pool.begin().await?;
        let job = sqlx::query_as::<_, AgentScanJob>(
            r#"UPDATE discovery_scan_jobs
               SET status = CASE WHEN $4 THEN 'completed' ELSE 'failed' END,
                   scan_run_id = $3, completed_at = NOW(), lease_expires_at = NULL
               FROM discovery_scan_runs scan
               WHERE discovery_scan_jobs.id = $1 AND discovery_scan_jobs.agent_id = $2
                 AND discovery_scan_jobs.status = 'leased'
                 AND discovery_scan_jobs.lease_expires_at > NOW()
                 AND scan.id = $3 AND scan.agent_id = $2
                 AND scan.status IN ('completed', 'partial')
               RETURNING discovery_scan_jobs.id, discovery_scan_jobs.batch_id, discovery_scan_jobs.agent_id,
                         discovery_scan_jobs.status, discovery_scan_jobs.attempts,
                         discovery_scan_jobs.lease_expires_at, discovery_scan_jobs.scan_run_id"#
        ).bind(job_id).bind(agent_id).bind(scan_run_id).bind(succeeded)
         .fetch_optional(&mut *tx).await?.ok_or(DiscoveryError::ScanNotFound)?;
        sqlx::query(
            r#"UPDATE discovery_scan_batches b
               SET completed_agents = counts.completed,
                   failed_agents = counts.failed,
                   status = CASE
                     WHEN counts.completed + counts.failed = b.expected_agents AND counts.failed = 0 THEN 'completed'
                     WHEN counts.completed + counts.failed = b.expected_agents THEN 'partial'
                     ELSE 'running' END,
                   completed_at = CASE WHEN counts.completed + counts.failed = b.expected_agents THEN NOW() ELSE NULL END
               FROM (
                 SELECT batch_id,
                   COUNT(*) FILTER (WHERE status = 'completed')::int AS completed,
                   COUNT(*) FILTER (WHERE status = 'failed')::int AS failed
                 FROM discovery_scan_jobs WHERE batch_id = $1 GROUP BY batch_id
               ) counts
               WHERE b.id = counts.batch_id"#
        ).bind(job.batch_id).execute(&mut *tx).await?;
        sai_sync::append_event(
            &mut tx,
            sai_sync::NewDomainEvent {
                aggregate_type: "scan_batch".into(),
                aggregate_id: job.batch_id,
                event_type: if job.status == "completed" {
                    "discovery.scan_job_completed"
                } else {
                    "discovery.scan_job_failed"
                }
                .into(),
                schema_version: 1,
                actor_kind: "agent".into(),
                actor_id: Some(agent_id),
                causation_id: Some(job.id),
                correlation_id: Some(job.batch_id),
                payload: serde_json::json!({
                    "job": job,
                    "scan_run_id": scan_run_id,
                    "succeeded": succeeded,
                }),
            },
        )
        .await?;
        tx.commit().await?;
        Ok(job)
    }

    pub async fn link_agent_to_asset(
        &self,
        agent_id: Uuid,
        asset_id: Uuid,
        actor_staff_id: Uuid,
        reason: &str,
    ) -> Result<AgentAssetLink, DiscoveryError> {
        validate_text("link reason", reason, 500)?;
        let mut transaction = self.pool.begin().await?;
        let active_agent: Option<Uuid> = sqlx::query_scalar(
            "SELECT id FROM discovery_agents WHERE id = $1 AND revoked_at IS NULL FOR SHARE",
        )
        .bind(agent_id)
        .fetch_optional(&mut *transaction)
        .await?;
        if active_agent.is_none() {
            return Err(DiscoveryError::AgentNotFound);
        }
        let existing_asset: Option<Uuid> =
            sqlx::query_scalar("SELECT id FROM inventory_assets WHERE id = $1 FOR SHARE")
                .bind(asset_id)
                .fetch_optional(&mut *transaction)
                .await?;
        if existing_asset.is_none() {
            return Err(DiscoveryError::AssetNotFound);
        }

        let link = sqlx::query_as::<_, AgentAssetLink>(
            r#"
            INSERT INTO inventory_agent_links (agent_id, asset_id, linked_by, reason)
            VALUES ($1, $2, $3, $4)
            RETURNING agent_id, asset_id, linked_by, reason, linked_at
            "#,
        )
        .bind(agent_id)
        .bind(asset_id)
        .bind(actor_staff_id)
        .bind(reason.trim())
        .fetch_one(&mut *transaction)
        .await
        .map_err(map_already_linked)?;

        insert_agent_link_event(
            &mut transaction,
            agent_id,
            asset_id,
            actor_staff_id,
            "agent.linked",
            reason.trim(),
        )
        .await?;

        sai_sync::append_event(
            &mut transaction,
            sai_sync::NewDomainEvent {
                aggregate_type: "agent".into(),
                aggregate_id: agent_id,
                event_type: "discovery.agent_linked".into(),
                schema_version: 1,
                actor_kind: "staff".into(),
                actor_id: Some(actor_staff_id),
                causation_id: Some(asset_id),
                correlation_id: Some(agent_id),
                payload: serde_json::json!({ "agent_id": agent_id, "asset_id": asset_id, "reason": reason.trim(), "action": "linked" }),
            },
        ).await?;

        transaction.commit().await?;
        Ok(link)
    }

    pub async fn unlink_agent_from_asset(
        &self,
        agent_id: Uuid,
        actor_staff_id: Uuid,
        reason: &str,
    ) -> Result<Uuid, DiscoveryError> {
        validate_text("unlink reason", reason, 500)?;
        let mut transaction = self.pool.begin().await?;
        let agent_exists: Option<Uuid> =
            sqlx::query_scalar("SELECT id FROM discovery_agents WHERE id = $1 FOR UPDATE")
                .bind(agent_id)
                .fetch_optional(&mut *transaction)
                .await?;
        if agent_exists.is_none() {
            return Err(DiscoveryError::AgentNotFound);
        }
        let asset_id: Uuid = sqlx::query_scalar(
            "DELETE FROM inventory_agent_links WHERE agent_id = $1 RETURNING asset_id",
        )
        .bind(agent_id)
        .fetch_optional(&mut *transaction)
        .await?
        .ok_or(DiscoveryError::LinkNotFound)?;

        insert_agent_link_event(
            &mut transaction,
            agent_id,
            asset_id,
            actor_staff_id,
            "agent.unlinked",
            reason.trim(),
        )
        .await?;

        sai_sync::append_event(
            &mut transaction,
            sai_sync::NewDomainEvent {
                aggregate_type: "agent".into(),
                aggregate_id: agent_id,
                event_type: "discovery.agent_unlinked".into(),
                schema_version: 1,
                actor_kind: "staff".into(),
                actor_id: Some(actor_staff_id),
                causation_id: Some(asset_id),
                correlation_id: Some(agent_id),
                payload: serde_json::json!({ "agent_id": agent_id, "asset_id": asset_id, "reason": reason.trim(), "action": "unlinked" }),
            },
        ).await?;

        transaction.commit().await?;
        Ok(asset_id)
    }

    pub async fn agent_link_history(
        &self,
        agent_id: Uuid,
    ) -> Result<Vec<AgentLinkEvent>, DiscoveryError> {
        Ok(sqlx::query_as::<_, AgentLinkEvent>(
            r#"
            SELECT id, agent_id, asset_id, actor_staff_id, action, reason, recorded_at
            FROM inventory_agent_link_events
            WHERE agent_id = $1
            ORDER BY recorded_at DESC, id DESC
            "#,
        )
        .bind(agent_id)
        .fetch_all(&self.pool)
        .await?)
    }

    pub async fn linked_observations(&self) -> Result<Vec<LinkedAgentObservation>, DiscoveryError> {
        Ok(sqlx::query_as::<_, LinkedAgentObservation>(
            r#"
            SELECT l.asset_id, a.id AS agent_id, a.name AS agent_name,
                   o.observed_at, o.hostname, o.manufacturer, o.model,
                   o.os_name, o.os_version, o.cpu_name, o.memory_bytes,
                   o.storage_bytes, a.last_seen_at, a.revoked_at
            FROM inventory_agent_links l
            JOIN discovery_agents a ON a.id = l.agent_id
            LEFT JOIN LATERAL (
                SELECT observed_at, hostname, manufacturer, model,
                       os_name, os_version, cpu_name, memory_bytes, storage_bytes
                FROM device_observations
                WHERE agent_id = a.id
                ORDER BY observed_at DESC, received_at DESC
                LIMIT 1
            ) o ON TRUE
            ORDER BY l.asset_id
            "#,
        )
        .fetch_all(&self.pool)
        .await?)
    }

    pub async fn list_scan_runs(&self, limit: i64) -> Result<Vec<ScanRunSummary>, DiscoveryError> {
        let limit = limit.clamp(1, 200);
        Ok(sqlx::query_as::<_, ScanRunSummary>(
            r#"
            SELECT run.id, run.agent_id, agent.name AS agent_name,
                   agent.department, agent.location, run.status, run.started_at,
                   run.completed_at, run.accepted_count, run.duplicate_count,
                   run.rejected_count
            FROM discovery_scan_runs run
            JOIN discovery_agents agent ON agent.id = run.agent_id
            ORDER BY run.started_at DESC, run.id DESC
            LIMIT $1
            "#,
        )
        .bind(limit)
        .fetch_all(&self.pool)
        .await?)
    }

    pub async fn latest_observations(&self) -> Result<Vec<LatestAgentObservation>, DiscoveryError> {
        Ok(sqlx::query_as::<_, LatestAgentObservation>(
            r#"
            SELECT DISTINCT ON (a.id)
                   a.id AS agent_id, a.name AS agent_name, a.department, a.location,
                   o.observed_at, o.hostname, o.manufacturer, o.model,
                   o.os_name, o.os_version, o.cpu_name, o.memory_bytes,
                   o.storage_bytes, a.last_seen_at
            FROM discovery_agents a
            JOIN device_observations o ON o.agent_id = a.id
            WHERE a.revoked_at IS NULL
              AND NOT EXISTS (
                  SELECT 1 FROM inventory_agent_links l WHERE l.agent_id = a.id
              )
            ORDER BY a.id, o.observed_at DESC, o.received_at DESC
            "#,
        )
        .fetch_all(&self.pool)
        .await?)
    }

    pub async fn observations_for_agent(
        &self,
        agent_id: Uuid,
    ) -> Result<Vec<DeviceObservation>, DiscoveryError> {
        Ok(sqlx::query_as::<_, DeviceObservation>(
            r#"
            SELECT id, agent_id, scan_run_id, idempotency_key, observed_at,
                   hostname, manufacturer, model, os_name, os_version, cpu_name,
                   memory_bytes, storage_bytes, payload_hash, received_at
            FROM device_observations
            WHERE agent_id = $1
            ORDER BY observed_at DESC, received_at DESC
            "#,
        )
        .bind(agent_id)
        .fetch_all(&self.pool)
        .await?)
    }

    pub async fn observations_for_scan(
        &self,
        scan_run_id: Uuid,
    ) -> Result<Vec<DeviceObservation>, DiscoveryError> {
        Ok(sqlx::query_as::<_, DeviceObservation>(
            r#"
            SELECT id, agent_id, scan_run_id, idempotency_key, observed_at,
                   hostname, manufacturer, model, os_name, os_version, cpu_name,
                   memory_bytes, storage_bytes, payload_hash, received_at
            FROM device_observations
            WHERE scan_run_id = $1
            ORDER BY observed_at ASC, id ASC
            "#,
        )
        .bind(scan_run_id)
        .fetch_all(&self.pool)
        .await?)
    }
}

async fn insert_agent_link_event(
    transaction: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    agent_id: Uuid,
    asset_id: Uuid,
    actor_staff_id: Uuid,
    action: &str,
    reason: &str,
) -> Result<(), DiscoveryError> {
    sqlx::query(
        r#"
        INSERT INTO inventory_agent_link_events (
            id, agent_id, asset_id, actor_staff_id, action, reason
        )
        VALUES ($1, $2, $3, $4, $5, $6)
        "#,
    )
    .bind(Uuid::new_v4())
    .bind(agent_id)
    .bind(asset_id)
    .bind(actor_staff_id)
    .bind(action)
    .bind(reason)
    .execute(&mut **transaction)
    .await?;
    Ok(())
}

fn map_already_linked(error: sqlx::Error) -> DiscoveryError {
    if let sqlx::Error::Database(database_error) = &error {
        if database_error.code().as_deref() == Some("23505") {
            return DiscoveryError::AlreadyLinked;
        }
    }
    DiscoveryError::Database(error)
}

fn validate_observation(observation: &ObservationInput) -> Result<(), String> {
    validate_text("hostname", &observation.hostname, 255).map_err(|error| error.to_string())?;
    validate_optional_text("manufacturer", observation.manufacturer.as_deref(), 120)?;
    validate_optional_text("model", observation.model.as_deref(), 120)?;
    validate_optional_text("os_name", observation.os_name.as_deref(), 120)?;
    validate_optional_text("os_version", observation.os_version.as_deref(), 120)?;
    validate_optional_text("cpu_name", observation.cpu_name.as_deref(), 180)?;

    if observation.memory_bytes <= 0 || observation.memory_bytes > MAX_MEMORY_BYTES {
        return Err("memory_bytes is outside the accepted range".into());
    }
    if observation.storage_bytes < 0 || observation.storage_bytes > MAX_STORAGE_BYTES {
        return Err("storage_bytes is outside the accepted range".into());
    }

    let now = Utc::now();
    if observation.observed_at > now + ChronoDuration::minutes(5)
        || observation.observed_at < now - ChronoDuration::days(180)
    {
        return Err("observation timestamp is outside the accepted clock window".into());
    }
    Ok(())
}

fn validate_text(field: &str, value: &str, max: usize) -> Result<(), DiscoveryError> {
    let value = value.trim();
    if value.is_empty() || value.len() > max || value.chars().any(char::is_control) {
        return Err(DiscoveryError::Validation(format!(
            "{field} must be non-empty, contain no control characters, and be at most {max} bytes"
        )));
    }
    Ok(())
}

fn validate_optional_text(field: &str, value: Option<&str>, max: usize) -> Result<(), String> {
    if let Some(value) = value {
        if value.trim().is_empty() || value.len() > max || value.chars().any(char::is_control) {
            return Err(format!(
                "{field} must be non-empty, contain no control characters, and be at most {max} bytes"
            ));
        }
    }
    Ok(())
}

fn trim_optional(value: Option<&str>) -> Option<&str> {
    value.map(str::trim)
}

fn hash_token(token: &str) -> [u8; 32] {
    Sha256::digest(token.as_bytes()).into()
}

fn map_duplicate_agent_name(error: sqlx::Error) -> DiscoveryError {
    if let sqlx::Error::Database(database_error) = &error {
        if database_error.code().as_deref() == Some("23505") {
            return DiscoveryError::DuplicateAgentName;
        }
    }
    DiscoveryError::Database(error)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn valid_observation() -> ObservationInput {
        ObservationInput {
            idempotency_key: Uuid::new_v4(),
            observed_at: Utc::now(),
            hostname: "ICT-LAB-001".into(),
            manufacturer: Some("Example Manufacturer".into()),
            model: Some("Example Model".into()),
            os_name: Some("Windows".into()),
            os_version: Some("11".into()),
            cpu_name: Some("Example CPU".into()),
            memory_bytes: 16 * 1024 * 1024 * 1024,
            storage_bytes: 512 * 1024 * 1024 * 1024,
        }
    }

    #[test]
    fn accepts_the_initial_minimal_hardware_allowlist() {
        assert!(validate_observation(&valid_observation()).is_ok());
    }

    #[test]
    fn rejects_control_characters_and_invalid_memory() {
        let mut observation = valid_observation();
        observation.hostname = "ICT-LAB\n001".into();
        assert!(validate_observation(&observation).is_err());

        let mut observation = valid_observation();
        observation.memory_bytes = 0;
        assert!(validate_observation(&observation).is_err());
    }

    #[test]
    fn hashes_agent_tokens_one_way() {
        assert_ne!(hash_token("agent-token-a"), hash_token("agent-token-b"));
        assert_eq!(hash_token("agent-token"), hash_token("agent-token"));
    }
}
