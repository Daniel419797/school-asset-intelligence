//! Local staff identity, password verification, sessions, and role policy.

use std::time::Duration;

use argon2::{
    Argon2,
    password_hash::{PasswordHash, PasswordHasher, PasswordVerifier, SaltString},
};
use base64::{Engine as _, engine::general_purpose::URL_SAFE_NO_PAD};
use chrono::{DateTime, Duration as ChronoDuration, Utc};
use rand::{RngCore, rngs::OsRng};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use sqlx::{FromRow, PgPool, postgres::PgPoolOptions};
use uuid::Uuid;

const SESSION_TTL_HOURS: i64 = 12;
const MAX_FAILED_LOGINS: i16 = 5;
const LOCKOUT_MINUTES: i64 = 15;

#[derive(Debug, thiserror::Error)]
pub enum IdentityError {
    #[error("invalid email address")]
    InvalidEmail,
    #[error("invalid display name")]
    InvalidDisplayName,
    #[error("audit reason must be non-empty and at most 500 bytes")]
    InvalidReason,
    #[error("an administrator cannot deactivate their own account")]
    SelfDeactivation,
    #[error("an administrator cannot change their own role")]
    SelfRoleChange,
    #[error("the last active administrator cannot be demoted or deactivated")]
    LastAdministrator,
    #[error("password does not meet the minimum requirements")]
    WeakPassword,
    #[error("staff account already exists")]
    DuplicateEmail,
    #[error("staff account was not found")]
    NotFound,
    #[error("invalid credentials or account temporarily unavailable")]
    InvalidCredentials,
    #[error("database operation failed: {0}")]
    Database(#[from] sqlx::Error),
    #[error("database migration failed: {0}")]
    Migration(#[from] sqlx::migrate::MigrateError),
    #[error("password hashing failed")]
    PasswordHash,
    #[error("audit serialization failed: {0}")]
    Serialization(#[from] serde_json::Error),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StaffRole {
    Administrator,
    InventoryManager,
    Technician,
    Viewer,
}

impl StaffRole {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Administrator => "administrator",
            Self::InventoryManager => "inventory_manager",
            Self::Technician => "technician",
            Self::Viewer => "viewer",
        }
    }

    pub fn can_read_inventory(self) -> bool {
        true
    }

    pub fn can_manage_inventory(self) -> bool {
        matches!(self, Self::Administrator | Self::InventoryManager)
    }

    pub fn can_update_condition(self) -> bool {
        matches!(
            self,
            Self::Administrator | Self::InventoryManager | Self::Technician
        )
    }

    pub fn can_manage_staff(self) -> bool {
        matches!(self, Self::Administrator)
    }
}

impl TryFrom<&str> for StaffRole {
    type Error = IdentityError;

