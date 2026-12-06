//! Read-only audit intelligence over canonical inventory and scanner evidence.

use std::time::Duration;

use chrono::{DateTime, Duration as ChronoDuration, Utc};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use sqlx::{FromRow, PgPool, postgres::PgPoolOptions};
use uuid::Uuid;

#[derive(Debug, thiserror::Error)]
pub enum AuditError {
    #[error("audit query failed: {0}")]
    Database(#[from] sqlx::Error),
    #[error("audit snapshot serialization failed: {0}")]
    Serialization(#[from] serde_json::Error),
    #[error("invalid audit finding review input")]
    InvalidWorkflowInput,
    #[error("audit finding review transition is not allowed")]
    InvalidWorkflowTransition,
    #[error("audit finding was not found in a persisted run")]
    FindingNotFound,
    #[error("invalid duplicate investigation input")]
    InvalidInvestigationInput,
    #[error("finding is not a duplicate-device candidate")]
    NotDuplicateFinding,
    #[error("invalid audit exception input")]
    InvalidExceptionInput,
    #[error("invalid report export input")]
    InvalidExportInput,
    #[error("invalid scheduled report input")]
    InvalidScheduleInput,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AuditFinding {
    pub id: String,
    pub finding_type: String,
    pub severity: String,
    pub title: String,
    pub description: String,
    pub asset_id: Option<Uuid>,
    pub asset_code: Option<String>,
    pub agent_ids: Vec<Uuid>,
    pub hostname: Option<String>,
    pub detected_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, FromRow)]
pub struct AuditRunSummary {
    pub id: Uuid,
    pub generated_at: DateTime<Utc>,
    pub total_findings: i32,
    pub high_findings: i32,
    pub medium_findings: i32,
    pub low_findings: i32,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, FromRow)]
pub struct AuditFindingWorkflow {
    pub finding_key: String,
    pub status: String,
    pub updated_by_staff_id: Uuid,
    pub updated_at: DateTime<Utc>,
    pub latest_reason: String,
}

#[derive(Debug, Clone, Serialize, FromRow)]
pub struct AuditFindingEvent {
    pub id: Uuid,
    pub finding_key: String,
    pub actor_staff_id: Uuid,
    pub action: String,
    pub reason: String,
    pub recorded_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize)]
pub struct AuditRunDetail {
    pub run: AuditRunSummary,
    pub findings: Vec<AuditFinding>,
}

#[derive(Debug, Clone, Serialize)]
pub struct AuditSummary {
    pub generated_at: DateTime<Utc>,
    pub total_findings: usize,
    pub high: usize,
    pub medium: usize,
    pub low: usize,
    pub findings: Vec<AuditFinding>,
}

#[derive(Debug, FromRow)]
struct DuplicateHostnameRow {
    hostname_key: String,
    hostname: String,
    agent_ids: Vec<Uuid>,
}

#[derive(Debug, FromRow)]
struct NewDeviceRow {
    agent_id: Uuid,
    hostname: String,
    department: String,
    location: String,
    observed_at: DateTime<Utc>,
}

#[derive(Debug, FromRow)]
struct DuplicateProfileRow {
    profile_key: String,
    manufacturer: Option<String>,
    model: Option<String>,
    cpu_name: Option<String>,
    memory_bytes: i64,
    storage_bytes: i64,
    agent_ids: Vec<Uuid>,
    hostnames: Vec<String>,
}

#[derive(Debug, FromRow)]
struct HardwareProfileChangeRow {
    agent_id: Uuid,
    current_observation_id: Uuid,
    agent_name: String,
    previous_observed_at: DateTime<Utc>,
    current_observed_at: DateTime<Utc>,
    previous_manufacturer: Option<String>,
    current_manufacturer: Option<String>,
    previous_model: Option<String>,
    current_model: Option<String>,
    previous_cpu: Option<String>,
    current_cpu: Option<String>,
    previous_memory_bytes: i64,
    current_memory_bytes: i64,
    previous_storage_bytes: i64,
    current_storage_bytes: i64,
    changed_fields: Vec<String>,
}

#[derive(Debug, FromRow)]
struct LinkedDeviceRow {
    asset_id: Uuid,
    asset_code: String,
    asset_name: String,
    agent_id: Uuid,
    hostname: Option<String>,
    observed_at: Option<DateTime<Utc>>,
}

#[derive(Debug, FromRow)]
struct DamagedAssetRow {
    asset_id: Uuid,
    asset_code: String,
    asset_name: String,
    department: String,
    location: String,
    updated_at: DateTime<Utc>,
}

#[derive(Clone)]
pub struct PgAuditRepository {
    pool: PgPool,
}

impl PgAuditRepository {
    pub async fn connect(database_url: &str) -> Result<Self, AuditError> {
        let pool = PgPoolOptions::new()
            .max_connections(5)
            .acquire_timeout(Duration::from_secs(5))
            .connect(database_url)
            .await?;
        Ok(Self { pool })
    }

    pub fn from_pool(pool: PgPool) -> Self {
        Self { pool }
    }

