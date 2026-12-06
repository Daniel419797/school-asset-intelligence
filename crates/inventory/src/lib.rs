//! Inventory domain and PostgreSQL persistence.
//!
//! This crate owns canonical asset records and their append-only change history.
//! It deliberately excludes automatic hardware identity matching; discovery
//! evidence will be reconciled with assets by the audit-intelligence module.

use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD};
use chrono::{DateTime, Utc};
use rand::{RngCore, rngs::OsRng};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use sqlx::{FromRow, PgPool, Postgres, Transaction, postgres::PgPoolOptions};
use uuid::Uuid;

#[derive(Debug, thiserror::Error)]
pub enum InventoryError {
    #[error("asset validation failed: {0}")]
    Validation(String),
    #[error("asset {0} was not found")]
    NotFound(Uuid),
    #[error("asset changed since this update was prepared")]
    Conflict,
    #[error("idempotency key was already used with a different request")]
    IdempotencyConflict,
    #[error("invalid asset lifecycle transition from {from:?} to {to:?}")]
    InvalidLifecycleTransition {
        from: AssetLifecycle,
        to: AssetLifecycle,
    },
    #[error("asset code already exists: {0}")]
    DuplicateAssetCode(String),
    #[error("database operation failed: {0}")]
    Database(#[from] sqlx::Error),
    #[error("database migration failed: {0}")]
    Migration(#[from] sqlx::migrate::MigrateError),
    #[error("asset history serialization failed: {0}")]
    Serialization(#[from] serde_json::Error),
    #[error("QR token is invalid or revoked")]
    InvalidQrToken,
    #[error("asset has no active QR token")]
    QrTokenNotFound,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, sqlx::Type)]
#[sqlx(type_name = "asset_condition", rename_all = "snake_case")]
#[serde(rename_all = "snake_case")]
pub enum AssetCondition {
    Good,
    Fair,
    Poor,
    Damaged,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, sqlx::Type)]
#[sqlx(type_name = "asset_lifecycle", rename_all = "snake_case")]
#[serde(rename_all = "snake_case")]
pub enum AssetLifecycle {
    Active,
    InRepair,
    Retired,
}

impl AssetLifecycle {
    /// Retired is terminal in the ordinary workflow. Reinstatement requires
    /// a separate, explicitly authorized administrative process.
    pub fn can_transition_to(self, next: Self) -> bool {
        match self {
            Self::Active => matches!(next, Self::InRepair | Self::Retired),
            Self::InRepair => matches!(next, Self::Active | Self::Retired),
            Self::Retired => false,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ActorKind {
    System,
    Staff,
    Agent,
}

impl ActorKind {
    fn as_str(self) -> &'static str {
        match self {
            Self::System => "system",
            Self::Staff => "staff",
            Self::Agent => "agent",
        }
    }
}

#[derive(Debug, Clone, Copy)]
pub struct AuditActor {
    pub kind: ActorKind,
    pub id: Option<Uuid>,
}

impl AuditActor {
    pub fn system() -> Self {
        Self {
            kind: ActorKind::System,
            id: None,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CreateAsset {
    pub asset_code: String,
    pub name: String,
    pub category: String,
    pub manufacturer: Option<String>,
    pub model: Option<String>,
    pub department: String,
    pub location: String,
    pub condition: AssetCondition,
    pub reason: String,
}

impl CreateAsset {
    pub fn validate(&self) -> Result<(), InventoryError> {
        validate_required("asset_code", &self.asset_code, 64)?;
        validate_required("name", &self.name, 160)?;
        validate_required("category", &self.category, 80)?;
        validate_required("department", &self.department, 120)?;
        validate_required("location", &self.location, 120)?;
        validate_optional("manufacturer", self.manufacturer.as_deref(), 120)?;
        validate_optional("model", self.model.as_deref(), 120)?;
        validate_reason(&self.reason)?;
        Ok(())
    }
}

fn validate_required(field: &str, value: &str, max: usize) -> Result<(), InventoryError> {
    let normalized = value.trim();
    if normalized.is_empty() {
        return Err(InventoryError::Validation(format!(
            "{field} must not be empty"
        )));
    }
    if normalized.len() > max {
        return Err(InventoryError::Validation(format!(
            "{field} must be at most {max} bytes"
        )));
    }
    if normalized.chars().any(char::is_control) {
        return Err(InventoryError::Validation(format!(
            "{field} must not contain control characters"
        )));
    }
    Ok(())
}

fn validate_reason(reason: &str) -> Result<(), InventoryError> {
    let reason = reason.trim();
    if reason.is_empty() || reason.len() > 500 || reason.chars().any(char::is_control) {
        return Err(InventoryError::Validation(
            "reason must be non-empty, contain no control characters, and be at most 500 bytes"
                .into(),
        ));
    }
    Ok(())
}

fn validate_optional(field: &str, value: Option<&str>, max: usize) -> Result<(), InventoryError> {
    if let Some(value) = value {
        if value.trim().is_empty() || value.len() > max || value.chars().any(char::is_control) {
            return Err(InventoryError::Validation(format!(
                "{field} must be non-empty, contain no control characters, and be at most {max} bytes"
            )));
        }
    }
    Ok(())
}

#[derive(Debug, Clone, Serialize, Deserialize, FromRow)]
pub struct Asset {
    pub id: Uuid,
    pub asset_code: String,
    pub name: String,
    pub category: String,
    pub manufacturer: Option<String>,
    pub model: Option<String>,
    pub department: String,
    pub location: String,
    pub condition: AssetCondition,
    pub lifecycle: AssetLifecycle,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, FromRow)]
pub struct AssetHistoryEntry {
    pub id: Uuid,
    pub asset_id: Uuid,
    pub actor_kind: String,
    pub actor_id: Option<Uuid>,
    pub action: String,
    pub reason: String,
    pub previous_state: Option<serde_json::Value>,
    pub new_state: serde_json::Value,
    pub recorded_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, FromRow)]
pub struct AssetQrToken {
    pub id: Uuid,
    pub asset_id: Uuid,
    pub created_by: Uuid,
    pub created_at: DateTime<Utc>,
    pub revoked_at: Option<DateTime<Utc>>,
}

#[derive(Debug, Clone, Serialize)]
pub struct IssuedQrLabel {
    pub token: String,
    pub qr_token: AssetQrToken,
    pub asset: Asset,
}

#[derive(Debug, Clone, Serialize, FromRow)]
pub struct AssetQrEvent {
    pub id: Uuid,
    pub qr_token_id: Uuid,
    pub asset_id: Uuid,
    pub actor_staff_id: Uuid,
    pub action: String,
    pub reason: String,
    pub recorded_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, FromRow)]
pub struct AssetMaintenanceRecord {
    pub id: Uuid,
    pub asset_id: Uuid,
    pub maintenance_type: String,
    pub description: String,
    pub performed_by: Option<String>,
    pub vendor: Option<String>,
    pub cost_minor_units: Option<i64>,
    pub currency: String,
    pub occurred_at: DateTime<Utc>,
    pub recorded_by_staff_id: Uuid,
    pub recorded_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct CreateMaintenanceRecord {
    pub maintenance_type: String,
    pub description: String,
    pub performed_by: Option<String>,
    pub vendor: Option<String>,
    pub cost_minor_units: Option<i64>,
    pub currency: String,
    pub occurred_at: DateTime<Utc>,
}

impl CreateMaintenanceRecord {
    pub fn validate(&self) -> Result<(), InventoryError> {
        if !matches!(
            self.maintenance_type.as_str(),
            "inspection" | "preventive" | "repair" | "replacement" | "other"
        ) {
            return Err(InventoryError::Validation(
                "unsupported maintenance type".into(),
            ));
        }
        validate_required("description", &self.description, 2000)?;
        validate_optional("performed_by", self.performed_by.as_deref(), 160)?;
        validate_optional("vendor", self.vendor.as_deref(), 160)?;
        if self.cost_minor_units.is_some_and(|amount| amount < 0) {
            return Err(InventoryError::Validation(
                "cost_minor_units must be non-negative".into(),
            ));
        }
        if self.currency.len() != 3 || !self.currency.bytes().all(|byte| byte.is_ascii_uppercase())
        {
            return Err(InventoryError::Validation(
                "currency must be a three-letter uppercase code".into(),
            ));
        }
        Ok(())
    }
}

#[derive(Debug, Clone, Copy)]
pub struct AssetPage {
    pub limit: i64,
    pub offset: i64,
}

impl Default for AssetPage {
    fn default() -> Self {
        Self {
            limit: 50,
            offset: 0,
        }
    }
}

#[derive(Clone)]
pub struct PgInventoryRepository {
    pool: PgPool,
}

impl PgInventoryRepository {
    pub async fn connect(database_url: &str) -> Result<Self, InventoryError> {
        let pool = PgPoolOptions::new()
            .max_connections(10)
            .connect(database_url)
            .await?;
        sqlx::migrate!("../migrations").run(&pool).await?;
        Ok(Self { pool })
    }

    pub fn from_pool(pool: PgPool) -> Self {
        Self { pool }
    }

    pub async fn create_asset(
        &self,
        input: CreateAsset,
        actor: AuditActor,
    ) -> Result<Asset, InventoryError> {
        input.validate()?;
        let mut transaction = self.pool.begin().await?;
        let id = Uuid::new_v4();

        let inserted = sqlx::query_as::<_, Asset>(
            r#"
            INSERT INTO inventory_assets (
                id, asset_code, name, category, manufacturer, model,
                department, location, condition
            )
            VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9)
            RETURNING id, asset_code, name, category, manufacturer, model,
                      department, location, condition, lifecycle, created_at, updated_at
            "#,
        )
        .bind(id)
        .bind(input.asset_code.trim())
        .bind(input.name.trim())
        .bind(input.category.trim())
        .bind(input.manufacturer.as_deref().map(str::trim))
        .bind(input.model.as_deref().map(str::trim))
        .bind(input.department.trim())
        .bind(input.location.trim())
        .bind(input.condition)
        .fetch_one(&mut *transaction)
        .await
        .map_err(|error| map_database_error(error, input.asset_code.trim()))?;

        let snapshot = serde_json::to_value(&inserted)?;
        insert_history(
            &mut transaction,
            inserted.id,
            actor,
            "asset.created",
            input.reason.trim(),
            None,
            snapshot,
        )
        .await?;

        sai_sync::append_event(
            &mut transaction,
            sai_sync::NewDomainEvent {
                aggregate_type: "asset".into(),
                aggregate_id: inserted.id,
                event_type: "asset.created".into(),
                schema_version: 1,
                actor_kind: actor_kind_name(actor.kind).into(),
                actor_id: actor.id,
                causation_id: None,
                correlation_id: None,
                payload: serde_json::to_value(&inserted)?,
            },
        )
        .await?;

        transaction.commit().await?;
        Ok(inserted)
    }

    pub async fn get_asset(&self, id: Uuid) -> Result<Asset, InventoryError> {
        sqlx::query_as::<_, Asset>(
            r#"
            SELECT id, asset_code, name, category, manufacturer, model,
                   department, location, condition, lifecycle, created_at, updated_at
            FROM inventory_assets
            WHERE id = $1
            "#,
        )
        .bind(id)
        .fetch_optional(&self.pool)
        .await?
        .ok_or(InventoryError::NotFound(id))
    }

    pub async fn list_assets(
        &self,
        search: Option<&str>,
        page: AssetPage,
    ) -> Result<Vec<Asset>, InventoryError> {
        let limit = page.limit.clamp(1, 200);
        let offset = page.offset.max(0);
        let search = search.map(str::trim).filter(|value| !value.is_empty());

        Ok(sqlx::query_as::<_, Asset>(
            r#"
            SELECT id, asset_code, name, category, manufacturer, model,
                   department, location, condition, lifecycle, created_at, updated_at
            FROM inventory_assets
            WHERE (
                $1::text IS NULL
                OR asset_code ILIKE '%' || $1 || '%'
                OR name ILIKE '%' || $1 || '%'
                OR department ILIKE '%' || $1 || '%'
                OR location ILIKE '%' || $1 || '%'
            )
            ORDER BY asset_code ASC
            LIMIT $2 OFFSET $3
            "#,
        )
        .bind(search)
        .bind(limit)
        .bind(offset)
        .fetch_all(&self.pool)
        .await?)
    }

    pub async fn change_condition(
        &self,
        id: Uuid,
        condition: AssetCondition,
        reason: &str,
        actor: AuditActor,
        expected_updated_at: DateTime<Utc>,
        mutation_id: Uuid,
    ) -> Result<Asset, InventoryError> {
        validate_reason(reason)?;
        let mut transaction = self.pool.begin().await?;
        let staff_id = actor.id.ok_or_else(|| {
            InventoryError::Validation("staff actor required for idempotent asset mutation".into())
        })?;
        let (request_hash, replay) = prepare_mutation(
            &mut transaction,
            staff_id,
            "condition",
            mutation_id,
            id,
            serde_json::json!({ "value": condition, "reason": reason.trim(), "expected_updated_at": expected_updated_at }),
        ).await?;
        if let Some(asset) = replay {
            transaction.commit().await?;
            return Ok(asset);
        }
        let previous = sqlx::query_as::<_, Asset>(
            r#"
            SELECT id, asset_code, name, category, manufacturer, model,
                   department, location, condition, lifecycle, created_at, updated_at
            FROM inventory_assets
            WHERE id = $1
            FOR UPDATE
            "#,
        )
        .bind(id)
        .fetch_optional(&mut *transaction)
        .await?
        .ok_or(InventoryError::NotFound(id))?;

        if previous.updated_at != expected_updated_at {
            return Err(InventoryError::Conflict);
        }
        if previous.condition == condition {
            store_mutation_receipt(
                &mut transaction,
                staff_id,
                "condition",
                mutation_id,
                id,
                &request_hash,
                &previous,
            )
            .await?;
            transaction.commit().await?;
            return Ok(previous);
        }

        let updated = sqlx::query_as::<_, Asset>(
            r#"
            UPDATE inventory_assets
            SET condition = $2, updated_at = NOW()
            WHERE id = $1
            RETURNING id, asset_code, name, category, manufacturer, model,
                      department, location, condition, lifecycle, created_at, updated_at
            "#,
        )
        .bind(id)
        .bind(condition)
        .fetch_one(&mut *transaction)
        .await?;

        insert_history(
            &mut transaction,
            id,
            actor,
            "asset.condition_changed",
            reason.trim(),
            Some(serde_json::to_value(previous)?),
            serde_json::to_value(&updated)?,
        )
        .await?;

        sai_sync::append_event(
            &mut transaction,
            sai_sync::NewDomainEvent {
                aggregate_type: "asset".into(),
                aggregate_id: id,
                event_type: "asset.condition_changed".into(),
                schema_version: 1,
                actor_kind: actor_kind_name(actor.kind).into(),
                actor_id: actor.id,
                causation_id: Some(mutation_id),
                correlation_id: Some(mutation_id),
                payload: serde_json::to_value(&updated)?,
            },
        )
        .await?;

        store_mutation_receipt(
            &mut transaction,
            staff_id,
            "condition",
            mutation_id,
            id,
            &request_hash,
            &updated,
        )
        .await?;
        transaction.commit().await?;
        Ok(updated)
    }

    pub async fn change_location(
        &self,
        id: Uuid,
        location: &str,
        reason: &str,
        actor: AuditActor,
        expected_updated_at: DateTime<Utc>,
        mutation_id: Uuid,
    ) -> Result<Asset, InventoryError> {
        validate_required("location", location, 120)?;
        validate_required("reason", reason, 500)?;
        let mut transaction = self.pool.begin().await?;
        let staff_id = actor.id.ok_or_else(|| {
            InventoryError::Validation("staff actor required for idempotent asset mutation".into())
        })?;
        let (request_hash, replay) = prepare_mutation(
            &mut transaction,
            staff_id,
            "location",
            mutation_id,
            id,
            serde_json::json!({ "value": location.trim(), "reason": reason.trim(), "expected_updated_at": expected_updated_at }),
        ).await?;
        if let Some(asset) = replay {
            transaction.commit().await?;
            return Ok(asset);
        }
        let previous = sqlx::query_as::<_, Asset>(
            r#"
            SELECT id, asset_code, name, category, manufacturer, model,
                   department, location, condition, lifecycle, created_at, updated_at
            FROM inventory_assets
            WHERE id = $1
            FOR UPDATE
            "#,
        )
        .bind(id)
        .fetch_optional(&mut *transaction)
        .await?
        .ok_or(InventoryError::NotFound(id))?;

        if previous.updated_at != expected_updated_at {
            return Err(InventoryError::Conflict);
        }
        if previous.location == location.trim() {
            store_mutation_receipt(
                &mut transaction,
                staff_id,
                "location",
                mutation_id,
                id,
                &request_hash,
                &previous,
            )
            .await?;
            transaction.commit().await?;
            return Ok(previous);
        }

        let updated = sqlx::query_as::<_, Asset>(
            r#"
            UPDATE inventory_assets
            SET location = $2, updated_at = NOW()
            WHERE id = $1
            RETURNING id, asset_code, name, category, manufacturer, model,
                      department, location, condition, lifecycle, created_at, updated_at
            "#,
        )
        .bind(id)
        .bind(location.trim())
        .fetch_one(&mut *transaction)
        .await?;

        insert_history(
            &mut transaction,
            id,
            actor,
            "asset.location_changed",
            reason.trim(),
            Some(serde_json::to_value(previous)?),
            serde_json::to_value(&updated)?,
        )
        .await?;

        sai_sync::append_event(
            &mut transaction,
            sai_sync::NewDomainEvent {
                aggregate_type: "asset".into(),
                aggregate_id: id,
                event_type: "asset.location_changed".into(),
                schema_version: 1,
                actor_kind: actor_kind_name(actor.kind).into(),
                actor_id: actor.id,
                causation_id: Some(mutation_id),
                correlation_id: Some(mutation_id),
                payload: serde_json::to_value(&updated)?,
            },
        )
        .await?;

        store_mutation_receipt(
            &mut transaction,
            staff_id,
            "location",
            mutation_id,
            id,
            &request_hash,
            &updated,
        )
        .await?;
        transaction.commit().await?;
        Ok(updated)
    }

    pub async fn change_lifecycle(
        &self,
        id: Uuid,
        lifecycle: AssetLifecycle,
        reason: &str,
        actor: AuditActor,
        expected_updated_at: DateTime<Utc>,
        mutation_id: Uuid,
    ) -> Result<Asset, InventoryError> {
        validate_reason(reason)?;
        let mut transaction = self.pool.begin().await?;
        let staff_id = actor.id.ok_or_else(|| {
            InventoryError::Validation("staff actor required for idempotent asset mutation".into())
        })?;
        let (request_hash, replay) = prepare_mutation(
            &mut transaction,
            staff_id,
            "lifecycle",
            mutation_id,
            id,
            serde_json::json!({ "value": lifecycle, "reason": reason.trim(), "expected_updated_at": expected_updated_at }),
        ).await?;
        if let Some(asset) = replay {
            transaction.commit().await?;
            return Ok(asset);
        }
        let previous = sqlx::query_as::<_, Asset>(
            r#"
            SELECT id, asset_code, name, category, manufacturer, model,
                   department, location, condition, lifecycle, created_at, updated_at
            FROM inventory_assets
            WHERE id = $1
            FOR UPDATE
            "#,
        )
        .bind(id)
        .fetch_optional(&mut *transaction)
        .await?
        .ok_or(InventoryError::NotFound(id))?;

        if previous.updated_at != expected_updated_at {
            return Err(InventoryError::Conflict);
        }
        if previous.lifecycle == lifecycle {
            store_mutation_receipt(
                &mut transaction,
                staff_id,
                "lifecycle",
                mutation_id,
                id,
                &request_hash,
                &previous,
            )
            .await?;
            transaction.commit().await?;
            return Ok(previous);
        }
        if !previous.lifecycle.can_transition_to(lifecycle) {
            return Err(InventoryError::InvalidLifecycleTransition {
                from: previous.lifecycle,
                to: lifecycle,
            });
        }

        let updated = sqlx::query_as::<_, Asset>(
            r#"
            UPDATE inventory_assets
            SET lifecycle = $2, updated_at = NOW()
            WHERE id = $1
            RETURNING id, asset_code, name, category, manufacturer, model,
                      department, location, condition, lifecycle, created_at, updated_at
            "#,
        )
        .bind(id)
        .bind(lifecycle)
        .fetch_one(&mut *transaction)
        .await?;

        insert_history(
            &mut transaction,
            id,
            actor,
            "asset.lifecycle_changed",
            reason.trim(),
            Some(serde_json::to_value(previous)?),
            serde_json::to_value(&updated)?,
        )
        .await?;

        sai_sync::append_event(
            &mut transaction,
            sai_sync::NewDomainEvent {
                aggregate_type: "asset".into(),
                aggregate_id: id,
                event_type: "asset.lifecycle_changed".into(),
                schema_version: 1,
                actor_kind: actor_kind_name(actor.kind).into(),
                actor_id: actor.id,
                causation_id: Some(mutation_id),
                correlation_id: Some(mutation_id),
                payload: serde_json::to_value(&updated)?,
            },
        )
        .await?;

        store_mutation_receipt(
            &mut transaction,
            staff_id,
            "lifecycle",
            mutation_id,
            id,
            &request_hash,
            &updated,
        )
        .await?;
        transaction.commit().await?;
        Ok(updated)
    }

    pub async fn issue_qr_token(
        &self,
        asset_id: Uuid,
        actor_staff_id: Uuid,
        reason: &str,
    ) -> Result<IssuedQrLabel, InventoryError> {
        validate_required("QR issuance reason", reason, 500)?;
        let mut random = [0_u8; 32];
        OsRng.fill_bytes(&mut random);
        let token = URL_SAFE_NO_PAD.encode(random);
        let token_hash = Sha256::digest(token.as_bytes()).to_vec();

        let mut transaction = self.pool.begin().await?;
        let asset = sqlx::query_as::<_, Asset>(
            r#"
            SELECT id, asset_code, name, category, manufacturer, model,
                   department, location, condition, lifecycle, created_at, updated_at
            FROM inventory_assets
            WHERE id = $1
            FOR UPDATE
            "#,
        )
        .bind(asset_id)
        .fetch_optional(&mut *transaction)
        .await?
        .ok_or(InventoryError::NotFound(asset_id))?;

        let previous_token: Option<Uuid> = sqlx::query_scalar(
            r#"
            UPDATE inventory_asset_qr_tokens
            SET revoked_at = NOW(), revoked_by = $2, revocation_reason = $3
            WHERE asset_id = $1 AND revoked_at IS NULL
            RETURNING id
            "#,
        )
        .bind(asset_id)
        .bind(actor_staff_id)
        .bind(reason.trim())
        .fetch_optional(&mut *transaction)
        .await?;

        if let Some(previous_id) = previous_token {
            insert_qr_event(
                &mut transaction,
                previous_id,
                asset_id,
                actor_staff_id,
                "qr.revoked",
                reason.trim(),
            )
            .await?;
        }

        let qr_token = sqlx::query_as::<_, AssetQrToken>(
            r#"
            INSERT INTO inventory_asset_qr_tokens (id, asset_id, token_hash, created_by)
            VALUES ($1, $2, $3, $4)
            RETURNING id, asset_id, created_by, created_at, revoked_at
            "#,
        )
        .bind(Uuid::new_v4())
        .bind(asset_id)
        .bind(token_hash)
        .bind(actor_staff_id)
        .fetch_one(&mut *transaction)
        .await?;

        insert_qr_event(
            &mut transaction,
            qr_token.id,
            asset_id,
            actor_staff_id,
            "qr.created",
            reason.trim(),
        )
        .await?;

        sai_sync::append_event(
            &mut transaction,
            sai_sync::NewDomainEvent {
                aggregate_type: "asset".into(),
                aggregate_id: asset_id,
                event_type: "asset.qr_issued".into(),
                schema_version: 1,
                actor_kind: "staff".into(),
                actor_id: Some(actor_staff_id),
                causation_id: Some(qr_token.id),
                correlation_id: Some(asset_id),
                payload: serde_json::json!({
                    "asset_id": asset_id,
                    "qr_token_id": qr_token.id,
                    "previous_token_id": previous_token,
                    "action": "issued",
                }),
            },
        )
        .await?;

        transaction.commit().await?;
        Ok(IssuedQrLabel {
            token,
            qr_token,
            asset,
        })
    }

    pub async fn resolve_qr_token(&self, token: &str) -> Result<Asset, InventoryError> {
        if !(32..=128).contains(&token.len()) {
            return Err(InventoryError::InvalidQrToken);
        }
        let token_hash = Sha256::digest(token.as_bytes()).to_vec();
        sqlx::query_as::<_, Asset>(
            r#"
            SELECT asset.id, asset.asset_code, asset.name, asset.category,
                   asset.manufacturer, asset.model, asset.department, asset.location,
                   asset.condition, asset.lifecycle, asset.created_at, asset.updated_at
            FROM inventory_asset_qr_tokens qr
            JOIN inventory_assets asset ON asset.id = qr.asset_id
            WHERE qr.token_hash = $1 AND qr.revoked_at IS NULL
            "#,
        )
        .bind(token_hash)
        .fetch_optional(&self.pool)
        .await?
        .ok_or(InventoryError::InvalidQrToken)
    }

    pub async fn active_qr_token(
        &self,
        asset_id: Uuid,
    ) -> Result<Option<AssetQrToken>, InventoryError> {
        Ok(sqlx::query_as::<_, AssetQrToken>(
            r#"
            SELECT id, asset_id, created_by, created_at, revoked_at
            FROM inventory_asset_qr_tokens
            WHERE asset_id = $1 AND revoked_at IS NULL
            "#,
        )
        .bind(asset_id)
        .fetch_optional(&self.pool)
        .await?)
    }

    pub async fn revoke_qr_token(
        &self,
        asset_id: Uuid,
        actor_staff_id: Uuid,
        reason: &str,
    ) -> Result<(), InventoryError> {
        validate_required("QR revocation reason", reason, 500)?;
        let mut transaction = self.pool.begin().await?;
        let asset_exists: Option<Uuid> =
            sqlx::query_scalar("SELECT id FROM inventory_assets WHERE id = $1 FOR UPDATE")
                .bind(asset_id)
                .fetch_optional(&mut *transaction)
                .await?;
        if asset_exists.is_none() {
            return Err(InventoryError::NotFound(asset_id));
        }
        let token_id: Uuid = sqlx::query_scalar(
            r#"
            UPDATE inventory_asset_qr_tokens
            SET revoked_at = NOW(), revoked_by = $2, revocation_reason = $3
            WHERE asset_id = $1 AND revoked_at IS NULL
            RETURNING id
            "#,
        )
        .bind(asset_id)
        .bind(actor_staff_id)
        .bind(reason.trim())
        .fetch_optional(&mut *transaction)
        .await?
        .ok_or(InventoryError::QrTokenNotFound)?;

        insert_qr_event(
            &mut transaction,
            token_id,
            asset_id,
            actor_staff_id,
            "qr.revoked",
            reason.trim(),
        )
        .await?;

        sai_sync::append_event(
            &mut transaction,
            sai_sync::NewDomainEvent {
                aggregate_type: "asset".into(),
                aggregate_id: asset_id,
                event_type: "asset.qr_revoked".into(),
                schema_version: 1,
                actor_kind: "staff".into(),
                actor_id: Some(actor_staff_id),
                causation_id: Some(token_id),
                correlation_id: Some(asset_id),
                payload: serde_json::json!({ "asset_id": asset_id, "qr_token_id": token_id, "action": "revoked" }),
            },
        ).await?;

        transaction.commit().await?;
        Ok(())
    }

    pub async fn qr_history(&self, asset_id: Uuid) -> Result<Vec<AssetQrEvent>, InventoryError> {
        self.get_asset(asset_id).await?;
        Ok(sqlx::query_as::<_, AssetQrEvent>(
            r#"
            SELECT id, qr_token_id, asset_id, actor_staff_id, action, reason, recorded_at
            FROM inventory_asset_qr_events
            WHERE asset_id = $1
            ORDER BY recorded_at DESC, id DESC
            "#,
        )
        .bind(asset_id)
        .fetch_all(&self.pool)
        .await?)
    }

    pub async fn record_maintenance(
        &self,
        asset_id: Uuid,
        input: CreateMaintenanceRecord,
        recorded_by_staff_id: Uuid,
    ) -> Result<AssetMaintenanceRecord, InventoryError> {
        input.validate()?;
        let mut transaction = self.pool.begin().await?;
        let asset = sqlx::query_as::<_, Asset>(
            r#"SELECT id, asset_code, name, category, manufacturer, model,
                      department, location, condition, lifecycle, created_at, updated_at
               FROM inventory_assets WHERE id = $1 FOR UPDATE"#,
        )
        .bind(asset_id)
        .fetch_optional(&mut *transaction)
        .await?
        .ok_or(InventoryError::NotFound(asset_id))?;

        let record = sqlx::query_as::<_, AssetMaintenanceRecord>(
            r#"INSERT INTO asset_maintenance_records (
                   id, asset_id, maintenance_type, description, performed_by,
                   vendor, cost_minor_units, currency, occurred_at, recorded_by_staff_id
               )
               VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10)
               RETURNING id, asset_id, maintenance_type, description, performed_by,
                         vendor, cost_minor_units, currency, occurred_at,
                         recorded_by_staff_id, recorded_at"#,
        )
        .bind(Uuid::new_v4())
        .bind(asset_id)
        .bind(input.maintenance_type)
        .bind(input.description.trim())
        .bind(input.performed_by.as_deref().map(str::trim))
        .bind(input.vendor.as_deref().map(str::trim))
        .bind(input.cost_minor_units)
        .bind(input.currency)
        .bind(input.occurred_at)
        .bind(recorded_by_staff_id)
        .fetch_one(&mut *transaction)
        .await?;

        sai_sync::append_event(
            &mut transaction,
            sai_sync::NewDomainEvent {
                aggregate_type: "asset".into(),
                aggregate_id: asset_id,
                event_type: "asset.maintenance_recorded".into(),
                schema_version: 1,
                actor_kind: "staff".into(),
                actor_id: Some(recorded_by_staff_id),
                causation_id: Some(record.id),
                correlation_id: Some(asset_id),
                payload: serde_json::json!({ "asset": asset, "maintenance": record }),
            },
        )
        .await?;

        transaction.commit().await?;
        Ok(record)
    }