    fn try_from(value: &str) -> Result<Self, Self::Error> {
        match value {
            "administrator" => Ok(Self::Administrator),
            "inventory_manager" => Ok(Self::InventoryManager),
            "technician" => Ok(Self::Technician),
            "viewer" => Ok(Self::Viewer),
            _ => Err(IdentityError::InvalidCredentials),
        }
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct StaffPrincipal {
    pub id: Uuid,
    pub email: String,
    pub display_name: String,
    pub role: StaffRole,
}

#[derive(Debug, Clone)]
pub struct IssuedSession {
    pub token: String,
    pub expires_at: DateTime<Utc>,
    pub principal: StaffPrincipal,
}

#[derive(Debug, Clone, FromRow)]
struct StaffCredential {
    id: Uuid,
    email: String,
    display_name: String,
    password_hash: String,
    role: String,
    active: bool,
    locked_until: Option<DateTime<Utc>>,
}

#[derive(Debug, Clone, FromRow)]
struct SessionPrincipalRow {
    id: Uuid,
    email: String,
    display_name: String,
    role: String,
}

#[derive(Debug, Clone, Serialize, FromRow)]
pub struct StaffUserSummary {
    pub id: Uuid,
    pub email: String,
    pub display_name: String,
    pub role: String,
    pub active: bool,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, FromRow)]
pub struct StaffAdminEvent {
    pub id: Uuid,
    pub actor_staff_id: Uuid,
    pub target_staff_id: Uuid,
    pub action: String,
    pub reason: String,
    pub previous_state: Option<serde_json::Value>,
    pub new_state: serde_json::Value,
    pub recorded_at: DateTime<Utc>,
}

#[derive(Clone)]
pub struct PgIdentityRepository {
    pool: PgPool,
}

impl PgIdentityRepository {
    pub async fn connect(database_url: &str) -> Result<Self, IdentityError> {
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

    /// Creates the first administrator only while the staff table is empty.
    /// The advisory transaction lock prevents concurrent bootstrap races.
    pub async fn bootstrap_first_administrator(
        &self,
        email: &str,
        display_name: &str,
        password: &str,
    ) -> Result<bool, IdentityError> {
        let email = normalize_email(email)?;
        validate_display_name(display_name)?;
        validate_password(password)?;
        let password_hash = hash_password(password.to_owned()).await?;

        let mut transaction = self.pool.begin().await?;
        sqlx::query("SELECT pg_advisory_xact_lock(781234901)")
            .execute(&mut *transaction)
            .await?;
        let count: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM staff_users")
            .fetch_one(&mut *transaction)
            .await?;
        if count > 0 {
            transaction.rollback().await?;
            return Ok(false);
        }

        sqlx::query(
            r#"
            INSERT INTO staff_users (id, email, display_name, password_hash, role)
            VALUES ($1, $2, $3, $4, 'administrator')
            "#,
        )
        .bind(Uuid::new_v4())
        .bind(&email)
        .bind(display_name.trim())
        .bind(password_hash)
        .execute(&mut *transaction)
        .await
        .map_err(map_duplicate_email)?;

        let staff_id = sqlx::query_scalar::<_, Uuid>("SELECT id FROM staff_users WHERE email = $1")
            .bind(&email)
            .fetch_one(&mut *transaction)
            .await?;
        sai_sync::append_event(
            &mut transaction,
            sai_sync::NewDomainEvent {
                aggregate_type: "staff_user".into(),
                aggregate_id: staff_id,
                event_type: "identity.staff_bootstrapped".into(),
                schema_version: 1,
                actor_kind: "system".into(),
                actor_id: None,
                causation_id: None,
                correlation_id: Some(staff_id),
                payload: serde_json::json!({
                    "id": staff_id,
                    "email": email,
                    "display_name": display_name.trim(),
                    "role": "administrator",
                    "active": true,
                }),
            },
        )
        .await?;
        transaction.commit().await?;
        Ok(true)
    }

    pub async fn list_staff_users(&self) -> Result<Vec<StaffUserSummary>, IdentityError> {
        Ok(sqlx::query_as::<_, StaffUserSummary>(
            r#"
            SELECT id, email, display_name, role, active, created_at, updated_at
            FROM staff_users
            ORDER BY LOWER(email) ASC
            "#,
        )
        .fetch_all(&self.pool)
        .await?)
    }

    pub async fn create_staff_user(
        &self,
        email: &str,
        display_name: &str,
        password: &str,
        role: StaffRole,
        actor_staff_id: Uuid,
        reason: &str,
    ) -> Result<StaffUserSummary, IdentityError> {
        let email = normalize_email(email)?;
        validate_display_name(display_name)?;
        validate_password(password)?;
        validate_reason(reason)?;
        let password_hash = hash_password(password.to_owned()).await?;
        let id = Uuid::new_v4();
        let mut transaction = self.pool.begin().await?;

        let created = sqlx::query_as::<_, StaffUserSummary>(
            r#"
            INSERT INTO staff_users (id, email, display_name, password_hash, role)
            VALUES ($1, $2, $3, $4, $5)
            RETURNING id, email, display_name, role, active, created_at, updated_at
            "#,
        )
        .bind(id)
        .bind(email)
        .bind(display_name.trim())
        .bind(password_hash)
        .bind(role.as_str())
        .fetch_one(&mut *transaction)
        .await
        .map_err(map_duplicate_email)?;

        insert_staff_admin_event(
            &mut transaction,
            actor_staff_id,
            id,
            "staff.created",
            reason.trim(),
            None,
            serde_json::to_value(&created)?,
        )
        .await?;

        sai_sync::append_event(
            &mut transaction,
            sai_sync::NewDomainEvent {
                aggregate_type: "staff_user".into(),
                aggregate_id: created.id,
                event_type: "identity.staff_created".into(),
                schema_version: 1,
                actor_kind: "staff".into(),
                actor_id: Some(actor_staff_id),
                causation_id: None,
                correlation_id: Some(created.id),
                payload: serde_json::to_value(&created)?,
            },
        )
        .await?;

        transaction.commit().await?;
        Ok(created)
    }

    pub async fn update_staff_role(
        &self,
        target_staff_id: Uuid,
        role: StaffRole,
        actor_staff_id: Uuid,
        reason: &str,
    ) -> Result<StaffUserSummary, IdentityError> {
        validate_reason(reason)?;
        let mut transaction = self.pool.begin().await?;
        sqlx::query("SELECT pg_advisory_xact_lock(781234902)")
            .execute(&mut *transaction)
            .await?;
        let previous = sqlx::query_as::<_, StaffUserSummary>(
            r#"
            SELECT id, email, display_name, role, active, created_at, updated_at
            FROM staff_users
            WHERE id = $1
            FOR UPDATE
            "#,
        )
        .bind(target_staff_id)
        .fetch_optional(&mut *transaction)
        .await?
        .ok_or(IdentityError::NotFound)?;

        if target_staff_id == actor_staff_id && previous.role != role.as_str() {
            return Err(IdentityError::SelfRoleChange);
        }
        if previous.active
            && previous.role == StaffRole::Administrator.as_str()
            && role != StaffRole::Administrator
        {
            let active_administrators: i64 = sqlx::query_scalar(
                "SELECT COUNT(*) FROM staff_users WHERE active = TRUE AND role = 'administrator'",
            )
            .fetch_one(&mut *transaction)
            .await?;
            if active_administrators <= 1 {
                return Err(IdentityError::LastAdministrator);
            }
        }
        if previous.role == role.as_str() {
            transaction.commit().await?;
            return Ok(previous);
        }

        let updated = sqlx::query_as::<_, StaffUserSummary>(
            r#"
            UPDATE staff_users
            SET role = $2, updated_at = NOW()
            WHERE id = $1
            RETURNING id, email, display_name, role, active, created_at, updated_at
            "#,
        )
        .bind(target_staff_id)
        .bind(role.as_str())
        .fetch_one(&mut *transaction)
        .await?;

        insert_staff_admin_event(
            &mut transaction,
            actor_staff_id,
            target_staff_id,
            "staff.role_changed",
            reason.trim(),
            Some(serde_json::to_value(&previous)?),
            serde_json::to_value(&updated)?,
        )
        .await?;

        sai_sync::append_event(
            &mut transaction,
            sai_sync::NewDomainEvent {
                aggregate_type: "staff_user".into(),
                aggregate_id: target_staff_id,
                event_type: "identity.staff_role_changed".into(),
                schema_version: 1,
                actor_kind: "staff".into(),
                actor_id: Some(actor_staff_id),
                causation_id: None,
                correlation_id: Some(target_staff_id),
                payload: serde_json::json!({ "previous": previous, "current": updated }),
            },
        )
        .await?;

        transaction.commit().await?;
        Ok(updated)
    }

    pub async fn deactivate_staff_user(
        &self,
        target_staff_id: Uuid,
        actor_staff_id: Uuid,
        reason: &str,
    ) -> Result<StaffUserSummary, IdentityError> {
        if target_staff_id == actor_staff_id {
            return Err(IdentityError::SelfDeactivation);
        }
        validate_reason(reason)?;
        let mut transaction = self.pool.begin().await?;
        sqlx::query("SELECT pg_advisory_xact_lock(781234902)")
            .execute(&mut *transaction)
            .await?;
        let previous = sqlx::query_as::<_, StaffUserSummary>(
            r#"
            SELECT id, email, display_name, role, active, created_at, updated_at
            FROM staff_users
            WHERE id = $1
            FOR UPDATE
            "#,
        )
        .bind(target_staff_id)
        .fetch_optional(&mut *transaction)
        .await?
        .ok_or(IdentityError::NotFound)?;

        if previous.active && previous.role == StaffRole::Administrator.as_str() {
            let active_administrators: i64 = sqlx::query_scalar(
                "SELECT COUNT(*) FROM staff_users WHERE active = TRUE AND role = 'administrator'",
            )
            .fetch_one(&mut *transaction)
            .await?;
            if active_administrators <= 1 {
                return Err(IdentityError::LastAdministrator);
            }
        }
        if !previous.active {
            transaction.commit().await?;
            return Ok(previous);
        }

        let updated = sqlx::query_as::<_, StaffUserSummary>(
            r#"
            UPDATE staff_users
            SET active = FALSE, updated_at = NOW()
            WHERE id = $1
            RETURNING id, email, display_name, role, active, created_at, updated_at
            "#,
        )
        .bind(target_staff_id)
        .fetch_one(&mut *transaction)
        .await?;

        insert_staff_admin_event(
            &mut transaction,
            actor_staff_id,
            target_staff_id,
            "staff.deactivated",
            reason.trim(),
            Some(serde_json::to_value(&previous)?),
            serde_json::to_value(&updated)?,
        )
        .await?;

        sai_sync::append_event(
            &mut transaction,
            sai_sync::NewDomainEvent {
                aggregate_type: "staff_user".into(),
                aggregate_id: target_staff_id,
                event_type: "identity.staff_deactivated".into(),
                schema_version: 1,
                actor_kind: "staff".into(),
                actor_id: Some(actor_staff_id),
                causation_id: None,
                correlation_id: Some(target_staff_id),
                payload: serde_json::json!({ "previous": previous, "current": updated }),
            },
        )
        .await?;

        transaction.commit().await?;
        Ok(updated)
    }

    pub async fn staff_history(
        &self,
        target_staff_id: Uuid,
    ) -> Result<Vec<StaffAdminEvent>, IdentityError> {
        let exists: bool =
            sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM staff_users WHERE id = $1)")
                .bind(target_staff_id)
                .fetch_one(&self.pool)
                .await?;
        if !exists {
            return Err(IdentityError::NotFound);
        }

        Ok(sqlx::query_as::<_, StaffAdminEvent>(
            r#"
            SELECT id, actor_staff_id, target_staff_id, action, reason,
                   previous_state, new_state, recorded_at
            FROM staff_admin_events
            WHERE target_staff_id = $1
            ORDER BY recorded_at DESC, id DESC
            "#,
        )
        .bind(target_staff_id)
        .fetch_all(&self.pool)
        .await?)
    }