    /// Apply a reason-bearing finding review transition and append immutable history.
    pub async fn update_finding_workflow(
        &self,
        finding_key: &str,
        status: &str,
        actor_staff_id: Uuid,
        reason: &str,
    ) -> Result<AuditFindingWorkflow, AuditError> {
        let key = finding_key.trim();
        let reason = reason.trim();
        if key.is_empty() || key.len() > 500 || reason.is_empty() || reason.len() > 500 {
            return Err(AuditError::InvalidWorkflowInput);
        }
        if !matches!(status, "acknowledged" | "resolved" | "open") {
            return Err(AuditError::InvalidWorkflowInput);
        }

        let mut transaction = self.pool.begin().await?;
        let exists: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM audit_run_findings WHERE finding_key = $1)",
        )
        .bind(key)
        .fetch_one(&mut *transaction)
        .await?;
        if !exists {
            return Err(AuditError::FindingNotFound);
        }
        sqlx::query("SELECT pg_advisory_xact_lock(hashtextextended($1, 781234903))")
            .bind(key)
            .execute(&mut *transaction)
            .await?;
        let current = sqlx::query_as::<_, AuditFindingWorkflow>(
            r#"
            SELECT finding_key, status, updated_by_staff_id, updated_at, latest_reason
            FROM audit_finding_workflows
            WHERE finding_key = $1
            FOR UPDATE
            "#,
        )
        .bind(key)
        .fetch_optional(&mut *transaction)
        .await?;

        let previous_status = current
            .as_ref()
            .map(|value| value.status.as_str())
            .unwrap_or("open");
        if previous_status == status {
            let existing = current.ok_or(AuditError::InvalidWorkflowTransition)?;
            transaction.commit().await?;
            return Ok(existing);
        }
        let action = match (previous_status, status) {
            ("open", "acknowledged") => "acknowledged",
            ("open", "resolved") | ("acknowledged", "resolved") => "resolved",
            ("resolved", "open") => "reopened",
            ("acknowledged", "open") => "reopened",
            _ => return Err(AuditError::InvalidWorkflowTransition),
        };

        let updated = sqlx::query_as::<_, AuditFindingWorkflow>(
            r#"
            INSERT INTO audit_finding_workflows (
                finding_key, status, updated_by_staff_id, latest_reason
            )
            VALUES ($1, $2, $3, $4)
            ON CONFLICT (finding_key) DO UPDATE
            SET status = EXCLUDED.status,
                updated_by_staff_id = EXCLUDED.updated_by_staff_id,
                updated_at = NOW(),
                latest_reason = EXCLUDED.latest_reason
            RETURNING finding_key, status, updated_by_staff_id, updated_at, latest_reason
            "#,
        )
        .bind(key)
        .bind(status)
        .bind(actor_staff_id)
        .bind(reason)
        .fetch_one(&mut *transaction)
        .await?;

        sqlx::query(
            r#"
            INSERT INTO audit_finding_events (id, finding_key, actor_staff_id, action, reason)
            VALUES ($1, $2, $3, $4, $5)
            "#,
        )
        .bind(Uuid::new_v4())
        .bind(key)
        .bind(actor_staff_id)
        .bind(action)
        .bind(reason)
        .execute(&mut *transaction)
        .await?;

        sai_sync::append_event(
            &mut transaction,
            sai_sync::NewDomainEvent {
                aggregate_type: "audit_finding".into(),
                aggregate_id: stable_finding_id(key),
                event_type: "audit.finding_workflow_updated".into(),
                schema_version: 1,
                actor_kind: "staff".into(),
                actor_id: Some(actor_staff_id),
                causation_id: None,
                correlation_id: Some(stable_finding_id(key)),
                payload: serde_json::json!({
                    "finding_key": key,
                    "previous_status": previous_status,
                    "status": updated.status,
                    "reason": reason,
                    "actor_staff_id": actor_staff_id,
                }),
            },
        )
        .await?;

        transaction.commit().await?;
        Ok(updated)
    }

    pub async fn finding_workflow(
        &self,
        finding_key: &str,
    ) -> Result<Option<AuditFindingWorkflow>, AuditError> {
        Ok(sqlx::query_as::<_, AuditFindingWorkflow>(
            r#"
            SELECT finding_key, status, updated_by_staff_id, updated_at, latest_reason
            FROM audit_finding_workflows
            WHERE finding_key = $1
            "#,
        )
        .bind(finding_key)
        .fetch_optional(&self.pool)
        .await?)
    }

    pub async fn finding_history(
        &self,
        finding_key: &str,
    ) -> Result<Vec<AuditFindingEvent>, AuditError> {
        Ok(sqlx::query_as::<_, AuditFindingEvent>(
            r#"
            SELECT id, finding_key, actor_staff_id, action, reason, recorded_at
            FROM audit_finding_events
            WHERE finding_key = $1
            ORDER BY recorded_at DESC, id DESC
            "#,
        )
        .bind(finding_key)
        .fetch_all(&self.pool)
        .await?)
    }

    /// Persist a point-in-time audit result. Each run and its evidence are immutable.
    pub async fn create_run(
        &self,
        actor_staff_id: Option<Uuid>,
    ) -> Result<AuditRunDetail, AuditError> {
        let snapshot = self.snapshot().await?;
        let run_id = Uuid::new_v4();
        let mut transaction = self.pool.begin().await?;
        let run = sqlx::query_as::<_, AuditRunSummary>(
            r#"
            INSERT INTO audit_runs (
                id, generated_at, total_findings,
                high_findings, medium_findings, low_findings
            )
            VALUES ($1, $2, $3, $4, $5, $6)
            RETURNING id, generated_at, total_findings,
                      high_findings, medium_findings, low_findings, created_at
            "#,
        )
        .bind(run_id)
        .bind(snapshot.generated_at)
        .bind(snapshot.total_findings as i32)
        .bind(snapshot.high as i32)
        .bind(snapshot.medium as i32)
        .bind(snapshot.low as i32)
        .fetch_one(&mut *transaction)
        .await?;

        for finding in &snapshot.findings {
            sqlx::query(
                r#"
                INSERT INTO audit_run_findings (
                    id, run_id, finding_key, finding_type, severity, finding
                )
                VALUES ($1, $2, $3, $4, $5, $6)
                "#,
            )
            .bind(Uuid::new_v4())
            .bind(run_id)
            .bind(&finding.id)
            .bind(&finding.finding_type)
            .bind(&finding.severity)
            .bind(serde_json::to_value(finding)?)
            .execute(&mut *transaction)
            .await?;

            // Promote high/medium findings into the staff inbox once per stable
            // finding key. The immutable audit snapshot remains the evidence source.
            if matches!(finding.severity.as_str(), "high" | "medium") {
                sqlx::query(
                    r#"INSERT INTO staff_notifications (id, finding_key, run_id, severity, finding)
                       VALUES ($1, $2, $3, $4, $5)
                       ON CONFLICT (finding_key) DO NOTHING"#,
                )
                .bind(Uuid::new_v4())
                .bind(&finding.id)
                .bind(run_id)
                .bind(&finding.severity)
                .bind(serde_json::to_value(finding)?)
                .execute(&mut *transaction)
                .await?;
            }
        }

        sai_sync::append_event(
            &mut transaction,
            sai_sync::NewDomainEvent {
                aggregate_type: "audit_run".into(),
                aggregate_id: run_id,
                event_type: "audit.run_created".into(),
                schema_version: 1,
                actor_kind: if actor_staff_id.is_some() {
                    "staff"
                } else {
                    "system"
                }
                .into(),
                actor_id: actor_staff_id,
                causation_id: None,
                correlation_id: Some(run_id),
                payload: serde_json::json!({ "run": run, "findings": snapshot.findings }),
            },
        )
        .await?;

        transaction.commit().await?;
        Ok(AuditRunDetail {
            run,
            findings: snapshot.findings,
        })
    }

    /// Return recent immutable audit run metadata, newest first.
    pub async fn list_runs(&self, limit: i64) -> Result<Vec<AuditRunSummary>, AuditError> {
        let limit = limit.clamp(1, 100);
        Ok(sqlx::query_as::<_, AuditRunSummary>(
            r#"
            SELECT id, generated_at, total_findings,
                   high_findings, medium_findings, low_findings, created_at
            FROM audit_runs
            ORDER BY generated_at DESC, id DESC
            LIMIT $1
            "#,
        )
        .bind(limit)
        .fetch_all(&self.pool)
        .await?)
    }

    /// Retrieve a previously persisted audit snapshot without recomputing it.
    pub async fn get_run(&self, run_id: Uuid) -> Result<Option<AuditRunDetail>, AuditError> {
        let run = sqlx::query_as::<_, AuditRunSummary>(
            r#"
            SELECT id, generated_at, total_findings,
                   high_findings, medium_findings, low_findings, created_at
            FROM audit_runs
            WHERE id = $1
            "#,
        )
        .bind(run_id)
        .fetch_optional(&self.pool)
        .await?;

        let Some(run) = run else {
            return Ok(None);
        };

        let rows = sqlx::query_scalar::<_, serde_json::Value>(
            r#"
            SELECT finding
            FROM audit_run_findings
            WHERE run_id = $1
            ORDER BY CASE severity WHEN 'high' THEN 0 WHEN 'medium' THEN 1 ELSE 2 END,
                     recorded_at ASC, id ASC
            "#,
        )
        .bind(run_id)
        .fetch_all(&self.pool)
        .await?;
        let findings = rows
            .into_iter()
            .map(serde_json::from_value)
            .collect::<Result<Vec<AuditFinding>, _>>()?;

        Ok(Some(AuditRunDetail { run, findings }))
    }

    pub async fn snapshot(&self) -> Result<AuditSummary, AuditError> {
        let generated_at = Utc::now();
        let mut findings = Vec::new();

        let duplicates = sqlx::query_as::<_, DuplicateHostnameRow>(
            r#"
            WITH latest AS (
                SELECT DISTINCT ON (a.id)
                       a.id AS agent_id,
                       LOWER(BTRIM(o.hostname)) AS hostname_key,
                       o.hostname
                FROM discovery_agents a
                JOIN device_observations o ON o.agent_id = a.id
                WHERE a.revoked_at IS NULL
                ORDER BY a.id, o.observed_at DESC, o.received_at DESC
            )
            SELECT hostname_key, MIN(hostname) AS hostname,
                   ARRAY_AGG(agent_id ORDER BY agent_id) AS agent_ids
            FROM latest
            GROUP BY hostname_key
            HAVING COUNT(*) > 1
            "#,
        )
        .fetch_all(&self.pool)
        .await?;

        for duplicate in duplicates {
            findings.push(AuditFinding {
                id: format!("duplicate-hostname:{}", duplicate.hostname_key),
                finding_type: "possible_duplicate_hostname".into(),
                severity: "medium".into(),
                title: "Repeated hostname detected".into(),
                description: format!(
                    "{} active scanner agents report hostname '{}'. Confirm whether this is a cloned device name or a duplicate endpoint identity.",
                    duplicate.agent_ids.len(),
                    duplicate.hostname
                ),
                asset_id: None,
                asset_code: None,
                agent_ids: duplicate.agent_ids,
                hostname: Some(duplicate.hostname),
                detected_at: generated_at,
            });
        }

        // Similar hardware specifications are a review signal, never proof
        // that two physical devices are duplicates.
        let duplicate_profiles = sqlx::query_as::<_, DuplicateProfileRow>(
            r#"
            WITH latest AS (
                SELECT DISTINCT ON (a.id)
                       a.id AS agent_id,
                       o.hostname,
                       NULLIF(LOWER(BTRIM(o.manufacturer)), '') AS manufacturer_key,
                       NULLIF(LOWER(BTRIM(o.model)), '') AS model_key,
                       NULLIF(LOWER(BTRIM(o.cpu_name)), '') AS cpu_key,
                       o.manufacturer,
                       o.model,
                       o.cpu_name,
                       o.memory_bytes,
                       o.storage_bytes
                FROM discovery_agents a
                JOIN device_observations o ON o.agent_id = a.id
                WHERE a.revoked_at IS NULL
                ORDER BY a.id, o.observed_at DESC, o.received_at DESC
            )
            SELECT
                CONCAT_WS('|',
                    COALESCE(manufacturer_key, ''),
                    COALESCE(model_key, ''),
                    COALESCE(cpu_key, ''),
                    memory_bytes::text,
                    storage_bytes::text
                ) AS profile_key,
                MIN(manufacturer) AS manufacturer,
                MIN(model) AS model,
                MIN(cpu_name) AS cpu_name,
                memory_bytes,
                storage_bytes,
                ARRAY_AGG(agent_id ORDER BY agent_id) AS agent_ids,
                ARRAY_AGG(hostname ORDER BY hostname) AS hostnames
            FROM latest
            WHERE (model_key IS NOT NULL OR cpu_key IS NOT NULL)
              AND memory_bytes > 0
              AND storage_bytes > 0
            GROUP BY manufacturer_key, model_key, cpu_key, memory_bytes, storage_bytes
            HAVING COUNT(*) > 1
            "#,
        )
        .fetch_all(&self.pool)
        .await?;

        for profile in duplicate_profiles {
            findings.push(AuditFinding {
                id: format!("similar-hardware-profile:{}", profile.profile_key),
                finding_type: "similar_hardware_profile".into(),
                severity: "low".into(),
                title: "Multiple devices share a hardware profile".into(),
                description: format!(
                    "{} scanner agents report a similar hardware profile (manufacturer: {}, model: {}, CPU: {}, memory: {} bytes, storage: {} bytes). This is a review candidate only; common school device models can legitimately share specifications. Hostnames: {}.",
                    profile.agent_ids.len(),
                    profile.manufacturer.as_deref().unwrap_or("unknown"),
                    profile.model.as_deref().unwrap_or("unknown"),
                    profile.cpu_name.as_deref().unwrap_or("unknown"),
                    profile.memory_bytes,
                    profile.storage_bytes,
                    profile.hostnames.join(", ")
                ),
                asset_id: None,
                asset_code: None,
                agent_ids: profile.agent_ids,
                hostname: profile.hostnames.first().cloned(),
                detected_at: generated_at,
            });
        }

        // Compare each active agent's two latest observations. Only compare a
        // field when both observations contain usable values; OS updates are
        // deliberately excluded from the hardware identity signal.
        let hardware_changes = sqlx::query_as::<_, HardwareProfileChangeRow>(
            r#"
            WITH ranked AS (
                SELECT o.id, o.agent_id, o.observed_at, o.received_at,
                       o.manufacturer, o.model, o.cpu_name, o.memory_bytes, o.storage_bytes,
                       ROW_NUMBER() OVER (
                           PARTITION BY o.agent_id
                           ORDER BY o.observed_at DESC, o.received_at DESC
                       ) AS position
                FROM device_observations o
            ),
            compared AS (
                SELECT a.id AS agent_id, latest.id AS current_observation_id, a.name AS agent_name,
                       previous.observed_at AS previous_observed_at,
                       latest.observed_at AS current_observed_at,
                       previous.manufacturer AS previous_manufacturer,
                       latest.manufacturer AS current_manufacturer,
                       previous.model AS previous_model,
                       latest.model AS current_model,
                       previous.cpu_name AS previous_cpu,
                       latest.cpu_name AS current_cpu,
                       previous.memory_bytes AS previous_memory_bytes,
                       latest.memory_bytes AS current_memory_bytes,
                       previous.storage_bytes AS previous_storage_bytes,
                       latest.storage_bytes AS current_storage_bytes,
                       ARRAY_REMOVE(ARRAY[
                           CASE WHEN NULLIF(BTRIM(previous.manufacturer), '') IS NOT NULL
                                  AND NULLIF(BTRIM(latest.manufacturer), '') IS NOT NULL
                                  AND LOWER(BTRIM(previous.manufacturer)) <> LOWER(BTRIM(latest.manufacturer))
                                THEN 'manufacturer' END,
                           CASE WHEN NULLIF(BTRIM(previous.model), '') IS NOT NULL
                                  AND NULLIF(BTRIM(latest.model), '') IS NOT NULL
                                  AND LOWER(BTRIM(previous.model)) <> LOWER(BTRIM(latest.model))
                                THEN 'model' END,
                           CASE WHEN NULLIF(BTRIM(previous.cpu_name), '') IS NOT NULL
                                  AND NULLIF(BTRIM(latest.cpu_name), '') IS NOT NULL
                                  AND LOWER(BTRIM(previous.cpu_name)) <> LOWER(BTRIM(latest.cpu_name))
                                THEN 'cpu' END,
                           CASE WHEN previous.memory_bytes > 0 AND latest.memory_bytes > 0
                                  AND previous.memory_bytes <> latest.memory_bytes
                                THEN 'memory' END,
                           CASE WHEN previous.storage_bytes > 0 AND latest.storage_bytes > 0
                                  AND previous.storage_bytes <> latest.storage_bytes
                                THEN 'storage' END
                       ], NULL) AS changed_fields
                FROM discovery_agents a
                JOIN ranked latest ON latest.agent_id = a.id AND latest.position = 1
                JOIN ranked previous ON previous.agent_id = a.id AND previous.position = 2
                WHERE a.revoked_at IS NULL
            )
            SELECT * FROM compared WHERE CARDINALITY(changed_fields) > 0
            ORDER BY current_observed_at DESC, agent_id
            "#
        )
        .fetch_all(&self.pool)
        .await?;

        for change in hardware_changes {
            let confidence = hardware_change_severity(change.changed_fields.len());
            let changed = change.changed_fields.join(", ");
            findings.push(AuditFinding {
                id: format!(
                    "hardware-profile-change:{}:{}",
                    change.agent_id,
                    change.current_observation_id
                ),
                finding_type: "hardware_profile_changed".into(),
                severity: confidence.into(),
                title: "Hardware profile changed between scans".into(),
                description: format!(
                    "Agent '{}' changed {} between observations at {} and {}. Previous: manufacturer {}, model {}, CPU {}, memory {} bytes, storage {} bytes. Current: manufacturer {}, model {}, CPU {}, memory {} bytes, storage {} bytes. Heuristic confidence: {} based on {} changed hardware fields; verify the physical device before changing inventory identity.",
                    change.agent_name,
                    changed,
                    change.previous_observed_at,
                    change.current_observed_at,
                    change.previous_manufacturer.as_deref().unwrap_or("unavailable"),
                    change.previous_model.as_deref().unwrap_or("unavailable"),
                    change.previous_cpu.as_deref().unwrap_or("unavailable"),
                    change.previous_memory_bytes,
                    change.previous_storage_bytes,
                    change.current_manufacturer.as_deref().unwrap_or("unavailable"),
                    change.current_model.as_deref().unwrap_or("unavailable"),
                    change.current_cpu.as_deref().unwrap_or("unavailable"),
                    change.current_memory_bytes,
                    change.current_storage_bytes,
                    confidence,
                    change.changed_fields.len()
                ),
                asset_id: None,
                asset_code: None,
                agent_ids: vec![change.agent_id],
                hostname: None,
                detected_at: change.current_observed_at,
            });
        }

        let new_devices = sqlx::query_as::<_, NewDeviceRow>(
            r#"
            SELECT DISTINCT ON (a.id)
                   a.id AS agent_id, o.hostname, a.department, a.location, o.observed_at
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
        .await?;

        for device in new_devices {
            findings.push(AuditFinding {
                id: format!("new-device:{}", device.agent_id),
                finding_type: "new_device".into(),
                severity: "low".into(),
                title: "Unmatched device discovered".into(),
                description: format!(
                    "{} was observed in {} / {} and has not been reconciled to an inventory record.",
                    device.hostname, device.department, device.location
                ),
                asset_id: None,
                asset_code: None,
                agent_ids: vec![device.agent_id],
                hostname: Some(device.hostname),
                detected_at: device.observed_at,
            });
        }

        let linked_devices = sqlx::query_as::<_, LinkedDeviceRow>(
            r#"
            SELECT asset.id AS asset_id, asset.asset_code, asset.name AS asset_name,
                   agent.id AS agent_id, observation.hostname, observation.observed_at
            FROM inventory_agent_links link
            JOIN inventory_assets asset ON asset.id = link.asset_id
            JOIN discovery_agents agent ON agent.id = link.agent_id
            LEFT JOIN LATERAL (
                SELECT hostname, observed_at
                FROM device_observations
                WHERE agent_id = agent.id
                ORDER BY observed_at DESC, received_at DESC
                LIMIT 1
            ) observation ON TRUE
            WHERE agent.revoked_at IS NULL
            "#,
        )
        .fetch_all(&self.pool)
        .await?;

        for device in linked_devices {
            let Some(observed_at) = device.observed_at else {
                findings.push(AuditFinding {
                    id: format!("never-seen:{}", device.asset_id),
                    finding_type: "never_observed".into(),
                    severity: "medium".into(),
                    title: "Enrolled device has never reported".into(),
                    description: format!(
                        "{} ({}) is linked to a scanner agent but has not submitted a hardware observation.",
                        device.asset_name, device.asset_code
                    ),
                    asset_id: Some(device.asset_id),
                    asset_code: Some(device.asset_code),
                    agent_ids: vec![device.agent_id],
                    hostname: device.hostname,
                    detected_at: generated_at,
                });
                continue;
            };

            match freshness_finding(observed_at, generated_at) {
                Some("missing") => findings.push(AuditFinding {
                    id: format!("missing:{}", device.asset_id),
                    finding_type: "missing_device".into(),
                    severity: "high".into(),
                    title: "Device has not checked in for seven days".into(),
                    description: format!(
                        "{} ({}) was last observed at {}.",
                        device.asset_name, device.asset_code, observed_at
                    ),
                    asset_id: Some(device.asset_id),
                    asset_code: Some(device.asset_code),
                    agent_ids: vec![device.agent_id],
                    hostname: device.hostname,
                    detected_at: generated_at,
                }),
                Some("stale") => findings.push(AuditFinding {
                    id: format!("stale:{}", device.asset_id),
                    finding_type: "stale_device".into(),
                    severity: "medium".into(),
                    title: "Device observation is stale".into(),
                    description: format!(
                        "{} ({}) was last observed at {}.",
                        device.asset_name, device.asset_code, observed_at
                    ),
                    asset_id: Some(device.asset_id),
                    asset_code: Some(device.asset_code),
                    agent_ids: vec![device.agent_id],
                    hostname: device.hostname,
                    detected_at: generated_at,
                }),
                _ => {}
            }
        }

        let damaged_assets = sqlx::query_as::<_, DamagedAssetRow>(
            r#"
            SELECT id AS asset_id, asset_code, name AS asset_name,
                   department, location, updated_at
            FROM inventory_assets
            WHERE condition = 'damaged' AND lifecycle <> 'retired'
            "#,
        )
        .fetch_all(&self.pool)
        .await?;

        for asset in damaged_assets {
            findings.push(AuditFinding {
                id: format!("damaged:{}", asset.asset_id),
                finding_type: "damaged_asset".into(),
                severity: "high".into(),
                title: "Asset reported as damaged".into(),
                description: format!(
                    "{} ({}) in {} / {} is marked damaged. Last updated at {}.",
                    asset.asset_name,
                    asset.asset_code,
                    asset.department,
                    asset.location,
                    asset.updated_at
                ),
                asset_id: Some(asset.asset_id),
                asset_code: Some(asset.asset_code),
                agent_ids: Vec::new(),
                hostname: None,
                detected_at: asset.updated_at,
            });
        }

        findings.sort_by(|left, right| {
            severity_rank(&left.severity)
                .cmp(&severity_rank(&right.severity))
                .then_with(|| right.detected_at.cmp(&left.detected_at))
        });

        let high = findings
            .iter()
            .filter(|finding| finding.severity == "high")
            .count();
        let medium = findings
            .iter()
            .filter(|finding| finding.severity == "medium")
            .count();
        let low = findings
            .iter()
            .filter(|finding| finding.severity == "low")
            .count();
        let total_findings = findings.len();

        Ok(AuditSummary {
            generated_at,
            total_findings,
            high,
            medium,
            low,
            findings,
        })
    }
}