    pub async fn maintenance_history(
        &self,
        asset_id: Uuid,
    ) -> Result<Vec<AssetMaintenanceRecord>, InventoryError> {
        self.get_asset(asset_id).await?;
        Ok(sqlx::query_as::<_, AssetMaintenanceRecord>(
            r#"SELECT id, asset_id, maintenance_type, description, performed_by,
                      vendor, cost_minor_units, currency, occurred_at,
                      recorded_by_staff_id, recorded_at
               FROM asset_maintenance_records
               WHERE asset_id = $1
               ORDER BY occurred_at DESC, id DESC"#,
        )
        .bind(asset_id)
        .fetch_all(&self.pool)
        .await?)
    }

    pub async fn history(&self, id: Uuid) -> Result<Vec<AssetHistoryEntry>, InventoryError> {
        // Confirm the asset exists so an empty history is not confused with an unknown ID.
        self.get_asset(id).await?;
        Ok(sqlx::query_as::<_, AssetHistoryEntry>(
            r#"
            SELECT id, asset_id, actor_kind, actor_id, action, reason,
                   previous_state, new_state, recorded_at
            FROM inventory_asset_history
            WHERE asset_id = $1
            ORDER BY recorded_at DESC, id DESC
            "#,
        )
        .bind(id)
        .fetch_all(&self.pool)
        .await?)
    }
}

fn actor_kind_name(kind: ActorKind) -> &'static str {
    match kind {
        ActorKind::System => "system",
        ActorKind::Staff => "staff",
        ActorKind::Agent => "agent",
    }
}