    pub async fn login(&self, email: &str, password: &str) -> Result<IssuedSession, IdentityError> {
        let email = normalize_email(email)?;
        let credential = sqlx::query_as::<_, StaffCredential>(
            r#"
            SELECT id, email, display_name, password_hash, role, active, locked_until
            FROM staff_users
            WHERE LOWER(email) = $1
            "#,
        )
        .bind(&email)
        .fetch_optional(&self.pool)
        .await?
        .ok_or(IdentityError::InvalidCredentials)?;

        if !credential.active
            || credential
                .locked_until
                .is_some_and(|locked_until| locked_until > Utc::now())
        {
            return Err(IdentityError::InvalidCredentials);
        }

        let password_hash = credential.password_hash.clone();
        let password = password.to_owned();
        let valid = tokio::task::spawn_blocking(move || verify_password(&password, &password_hash))
            .await
            .map_err(|_| IdentityError::PasswordHash)??;

        if !valid {
            sqlx::query(
                r#"
                UPDATE staff_users
                SET failed_login_count = LEAST(failed_login_count + 1, $2),
                    locked_until = CASE
                        WHEN failed_login_count + 1 >= $2
                        THEN NOW() + ($3 * INTERVAL '1 minute')
                        ELSE locked_until
                    END,
                    updated_at = NOW()
                WHERE id = $1
                "#,
            )
            .bind(credential.id)
            .bind(MAX_FAILED_LOGINS)
            .bind(LOCKOUT_MINUTES as f64)
            .execute(&self.pool)
            .await?;
            return Err(IdentityError::InvalidCredentials);
        }

        sqlx::query(
            r#"
            UPDATE staff_users
            SET failed_login_count = 0, locked_until = NULL, updated_at = NOW()
            WHERE id = $1
            "#,
        )
        .bind(credential.id)
        .execute(&self.pool)
        .await?;

        let mut random = [0_u8; 32];
        OsRng.fill_bytes(&mut random);
        let token = URL_SAFE_NO_PAD.encode(random);
        let token_hash = hash_session_token(&token);
        let expires_at = Utc::now() + ChronoDuration::hours(SESSION_TTL_HOURS);

        sqlx::query(
            r#"
            INSERT INTO staff_sessions (id, staff_user_id, token_hash, expires_at)
            VALUES ($1, $2, $3, $4)
            "#,
        )
        .bind(Uuid::new_v4())
        .bind(credential.id)
        .bind(token_hash.as_slice())
        .bind(expires_at)
        .execute(&self.pool)
        .await?;

        Ok(IssuedSession {
            token,
            expires_at,
            principal: StaffPrincipal {
                id: credential.id,
                email: credential.email,
                display_name: credential.display_name,
                role: StaffRole::try_from(credential.role.as_str())?,
            },
        })
    }