fn freshness_finding(observed_at: DateTime<Utc>, now: DateTime<Utc>) -> Option<&'static str> {
    if observed_at < now - ChronoDuration::days(7) {
        Some("missing")
    } else if observed_at < now - ChronoDuration::hours(24) {
        Some("stale")
    } else {
        None
    }
}

fn hardware_change_severity(changed_field_count: usize) -> &'static str {
    match changed_field_count {
        0 | 1 => "low",
        2 => "medium",
        _ => "high",
    }
}

fn severity_rank(severity: &str) -> u8 {
    match severity {
        "high" => 0,
        "medium" => 1,
        _ => 2,
    }
}

fn stable_finding_id(key: &str) -> Uuid {
    let digest = Sha256::digest(key.as_bytes());
    let mut bytes = [0_u8; 16];
    bytes.copy_from_slice(&digest[..16]);
    bytes[6] = (bytes[6] & 0x0f) | 0x80;
    bytes[8] = (bytes[8] & 0x3f) | 0x80;
    Uuid::from_bytes(bytes)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finding_stream_ids_are_stable_and_distinct() {
        assert_eq!(
            stable_finding_id("finding-a"),
            stable_finding_id("finding-a")
        );
        assert_ne!(
            stable_finding_id("finding-a"),
            stable_finding_id("finding-b")
        );
        assert!(!stable_finding_id("finding-a").is_nil());
    }

    #[test]
    fn classifies_observation_freshness_at_thresholds() {
        let now = Utc::now();
        assert_eq!(
            freshness_finding(now - ChronoDuration::days(8), now),
            Some("missing")
        );
        assert_eq!(
            freshness_finding(now - ChronoDuration::days(2), now),
            Some("stale")
        );
        assert_eq!(freshness_finding(now - ChronoDuration::hours(2), now), None);
    }

    #[test]
    fn hardware_change_confidence_scales_with_changed_fields() {
        assert_eq!(hardware_change_severity(0), "low");
        assert_eq!(hardware_change_severity(1), "low");
        assert_eq!(hardware_change_severity(2), "medium");
        assert_eq!(hardware_change_severity(3), "high");
        assert_eq!(hardware_change_severity(5), "high");
    }

    #[test]
    fn severity_sorting_prioritizes_high_findings() {
        assert!(severity_rank("high") < severity_rank("medium"));
        assert!(severity_rank("medium") < severity_rank("low"));
    }

    #[test]
    fn scheduled_report_intervals_are_bounded_and_names_are_required() {
        assert!(
            CreateScheduledReportSchedule {
                name: "Daily inventory".into(),
                interval_minutes: 1440,
            }
            .validate()
            .is_ok()
        );
        assert!(
            CreateScheduledReportSchedule {
                name: "Weekly inventory".into(),
                interval_minutes: 10080,
            }
            .validate()
            .is_ok()
        );
        assert!(
            CreateScheduledReportSchedule {
                name: "Too frequent".into(),
                interval_minutes: 59,
            }
            .validate()
            .is_err()
        );
        assert!(
            CreateScheduledReportSchedule {
                name: "Too slow".into(),
                interval_minutes: 10081,
            }
            .validate()
            .is_err()
        );
        assert!(
            CreateScheduledReportSchedule {
                name: "   ".into(),
                interval_minutes: 1440,
            }
            .validate()
            .is_err()
        );
    }
}