async fn insert_history(
    transaction: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    asset_id: Uuid,
    actor: AuditActor,
    action: &str,
    reason: &str,
    previous_state: Option<serde_json::Value>,
    new_state: serde_json::Value,
) -> Result<(), InventoryError> {
    sqlx::query(
        r#"
        INSERT INTO inventory_asset_history (
            id, asset_id, actor_kind, actor_id, action, reason, previous_state, new_state
        )
        VALUES ($1, $2, $3, $4, $5, $6, $7, $8)
        "#,
    )
    .bind(Uuid::new_v4())
    .bind(asset_id)
    .bind(actor.kind.as_str())
    .bind(actor.id)
    .bind(action)
    .bind(reason)
    .bind(previous_state)
    .bind(new_state)
    .execute(&mut **transaction)
    .await?;
    Ok(())
}

async fn insert_qr_event(
    transaction: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    qr_token_id: Uuid,
    asset_id: Uuid,
    actor_staff_id: Uuid,
    action: &str,
    reason: &str,
) -> Result<(), InventoryError> {
    sqlx::query(
        r#"
        INSERT INTO inventory_asset_qr_events (
            id, qr_token_id, asset_id, actor_staff_id, action, reason, recorded_at
        )
        VALUES ($1, $2, $3, $4, $5, $6, clock_timestamp())
        "#,
    )
    .bind(Uuid::new_v4())
    .bind(qr_token_id)
    .bind(asset_id)
    .bind(actor_staff_id)
    .bind(action)
    .bind(reason)
    .execute(&mut **transaction)
    .await?;
    Ok(())
}