    /// Resolves a bearer token on every protected request. Revocation,
    /// account deactivation, and expiry therefore take effect immediately.
    pub async fn authenticate_session(&self, token: &str) -> Result<StaffPrincipal, IdentityError> {
        if token.len() < 32 || token.len() > 128 {
            return Err(IdentityError::InvalidCredentials);
        }
        let token_hash = hash_session_token(token);
        let row = sqlx::query_as::<_, SessionPrincipalRow>(
            r#"
            SELECT u.id, u.email, u.display_name, u.role
            FROM staff_sessions s
            JOIN staff_users u ON u.id = s.staff_user_id
            WHERE s.token_hash = $1
              AND s.revoked_at IS NULL
              AND s.expires_at > NOW()
              AND u.active = TRUE
            "#,
        )
        .bind(token_hash.as_slice())
        .fetch_optional(&self.pool)
        .await?
        .ok_or(IdentityError::InvalidCredentials)?;

        sqlx::query("UPDATE staff_sessions SET last_seen_at = NOW() WHERE token_hash = $1")
            .bind(token_hash.as_slice())
            .execute(&self.pool)
            .await?;

        Ok(StaffPrincipal {
            id: row.id,
            email: row.email,
            display_name: row.display_name,
            role: StaffRole::try_from(row.role.as_str())?,
        })
    }