#[derive(Debug, Clone, Serialize, FromRow)]
pub struct DuplicateInvestigation {
    pub finding_key: String,
    pub classification: String,
    pub status: String,
    pub reviewed_by_staff_id: Uuid,
    pub reviewed_at: DateTime<Utc>,
    pub reason: String,
    pub follow_up_at: Option<DateTime<Utc>>,
}

#[derive(Debug, Clone, Serialize, FromRow)]
pub struct DuplicateInvestigationEvent {
    pub id: Uuid,
    pub finding_key: String,
    pub actor_staff_id: Uuid,
    pub classification: String,
    pub status: String,
    pub reason: String,
    pub follow_up_at: Option<DateTime<Utc>>,
    pub recorded_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, FromRow)]
pub struct DuplicateCandidateEvidence {
    pub agent_id: Uuid,
    pub agent_name: String,
    pub department: String,
    pub location: String,
    pub enrolled_at: DateTime<Utc>,
    pub last_seen_at: Option<DateTime<Utc>>,
    pub observed_at: Option<DateTime<Utc>>,
    pub hostname: Option<String>,
    pub manufacturer: Option<String>,
    pub model: Option<String>,
    pub os_name: Option<String>,
    pub os_version: Option<String>,
    pub cpu_name: Option<String>,
    pub memory_bytes: Option<i64>,
    pub storage_bytes: Option<i64>,
    pub linked_asset_id: Option<Uuid>,
    pub linked_asset_code: Option<String>,
    pub linked_asset_name: Option<String>,
}

impl PgAuditRepository {
    /// Record a human decision for a persisted duplicate-device candidate.
    /// This never merges agents or canonical inventory assets.
    pub async fn review_duplicate_finding(
        &self,
        finding_key: &str,
        classification: &str,
        status: &str,
        actor_staff_id: Uuid,
        reason: &str,
        follow_up_at: Option<DateTime<Utc>>,
    ) -> Result<DuplicateInvestigation, AuditError> {
        let key = finding_key.trim();
        let reason = reason.trim();
        if key.is_empty()
            || key.len() > 500
            || reason.is_empty()
            || reason.len() > 500
            || !matches!(
                classification,
                "same_physical_device"
                    | "distinct_devices"
                    | "false_positive"
                    | "physical_inspection_required"
            )
            || !matches!(status, "reviewed" | "follow_up_required")
            || (status == "follow_up_required"
                && (follow_up_at.is_none() || classification != "physical_inspection_required"))
            || (status == "reviewed"
                && (follow_up_at.is_some() || classification == "physical_inspection_required"))
        {
            return Err(AuditError::InvalidInvestigationInput);
        }

        let mut tx = self.pool.begin().await?;
        sqlx::query("SELECT pg_advisory_xact_lock(hashtextextended($1, 99173411))")
            .bind(key)
            .execute(&mut *tx)
            .await?;
        let finding_type: Option<String> = sqlx::query_scalar(
            "SELECT finding_type FROM audit_run_findings WHERE finding_key = $1 ORDER BY recorded_at DESC LIMIT 1"
        ).bind(key).fetch_optional(&mut *tx).await?;
        let Some(finding_type) = finding_type else {
            return Err(AuditError::FindingNotFound);
        };
        if !matches!(
            finding_type.as_str(),
            "possible_duplicate_hostname" | "similar_hardware_profile"
        ) {
            return Err(AuditError::NotDuplicateFinding);
        }

        let decision = sqlx::query_as::<_, DuplicateInvestigation>(
            r#"
            INSERT INTO duplicate_investigations
                (finding_key, classification, status, reviewed_by_staff_id, reason, follow_up_at)
            VALUES ($1, $2, $3, $4, $5, $6)
            ON CONFLICT (finding_key) DO UPDATE SET
                classification = EXCLUDED.classification,
                status = EXCLUDED.status,
                reviewed_by_staff_id = EXCLUDED.reviewed_by_staff_id,
                reviewed_at = NOW(),
                reason = EXCLUDED.reason,
                follow_up_at = EXCLUDED.follow_up_at
            RETURNING finding_key, classification, status, reviewed_by_staff_id,
                      reviewed_at, reason, follow_up_at
            "#,
        )
        .bind(key)
        .bind(classification)
        .bind(status)
        .bind(actor_staff_id)
        .bind(reason)
        .bind(follow_up_at.clone())
        .fetch_one(&mut *tx)
        .await?;

        sqlx::query(
            r#"INSERT INTO duplicate_investigation_events
                (id, finding_key, actor_staff_id, classification, status, reason, follow_up_at)
               VALUES ($1, $2, $3, $4, $5, $6, $7)"#,
        )
        .bind(Uuid::new_v4())
        .bind(key)
        .bind(actor_staff_id)
        .bind(classification)
        .bind(status)
        .bind(reason)
        .bind(follow_up_at)
        .execute(&mut *tx)
        .await?;
        sai_sync::append_event(
            &mut tx,
            sai_sync::NewDomainEvent {
                aggregate_type: "audit_finding".into(),
                aggregate_id: stable_finding_id(key),
                event_type: "audit.duplicate_investigation_updated".into(),
                schema_version: 1,
                actor_kind: "staff".into(),
                actor_id: Some(actor_staff_id),
                causation_id: None,
                correlation_id: Some(stable_finding_id(key)),
                payload: serde_json::json!({ "finding_key": key, "decision": decision, "reason": reason }),
            },
        ).await?;
        tx.commit().await?;
        Ok(decision)
    }