async fn prepare_mutation(
    transaction: &mut Transaction<'_, Postgres>,
    staff_id: Uuid,
    operation: &str,
    mutation_id: Uuid,
    asset_id: Uuid,
    request: serde_json::Value,
) -> Result<(Vec<u8>, Option<Asset>), InventoryError> {
    if mutation_id.is_nil() {
        return Err(InventoryError::Validation(
            "mutation_id must be a non-nil UUID".into(),
        ));
    }
    let canonical = serde_json::to_vec(&(operation, asset_id, request))?;
    let request_hash = Sha256::digest(canonical).to_vec();
    let lock_material = Sha256::digest(format!("{staff_id}:{operation}:{mutation_id}").as_bytes());
    let lock_key = i64::from_be_bytes(lock_material[..8].try_into().expect("SHA-256 prefix"));
    sqlx::query("SELECT pg_advisory_xact_lock($1)")
        .bind(lock_key)
        .fetch_one(&mut **transaction)
        .await?;

    let existing = sqlx::query_as::<_, (Vec<u8>, serde_json::Value)>(
        "SELECT request_hash, response FROM asset_mutation_receipts WHERE staff_id = $1 AND operation = $2 AND mutation_id = $3"
    )
    .bind(staff_id)
    .bind(operation)
    .bind(mutation_id)
    .fetch_optional(&mut **transaction)
    .await?;

    if let Some((stored_hash, response)) = existing {
        if stored_hash != request_hash {
            return Err(InventoryError::IdempotencyConflict);
        }
        return Ok((request_hash, Some(serde_json::from_value(response)?)));
    }
    Ok((request_hash, None))
}