    pub async fn revoke_session(&self, token: &str) -> Result<(), IdentityError> {
        let token_hash = hash_session_token(token);
        sqlx::query(
            "UPDATE staff_sessions SET revoked_at = NOW() WHERE token_hash = $1 AND revoked_at IS NULL",
        )
        .bind(token_hash.as_slice())
        .execute(&self.pool)
        .await?;
        Ok(())
    }
}

async fn insert_staff_admin_event(
    transaction: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    actor_staff_id: Uuid,
    target_staff_id: Uuid,
    action: &str,
    reason: &str,
    previous_state: Option<serde_json::Value>,
    new_state: serde_json::Value,
) -> Result<(), IdentityError> {
    sqlx::query(
        r#"
        INSERT INTO staff_admin_events (
            id, actor_staff_id, target_staff_id, action, reason,
            previous_state, new_state
        )
        VALUES ($1, $2, $3, $4, $5, $6, $7)
        "#,
    )
    .bind(Uuid::new_v4())
    .bind(actor_staff_id)
    .bind(target_staff_id)
    .bind(action)
    .bind(reason)
    .bind(previous_state)
    .bind(new_state)
    .execute(&mut **transaction)
    .await?;
    Ok(())
}

fn validate_reason(reason: &str) -> Result<(), IdentityError> {
    let reason = reason.trim();
    if reason.is_empty() || reason.len() > 500 || reason.chars().any(char::is_control) {
        return Err(IdentityError::InvalidReason);
    }
    Ok(())
}

pub fn normalize_email(email: &str) -> Result<String, IdentityError> {
    let email = email.trim().to_ascii_lowercase();
    let Some((local, domain)) = email.split_once('@') else {
        return Err(IdentityError::InvalidEmail);
    };
    if local.is_empty()
        || domain.is_empty()
        || domain.starts_with('.')
        || domain.ends_with('.')
        || !domain.contains('.')
        || email.len() > 254
        || email.chars().any(char::is_whitespace)
    {
        return Err(IdentityError::InvalidEmail);
    }
    Ok(email)
}

fn validate_display_name(name: &str) -> Result<(), IdentityError> {
    let name = name.trim();
    if name.is_empty() || name.len() > 120 || name.chars().any(char::is_control) {
        return Err(IdentityError::InvalidDisplayName);
    }
    Ok(())
}

fn validate_password(password: &str) -> Result<(), IdentityError> {
    if password.chars().count() < 12 || password.len() > 1024 {
        return Err(IdentityError::WeakPassword);
    }
    Ok(())
}

async fn hash_password(password: String) -> Result<String, IdentityError> {
    tokio::task::spawn_blocking(move || {
        let salt = SaltString::generate(&mut OsRng);
        Argon2::default()
            .hash_password(password.as_bytes(), &salt)
            .map(|hash| hash.to_string())
            .map_err(|_| IdentityError::PasswordHash)
    })
    .await
    .map_err(|_| IdentityError::PasswordHash)?
}

fn verify_password(password: &str, encoded_hash: &str) -> Result<bool, IdentityError> {
    let parsed = PasswordHash::new(encoded_hash).map_err(|_| IdentityError::PasswordHash)?;
    Ok(Argon2::default()
        .verify_password(password.as_bytes(), &parsed)
        .is_ok())
}

fn hash_session_token(token: &str) -> [u8; 32] {
    Sha256::digest(token.as_bytes()).into()
}

fn map_duplicate_email(error: sqlx::Error) -> IdentityError {
    if let sqlx::Error::Database(database_error) = &error {
        if database_error.code().as_deref() == Some("23505") {
            return IdentityError::DuplicateEmail;
        }
    }
    IdentityError::Database(error)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalizes_email_addresses() {
        assert_eq!(
            normalize_email("  STAFF@SCHOOL.EDU.NG ").unwrap(),
            "staff@school.edu.ng"
        );
    }

    #[test]
    fn rejects_malformed_email_addresses() {
        assert!(normalize_email("not-an-email").is_err());
        assert!(normalize_email("@school.edu.ng").is_err());
        assert!(normalize_email("staff@localhost").is_err());
    }

    #[test]
    fn enforces_password_minimum_length() {
        assert!(validate_password("short").is_err());
        assert!(validate_password("a sufficiently long passphrase").is_ok());
    }

    #[test]
    fn audit_reasons_are_required_and_bounded() {
        assert!(validate_reason(" ").is_err());
        assert!(validate_reason(&"x".repeat(501)).is_err());
        assert!(validate_reason("Staff onboarding").is_ok());
    }

    #[test]
    fn role_permissions_follow_least_privilege() {
        assert!(StaffRole::Administrator.can_manage_staff());
        assert!(StaffRole::InventoryManager.can_manage_inventory());
        assert!(!StaffRole::Technician.can_manage_inventory());
        assert!(StaffRole::Technician.can_update_condition());
        assert!(!StaffRole::Viewer.can_update_condition());
        assert!(!StaffRole::Viewer.can_manage_staff());
    }

    #[test]
    fn session_tokens_are_stored_as_one_way_hashes() {
        assert_ne!(
            hash_session_token("first-secret-session-token"),
            hash_session_token("second-secret-session-token")
        );
        assert_eq!(
            hash_session_token("stable-session-token"),
            hash_session_token("stable-session-token")
        );
    }
}