    pub async fn duplicate_investigation(
        &self,
        finding_key: &str,
    ) -> Result<Option<DuplicateInvestigation>, AuditError> {
        Ok(sqlx::query_as::<_, DuplicateInvestigation>(
            r#"SELECT finding_key, classification, status, reviewed_by_staff_id,
                      reviewed_at, reason, follow_up_at
               FROM duplicate_investigations WHERE finding_key = $1"#,
        )
        .bind(finding_key)
        .fetch_optional(&self.pool)
        .await?)
    }

    /// Return the latest available evidence for each agent in a persisted duplicate finding.
    pub async fn duplicate_candidate_evidence(
        &self,
        finding_key: &str,
    ) -> Result<Vec<DuplicateCandidateEvidence>, AuditError> {
        let finding_type: Option<String> = sqlx::query_scalar(
            "SELECT finding_type FROM audit_run_findings WHERE finding_key = $1 ORDER BY recorded_at DESC LIMIT 1"
        ).bind(finding_key).fetch_optional(&self.pool).await?;
        let Some(finding_type) = finding_type else {
            return Err(AuditError::FindingNotFound);
        };
        if !matches!(
            finding_type.as_str(),
            "possible_duplicate_hostname" | "similar_hardware_profile"
        ) {
            return Err(AuditError::NotDuplicateFinding);
        }
        let finding: serde_json::Value = sqlx::query_scalar(
            "SELECT finding FROM audit_run_findings WHERE finding_key = $1 ORDER BY recorded_at DESC LIMIT 1"
        ).bind(finding_key).fetch_one(&self.pool).await?;
        let finding: AuditFinding = serde_json::from_value(finding)?;
        if finding.agent_ids.is_empty() {
            return Ok(Vec::new());
        }
        Ok(sqlx::query_as::<_, DuplicateCandidateEvidence>(
            r#"
            SELECT a.id AS agent_id, a.name AS agent_name, a.department, a.location,
                   a.created_at AS enrolled_at, a.last_seen_at,
                   o.observed_at, o.hostname, o.manufacturer, o.model,
                   o.os_name, o.os_version, o.cpu_name, o.memory_bytes, o.storage_bytes,
                   asset.id AS linked_asset_id, asset.asset_code AS linked_asset_code,
                   asset.name AS linked_asset_name
            FROM discovery_agents a
            LEFT JOIN LATERAL (
                SELECT observed_at, hostname, manufacturer, model, os_name, os_version,
                       cpu_name, memory_bytes, storage_bytes
                FROM device_observations
                WHERE agent_id = a.id
                ORDER BY observed_at DESC, received_at DESC
                LIMIT 1
            ) o ON TRUE
            LEFT JOIN inventory_agent_links link ON link.agent_id = a.id
            LEFT JOIN inventory_assets asset ON asset.id = link.asset_id
            WHERE a.id = ANY($1)
            ORDER BY a.department, a.location, a.name, a.id
            "#,
        )
        .bind(finding.agent_ids)
        .fetch_all(&self.pool)
        .await?)
    }

    pub async fn duplicate_investigation_history(
        &self,
        finding_key: &str,
    ) -> Result<Vec<DuplicateInvestigationEvent>, AuditError> {
        Ok(sqlx::query_as::<_, DuplicateInvestigationEvent>(
            r#"SELECT id, finding_key, actor_staff_id, classification, status,
                      reason, follow_up_at, recorded_at
               FROM duplicate_investigation_events
               WHERE finding_key = $1 ORDER BY recorded_at DESC, id DESC"#,
        )
        .bind(finding_key)
        .fetch_all(&self.pool)
        .await?)
    }
}

#[derive(Debug, Clone, Serialize, FromRow)]
pub struct AuditFindingException {
    pub finding_key: String,
    pub status: String,
    pub reason: String,
    pub created_by_staff_id: Uuid,
    pub updated_by_staff_id: Uuid,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
    pub expires_at: DateTime<Utc>,
    pub revoked_at: Option<DateTime<Utc>>,
    pub is_active: bool,
}

#[derive(Debug, Clone, Serialize, FromRow)]
pub struct AuditFindingExceptionEvent {
    pub id: Uuid,
    pub finding_key: String,
    pub actor_staff_id: Uuid,
    pub action: String,
    pub reason: String,
    pub expires_at: Option<DateTime<Utc>>,
    pub recorded_at: DateTime<Utc>,
}