async fn store_mutation_receipt(
    transaction: &mut Transaction<'_, Postgres>,
    staff_id: Uuid,
    operation: &str,
    mutation_id: Uuid,
    asset_id: Uuid,
    request_hash: &[u8],
    response: &Asset,
) -> Result<(), InventoryError> {
    sqlx::query(
        "INSERT INTO asset_mutation_receipts (staff_id, operation, mutation_id, asset_id, request_hash, response) VALUES ($1, $2, $3, $4, $5, $6)"
    )
    .bind(staff_id)
    .bind(operation)
    .bind(mutation_id)
    .bind(asset_id)
    .bind(request_hash)
    .bind(serde_json::to_value(response)?)
    .execute(&mut **transaction)
    .await?;
    Ok(())
}

fn map_database_error(error: sqlx::Error, asset_code: &str) -> InventoryError {
    if let sqlx::Error::Database(database_error) = &error {
        if database_error.code().as_deref() == Some("23505") {
            return InventoryError::DuplicateAssetCode(asset_code.to_owned());
        }
    }
    InventoryError::Database(error)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn valid_input() -> CreateAsset {
        CreateAsset {
            asset_code: "FUPRE-LAB-001".into(),
            name: "Laboratory Laptop 001".into(),
            category: "Laptop".into(),
            manufacturer: Some("Example Manufacturer".into()),
            model: Some("Example Model".into()),
            department: "Computer Science".into(),
            location: "ICT Laboratory".into(),
            condition: AssetCondition::Good,
            reason: "Initial asset registration".into(),
        }
    }

    fn valid_maintenance_input() -> CreateMaintenanceRecord {
        CreateMaintenanceRecord {
            maintenance_type: "repair".into(),
            description: "Replaced damaged laptop keyboard".into(),
            performed_by: Some("ICT technician".into()),
            vendor: None,
            cost_minor_units: Some(125000),
            currency: "NGN".into(),
            occurred_at: Utc::now(),
        }
    }

    #[test]
    fn accepts_a_valid_maintenance_record() {
        assert!(valid_maintenance_input().validate().is_ok());
    }

    #[test]
    fn rejects_invalid_maintenance_type_and_cost() {
        let mut input = valid_maintenance_input();
        input.maintenance_type = "unknown".into();
        assert!(input.validate().is_err());

        let mut input = valid_maintenance_input();
        input.cost_minor_units = Some(-1);
        assert!(input.validate().is_err());
    }

    #[test]
    fn rejects_invalid_maintenance_currency_and_description() {
        let mut input = valid_maintenance_input();
        input.currency = "naira".into();
        assert!(input.validate().is_err());

        let mut input = valid_maintenance_input();
        input.description = " ".into();
        assert!(input.validate().is_err());
    }

    #[test]
    fn accepts_a_valid_asset_record() {
        assert!(valid_input().validate().is_ok());
    }

    #[test]
    fn rejects_blank_required_fields() {
        let mut input = valid_input();
        input.asset_code = "   ".into();
        assert!(matches!(
            input.validate(),
            Err(InventoryError::Validation(_))
        ));
    }

    #[test]
    fn rejects_overlong_fields() {
        let mut input = valid_input();
        input.name = "x".repeat(161);
        assert!(matches!(
            input.validate(),
            Err(InventoryError::Validation(_))
        ));
    }

    #[test]
    fn rejects_control_characters() {
        let mut input = valid_input();
        input.location = "Lab\nRoom".into();
        assert!(matches!(
            input.validate(),
            Err(InventoryError::Validation(_))
        ));
    }

    #[test]
    fn rejects_missing_or_overlong_audit_reasons() {
        assert!(validate_reason("   ").is_err());
        assert!(validate_reason(&"x".repeat(501)).is_err());
        assert!(validate_reason("Initial registration").is_ok());
    }

    #[test]
    fn lifecycle_transitions_follow_the_domain_state_machine() {
        assert!(AssetLifecycle::Active.can_transition_to(AssetLifecycle::InRepair));
        assert!(AssetLifecycle::Active.can_transition_to(AssetLifecycle::Retired));
        assert!(AssetLifecycle::InRepair.can_transition_to(AssetLifecycle::Active));
        assert!(AssetLifecycle::InRepair.can_transition_to(AssetLifecycle::Retired));
        assert!(!AssetLifecycle::Retired.can_transition_to(AssetLifecycle::Active));
        assert!(!AssetLifecycle::Retired.can_transition_to(AssetLifecycle::InRepair));
    }

    #[test]
    fn serializes_domain_enums_as_stable_snake_case() {
        assert_eq!(
            serde_json::to_string(&AssetCondition::Damaged).unwrap(),
            "\"damaged\""
        );
        assert_eq!(
            serde_json::to_string(&AssetLifecycle::InRepair).unwrap(),
            "\"in_repair\""
        );
    }
}