impl PgAuditRepository {
    /// Create or renew a time-bounded exception without suppressing the finding.
    pub async fn set_finding_exception(
        &self,
        finding_key: &str,
        actor_staff_id: Uuid,
        reason: &str,
        expires_at: DateTime<Utc>,
    ) -> Result<AuditFindingException, AuditError> {
        let key = finding_key.trim();
        let reason = reason.trim();
        if key.is_empty()
            || key.len() > 500
            || reason.is_empty()
            || reason.len() > 500
            || expires_at <= Utc::now()
        {
            return Err(AuditError::InvalidExceptionInput);
        }
        let mut tx = self.pool.begin().await?;
        sqlx::query("SELECT pg_advisory_xact_lock(hashtextextended($1, 44190217))")
            .bind(key)
            .execute(&mut *tx)
            .await?;
        let exists: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM audit_run_findings WHERE finding_key = $1)",
        )
        .bind(key)
        .fetch_one(&mut *tx)
        .await?;
        if !exists {
            return Err(AuditError::FindingNotFound);
        }
        let previous: Option<String> = sqlx::query_scalar(
            "SELECT status FROM audit_finding_exceptions WHERE finding_key = $1 FOR UPDATE",
        )
        .bind(key)
        .fetch_optional(&mut *tx)
        .await?;
        let action = if previous.is_some() {
            "renewed"
        } else {
            "created"
        };
        let exception = sqlx::query_as::<_, AuditFindingException>(
            r#"
            INSERT INTO audit_finding_exceptions
                (finding_key, status, reason, created_by_staff_id, updated_by_staff_id, expires_at, revoked_at)
            VALUES ($1, 'active', $2, $3, $3, $4, NULL)
            ON CONFLICT (finding_key) DO UPDATE SET
                status = 'active', reason = EXCLUDED.reason,
                updated_by_staff_id = EXCLUDED.updated_by_staff_id,
                updated_at = NOW(), expires_at = EXCLUDED.expires_at, revoked_at = NULL
            RETURNING finding_key, status, reason, created_by_staff_id, updated_by_staff_id,
                      created_at, updated_at, expires_at, revoked_at,
                      (status = 'active' AND expires_at > NOW()) AS is_active
            "#
        ).bind(key).bind(reason).bind(actor_staff_id).bind(expires_at.clone())
         .fetch_one(&mut *tx).await?;
        sqlx::query(
            "INSERT INTO audit_finding_exception_events (id, finding_key, actor_staff_id, action, reason, expires_at) VALUES ($1, $2, $3, $4, $5, $6)"
        ).bind(Uuid::new_v4()).bind(key).bind(actor_staff_id).bind(action)
         .bind(reason).bind(expires_at).execute(&mut *tx).await?;
        sai_sync::append_event(
            &mut tx,
            sai_sync::NewDomainEvent {
                aggregate_type: "audit_finding".into(),
                aggregate_id: stable_finding_id(key),
                event_type: "audit.finding_exception_set".into(),
                schema_version: 1,
                actor_kind: "staff".into(),
                actor_id: Some(actor_staff_id),
                causation_id: None,
                correlation_id: Some(stable_finding_id(key)),
                payload: serde_json::json!({ "finding_key": key, "exception": exception, "action": action }),
            },
        ).await?;
        tx.commit().await?;
        Ok(exception)
    }

    pub async fn revoke_finding_exception(
        &self,
        finding_key: &str,
        actor_staff_id: Uuid,
        reason: &str,
    ) -> Result<AuditFindingException, AuditError> {
        let key = finding_key.trim();
        let reason = reason.trim();
        if key.is_empty() || key.len() > 500 || reason.is_empty() || reason.len() > 500 {
            return Err(AuditError::InvalidExceptionInput);
        }
        let mut tx = self.pool.begin().await?;
        sqlx::query("SELECT pg_advisory_xact_lock(hashtextextended($1, 44190217))")
            .bind(key)
            .execute(&mut *tx)
            .await?;
        let exception = sqlx::query_as::<_, AuditFindingException>(
            r#"
            UPDATE audit_finding_exceptions
            SET status = 'revoked', reason = $3, updated_by_staff_id = $2,
                updated_at = NOW(), revoked_at = NOW()
            WHERE finding_key = $1 AND status = 'active' AND expires_at > NOW()
            RETURNING finding_key, status, reason, created_by_staff_id, updated_by_staff_id,
                      created_at, updated_at, expires_at, revoked_at, FALSE AS is_active
            "#,
        )
        .bind(key)
        .bind(actor_staff_id)
        .bind(reason)
        .fetch_optional(&mut *tx)
        .await?
        .ok_or(AuditError::InvalidExceptionInput)?;
        sqlx::query(
            "INSERT INTO audit_finding_exception_events (id, finding_key, actor_staff_id, action, reason, expires_at) VALUES ($1, $2, $3, 'revoked', $4, $5)"
        ).bind(Uuid::new_v4()).bind(key).bind(actor_staff_id).bind(reason)
         .bind(exception.expires_at).execute(&mut *tx).await?;
        sai_sync::append_event(
            &mut tx,
            sai_sync::NewDomainEvent {
                aggregate_type: "audit_finding".into(),
                aggregate_id: stable_finding_id(key),
                event_type: "audit.finding_exception_revoked".into(),
                schema_version: 1,
                actor_kind: "staff".into(),
                actor_id: Some(actor_staff_id),
                causation_id: None,
                correlation_id: Some(stable_finding_id(key)),
                payload: serde_json::json!({ "finding_key": key, "exception": exception }),
            },
        )
        .await?;
        tx.commit().await?;
        Ok(exception)
    }

    pub async fn finding_exception(
        &self,
        finding_key: &str,
    ) -> Result<Option<AuditFindingException>, AuditError> {
        Ok(sqlx::query_as::<_, AuditFindingException>(
            r#"SELECT finding_key, status, reason, created_by_staff_id, updated_by_staff_id,
                      created_at, updated_at, expires_at, revoked_at,
                      (status = 'active' AND expires_at > NOW()) AS is_active
               FROM audit_finding_exceptions WHERE finding_key = $1"#,
        )
        .bind(finding_key)
        .fetch_optional(&self.pool)
        .await?)
    }

    pub async fn finding_exception_history(
        &self,
        finding_key: &str,
    ) -> Result<Vec<AuditFindingExceptionEvent>, AuditError> {
        Ok(sqlx::query_as::<_, AuditFindingExceptionEvent>(
            r#"SELECT id, finding_key, actor_staff_id, action, reason, expires_at, recorded_at
               FROM audit_finding_exception_events
               WHERE finding_key = $1 ORDER BY recorded_at DESC, id DESC"#,
        )
        .bind(finding_key)
        .fetch_all(&self.pool)
        .await?)
    }
}

#[derive(Debug, Clone, Serialize, FromRow)]
pub struct LifecycleTrendPoint {
    pub day: DateTime<Utc>,
    pub entered_active: i32,
    pub entered_in_repair: i32,
    pub entered_retired: i32,
}

#[derive(Debug, Clone, Serialize, FromRow)]
pub struct AuditTrendPoint {
    pub day: DateTime<Utc>,
    pub high_findings: i32,
    pub medium_findings: i32,
    pub low_findings: i32,
    pub total_findings: i32,
}

#[derive(Debug, Clone, Serialize, FromRow)]
pub struct ScheduledReportAccessEvent {
    pub id: Uuid,
    pub report_run_id: Uuid,
    pub actor_staff_id: Uuid,
    pub action: String,
    pub recorded_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, FromRow)]
pub struct ScheduledAssetSummary {
    pub total_assets: i32,
    pub good_condition: i32,
    pub fair_condition: i32,
    pub poor_condition: i32,
    pub damaged_condition: i32,
    pub active_lifecycle: i32,
    pub in_repair_lifecycle: i32,
    pub retired_lifecycle: i32,
}

#[derive(Debug, Clone, Serialize, FromRow)]
pub struct ScheduledReportSchedule {
    pub id: Uuid,
    pub name: String,
    pub interval_minutes: i32,
    pub enabled: bool,
    pub created_by_staff_id: Uuid,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
    pub next_run_at: DateTime<Utc>,
    pub last_run_at: Option<DateTime<Utc>>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct CreateScheduledReportSchedule {
    pub name: String,
    pub interval_minutes: i32,
}

impl CreateScheduledReportSchedule {
    pub fn validate(&self) -> Result<(), AuditError> {
        let name = self.name.trim();
        if name.is_empty() || name.len() > 120 || !(60..=10080).contains(&self.interval_minutes) {
            return Err(AuditError::InvalidScheduleInput);
        }
        Ok(())
    }
}

#[derive(Debug, Clone, Serialize, FromRow)]
pub struct ScheduledReportRunSummary {
    pub id: Uuid,
    pub schedule_id: Uuid,
    pub schedule_name: String,
    pub interval_minutes: i32,
    pub scheduled_for: DateTime<Utc>,
    pub status: String,
    pub error_message: Option<String>,
    pub total_findings: i32,
    pub high_findings: i32,
    pub medium_findings: i32,
    pub low_findings: i32,
    pub started_at: DateTime<Utc>,
    pub completed_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, FromRow)]
pub struct ScheduledReportRun {
    pub id: Uuid,
    pub schedule_id: Uuid,
    pub schedule_name: String,
    pub interval_minutes: i32,
    pub scheduled_for: DateTime<Utc>,
    pub status: String,
    pub payload: Option<serde_json::Value>,
    pub error_message: Option<String>,
    pub total_findings: i32,
    pub high_findings: i32,
    pub medium_findings: i32,
    pub low_findings: i32,
    pub started_at: DateTime<Utc>,
    pub completed_at: DateTime<Utc>,
}

#[derive(Debug, FromRow)]
struct DueScheduleRow {
    id: Uuid,
    name: String,
    interval_minutes: i32,
    next_run_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize)]
pub struct OperationalTrends {
    pub days: i64,
    pub lifecycle: Vec<LifecycleTrendPoint>,
    pub audit: Vec<AuditTrendPoint>,
}

#[derive(Debug, Clone, Serialize)]
pub struct StaffNotification {
    pub id: Uuid,
    pub finding_key: String,
    pub run_id: Uuid,
    pub severity: String,
    pub finding: AuditFinding,
    pub created_at: DateTime<Utc>,
    pub read_at: Option<DateTime<Utc>>,
    pub workflow_status: Option<String>,
}

#[derive(Debug, FromRow)]
struct StaffNotificationRow {
    id: Uuid,
    finding_key: String,
    run_id: Uuid,
    severity: String,
    finding: serde_json::Value,
    created_at: DateTime<Utc>,
    read_at: Option<DateTime<Utc>>,
    workflow_status: Option<String>,
}

impl TryFrom<StaffNotificationRow> for StaffNotification {
    type Error = serde_json::Error;

    fn try_from(row: StaffNotificationRow) -> Result<Self, Self::Error> {
        Ok(Self {
            id: row.id,
            finding_key: row.finding_key,
            run_id: row.run_id,
            severity: row.severity,
            finding: serde_json::from_value(row.finding)?,
            created_at: row.created_at,
            read_at: row.read_at,
            workflow_status: row.workflow_status,
        })
    }
}

impl PgAuditRepository {
    /// Return lifecycle transition activity and the latest saved audit snapshot per day.
    pub async fn operational_trends(&self, days: i64) -> Result<OperationalTrends, AuditError> {
        let days = days.clamp(7, 365);
        let lifecycle = sqlx::query_as::<_, LifecycleTrendPoint>(
            r#"SELECT date_trunc('day', recorded_at AT TIME ZONE 'UTC') AT TIME ZONE 'UTC' AS day,
                      COUNT(*) FILTER (WHERE new_state->>'lifecycle' = 'active')::int AS entered_active,
                      COUNT(*) FILTER (WHERE new_state->>'lifecycle' = 'in_repair')::int AS entered_in_repair,
                      COUNT(*) FILTER (WHERE new_state->>'lifecycle' = 'retired')::int AS entered_retired
               FROM inventory_asset_history
               WHERE action = 'asset.lifecycle_changed'
                 AND recorded_at >= NOW() - ($1::int * INTERVAL '1 day')
               GROUP BY date_trunc('day', recorded_at AT TIME ZONE 'UTC')
               ORDER BY day ASC"#,
        )
        .bind(days as i32)
        .fetch_all(&self.pool)
        .await?;

        let audit = sqlx::query_as::<_, AuditTrendPoint>(
            r#"WITH daily_snapshots AS (
                   SELECT DISTINCT ON (date_trunc('day', generated_at AT TIME ZONE 'UTC'))
                          date_trunc('day', generated_at AT TIME ZONE 'UTC') AT TIME ZONE 'UTC' AS day,
                          high_findings, medium_findings, low_findings, total_findings
                   FROM audit_runs
                   WHERE generated_at >= NOW() - ($1::int * INTERVAL '1 day')
                   ORDER BY date_trunc('day', generated_at AT TIME ZONE 'UTC'), generated_at DESC, id DESC
               )
               SELECT day, high_findings, medium_findings, low_findings, total_findings
               FROM daily_snapshots
               ORDER BY day ASC"#,
        )
        .bind(days as i32)
        .fetch_all(&self.pool)
        .await?;

        Ok(OperationalTrends {
            days,
            lifecycle,
            audit,
        })
    }

    /// List actionable high/medium findings for the authenticated staff member.
    pub async fn list_notifications(
        &self,
        staff_id: Uuid,
        limit: i64,
    ) -> Result<Vec<StaffNotification>, AuditError> {
        let rows = sqlx::query_as::<_, StaffNotificationRow>(
            r#"SELECT n.id, n.finding_key, n.run_id, n.severity, n.finding,
                      n.created_at, r.read_at, w.status AS workflow_status
               FROM staff_notifications n
               LEFT JOIN staff_notification_receipts r
                 ON r.notification_id = n.id AND r.staff_id = $1
               LEFT JOIN audit_finding_workflows w
                 ON w.finding_key = n.finding_key
               ORDER BY CASE n.severity WHEN 'high' THEN 0 ELSE 1 END,
                        n.created_at DESC, n.id DESC
               LIMIT $2"#,
        )
        .bind(staff_id)
        .bind(limit.clamp(1, 100))
        .fetch_all(&self.pool)
        .await?;
        rows.into_iter()
            .map(StaffNotification::try_from)
            .collect::<Result<Vec<_>, _>>()
            .map_err(AuditError::Serialization)
    }

    /// Persist a per-user read receipt. Repeated requests are idempotent.
    pub async fn mark_notification_read(
        &self,
        staff_id: Uuid,
        notification_id: Uuid,
    ) -> Result<bool, AuditError> {
        let mut transaction = self.pool.begin().await?;
        let inserted = sqlx::query_scalar::<_, DateTime<Utc>>(
            r#"INSERT INTO staff_notification_receipts (notification_id, staff_id, read_at)
               SELECT id, $2, NOW()
               FROM staff_notifications WHERE id = $1
               ON CONFLICT (notification_id, staff_id) DO NOTHING
               RETURNING read_at"#,
        )
        .bind(notification_id)
        .bind(staff_id)
        .fetch_optional(&mut *transaction)
        .await?;

        let exists = if let Some(read_at) = inserted {
            sai_sync::append_event(
                &mut transaction,
                sai_sync::NewDomainEvent {
                    aggregate_type: "staff_notification_read".into(),
                    aggregate_id: stable_finding_id(&format!("{notification_id}:{staff_id}")),
                    event_type: "notifications.read".into(),
                    schema_version: 1,
                    actor_kind: "staff".into(),
                    actor_id: Some(staff_id),
                    causation_id: Some(notification_id),
                    correlation_id: Some(staff_id),
                    payload: serde_json::json!({ "notification_id": notification_id, "staff_id": staff_id, "read_at": read_at }),
                },
            ).await?;
            true
        } else {
            sqlx::query_scalar::<_, bool>(
                "SELECT EXISTS (SELECT 1 FROM staff_notification_receipts WHERE notification_id = $1 AND staff_id = $2)"
            )
            .bind(notification_id)
            .bind(staff_id)
            .fetch_one(&mut *transaction)
            .await?
        };
        transaction.commit().await?;
        Ok(exists)
    }
}

#[derive(Debug, Clone, Serialize, FromRow)]
pub struct ReportExportEvent {
    pub id: Uuid,
    pub actor_staff_id: Uuid,
    pub export_type: String,
    pub record_count: i32,
    pub filters: serde_json::Value,
    pub recorded_at: DateTime<Utc>,
}

impl PgAuditRepository {
    /// Record a report export before the client receives the exported data.
    pub async fn create_report_schedule(
        &self,
        actor_staff_id: Uuid,
        input: CreateScheduledReportSchedule,
    ) -> Result<ScheduledReportSchedule, AuditError> {
        input.validate()?;
        let id = Uuid::new_v4();
        let mut transaction = self.pool.begin().await?;
        let schedule = sqlx::query_as::<_, ScheduledReportSchedule>(
            r#"INSERT INTO scheduled_report_schedules
                 (id, name, interval_minutes, created_by_staff_id, next_run_at)
               VALUES ($1, $2, $3, $4, NOW())
               RETURNING id, name, interval_minutes, enabled, created_by_staff_id,
                         created_at, updated_at, next_run_at, last_run_at"#,
        )
        .bind(id)
        .bind(input.name.trim())
        .bind(input.interval_minutes)
        .bind(actor_staff_id)
        .fetch_one(&mut *transaction)
        .await?;

        sai_sync::append_event(
            &mut transaction,
            sai_sync::NewDomainEvent {
                aggregate_type: "report_schedule".into(),
                aggregate_id: id,
                event_type: "reports.schedule_created".into(),
                schema_version: 1,
                actor_kind: "staff".into(),
                actor_id: Some(actor_staff_id),
                causation_id: None,
                correlation_id: Some(id),
                payload: serde_json::to_value(&schedule)?,
            },
        )
        .await?;

        transaction.commit().await?;
        Ok(schedule)
    }

    pub async fn list_report_schedules(&self) -> Result<Vec<ScheduledReportSchedule>, AuditError> {
        Ok(sqlx::query_as::<_, ScheduledReportSchedule>(
            r#"SELECT id, name, interval_minutes, enabled, created_by_staff_id,
                      created_at, updated_at, next_run_at, last_run_at
               FROM scheduled_report_schedules
               ORDER BY created_at DESC, id DESC"#,
        )
        .fetch_all(&self.pool)
        .await?)
    }

    pub async fn set_report_schedule_enabled(
        &self,
        schedule_id: Uuid,
        enabled: bool,
        actor_staff_id: Uuid,
    ) -> Result<Option<ScheduledReportSchedule>, AuditError> {
        let mut transaction = self.pool.begin().await?;
        let schedule = sqlx::query_as::<_, ScheduledReportSchedule>(
            r#"UPDATE scheduled_report_schedules
               SET enabled = $2, updated_at = NOW(),
                   next_run_at = CASE WHEN $2 THEN NOW() ELSE next_run_at END
               WHERE id = $1
               RETURNING id, name, interval_minutes, enabled, created_by_staff_id,
                         created_at, updated_at, next_run_at, last_run_at"#,
        )
        .bind(schedule_id)
        .bind(enabled)
        .fetch_optional(&mut *transaction)
        .await?;

        if let Some(schedule) = &schedule {
            sai_sync::append_event(
                &mut transaction,
                sai_sync::NewDomainEvent {
                    aggregate_type: "report_schedule".into(),
                    aggregate_id: schedule_id,
                    event_type: if enabled {
                        "reports.schedule_enabled"
                    } else {
                        "reports.schedule_paused"
                    }
                    .into(),
                    schema_version: 1,
                    actor_kind: "staff".into(),
                    actor_id: Some(actor_staff_id),
                    causation_id: None,
                    correlation_id: Some(schedule_id),
                    payload: serde_json::to_value(schedule)?,
                },
            )
            .await?;
        }

        transaction.commit().await?;
        Ok(schedule)
    }

    pub async fn list_report_runs(
        &self,
        limit: i64,
    ) -> Result<Vec<ScheduledReportRunSummary>, AuditError> {
        let limit = limit.clamp(1, 200);
        Ok(sqlx::query_as::<_, ScheduledReportRunSummary>(
            r#"SELECT id, schedule_id, schedule_name, interval_minutes, scheduled_for,
                      status, error_message, total_findings, high_findings, medium_findings, low_findings,
                      started_at, completed_at
               FROM scheduled_report_runs
               ORDER BY completed_at DESC, id DESC
               LIMIT $1"#,
        )
        .bind(limit)
        .fetch_all(&self.pool)
        .await?)
    }

    pub async fn record_report_archive_access(
        &self,
        actor_staff_id: Uuid,
        run_id: Uuid,
    ) -> Result<Option<ScheduledReportAccessEvent>, AuditError> {
        let mut transaction = self.pool.begin().await?;
        let access = sqlx::query_as::<_, ScheduledReportAccessEvent>(
            r#"INSERT INTO scheduled_report_access_events (id, report_run_id, actor_staff_id, action)
               SELECT $1, id, $2, 'retrieve' FROM scheduled_report_runs WHERE id = $3
               RETURNING id, report_run_id, actor_staff_id, action, recorded_at"#
        )
        .bind(Uuid::new_v4())
        .bind(actor_staff_id)
        .bind(run_id)
        .fetch_optional(&mut *transaction)
        .await?;

        if let Some(access) = &access {
            sai_sync::append_event(
                &mut transaction,
                sai_sync::NewDomainEvent {
                    aggregate_type: "scheduled_report_run".into(),
                    aggregate_id: run_id,
                    event_type: "reports.archive_accessed".into(),
                    schema_version: 1,
                    actor_kind: "staff".into(),
                    actor_id: Some(actor_staff_id),
                    causation_id: Some(access.id),
                    correlation_id: Some(run_id),
                    payload: serde_json::to_value(access)?,
                },
            )
            .await?;
        }

        transaction.commit().await?;
        Ok(access)
    }

    pub async fn list_report_archive_access(
        &self,
        limit: i64,
    ) -> Result<Vec<ScheduledReportAccessEvent>, AuditError> {
        Ok(sqlx::query_as::<_, ScheduledReportAccessEvent>(
            r#"SELECT id, report_run_id, actor_staff_id, action, recorded_at
               FROM scheduled_report_access_events
               ORDER BY recorded_at DESC, id DESC
               LIMIT $1"#,
        )
        .bind(limit.clamp(1, 200))
        .fetch_all(&self.pool)
        .await?)
    }

    pub async fn get_report_run(
        &self,
        run_id: Uuid,
    ) -> Result<Option<ScheduledReportRun>, AuditError> {
        Ok(sqlx::query_as::<_, ScheduledReportRun>(
            r#"SELECT id, schedule_id, schedule_name, interval_minutes, scheduled_for,
                      status, payload, error_message, total_findings, high_findings,
                      medium_findings, low_findings, started_at, completed_at
               FROM scheduled_report_runs WHERE id = $1"#,
        )
        .bind(run_id)
        .fetch_optional(&self.pool)
        .await?)
    }

    /// Execute one due schedule. Row locking makes this safe across multiple server instances.
    pub async fn execute_one_due_report(
        &self,
    ) -> Result<Option<ScheduledReportRunSummary>, AuditError> {
        let mut transaction = self.pool.begin().await?;
        let due = sqlx::query_as::<_, DueScheduleRow>(
            r#"SELECT id, name, interval_minutes, next_run_at
               FROM scheduled_report_schedules
               WHERE enabled = TRUE AND next_run_at <= NOW()
               ORDER BY next_run_at ASC, id ASC
               LIMIT 1
               FOR UPDATE SKIP LOCKED"#,
        )
        .fetch_optional(&mut *transaction)
        .await?;
        let Some(schedule) = due else {
            transaction.commit().await?;
            return Ok(None);
        };

        let run_id = Uuid::new_v4();
        let started_at = Utc::now();
        let (status, payload, error_message, total, high, medium, low) = match self
            .create_run(None)
            .await
        {
            Ok(audit_run) => match self.operational_trends(30).await {
                Ok(trends) => {
                    let assets = sqlx::query_as::<_, ScheduledAssetSummary>(
                            r#"SELECT COUNT(*)::int AS total_assets,
                                      COUNT(*) FILTER (WHERE condition = 'good')::int AS good_condition,
                                      COUNT(*) FILTER (WHERE condition = 'fair')::int AS fair_condition,
                                      COUNT(*) FILTER (WHERE condition = 'poor')::int AS poor_condition,
                                      COUNT(*) FILTER (WHERE condition = 'damaged')::int AS damaged_condition,
                                      COUNT(*) FILTER (WHERE lifecycle = 'active')::int AS active_lifecycle,
                                      COUNT(*) FILTER (WHERE lifecycle = 'in_repair')::int AS in_repair_lifecycle,
                                      COUNT(*) FILTER (WHERE lifecycle = 'retired')::int AS retired_lifecycle
                               FROM inventory_assets"#,
                        )
                        .fetch_one(&self.pool)
                        .await;
                    match assets {
                        Ok(assets) => {
                            let total = audit_run.run.total_findings;
                            let high = audit_run.run.high_findings;
                            let medium = audit_run.run.medium_findings;
                            let low = audit_run.run.low_findings;
                            let payload = serde_json::json!({
                                "schema_version": 1,
                                "generated_at": audit_run.run.generated_at.clone(),
                                "asset_summary": assets,
                                "audit_run": audit_run.run,
                                "audit_findings": audit_run.findings,
                                "operational_trends": trends,
                            });
                            ("succeeded", Some(payload), None, total, high, medium, low)
                        }
                        Err(_error) => (
                            "failed",
                            None,
                            Some(
                                "Scheduled report generation failed; inspect server logs."
                                    .to_owned(),
                            ),
                            0,
                            0,
                            0,
                            0,
                        ),
                    }
                }
                Err(error) => ("failed", None, Some(error.to_string()), 0, 0, 0, 0),
            },
            Err(error) => ("failed", None, Some(error.to_string()), 0, 0, 0, 0),
        };
        let completed_at = Utc::now();
        let scheduled_for = schedule.next_run_at.clone();
        let row = sqlx::query_as::<_, ScheduledReportRunSummary>(
            r#"INSERT INTO scheduled_report_runs
                 (id, schedule_id, schedule_name, interval_minutes, scheduled_for,
                  status, payload, error_message, total_findings, high_findings,
                  medium_findings, low_findings, started_at, completed_at)
               VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, $14)
               RETURNING id, schedule_id, schedule_name, interval_minutes, scheduled_for,
                         status, error_message, total_findings, high_findings, medium_findings,
                         low_findings, started_at, completed_at"#,
        )
        .bind(run_id)
        .bind(schedule.id)
        .bind(&schedule.name)
        .bind(schedule.interval_minutes)
        .bind(scheduled_for)
        .bind(status)
        .bind(payload)
        .bind(error_message)
        .bind(total)
        .bind(high)
        .bind(medium)
        .bind(low)
        .bind(started_at)
        .bind(completed_at)
        .fetch_one(&mut *transaction)
        .await?;

        sqlx::query(
            r#"UPDATE scheduled_report_schedules
               SET next_run_at = GREATEST(clock_timestamp(), $2) + ($3::int * INTERVAL '1 minute'),
                   last_run_at = $4, updated_at = NOW()
               WHERE id = $1"#,
        )
        .bind(schedule.id)
        .bind(scheduled_for)
        .bind(schedule.interval_minutes)
        .bind(completed_at)
        .execute(&mut *transaction)
        .await?;

        sai_sync::append_event(
            &mut transaction,
            sai_sync::NewDomainEvent {
                aggregate_type: "report_schedule".into(),
                aggregate_id: schedule.id,
                event_type: "reports.scheduled_run_archived".into(),
                schema_version: 1,
                actor_kind: "system".into(),
                actor_id: None,
                causation_id: Some(run_id),
                correlation_id: Some(schedule.id),
                payload: serde_json::to_value(&row)?,
            },
        )
        .await?;

        transaction.commit().await?;
        Ok(Some(row))
    }

    pub async fn record_report_export(
        &self,
        actor_staff_id: Uuid,
        export_type: &str,
        record_count: i32,
        filters: serde_json::Value,
    ) -> Result<ReportExportEvent, AuditError> {
        if !matches!(
            export_type,
            "asset_csv" | "audit_csv" | "management_pdf" | "scheduled_archive_json"
        ) || !(0..=100_000).contains(&record_count)
            || !filters.is_object()
            || filters.to_string().len() > 4_000
        {
            return Err(AuditError::InvalidExportInput);
        }
        let mut transaction = self.pool.begin().await?;
        let event = sqlx::query_as::<_, ReportExportEvent>(
            r#"INSERT INTO report_export_events
                (id, actor_staff_id, export_type, record_count, filters)
               VALUES ($1, $2, $3, $4, $5)
               RETURNING id, actor_staff_id, export_type, record_count, filters, recorded_at"#,
        )
        .bind(Uuid::new_v4())
        .bind(actor_staff_id)
        .bind(export_type)
        .bind(record_count)
        .bind(filters)
        .fetch_one(&mut *transaction)
        .await?;

        sai_sync::append_event(
            &mut transaction,
            sai_sync::NewDomainEvent {
                aggregate_type: "report_export".into(),
                aggregate_id: event.id,
                event_type: "reports.export_recorded".into(),
                schema_version: 1,
                actor_kind: "staff".into(),
                actor_id: Some(actor_staff_id),
                causation_id: None,
                correlation_id: Some(event.id),
                payload: serde_json::to_value(&event)?,
            },
        )
        .await?;

        transaction.commit().await?;
        Ok(event)
    }

    pub async fn list_report_exports(
        &self,
        limit: i64,
    ) -> Result<Vec<ReportExportEvent>, AuditError> {
        let limit = limit.clamp(1, 200);
        Ok(sqlx::query_as::<_, ReportExportEvent>(
            r#"SELECT id, actor_staff_id, export_type, record_count, filters, recorded_at
               FROM report_export_events
               ORDER BY recorded_at DESC, id DESC LIMIT $1"#,
        )
        .bind(limit)
        .fetch_all(&self.pool)
        .await?)
    }
}
