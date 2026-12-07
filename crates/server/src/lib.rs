//! HTTP host for the School Asset Intelligence kernel.

pub mod config;

use std::{sync::Arc, time::Instant};

use axum::{
    Json, Router,
    extract::State,
    extract::{Path, Query},
    http::StatusCode,
    response::IntoResponse,
    routing::{get, patch, post},
};
use sai_audit::{
    AuditError, AuditFindingEvent, AuditFindingException, AuditFindingExceptionEvent,
    AuditFindingWorkflow, AuditRunDetail, AuditRunSummary, AuditSummary,
    CreateScheduledReportSchedule, DuplicateCandidateEvidence, DuplicateInvestigation,
    DuplicateInvestigationEvent, OperationalTrends, PgAuditRepository, ReportExportEvent,
    ScheduledReportAccessEvent, ScheduledReportRun, ScheduledReportRunSummary,
    ScheduledReportSchedule, StaffNotification,
};
use sai_contracts::{Capability, ModuleId, ModuleManifest};
use sai_discovery::{
    AgentAssetLink, AgentEnrollment, AgentEnrollmentInput, AgentLinkEvent, AgentPrincipal,
    AgentSummary, BatchResult, ClaimedScanJob, CreateScanBatchInput, DeviceObservation,
    DiscoveryError, LatestAgentObservation, LinkedAgentObservation, ObservationInput,
    PgDiscoveryRepository, ScanBatchSummary, ScanRun, ScanRunSummary,
};
use sai_identity::{
    IdentityError, IssuedSession, PgIdentityRepository, StaffAdminEvent, StaffPrincipal, StaffRole,
    StaffUserSummary,
};
use sai_inventory::{
    ActorKind, Asset, AssetCondition, AssetHistoryEntry, AssetLifecycle, AssetMaintenanceRecord,
    AssetPage, AssetQrEvent, AuditActor, CreateAsset, CreateMaintenanceRecord, InventoryError,
    IssuedQrLabel, PgInventoryRepository,
};
use sai_kernel::{
    ModuleOrchestrator,
    module::{KernelModule, ModuleError, ModuleHealth, ModuleState},
};
use sai_sync::{PgSyncRepository, StreamRecoveryResult, SyncStatus};
use serde::{Deserialize, Serialize};
use serde_json::json;
use std::{
    collections::BTreeMap,
    env,
    time::{SystemTime, UNIX_EPOCH},
};
use tokio::{
    net::TcpListener,
    sync::{Mutex, oneshot},
};
use tracing::{error, info, warn};
use uuid::Uuid;

use crate::config::ServerConfig;

struct SystemModule {
    manifest: ModuleManifest,
}

impl SystemModule {
    fn new() -> Self {
        Self {
            manifest: ModuleManifest {
                id: ModuleId("system".into()),
                name: "System Runtime".into(),
                version: env!("CARGO_PKG_VERSION").into(),
                core_api_version: sai_kernel::CORE_API_VERSION.into(),
                required_capabilities: vec![Capability::ReadConfiguration],
                dependencies: Vec::new(),
            },
        }
    }
}

struct InventoryModule {
    manifest: ModuleManifest,
    repository: PgInventoryRepository,
}

impl InventoryModule {
    fn new(repository: PgInventoryRepository) -> Self {
        Self {
            manifest: ModuleManifest {
                id: ModuleId("inventory".into()),
                name: "Inventory Persistence".into(),
                version: env!("CARGO_PKG_VERSION").into(),
                core_api_version: sai_kernel::CORE_API_VERSION.into(),
                required_capabilities: vec![
                    Capability::ReadConfiguration,
                    Capability::WriteInventory,
                ],
                dependencies: vec![ModuleId("system".into())],
            },
            repository,
        }
    }
}

#[async_trait::async_trait]
impl KernelModule for InventoryModule {
    fn manifest(&self) -> &ModuleManifest {
        &self.manifest
    }

    async fn initialize(&mut self) -> Result<(), ModuleError> {
        info!("inventory persistence initialized and migrations applied");
        Ok(())
    }

    async fn start(&mut self) -> Result<(), ModuleError> {
        let _ = &self.repository;
        info!("inventory persistence started");
        Ok(())
    }

    async fn health(&self) -> ModuleHealth {
        ModuleHealth::new(ModuleState::Ready)
    }

    async fn shutdown(&mut self) -> Result<(), ModuleError> {
        info!("inventory persistence stopped");
        Ok(())
    }
}

struct IdentityModule {
    manifest: ModuleManifest,
    repository: PgIdentityRepository,
}

impl IdentityModule {
    fn new(repository: PgIdentityRepository) -> Self {
        Self {
            manifest: ModuleManifest {
                id: ModuleId("identity".into()),
                name: "Staff Identity and Access".into(),
                version: env!("CARGO_PKG_VERSION").into(),
                core_api_version: sai_kernel::CORE_API_VERSION.into(),
                required_capabilities: vec![
                    Capability::ReadConfiguration,
                    Capability::ManageIdentity,
                ],
                dependencies: vec![ModuleId("system".into())],
            },
            repository,
        }
    }
}

#[async_trait::async_trait]
impl KernelModule for IdentityModule {
    fn manifest(&self) -> &ModuleManifest {
        &self.manifest
    }

    async fn initialize(&mut self) -> Result<(), ModuleError> {
        let _ = &self.repository;
        info!("staff identity repository initialized");
        Ok(())
    }

    async fn start(&mut self) -> Result<(), ModuleError> {
        info!("staff identity module started");
        Ok(())
    }

    async fn health(&self) -> ModuleHealth {
        ModuleHealth::new(ModuleState::Ready)
    }

    async fn shutdown(&mut self) -> Result<(), ModuleError> {
        info!("staff identity module stopped");
        Ok(())
    }
}

struct DiscoveryModule {
    manifest: ModuleManifest,
    repository: PgDiscoveryRepository,
}

impl DiscoveryModule {
    fn new(repository: PgDiscoveryRepository) -> Self {
        Self {
            manifest: ModuleManifest {
                id: ModuleId("discovery".into()),
                name: "Scanner Discovery".into(),
                version: env!("CARGO_PKG_VERSION").into(),
                core_api_version: sai_kernel::CORE_API_VERSION.into(),
                required_capabilities: vec![
                    Capability::ReadConfiguration,
                    Capability::ManageDiscoveryAgents,
                ],
                dependencies: vec![
                    ModuleId("system".into()),
                    ModuleId("inventory".into()),
                    ModuleId("identity".into()),
                ],
            },
            repository,
        }
    }
}

#[async_trait::async_trait]
impl KernelModule for DiscoveryModule {
    fn manifest(&self) -> &ModuleManifest {
        &self.manifest
    }

    async fn initialize(&mut self) -> Result<(), ModuleError> {
        let _ = &self.repository;
        info!("discovery repository initialized");
        Ok(())
    }

    async fn start(&mut self) -> Result<(), ModuleError> {
        info!("scanner discovery module started");
        Ok(())
    }

    async fn health(&self) -> ModuleHealth {
        ModuleHealth::new(ModuleState::Ready)
    }

    async fn shutdown(&mut self) -> Result<(), ModuleError> {
        info!("scanner discovery module stopped");
        Ok(())
    }
}

struct AuditModule {
    manifest: ModuleManifest,
    repository: PgAuditRepository,
}

impl AuditModule {
    fn new(repository: PgAuditRepository) -> Self {
        Self {
            manifest: ModuleManifest {
                id: ModuleId("audit".into()),
                name: "Audit Intelligence".into(),
                version: env!("CARGO_PKG_VERSION").into(),
                core_api_version: sai_kernel::CORE_API_VERSION.into(),
                required_capabilities: vec![Capability::ReadConfiguration, Capability::RunAudits],
                dependencies: vec![
                    ModuleId("system".into()),
                    ModuleId("inventory".into()),
                    ModuleId("discovery".into()),
                ],
            },
            repository,
        }
    }
}

#[async_trait::async_trait]
impl KernelModule for AuditModule {
    fn manifest(&self) -> &ModuleManifest {
        &self.manifest
    }

    async fn initialize(&mut self) -> Result<(), ModuleError> {
        let _ = &self.repository;
        info!("audit intelligence initialized");
        Ok(())
    }

    async fn start(&mut self) -> Result<(), ModuleError> {
        info!("audit intelligence started");
        Ok(())
    }

    async fn health(&self) -> ModuleHealth {
        ModuleHealth::new(ModuleState::Ready)
    }

    async fn shutdown(&mut self) -> Result<(), ModuleError> {
        info!("audit intelligence stopped");
        Ok(())
    }
}

#[async_trait::async_trait]
impl KernelModule for SystemModule {
    fn manifest(&self) -> &ModuleManifest {
        &self.manifest
    }

    async fn initialize(&mut self) -> Result<(), ModuleError> {
        info!("system module initialized");
        Ok(())
    }

    async fn start(&mut self) -> Result<(), ModuleError> {
        info!("system module started");
        Ok(())
    }

    async fn health(&self) -> ModuleHealth {
        ModuleHealth::new(ModuleState::Ready)
    }

    async fn shutdown(&mut self) -> Result<(), ModuleError> {
        info!("system module stopped");
        Ok(())
    }
}

#[derive(Clone)]
struct AppState {
    kernel: Arc<Mutex<ModuleOrchestrator>>,
    started_at: Instant,
    identity: Option<PgIdentityRepository>,
    inventory: Option<PgInventoryRepository>,
    discovery: Option<PgDiscoveryRepository>,
    audit: Option<PgAuditRepository>,
    sync: Option<PgSyncRepository>,
}

#[derive(Debug, Serialize)]
struct ModuleStatusDto {
    module_id: String,
    state: &'static str,
    health_message: Option<String>,
}

#[derive(Debug, Serialize)]
struct HealthResponse {
    service: &'static str,
    status: &'static str,
    modules: Vec<ModuleStatusDto>,
}

fn module_statuses(kernel: &ModuleOrchestrator) -> Vec<ModuleStatusDto> {
    kernel
        .status()
        .into_iter()
        .map(|status| ModuleStatusDto {
            module_id: status.module_id.0,
            state: match status.state {
                ModuleState::Registered => "registered",
                ModuleState::Initializing => "initializing",
                ModuleState::Initialized => "initialized",
                ModuleState::Starting => "starting",
                ModuleState::Ready => "ready",
                ModuleState::Degraded => "degraded",
                ModuleState::Failed => "failed",
                ModuleState::Stopping => "stopping",
                ModuleState::Stopped => "stopped",
            },
            health_message: status.health_message,
        })
        .collect()
}

async fn liveness() -> (StatusCode, Json<serde_json::Value>) {
    (
        StatusCode::OK,
        Json(serde_json::json!({
            "service": "school-asset-intelligence",
            "status": "alive"
        })),
    )
}

async fn readiness(State(state): State<AppState>) -> (StatusCode, Json<HealthResponse>) {
    let kernel = state.kernel.lock().await;
    let modules = module_statuses(&kernel);
    let ready = modules.iter().all(|module| module.state == "ready");
    let response = HealthResponse {
        service: "school-asset-intelligence",
        status: if ready { "ready" } else { "not_ready" },
        modules,
    };

    (
        if ready {
            StatusCode::OK
        } else {
            StatusCode::SERVICE_UNAVAILABLE
        },
        Json(response),
    )
}

async fn list_modules(State(state): State<AppState>) -> Json<Vec<ModuleStatusDto>> {
    let kernel = state.kernel.lock().await;
    Json(module_statuses(&kernel))
}

async fn sync_status(
    State(state): State<AppState>,
    headers: axum::http::HeaderMap,
) -> Result<Json<SyncStatus>, ApiError> {
    require_inventory_manager(&state, &headers).await?;
    let repository = state.sync.as_ref().ok_or(ApiError::new(
        StatusCode::SERVICE_UNAVAILABLE,
        "synchronization service is unavailable",
    ))?;
    repository
        .status("local_archive")
        .await
        .map(Json)
        .map_err(|_| {
            ApiError::new(
                StatusCode::INTERNAL_SERVER_ERROR,
                "synchronization status unavailable",
            )
        })
}

#[derive(Debug, Deserialize)]
struct SyncStreamRecoveryRequest {
    aggregate_type: String,
    aggregate_id: Uuid,
    expected_current_version: Option<i64>,
    reason: String,
}

async fn recover_sync_stream(
    State(state): State<AppState>,
    headers: axum::http::HeaderMap,
    Json(request): Json<SyncStreamRecoveryRequest>,
) -> Result<Json<StreamRecoveryResult>, ApiError> {
    let manager = require_inventory_manager(&state, &headers).await?;
    let repository = state.sync.as_ref().ok_or(ApiError::new(
        StatusCode::SERVICE_UNAVAILABLE,
        "synchronization service is unavailable",
    ))?;
    repository
        .repair_stream_metadata(
            &request.aggregate_type,
            request.aggregate_id,
            request.expected_current_version,
            &request.reason,
            manager.id,
        )
        .await
        .map(Json)
        .map_err(|error| {
            let message = error.to_string();
            if message.starts_with("invalid synchronization input:") {
                ApiError::new(StatusCode::CONFLICT, "stream cannot be safely recovered; refresh diagnostics and inspect the event history")
            } else {
                ApiError::new(StatusCode::INTERNAL_SERVER_ERROR, "synchronization recovery failed")
            }
        })
}

async fn metrics(
    State(state): State<AppState>,
) -> (
    StatusCode,
    [(axum::http::header::HeaderName, &'static str); 1],
    String,
) {
    let kernel = state.kernel.lock().await;
    let statuses = kernel.status();
    let registered = statuses.len();
    let ready = statuses
        .iter()
        .filter(|module| module.state == ModuleState::Ready)
        .count();
    let uptime = state.started_at.elapsed().as_secs_f64();

    (
        StatusCode::OK,
        [(
            axum::http::header::CONTENT_TYPE,
            "text/plain; version=0.0.4; charset=utf-8",
        )],
        format!(
            "# HELP sai_process_uptime_seconds Process uptime in seconds.\n# TYPE sai_process_uptime_seconds gauge\nsai_process_uptime_seconds {uptime:.3}\n# HELP sai_modules_registered Number of registered kernel modules.\n# TYPE sai_modules_registered gauge\nsai_modules_registered {registered}\n# HELP sai_modules_ready Number of ready kernel modules.\n# TYPE sai_modules_ready gauge\nsai_modules_ready {ready}\n"
        ),
    )
}

#[derive(Deserialize)]
struct LoginRequest {
    email: String,
    password: String,
}

#[derive(Debug, Serialize)]
struct LoginResponse {
    access_token: String,
    token_type: &'static str,
    expires_at: String,
    staff: StaffPrincipal,
}

impl From<IssuedSession> for LoginResponse {
    fn from(session: IssuedSession) -> Self {
        Self {
            access_token: session.token,
            token_type: "Bearer",
            expires_at: session.expires_at.to_rfc3339(),
            staff: session.principal,
        }
    }
}

fn bearer_token(headers: &axum::http::HeaderMap) -> Option<&str> {
    let value = headers
        .get(axum::http::header::AUTHORIZATION)?
        .to_str()
        .ok()?;
    let (scheme, token) = value.split_once(' ')?;
    if scheme.eq_ignore_ascii_case("bearer") && !token.trim().is_empty() {
        Some(token.trim())
    } else {
        None
    }
}

async fn login(
    State(state): State<AppState>,
    Json(request): Json<LoginRequest>,
) -> Result<
    (
        [(axum::http::HeaderName, &'static str); 1],
        Json<LoginResponse>,
    ),
    StatusCode,
> {
    let repository = state
        .identity
        .as_ref()
        .ok_or(StatusCode::SERVICE_UNAVAILABLE)?;
    let session = repository
        .login(&request.email, &request.password)
        .await
        .map_err(|_| StatusCode::UNAUTHORIZED)?;
    Ok((
        [(axum::http::header::CACHE_CONTROL, "no-store")],
        Json(session.into()),
    ))
}

async fn logout(State(state): State<AppState>, headers: axum::http::HeaderMap) -> StatusCode {
    let Some(repository) = state.identity.as_ref() else {
        return StatusCode::SERVICE_UNAVAILABLE;
    };
    let Some(token) = bearer_token(&headers) else {
        return StatusCode::UNAUTHORIZED;
    };
    match repository.revoke_session(token).await {
        Ok(()) => StatusCode::NO_CONTENT,
        Err(_) => StatusCode::INTERNAL_SERVER_ERROR,
    }
}

async fn current_staff(
    State(state): State<AppState>,
    headers: axum::http::HeaderMap,
) -> Result<Json<StaffPrincipal>, StatusCode> {
    let repository = state
        .identity
        .as_ref()
        .ok_or(StatusCode::SERVICE_UNAVAILABLE)?;
    let token = bearer_token(&headers).ok_or(StatusCode::UNAUTHORIZED)?;
    let principal = repository
        .authenticate_session(token)
        .await
        .map_err(|_| StatusCode::UNAUTHORIZED)?;
    Ok(Json(principal))
}

#[derive(Debug, Serialize)]
struct ConstellationNode {
    id: Uuid,
    node_kind: &'static str,
    asset_code: Option<String>,
    name: String,
    hostname: Option<String>,
    category: String,
    condition: Option<AssetCondition>,
    lifecycle: Option<AssetLifecycle>,
    manufacturer: Option<String>,
    model: Option<String>,
    os_name: Option<String>,
    os_version: Option<String>,
    cpu_name: Option<String>,
    memory_bytes: Option<i64>,
    storage_bytes: Option<i64>,
    source_agent_id: Option<Uuid>,
    discovery_state: Option<&'static str>,
    last_seen_at: Option<String>,
    last_updated_at: String,
}

#[derive(Debug, Serialize)]
struct ConstellationGroup {
    department: String,
    location: String,
    nodes: Vec<ConstellationNode>,
}

#[derive(Debug, Serialize)]
struct ConstellationSnapshot {
    generated_at_unix_ms: u128,
    total_assets: usize,
    registered_assets: usize,
    discovered_candidates: usize,
    missing_devices: usize,
    stale_devices: usize,
    groups: Vec<ConstellationGroup>,
}

fn build_constellation(
    assets: Vec<Asset>,
    candidates: Vec<LatestAgentObservation>,
    linked: Vec<LinkedAgentObservation>,
) -> ConstellationSnapshot {
    let registered_assets = assets.len();
    let discovered_candidates = candidates.len();
    let linked_by_asset: BTreeMap<Uuid, LinkedAgentObservation> = linked
        .into_iter()
        .map(|observation| (observation.asset_id, observation))
        .collect();
    let mut missing_devices = 0;
    let mut stale_devices = 0;
    let now = chrono::Utc::now();
    let mut grouped: BTreeMap<(String, String), Vec<ConstellationNode>> = BTreeMap::new();

    for asset in assets {
        let linked_observation = linked_by_asset.get(&asset.id);
        let discovery_state = linked_observation.map(|observation| {
            if observation.revoked_at.is_some() {
                "revoked"
            } else if let Some(observed_at) = observation.observed_at {
                if observed_at < now - chrono::Duration::days(7) {
                    missing_devices += 1;
                    "missing"
                } else if observed_at < now - chrono::Duration::hours(24) {
                    stale_devices += 1;
                    "stale"
                } else {
                    "online"
                }
            } else {
                "never_seen"
            }
        });

        let last_seen_at = linked_observation
            .and_then(|observation| observation.observed_at)
            .map(|value| value.to_rfc3339());
        let manufacturer = linked_observation
            .and_then(|observation| observation.manufacturer.clone())
            .or(asset.manufacturer);
        let model = linked_observation
            .and_then(|observation| observation.model.clone())
            .or(asset.model);

        grouped
            .entry((asset.department.clone(), asset.location.clone()))
            .or_default()
            .push(ConstellationNode {
                id: asset.id,
                node_kind: "registered_asset",
                asset_code: Some(asset.asset_code),
                name: asset.name,
                hostname: linked_observation.and_then(|value| value.hostname.clone()),
                category: asset.category,
                condition: Some(asset.condition),
                lifecycle: Some(asset.lifecycle),
                manufacturer,
                model,
                os_name: linked_observation.and_then(|value| value.os_name.clone()),
                os_version: linked_observation.and_then(|value| value.os_version.clone()),
                cpu_name: linked_observation.and_then(|value| value.cpu_name.clone()),
                memory_bytes: linked_observation.and_then(|value| value.memory_bytes),
                storage_bytes: linked_observation.and_then(|value| value.storage_bytes),
                source_agent_id: linked_observation.map(|value| value.agent_id),
                discovery_state,
                last_seen_at,
                last_updated_at: asset.updated_at.to_rfc3339(),
            });
    }

    for candidate in candidates {
        grouped
            .entry((candidate.department.clone(), candidate.location.clone()))
            .or_default()
            .push(ConstellationNode {
                id: candidate.agent_id,
                node_kind: "discovered_candidate",
                asset_code: None,
                hostname: Some(candidate.hostname.clone()),
                name: candidate.hostname,
                category: "Discovered candidate".into(),
                condition: None,
                lifecycle: None,
                manufacturer: candidate.manufacturer,
                model: candidate.model,
                os_name: candidate.os_name,
                os_version: candidate.os_version,
                cpu_name: candidate.cpu_name,
                memory_bytes: Some(candidate.memory_bytes),
                storage_bytes: Some(candidate.storage_bytes),
                source_agent_id: Some(candidate.agent_id),
                discovery_state: Some("new"),
                last_seen_at: Some(candidate.observed_at.to_rfc3339()),
                last_updated_at: candidate.observed_at.to_rfc3339(),
            });
    }

    let groups = grouped
        .into_iter()
        .map(|((department, location), nodes)| ConstellationGroup {
            department,
            location,
            nodes,
        })
        .collect();

    let generated_at_unix_ms = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis();

    ConstellationSnapshot {
        generated_at_unix_ms,
        total_assets: registered_assets,
        registered_assets,
        discovered_candidates,
        missing_devices,
        stale_devices,
        groups,
    }
}

async fn constellation(
    State(state): State<AppState>,
    headers: axum::http::HeaderMap,
) -> Result<Json<ConstellationSnapshot>, ApiError> {
    let _principal = require_staff(&state, &headers).await?;
    let repository = inventory_repository(&state)?;
    let mut assets = Vec::new();
    let mut offset = 0_i64;

    loop {
        let page = repository
            .list_assets(None, AssetPage { limit: 200, offset })
            .await?;
        let page_len = page.len();
        assets.extend(page);
        if page_len < 200 {
            break;
        }
        offset = offset.saturating_add(page_len as i64);
    }

    let candidates = match state.discovery.as_ref() {
        Some(discovery) => discovery.latest_observations().await?,
        None => Vec::new(),
    };

    let linked = match state.discovery.as_ref() {
        Some(discovery) => discovery.linked_observations().await?,
        None => Vec::new(),
    };

    Ok(Json(build_constellation(assets, candidates, linked)))
}

#[derive(Debug)]
struct ApiError {
    status: StatusCode,
    message: &'static str,
}

impl ApiError {
    fn new(status: StatusCode, message: &'static str) -> Self {
        Self { status, message }
    }
}

impl IntoResponse for ApiError {
    fn into_response(self) -> axum::response::Response {
        (self.status, Json(json!({ "error": self.message }))).into_response()
    }
}

impl From<IdentityError> for ApiError {
    fn from(error: IdentityError) -> Self {
        match error {
            IdentityError::InvalidEmail
            | IdentityError::InvalidDisplayName
            | IdentityError::WeakPassword
            | IdentityError::InvalidReason => {
                Self::new(StatusCode::BAD_REQUEST, "invalid staff data")
            }
            IdentityError::DuplicateEmail => {
                Self::new(StatusCode::CONFLICT, "staff email already exists")
            }
            IdentityError::NotFound => Self::new(StatusCode::NOT_FOUND, "staff account not found"),
            IdentityError::SelfDeactivation => Self::new(
                StatusCode::CONFLICT,
                "you cannot deactivate your own account",
            ),
            IdentityError::SelfRoleChange => {
                Self::new(StatusCode::CONFLICT, "you cannot change your own role")
            }
            IdentityError::LastAdministrator => Self::new(
                StatusCode::CONFLICT,
                "the last active administrator cannot be demoted or deactivated",
            ),
            IdentityError::InvalidCredentials => {
                Self::new(StatusCode::UNAUTHORIZED, "invalid credentials")
            }
            IdentityError::Database(_)
            | IdentityError::Migration(_)
            | IdentityError::PasswordHash
            | IdentityError::Serialization(_) => {
                Self::new(StatusCode::INTERNAL_SERVER_ERROR, "staff operation failed")
            }
        }
    }
}

impl From<AuditError> for ApiError {
    fn from(error: AuditError) -> Self {
        match error {
            AuditError::InvalidWorkflowInput => Self::new(
                StatusCode::BAD_REQUEST,
                "invalid audit finding review input",
            ),
            AuditError::InvalidWorkflowTransition => Self::new(
                StatusCode::CONFLICT,
                "audit finding review transition is not allowed",
            ),
            AuditError::FindingNotFound => Self::new(
                StatusCode::NOT_FOUND,
                "finding does not exist in a persisted audit run",
            ),
            AuditError::InvalidInvestigationInput => Self::new(
                StatusCode::BAD_REQUEST,
                "invalid duplicate investigation input",
            ),
            AuditError::NotDuplicateFinding => Self::new(
                StatusCode::CONFLICT,
                "finding is not a duplicate-device candidate",
            ),
            AuditError::InvalidExceptionInput => Self::new(
                StatusCode::BAD_REQUEST,
                "invalid or unavailable audit exception",
            ),
            AuditError::InvalidExportInput => {
                Self::new(StatusCode::BAD_REQUEST, "invalid report export event")
            }
            AuditError::InvalidScheduleInput => Self::new(
                StatusCode::BAD_REQUEST,
                "invalid scheduled report definition",
            ),
            AuditError::Database(_) | AuditError::Serialization(_) => {
                error!(%error, "audit request failed");
                Self::new(StatusCode::INTERNAL_SERVER_ERROR, "audit request failed")
            }
        }
    }
}

impl From<DiscoveryError> for ApiError {
    fn from(error: DiscoveryError) -> Self {
        match error {
            DiscoveryError::Validation(_) => {
                Self::new(StatusCode::BAD_REQUEST, "invalid discovery input")
            }
            DiscoveryError::Unauthorized => Self::new(
                StatusCode::UNAUTHORIZED,
                "invalid or revoked agent credential",
            ),
            DiscoveryError::AgentNotFound
            | DiscoveryError::ScanNotFound
            | DiscoveryError::LinkNotFound => {
                Self::new(StatusCode::NOT_FOUND, "agent, scan run, or link not found")
            }
            DiscoveryError::AssetNotFound => {
                Self::new(StatusCode::NOT_FOUND, "inventory asset not found")
            }
            DiscoveryError::ScanClosed => {
                Self::new(StatusCode::CONFLICT, "scan run is already closed")
            }
            DiscoveryError::DuplicateAgentName => {
                Self::new(StatusCode::CONFLICT, "agent name already exists")
            }
            DiscoveryError::AlreadyLinked => Self::new(
                StatusCode::CONFLICT,
                "agent or asset already has an active link",
            ),
            DiscoveryError::Database(_)
            | DiscoveryError::Migration(_)
            | DiscoveryError::Serialization(_) => Self::new(
                StatusCode::INTERNAL_SERVER_ERROR,
                "discovery operation failed",
            ),
        }
    }
}

impl From<InventoryError> for ApiError {
    fn from(error: InventoryError) -> Self {
        match error {
            InventoryError::Validation(_) => {
                Self::new(StatusCode::BAD_REQUEST, "invalid asset data")
            }
            InventoryError::NotFound(_) => Self::new(StatusCode::NOT_FOUND, "asset not found"),
            InventoryError::Conflict | InventoryError::IdempotencyConflict => Self::new(
                StatusCode::CONFLICT,
                "asset changed or the mutation identifier was reused with different data; refresh and review the latest record",
            ),
            InventoryError::InvalidQrToken | InventoryError::QrTokenNotFound => {
                Self::new(StatusCode::NOT_FOUND, "QR token not found or revoked")
            }
            InventoryError::DuplicateAssetCode(_) => {
                Self::new(StatusCode::CONFLICT, "asset code already exists")
            }
            InventoryError::InvalidLifecycleTransition { .. } => {
                Self::new(StatusCode::CONFLICT, "invalid lifecycle transition")
            }
            InventoryError::Database(_)
            | InventoryError::Migration(_)
            | InventoryError::Serialization(_) => Self::new(
                StatusCode::INTERNAL_SERVER_ERROR,
                "inventory operation failed",
            ),
        }
    }
}

async fn require_staff(
    state: &AppState,
    headers: &axum::http::HeaderMap,
) -> Result<StaffPrincipal, ApiError> {
    let repository = state.identity.as_ref().ok_or(ApiError::new(
        StatusCode::SERVICE_UNAVAILABLE,
        "identity service is unavailable",
    ))?;
    let token = bearer_token(headers).ok_or(ApiError::new(
        StatusCode::UNAUTHORIZED,
        "authentication required",
    ))?;
    repository
        .authenticate_session(token)
        .await
        .map_err(|_| ApiError::new(StatusCode::UNAUTHORIZED, "invalid or expired session"))
}

async fn require_administrator(
    state: &AppState,
    headers: &axum::http::HeaderMap,
) -> Result<StaffPrincipal, ApiError> {
    let principal = require_staff(state, headers).await?;
    if !principal.role.can_manage_staff() {
        return Err(ApiError::new(
            StatusCode::FORBIDDEN,
            "administrator permission required",
        ));
    }
    Ok(principal)
}

fn identity_repository(state: &AppState) -> Result<&PgIdentityRepository, ApiError> {
    state.identity.as_ref().ok_or(ApiError::new(
        StatusCode::SERVICE_UNAVAILABLE,
        "identity service is unavailable",
    ))
}

#[derive(Debug, Deserialize)]
struct CreateStaffRequest {
    email: String,
    display_name: String,
    password: String,
    role: StaffRole,
    reason: String,
}

#[derive(Debug, Deserialize)]
struct ChangeStaffRoleRequest {
    role: StaffRole,
    reason: String,
}

#[derive(Debug, Deserialize)]
struct DeactivateStaffRequest {
    reason: String,
}

async fn list_staff(
    State(state): State<AppState>,
    headers: axum::http::HeaderMap,
) -> Result<Json<Vec<StaffUserSummary>>, ApiError> {
    let _administrator = require_administrator(&state, &headers).await?;
    Ok(Json(identity_repository(&state)?.list_staff_users().await?))
}

async fn create_staff(
    State(state): State<AppState>,
    headers: axum::http::HeaderMap,
    Json(request): Json<CreateStaffRequest>,
) -> Result<(StatusCode, Json<StaffUserSummary>), ApiError> {
    let administrator = require_administrator(&state, &headers).await?;
    let created = identity_repository(&state)?
        .create_staff_user(
            &request.email,
            &request.display_name,
            &request.password,
            request.role,
            administrator.id,
            &request.reason,
        )
        .await?;
    Ok((StatusCode::CREATED, Json(created)))
}

async fn change_staff_role(
    State(state): State<AppState>,
    headers: axum::http::HeaderMap,
    Path(staff_id): Path<Uuid>,
    Json(request): Json<ChangeStaffRoleRequest>,
) -> Result<Json<StaffUserSummary>, ApiError> {
    let administrator = require_administrator(&state, &headers).await?;
    let updated = identity_repository(&state)?
        .update_staff_role(staff_id, request.role, administrator.id, &request.reason)
        .await?;
    Ok(Json(updated))
}

async fn deactivate_staff(
    State(state): State<AppState>,
    headers: axum::http::HeaderMap,
    Path(staff_id): Path<Uuid>,
    Json(request): Json<DeactivateStaffRequest>,
) -> Result<Json<StaffUserSummary>, ApiError> {
    let administrator = require_administrator(&state, &headers).await?;
    let updated = identity_repository(&state)?
        .deactivate_staff_user(staff_id, administrator.id, &request.reason)
        .await?;
    Ok(Json(updated))
}

async fn staff_history(
    State(state): State<AppState>,
    headers: axum::http::HeaderMap,
    Path(staff_id): Path<Uuid>,
) -> Result<Json<Vec<StaffAdminEvent>>, ApiError> {
    let _administrator = require_administrator(&state, &headers).await?;
    Ok(Json(
        identity_repository(&state)?.staff_history(staff_id).await?,
    ))
}

fn inventory_repository(state: &AppState) -> Result<&PgInventoryRepository, ApiError> {
    state.inventory.as_ref().ok_or(ApiError::new(
        StatusCode::SERVICE_UNAVAILABLE,
        "inventory service is unavailable",
    ))
}

fn staff_actor(principal: &StaffPrincipal) -> AuditActor {
    AuditActor {
        kind: ActorKind::Staff,
        id: Some(principal.id),
    }
}

#[derive(Debug, Deserialize)]
struct AssetListQuery {
    search: Option<String>,
    limit: Option<i64>,
    offset: Option<i64>,
}

#[derive(Debug, Deserialize)]
struct UpdateConditionRequest {
    mutation_id: Uuid,
    condition: AssetCondition,
    reason: String,
    expected_updated_at: chrono::DateTime<chrono::Utc>,
}

#[derive(Debug, Deserialize)]
struct UpdateLifecycleRequest {
    mutation_id: Uuid,
    lifecycle: AssetLifecycle,
    reason: String,
    expected_updated_at: chrono::DateTime<chrono::Utc>,
}

fn discovery_repository(state: &AppState) -> Result<&PgDiscoveryRepository, ApiError> {
    state.discovery.as_ref().ok_or(ApiError::new(
        StatusCode::SERVICE_UNAVAILABLE,
        "discovery service is unavailable",
    ))
}

async fn require_agent(
    state: &AppState,
    headers: &axum::http::HeaderMap,
) -> Result<AgentPrincipal, ApiError> {
    let token = bearer_token(headers).ok_or(ApiError::new(
        StatusCode::UNAUTHORIZED,
        "agent bearer token required",
    ))?;
    discovery_repository(state)?
        .authenticate_agent(token)
        .await
        .map_err(Into::into)
}

#[derive(Debug, Deserialize)]
struct EnrollAgentRequest {
    name: String,
    department: String,
    location: String,
    reason: String,
}

#[derive(Debug, Serialize)]
struct AgentEnrollmentResponse {
    token: String,
    agent: AgentSummary,
}

impl From<AgentEnrollment> for AgentEnrollmentResponse {
    fn from(enrollment: AgentEnrollment) -> Self {
        Self {
            token: enrollment.token,
            agent: enrollment.agent,
        }
    }
}

#[derive(Debug, Deserialize)]
struct RevokeAgentRequest {
    reason: String,
}

#[derive(Debug, Deserialize)]
struct StartScanRequest {
    external_run_id: Uuid,
    started_at: chrono::DateTime<chrono::Utc>,
}

#[derive(Debug, Deserialize)]
struct SubmitObservationsRequest {
    observations: Vec<ObservationInput>,
}

#[derive(Debug, Deserialize)]
struct AuditWorkflowRequest {
    finding_key: String,
    status: String,
    reason: String,
}

#[derive(Debug, Deserialize)]
struct DuplicateInvestigationRequest {
    finding_key: String,
    classification: String,
    status: String,
    reason: String,
    follow_up_at: Option<chrono::DateTime<chrono::Utc>>,
}

#[derive(Debug, Deserialize)]
struct SetFindingExceptionRequest {
    finding_key: String,
    reason: String,
    expires_at: chrono::DateTime<chrono::Utc>,
}

#[derive(Debug, Deserialize)]
struct RevokeFindingExceptionRequest {
    reason: String,
}

async fn set_finding_exception(
    State(state): State<AppState>,
    headers: axum::http::HeaderMap,
    Json(request): Json<SetFindingExceptionRequest>,
) -> Result<Json<AuditFindingException>, ApiError> {
    let principal = require_staff(&state, &headers).await?;
    if !principal.role.can_manage_inventory() {
        return Err(ApiError::new(
            StatusCode::FORBIDDEN,
            "audit exception management permission required",
        ));
    }
    let repository = state.audit.as_ref().ok_or(ApiError::new(
        StatusCode::SERVICE_UNAVAILABLE,
        "audit service is unavailable",
    ))?;
    Ok(Json(
        repository
            .set_finding_exception(
                &request.finding_key,
                principal.id,
                &request.reason,
                request.expires_at,
            )
            .await?,
    ))
}

async fn get_finding_exception(
    State(state): State<AppState>,
    headers: axum::http::HeaderMap,
    Path(finding_key): Path<String>,
) -> Result<Json<Option<AuditFindingException>>, ApiError> {
    let _staff = require_staff(&state, &headers).await?;
    let repository = state.audit.as_ref().ok_or(ApiError::new(
        StatusCode::SERVICE_UNAVAILABLE,
        "audit service is unavailable",
    ))?;
    Ok(Json(repository.finding_exception(&finding_key).await?))
}

async fn get_finding_exception_history(
    State(state): State<AppState>,
    headers: axum::http::HeaderMap,
    Path(finding_key): Path<String>,
) -> Result<Json<Vec<AuditFindingExceptionEvent>>, ApiError> {
    let _staff = require_staff(&state, &headers).await?;
    let repository = state.audit.as_ref().ok_or(ApiError::new(
        StatusCode::SERVICE_UNAVAILABLE,
        "audit service is unavailable",
    ))?;
    Ok(Json(
        repository.finding_exception_history(&finding_key).await?,
    ))
}

async fn revoke_finding_exception(
    State(state): State<AppState>,
    headers: axum::http::HeaderMap,
    Path(finding_key): Path<String>,
    Json(request): Json<RevokeFindingExceptionRequest>,
) -> Result<Json<AuditFindingException>, ApiError> {
    let principal = require_staff(&state, &headers).await?;
    if !principal.role.can_manage_inventory() {
        return Err(ApiError::new(
            StatusCode::FORBIDDEN,
            "audit exception management permission required",
        ));
    }
    let repository = state.audit.as_ref().ok_or(ApiError::new(
        StatusCode::SERVICE_UNAVAILABLE,
        "audit service is unavailable",
    ))?;
    Ok(Json(
        repository
            .revoke_finding_exception(&finding_key, principal.id, &request.reason)
            .await?,
    ))
}

async fn review_duplicate_finding(
    State(state): State<AppState>,
    headers: axum::http::HeaderMap,
    Json(request): Json<DuplicateInvestigationRequest>,
) -> Result<Json<DuplicateInvestigation>, ApiError> {
    let principal = require_staff(&state, &headers).await?;
    if !principal.role.can_update_condition() {
        return Err(ApiError::new(
            StatusCode::FORBIDDEN,
            "duplicate investigation permission required",
        ));
    }
    let repository = state.audit.as_ref().ok_or(ApiError::new(
        StatusCode::SERVICE_UNAVAILABLE,
        "audit service is unavailable",
    ))?;
    Ok(Json(
        repository
            .review_duplicate_finding(
                &request.finding_key,
                &request.classification,
                &request.status,
                principal.id,
                &request.reason,
                request.follow_up_at,
            )
            .await?,
    ))
}

async fn get_duplicate_investigation(
    State(state): State<AppState>,
    headers: axum::http::HeaderMap,
    Path(finding_key): Path<String>,
) -> Result<Json<Option<DuplicateInvestigation>>, ApiError> {
    let _staff = require_staff(&state, &headers).await?;
    let repository = state.audit.as_ref().ok_or(ApiError::new(
        StatusCode::SERVICE_UNAVAILABLE,
        "audit service is unavailable",
    ))?;
    Ok(Json(
        repository.duplicate_investigation(&finding_key).await?,
    ))
}

async fn get_duplicate_candidate_evidence(
    State(state): State<AppState>,
    headers: axum::http::HeaderMap,
    Path(finding_key): Path<String>,
) -> Result<Json<Vec<DuplicateCandidateEvidence>>, ApiError> {
    let _staff = require_staff(&state, &headers).await?;
    let repository = state.audit.as_ref().ok_or(ApiError::new(
        StatusCode::SERVICE_UNAVAILABLE,
        "audit service is unavailable",
    ))?;
    Ok(Json(
        repository
            .duplicate_candidate_evidence(&finding_key)
            .await?,
    ))
}

async fn get_duplicate_investigation_history(
    State(state): State<AppState>,
    headers: axum::http::HeaderMap,
    Path(finding_key): Path<String>,
) -> Result<Json<Vec<DuplicateInvestigationEvent>>, ApiError> {
    let _staff = require_staff(&state, &headers).await?;
    let repository = state.audit.as_ref().ok_or(ApiError::new(
        StatusCode::SERVICE_UNAVAILABLE,
        "audit service is unavailable",
    ))?;
    Ok(Json(
        repository
            .duplicate_investigation_history(&finding_key)
            .await?,
    ))
}

async fn update_audit_finding_workflow(
    State(state): State<AppState>,
    headers: axum::http::HeaderMap,
    Json(request): Json<AuditWorkflowRequest>,
) -> Result<Json<AuditFindingWorkflow>, ApiError> {
    let principal = require_staff(&state, &headers).await?;
    match request.status.as_str() {
        "acknowledged" if principal.role.can_update_condition() => {}
        "resolved" | "open" if principal.role.can_manage_inventory() => {}
        "acknowledged" => {
            return Err(ApiError::new(
                StatusCode::FORBIDDEN,
                "finding acknowledgement permission required",
            ));
        }
        "resolved" | "open" => {
            return Err(ApiError::new(
                StatusCode::FORBIDDEN,
                "finding resolution permission required",
            ));
        }
        _ => {
            return Err(ApiError::new(
                StatusCode::BAD_REQUEST,
                "invalid finding status",
            ));
        }
    }
    let repository = state.audit.as_ref().ok_or(ApiError::new(
        StatusCode::SERVICE_UNAVAILABLE,
        "audit service is unavailable",
    ))?;
    Ok(Json(
        repository
            .update_finding_workflow(
                &request.finding_key,
                &request.status,
                principal.id,
                &request.reason,
            )
            .await?,
    ))
}

async fn get_audit_finding_workflow(
    State(state): State<AppState>,
    headers: axum::http::HeaderMap,
    Path(finding_key): Path<String>,
) -> Result<Json<Option<AuditFindingWorkflow>>, ApiError> {
    let _staff = require_staff(&state, &headers).await?;
    let repository = state.audit.as_ref().ok_or(ApiError::new(
        StatusCode::SERVICE_UNAVAILABLE,
        "audit service is unavailable",
    ))?;
    Ok(Json(repository.finding_workflow(&finding_key).await?))
}

async fn get_audit_finding_history(
    State(state): State<AppState>,
    headers: axum::http::HeaderMap,
    Path(finding_key): Path<String>,
) -> Result<Json<Vec<AuditFindingEvent>>, ApiError> {
    let _staff = require_staff(&state, &headers).await?;
    let repository = state.audit.as_ref().ok_or(ApiError::new(
        StatusCode::SERVICE_UNAVAILABLE,
        "audit service is unavailable",
    ))?;
    Ok(Json(repository.finding_history(&finding_key).await?))
}

#[derive(Debug, Deserialize)]
struct AuditRunsQuery {
    limit: Option<i64>,
}

async fn create_audit_run(
    State(state): State<AppState>,
    headers: axum::http::HeaderMap,
) -> Result<(StatusCode, Json<AuditRunDetail>), ApiError> {
    let manager = require_inventory_manager(&state, &headers).await?;
    let repository = state.audit.as_ref().ok_or(ApiError::new(
        StatusCode::SERVICE_UNAVAILABLE,
        "audit service is unavailable",
    ))?;
    Ok((
        StatusCode::CREATED,
        Json(repository.create_run(Some(manager.id)).await?),
    ))
}

async fn list_audit_runs(
    State(state): State<AppState>,
    headers: axum::http::HeaderMap,
    Query(query): Query<AuditRunsQuery>,
) -> Result<Json<Vec<AuditRunSummary>>, ApiError> {
    let _staff = require_staff(&state, &headers).await?;
    let repository = state.audit.as_ref().ok_or(ApiError::new(
        StatusCode::SERVICE_UNAVAILABLE,
        "audit service is unavailable",
    ))?;
    Ok(Json(repository.list_runs(query.limit.unwrap_or(25)).await?))
}

async fn get_audit_run(
    State(state): State<AppState>,
    headers: axum::http::HeaderMap,
    Path(run_id): Path<Uuid>,
) -> Result<Json<AuditRunDetail>, ApiError> {
    let _staff = require_staff(&state, &headers).await?;
    let repository = state.audit.as_ref().ok_or(ApiError::new(
        StatusCode::SERVICE_UNAVAILABLE,
        "audit service is unavailable",
    ))?;
    repository
        .get_run(run_id)
        .await?
        .map(Json)
        .ok_or(ApiError::new(StatusCode::NOT_FOUND, "audit run not found"))
}

#[derive(Debug, Deserialize)]
struct ReportExportRequest {
    export_type: String,
    record_count: i32,
    #[serde(default)]
    filters: serde_json::Value,
}

async fn record_report_export(
    State(state): State<AppState>,
    headers: axum::http::HeaderMap,
    Json(request): Json<ReportExportRequest>,
) -> Result<(StatusCode, Json<ReportExportEvent>), ApiError> {
    let staff = require_staff(&state, &headers).await?;
    let repository = state.audit.as_ref().ok_or(ApiError::new(
        StatusCode::SERVICE_UNAVAILABLE,
        "audit service is unavailable",
    ))?;
    let event = repository
        .record_report_export(
            staff.id,
            &request.export_type,
            request.record_count,
            request.filters,
        )
        .await?;
    Ok((StatusCode::CREATED, Json(event)))
}

#[derive(Debug, Deserialize)]
struct ScheduleEnabledRequest {
    enabled: bool,
}

async fn list_report_schedules(
    State(state): State<AppState>,
    headers: axum::http::HeaderMap,
) -> Result<Json<Vec<ScheduledReportSchedule>>, ApiError> {
    let _staff = require_staff(&state, &headers).await?;
    let repository = state.audit.as_ref().ok_or(ApiError::new(
        StatusCode::SERVICE_UNAVAILABLE,
        "audit service is unavailable",
    ))?;
    Ok(Json(repository.list_report_schedules().await?))
}

async fn create_report_schedule(
    State(state): State<AppState>,
    headers: axum::http::HeaderMap,
    Json(input): Json<CreateScheduledReportSchedule>,
) -> Result<(StatusCode, Json<ScheduledReportSchedule>), ApiError> {
    let staff = require_inventory_manager(&state, &headers).await?;
    let repository = state.audit.as_ref().ok_or(ApiError::new(
        StatusCode::SERVICE_UNAVAILABLE,
        "audit service is unavailable",
    ))?;
    Ok((
        StatusCode::CREATED,
        Json(repository.create_report_schedule(staff.id, input).await?),
    ))
}

async fn set_report_schedule_enabled(
    State(state): State<AppState>,
    headers: axum::http::HeaderMap,
    Path(schedule_id): Path<Uuid>,
    Json(request): Json<ScheduleEnabledRequest>,
) -> Result<Json<ScheduledReportSchedule>, ApiError> {
    let manager = require_inventory_manager(&state, &headers).await?;
    let repository = state.audit.as_ref().ok_or(ApiError::new(
        StatusCode::SERVICE_UNAVAILABLE,
        "audit service is unavailable",
    ))?;
    repository
        .set_report_schedule_enabled(schedule_id, request.enabled, manager.id)
        .await?
        .map(Json)
        .ok_or(ApiError::new(
            StatusCode::NOT_FOUND,
            "report schedule not found",
        ))
}

async fn list_scheduled_report_runs(
    State(state): State<AppState>,
    headers: axum::http::HeaderMap,
    Query(query): Query<AuditRunsQuery>,
) -> Result<Json<Vec<ScheduledReportRunSummary>>, ApiError> {
    let _staff = require_staff(&state, &headers).await?;
    let repository = state.audit.as_ref().ok_or(ApiError::new(
        StatusCode::SERVICE_UNAVAILABLE,
        "audit service is unavailable",
    ))?;
    Ok(Json(
        repository
            .list_report_runs(query.limit.unwrap_or(50))
            .await?,
    ))
}

async fn get_scheduled_report_run(
    State(state): State<AppState>,
    headers: axum::http::HeaderMap,
    Path(run_id): Path<Uuid>,
) -> Result<Json<ScheduledReportRun>, ApiError> {
    let staff = require_staff(&state, &headers).await?;
    let repository = state.audit.as_ref().ok_or(ApiError::new(
        StatusCode::SERVICE_UNAVAILABLE,
        "audit service is unavailable",
    ))?;
    let archive = repository
        .get_report_run(run_id)
        .await?
        .ok_or(ApiError::new(
            StatusCode::NOT_FOUND,
            "scheduled report archive not found",
        ))?;
    repository
        .record_report_archive_access(staff.id, run_id)
        .await?
        .ok_or(ApiError::new(
            StatusCode::NOT_FOUND,
            "scheduled report archive not found",
        ))?;
    Ok(Json(archive))
}

async fn list_scheduled_report_access(
    State(state): State<AppState>,
    headers: axum::http::HeaderMap,
    Query(query): Query<AuditRunsQuery>,
) -> Result<Json<Vec<ScheduledReportAccessEvent>>, ApiError> {
    let _manager = require_inventory_manager(&state, &headers).await?;
    let repository = state.audit.as_ref().ok_or(ApiError::new(
        StatusCode::SERVICE_UNAVAILABLE,
        "audit service is unavailable",
    ))?;
    Ok(Json(
        repository
            .list_report_archive_access(query.limit.unwrap_or(50))
            .await?,
    ))
}

async fn list_report_exports(
    State(state): State<AppState>,
    headers: axum::http::HeaderMap,
    Query(query): Query<AuditRunsQuery>,
) -> Result<Json<Vec<ReportExportEvent>>, ApiError> {
    let _manager = require_inventory_manager(&state, &headers).await?;
    let repository = state.audit.as_ref().ok_or(ApiError::new(
        StatusCode::SERVICE_UNAVAILABLE,
        "audit service is unavailable",
    ))?;
    Ok(Json(
        repository
            .list_report_exports(query.limit.unwrap_or(50))
            .await?,
    ))
}

#[derive(Debug, Deserialize)]
struct TrendsQuery {
    days: Option<i64>,
}

async fn operational_trends(
    State(state): State<AppState>,
    headers: axum::http::HeaderMap,
    Query(query): Query<TrendsQuery>,
) -> Result<Json<OperationalTrends>, ApiError> {
    let _staff = require_staff(&state, &headers).await?;
    let repository = state.audit.as_ref().ok_or(ApiError::new(
        StatusCode::SERVICE_UNAVAILABLE,
        "audit service is unavailable",
    ))?;
    Ok(Json(
        repository
            .operational_trends(query.days.unwrap_or(30))
            .await?,
    ))
}

async fn list_notifications(
    State(state): State<AppState>,
    headers: axum::http::HeaderMap,
    Query(query): Query<AuditRunsQuery>,
) -> Result<Json<Vec<StaffNotification>>, ApiError> {
    let staff = require_staff(&state, &headers).await?;
    let repository = state.audit.as_ref().ok_or(ApiError::new(
        StatusCode::SERVICE_UNAVAILABLE,
        "audit service is unavailable",
    ))?;
    Ok(Json(
        repository
            .list_notifications(staff.id, query.limit.unwrap_or(50))
            .await?,
    ))
}

async fn mark_notification_read(
    State(state): State<AppState>,
    headers: axum::http::HeaderMap,
    Path(notification_id): Path<Uuid>,
) -> Result<StatusCode, ApiError> {
    let staff = require_staff(&state, &headers).await?;
    let repository = state.audit.as_ref().ok_or(ApiError::new(
        StatusCode::SERVICE_UNAVAILABLE,
        "audit service is unavailable",
    ))?;
    if !repository
        .mark_notification_read(staff.id, notification_id)
        .await?
    {
        return Err(ApiError::new(
            StatusCode::NOT_FOUND,
            "notification not found",
        ));
    }
    Ok(StatusCode::NO_CONTENT)
}

async fn audit_findings(
    State(state): State<AppState>,
    headers: axum::http::HeaderMap,
) -> Result<Json<AuditSummary>, ApiError> {
    let _staff = require_staff(&state, &headers).await?;
    let repository = state.audit.as_ref().ok_or(ApiError::new(
        StatusCode::SERVICE_UNAVAILABLE,
        "audit service is unavailable",
    ))?;
    Ok(Json(repository.snapshot().await?))
}

async fn list_agents(
    State(state): State<AppState>,
    headers: axum::http::HeaderMap,
) -> Result<Json<Vec<AgentSummary>>, ApiError> {
    let _manager = require_inventory_manager(&state, &headers).await?;
    Ok(Json(discovery_repository(&state)?.list_agents().await?))
}

async fn enroll_agent(
    State(state): State<AppState>,
    headers: axum::http::HeaderMap,
    Json(request): Json<EnrollAgentRequest>,
) -> Result<
    (
        StatusCode,
        [(axum::http::HeaderName, &'static str); 1],
        Json<AgentEnrollmentResponse>,
    ),
    ApiError,
> {
    let administrator = require_administrator(&state, &headers).await?;
    let enrollment = discovery_repository(&state)?
        .enroll_agent(
            &request.name,
            &request.department,
            &request.location,
            administrator.id,
            &request.reason,
        )
        .await?;
    Ok((
        StatusCode::CREATED,
        [(axum::http::header::CACHE_CONTROL, "no-store")],
        Json(enrollment.into()),
    ))
}

#[derive(Debug, Deserialize)]
struct BatchEnrollAgentRequest {
    agents: Vec<AgentEnrollmentInput>,
}

async fn enroll_agents(
    State(state): State<AppState>,
    headers: axum::http::HeaderMap,
    Json(request): Json<BatchEnrollAgentRequest>,
) -> Result<
    (
        StatusCode,
        [(axum::http::HeaderName, &'static str); 1],
        Json<Vec<AgentEnrollment>>,
    ),
    ApiError,
> {
    let actor = require_administrator(&state, &headers).await?;
    let enrollments = discovery_repository(&state)?
        .enroll_agents(&request.agents, actor.id)
        .await?;
    Ok((
        StatusCode::CREATED,
        [(axum::http::header::CACHE_CONTROL, "no-store")],
        Json(enrollments),
    ))
}

async fn revoke_agent(
    State(state): State<AppState>,
    headers: axum::http::HeaderMap,
    Path(agent_id): Path<Uuid>,
    Json(request): Json<RevokeAgentRequest>,
) -> Result<Json<AgentSummary>, ApiError> {
    let administrator = require_administrator(&state, &headers).await?;
    Ok(Json(
        discovery_repository(&state)?
            .revoke_agent(agent_id, administrator.id, &request.reason)
            .await?,
    ))
}

async fn require_inventory_manager(
    state: &AppState,
    headers: &axum::http::HeaderMap,
) -> Result<StaffPrincipal, ApiError> {
    let principal = require_staff(state, headers).await?;
    if !principal.role.can_manage_inventory() {
        return Err(ApiError::new(
            StatusCode::FORBIDDEN,
            "inventory management permission required",
        ));
    }
    Ok(principal)
}

#[derive(Debug, Deserialize)]
struct LinkAgentRequest {
    asset_id: Uuid,
    reason: String,
}

#[derive(Debug, Deserialize)]
struct UnlinkAgentRequest {
    reason: String,
}

async fn link_agent(
    State(state): State<AppState>,
    headers: axum::http::HeaderMap,
    Path(agent_id): Path<Uuid>,
    Json(request): Json<LinkAgentRequest>,
) -> Result<Json<AgentAssetLink>, ApiError> {
    let actor = require_inventory_manager(&state, &headers).await?;
    Ok(Json(
        discovery_repository(&state)?
            .link_agent_to_asset(agent_id, request.asset_id, actor.id, &request.reason)
            .await?,
    ))
}

async fn unlink_agent(
    State(state): State<AppState>,
    headers: axum::http::HeaderMap,
    Path(agent_id): Path<Uuid>,
    Json(request): Json<UnlinkAgentRequest>,
) -> Result<StatusCode, ApiError> {
    let actor = require_inventory_manager(&state, &headers).await?;
    discovery_repository(&state)?
        .unlink_agent_from_asset(agent_id, actor.id, &request.reason)
        .await?;
    Ok(StatusCode::NO_CONTENT)
}

async fn agent_link_history(
    State(state): State<AppState>,
    headers: axum::http::HeaderMap,
    Path(agent_id): Path<Uuid>,
) -> Result<Json<Vec<AgentLinkEvent>>, ApiError> {
    let _staff = require_staff(&state, &headers).await?;
    Ok(Json(
        discovery_repository(&state)?
            .agent_link_history(agent_id)
            .await?,
    ))
}

#[derive(Debug, Deserialize)]
struct ScanRunsQuery {
    limit: Option<i64>,
}

async fn scan_run_observations(
    State(state): State<AppState>,
    headers: axum::http::HeaderMap,
    Path(scan_run_id): Path<Uuid>,
) -> Result<Json<Vec<DeviceObservation>>, ApiError> {
    let _staff = require_staff(&state, &headers).await?;
    Ok(Json(
        discovery_repository(&state)?
            .observations_for_scan(scan_run_id)
            .await?,
    ))
}

async fn list_scan_runs(
    State(state): State<AppState>,
    headers: axum::http::HeaderMap,
    Query(query): Query<ScanRunsQuery>,
) -> Result<Json<Vec<ScanRunSummary>>, ApiError> {
    let _staff = require_staff(&state, &headers).await?;
    Ok(Json(
        discovery_repository(&state)?
            .list_scan_runs(query.limit.unwrap_or(50))
            .await?,
    ))
}

async fn agent_observations(
    State(state): State<AppState>,
    headers: axum::http::HeaderMap,
    Path(agent_id): Path<Uuid>,
) -> Result<Json<Vec<DeviceObservation>>, ApiError> {
    let _staff = require_staff(&state, &headers).await?;
    Ok(Json(
        discovery_repository(&state)?
            .observations_for_agent(agent_id)
            .await?,
    ))
}

#[derive(Debug, Deserialize)]
struct CompleteAgentJobRequest {
    scan_run_id: Uuid,
    succeeded: bool,
}

async fn create_scan_batch(
    State(state): State<AppState>,
    headers: axum::http::HeaderMap,
    Json(request): Json<CreateScanBatchInput>,
) -> Result<(StatusCode, Json<ScanBatchSummary>), ApiError> {
    let actor = require_inventory_manager(&state, &headers).await?;
    let batch = discovery_repository(&state)?
        .create_scan_batch(&request.name, &request.reason, &request.agent_ids, actor.id)
        .await?;
    Ok((StatusCode::CREATED, Json(batch)))
}

async fn list_scan_batches(
    State(state): State<AppState>,
    headers: axum::http::HeaderMap,
) -> Result<Json<Vec<ScanBatchSummary>>, ApiError> {
    let _staff = require_staff(&state, &headers).await?;
    Ok(Json(
        discovery_repository(&state)?.list_scan_batches(50).await?,
    ))
}

async fn scan_batch_jobs(
    State(state): State<AppState>,
    headers: axum::http::HeaderMap,
    Path(batch_id): Path<Uuid>,
) -> Result<Json<Vec<sai_discovery::AgentScanJob>>, ApiError> {
    let _staff = require_staff(&state, &headers).await?;
    Ok(Json(
        discovery_repository(&state)?
            .scan_batch_jobs(batch_id)
            .await?,
    ))
}

async fn claim_agent_scan_job(
    State(state): State<AppState>,
    headers: axum::http::HeaderMap,
) -> Result<Json<Option<ClaimedScanJob>>, ApiError> {
    let agent = require_agent(&state, &headers).await?;
    Ok(Json(
        discovery_repository(&state)?
            .claim_scan_job(agent.id)
            .await?,
    ))
}

async fn complete_agent_scan_job(
    State(state): State<AppState>,
    headers: axum::http::HeaderMap,
    Path(job_id): Path<Uuid>,
    Json(request): Json<CompleteAgentJobRequest>,
) -> Result<Json<sai_discovery::AgentScanJob>, ApiError> {
    let agent = require_agent(&state, &headers).await?;
    Ok(Json(
        discovery_repository(&state)?
            .complete_scan_job(agent.id, job_id, request.scan_run_id, request.succeeded)
            .await?,
    ))
}

async fn start_agent_scan(
    State(state): State<AppState>,
    headers: axum::http::HeaderMap,
    Json(request): Json<StartScanRequest>,
) -> Result<Json<ScanRun>, ApiError> {
    let agent = require_agent(&state, &headers).await?;
    Ok(Json(
        discovery_repository(&state)?
            .start_scan(agent.id, request.external_run_id, request.started_at)
            .await?,
    ))
}

async fn submit_agent_observations(
    State(state): State<AppState>,
    headers: axum::http::HeaderMap,
    Path(scan_run_id): Path<Uuid>,
    Json(request): Json<SubmitObservationsRequest>,
) -> Result<Json<BatchResult>, ApiError> {
    let agent = require_agent(&state, &headers).await?;
    Ok(Json(
        discovery_repository(&state)?
            .submit_observations(agent.id, scan_run_id, request.observations)
            .await?,
    ))
}

async fn complete_agent_scan(
    State(state): State<AppState>,
    headers: axum::http::HeaderMap,
    Path(scan_run_id): Path<Uuid>,
) -> Result<Json<ScanRun>, ApiError> {
    let agent = require_agent(&state, &headers).await?;
    Ok(Json(
        discovery_repository(&state)?
            .complete_scan(agent.id, scan_run_id)
            .await?,
    ))
}

#[derive(Debug, Deserialize)]
struct QrReasonRequest {
    reason: String,
}

async fn issue_asset_qr(
    State(state): State<AppState>,
    headers: axum::http::HeaderMap,
    Path(asset_id): Path<Uuid>,
    Json(request): Json<QrReasonRequest>,
) -> Result<
    (
        StatusCode,
        [(axum::http::HeaderName, &'static str); 1],
        Json<IssuedQrLabel>,
    ),
    ApiError,
> {
    let actor = require_inventory_manager(&state, &headers).await?;
    let repository = state.inventory.as_ref().ok_or(ApiError::new(
        StatusCode::SERVICE_UNAVAILABLE,
        "inventory service is unavailable",
    ))?;
    let label = repository
        .issue_qr_token(asset_id, actor.id, &request.reason)
        .await?;
    Ok((
        StatusCode::CREATED,
        [(axum::http::header::CACHE_CONTROL, "no-store")],
        Json(label),
    ))
}

#[derive(Debug, Deserialize)]
struct ResolveQrRequest {
    token: String,
}

async fn resolve_qr(
    State(state): State<AppState>,
    headers: axum::http::HeaderMap,
    Json(request): Json<ResolveQrRequest>,
) -> Result<Json<Asset>, ApiError> {
    let _staff = require_staff(&state, &headers).await?;
    let repository = state.inventory.as_ref().ok_or(ApiError::new(
        StatusCode::SERVICE_UNAVAILABLE,
        "inventory service is unavailable",
    ))?;
    Ok(Json(repository.resolve_qr_token(&request.token).await?))
}

async fn revoke_asset_qr(
    State(state): State<AppState>,
    headers: axum::http::HeaderMap,
    Path(asset_id): Path<Uuid>,
    Json(request): Json<QrReasonRequest>,
) -> Result<StatusCode, ApiError> {
    let actor = require_inventory_manager(&state, &headers).await?;
    let repository = state.inventory.as_ref().ok_or(ApiError::new(
        StatusCode::SERVICE_UNAVAILABLE,
        "inventory service is unavailable",
    ))?;
    repository
        .revoke_qr_token(asset_id, actor.id, &request.reason)
        .await?;
    Ok(StatusCode::NO_CONTENT)
}

async fn asset_qr_history(
    State(state): State<AppState>,
    headers: axum::http::HeaderMap,
    Path(asset_id): Path<Uuid>,
) -> Result<Json<Vec<AssetQrEvent>>, ApiError> {
    let _staff = require_staff(&state, &headers).await?;
    let repository = state.inventory.as_ref().ok_or(ApiError::new(
        StatusCode::SERVICE_UNAVAILABLE,
        "inventory service is unavailable",
    ))?;
    Ok(Json(repository.qr_history(asset_id).await?))
}

async fn list_assets(
    State(state): State<AppState>,
    headers: axum::http::HeaderMap,
    Query(query): Query<AssetListQuery>,
) -> Result<Json<Vec<Asset>>, ApiError> {
    let _principal = require_staff(&state, &headers).await?;
    let repository = inventory_repository(&state)?;
    let page = AssetPage {
        limit: query.limit.unwrap_or(50),
        offset: query.offset.unwrap_or(0),
    };
    let assets = repository
        .list_assets(query.search.as_deref(), page)
        .await?;
    Ok(Json(assets))
}

async fn create_asset(
    State(state): State<AppState>,
    headers: axum::http::HeaderMap,
    Json(input): Json<CreateAsset>,
) -> Result<(StatusCode, Json<Asset>), ApiError> {
    let principal = require_staff(&state, &headers).await?;
    if !principal.role.can_manage_inventory() {
        return Err(ApiError::new(
            StatusCode::FORBIDDEN,
            "inventory management permission required",
        ));
    }
    let asset = inventory_repository(&state)?
        .create_asset(input, staff_actor(&principal))
        .await?;
    Ok((StatusCode::CREATED, Json(asset)))
}

async fn get_asset(
    State(state): State<AppState>,
    headers: axum::http::HeaderMap,
    Path(asset_id): Path<Uuid>,
) -> Result<Json<Asset>, ApiError> {
    let _principal = require_staff(&state, &headers).await?;
    Ok(Json(
        inventory_repository(&state)?.get_asset(asset_id).await?,
    ))
}

async fn asset_history(
    State(state): State<AppState>,
    headers: axum::http::HeaderMap,
    Path(asset_id): Path<Uuid>,
) -> Result<Json<Vec<AssetHistoryEntry>>, ApiError> {
    let _principal = require_staff(&state, &headers).await?;
    Ok(Json(inventory_repository(&state)?.history(asset_id).await?))
}

async fn asset_maintenance_history(
    State(state): State<AppState>,
    headers: axum::http::HeaderMap,
    Path(asset_id): Path<Uuid>,
) -> Result<Json<Vec<AssetMaintenanceRecord>>, ApiError> {
    let _principal = require_staff(&state, &headers).await?;
    Ok(Json(
        inventory_repository(&state)?
            .maintenance_history(asset_id)
            .await?,
    ))
}

async fn record_asset_maintenance(
    State(state): State<AppState>,
    headers: axum::http::HeaderMap,
    Path(asset_id): Path<Uuid>,
    Json(request): Json<CreateMaintenanceRecord>,
) -> Result<(StatusCode, Json<AssetMaintenanceRecord>), ApiError> {
    let principal = require_staff(&state, &headers).await?;
    if !principal.role.can_update_condition() {
        return Err(ApiError::new(
            StatusCode::FORBIDDEN,
            "asset maintenance permission required",
        ));
    }
    let record = inventory_repository(&state)?
        .record_maintenance(asset_id, request, principal.id)
        .await?;
    Ok((StatusCode::CREATED, Json(record)))
}

#[derive(Debug, Deserialize)]
struct UpdateLocationRequest {
    mutation_id: Uuid,
    location: String,
    reason: String,
    expected_updated_at: chrono::DateTime<chrono::Utc>,
}

async fn update_location(
    State(state): State<AppState>,
    headers: axum::http::HeaderMap,
    Path(asset_id): Path<Uuid>,
    Json(request): Json<UpdateLocationRequest>,
) -> Result<Json<Asset>, ApiError> {
    let actor = require_staff(&state, &headers).await?;
    if !actor.role.can_update_condition() {
        return Err(ApiError::new(
            StatusCode::FORBIDDEN,
            "asset update permission required",
        ));
    }
    let repository = state.inventory.as_ref().ok_or(ApiError::new(
        StatusCode::SERVICE_UNAVAILABLE,
        "inventory service is unavailable",
    ))?;
    Ok(Json(
        repository
            .change_location(
                asset_id,
                &request.location,
                &request.reason,
                staff_actor(&actor),
                request.expected_updated_at,
                request.mutation_id,
            )
            .await?,
    ))
}

async fn update_condition(
    State(state): State<AppState>,
    headers: axum::http::HeaderMap,
    Path(asset_id): Path<Uuid>,
    Json(request): Json<UpdateConditionRequest>,
) -> Result<Json<Asset>, ApiError> {
    let principal = require_staff(&state, &headers).await?;
    if !principal.role.can_update_condition() {
        return Err(ApiError::new(
            StatusCode::FORBIDDEN,
            "condition update permission required",
        ));
    }
    let asset = inventory_repository(&state)?
        .change_condition(
            asset_id,
            request.condition,
            &request.reason,
            staff_actor(&principal),
            request.expected_updated_at,
            request.mutation_id,
        )
        .await?;
    Ok(Json(asset))
}

async fn update_lifecycle(
    State(state): State<AppState>,
    headers: axum::http::HeaderMap,
    Path(asset_id): Path<Uuid>,
    Json(request): Json<UpdateLifecycleRequest>,
) -> Result<Json<Asset>, ApiError> {
    let principal = require_staff(&state, &headers).await?;
    if !principal.role.can_update_condition() {
        return Err(ApiError::new(
            StatusCode::FORBIDDEN,
            "lifecycle update permission required",
        ));
    }
    let asset = inventory_repository(&state)?
        .change_lifecycle(
            asset_id,
            request.lifecycle,
            &request.reason,
            staff_actor(&principal),
            request.expected_updated_at,
            request.mutation_id,
        )
        .await?;
    Ok(Json(asset))
}

fn build_router(state: AppState) -> Router {
    Router::new()
        .route("/api/v1/auth/login", post(login))
        .route("/api/v1/auth/logout", post(logout))
        .route("/api/v1/auth/me", get(current_staff))
        .route("/api/v1/staff", get(list_staff).post(create_staff))
        .route("/api/v1/staff/{staff_id}/role", patch(change_staff_role))
        .route(
            "/api/v1/staff/{staff_id}/deactivate",
            post(deactivate_staff),
        )
        .route("/api/v1/staff/{staff_id}/history", get(staff_history))
        .route(
            "/api/v1/reports/exports",
            get(list_report_exports).post(record_report_export),
        )
        .route(
            "/api/v1/reports/schedules",
            get(list_report_schedules).post(create_report_schedule),
        )
        .route(
            "/api/v1/reports/schedules/{schedule_id}/enabled",
            patch(set_report_schedule_enabled),
        )
        .route(
            "/api/v1/reports/scheduled-runs",
            get(list_scheduled_report_runs),
        )
        .route(
            "/api/v1/reports/scheduled-runs/{run_id}",
            get(get_scheduled_report_run),
        )
        .route(
            "/api/v1/reports/archive-access",
            get(list_scheduled_report_access),
        )
        .route("/api/v1/reports/trends", get(operational_trends))
        .route("/api/v1/notifications", get(list_notifications))
        .route(
            "/api/v1/notifications/{notification_id}/read",
            post(mark_notification_read),
        )
        .route("/api/v1/audit/findings", get(audit_findings))
        .route(
            "/api/v1/audit/runs",
            get(list_audit_runs).post(create_audit_run),
        )
        .route("/api/v1/audit/runs/{run_id}", get(get_audit_run))
        .route(
            "/api/v1/audit/findings/workflow",
            post(update_audit_finding_workflow),
        )
        .route("/api/v1/audit/exceptions", post(set_finding_exception))
        .route(
            "/api/v1/audit/exceptions/{finding_key}",
            get(get_finding_exception),
        )
        .route(
            "/api/v1/audit/exceptions/{finding_key}/history",
            get(get_finding_exception_history),
        )
        .route(
            "/api/v1/audit/exceptions/{finding_key}/revoke",
            post(revoke_finding_exception),
        )
        .route(
            "/api/v1/audit/duplicates/review",
            post(review_duplicate_finding),
        )
        .route(
            "/api/v1/audit/duplicates/{finding_key}",
            get(get_duplicate_investigation),
        )
        .route(
            "/api/v1/audit/duplicates/{finding_key}/evidence",
            get(get_duplicate_candidate_evidence),
        )
        .route(
            "/api/v1/audit/duplicates/{finding_key}/history",
            get(get_duplicate_investigation_history),
        )
        .route(
            "/api/v1/audit/findings/{finding_key}/workflow",
            get(get_audit_finding_workflow),
        )
        .route(
            "/api/v1/audit/findings/{finding_key}/history",
            get(get_audit_finding_history),
        )
        .route("/api/v1/agents/batch", post(enroll_agents))
        .route("/api/v1/agents", get(list_agents).post(enroll_agent))
        .route("/api/v1/agents/{agent_id}/revoke", post(revoke_agent))
        .route(
            "/api/v1/agents/{agent_id}/link",
            post(link_agent).delete(unlink_agent),
        )
        .route(
            "/api/v1/agents/{agent_id}/link-history",
            get(agent_link_history),
        )
        .route(
            "/api/v1/agents/{agent_id}/observations",
            get(agent_observations),
        )
        .route(
            "/api/v1/scan-batches",
            get(list_scan_batches).post(create_scan_batch),
        )
        .route("/api/v1/scan-batches/{batch_id}/jobs", get(scan_batch_jobs))
        .route("/api/v1/agent/jobs/next", post(claim_agent_scan_job))
        .route(
            "/api/v1/agent/jobs/{job_id}/complete",
            post(complete_agent_scan_job),
        )
        .route("/api/v1/scans", get(list_scan_runs))
        .route(
            "/api/v1/scans/{scan_run_id}/observations",
            get(scan_run_observations),
        )
        .route("/api/v1/agent/scans", post(start_agent_scan))
        .route(
            "/api/v1/agent/scans/{scan_run_id}/observations",
            post(submit_agent_observations),
        )
        .route(
            "/api/v1/agent/scans/{scan_run_id}/complete",
            post(complete_agent_scan),
        )
        .route("/api/v1/constellation", get(constellation))
        .route(
            "/api/v1/inventory/assets",
            get(list_assets).post(create_asset),
        )
        .route("/api/v1/inventory/assets/{asset_id}", get(get_asset))
        .route(
            "/api/v1/inventory/assets/{asset_id}/history",
            get(asset_history),
        )
        .route(
            "/api/v1/inventory/assets/{asset_id}/maintenance",
            get(asset_maintenance_history).post(record_asset_maintenance),
        )
        .route(
            "/api/v1/inventory/assets/{asset_id}/condition",
            patch(update_condition),
        )
        .route(
            "/api/v1/inventory/assets/{asset_id}/location",
            patch(update_location),
        )
        .route(
            "/api/v1/inventory/assets/{asset_id}/lifecycle",
            patch(update_lifecycle),
        )
        .route(
            "/api/v1/inventory/assets/{asset_id}/qr",
            post(issue_asset_qr).delete(revoke_asset_qr),
        )
        .route(
            "/api/v1/inventory/assets/{asset_id}/qr/history",
            get(asset_qr_history),
        )
        .route("/api/v1/qr/resolve", post(resolve_qr))
        .route("/health/live", get(liveness))
        .route("/health/ready", get(readiness))
        .route("/metrics", get(metrics))
        .route("/api/v1/system/modules", get(list_modules))
        .route("/api/v1/sync/status", get(sync_status))
        .route(
            "/api/v1/sync/recover-stream",
            axum::routing::post(recover_sync_stream),
        )
        .with_state(state)
}

/// Start the HTTP service and shut modules down gracefully when the process stops.
pub async fn run(config: ServerConfig) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    let granted = [
        Capability::ReadConfiguration,
        Capability::PublishEvents,
        Capability::SubscribeEvents,
        Capability::RegisterHttpRoutes,
        Capability::WriteInventory,
        Capability::ManageIdentity,
        Capability::ManageDiscoveryAgents,
        Capability::RunAudits,
    ]
    .into_iter()
    .collect();

    let mut modules: Vec<Box<dyn KernelModule>> = vec![Box::new(SystemModule::new())];
    let mut identity_repository = None;
    let mut inventory_repository = None;
    let mut discovery_repository = None;
    let mut audit_repository = None;
    let mut sync_repository = None;
    if let Some(database_url) = config.database_url.clone() {
        let inventory = PgInventoryRepository::connect(&database_url).await?;
        modules.push(Box::new(InventoryModule::new(inventory.clone())));
        inventory_repository = Some(inventory);

        let identity = PgIdentityRepository::connect(&database_url).await?;
        if let (Ok(email), Ok(password)) = (
            env::var("SAI_BOOTSTRAP_ADMIN_EMAIL"),
            env::var("SAI_BOOTSTRAP_ADMIN_PASSWORD"),
        ) {
            let display_name = env::var("SAI_BOOTSTRAP_ADMIN_NAME")
                .unwrap_or_else(|_| "School Administrator".to_owned());
            if identity
                .bootstrap_first_administrator(&email, &display_name, &password)
                .await?
            {
                info!("first administrator account bootstrapped");
            }
        }
        modules.push(Box::new(IdentityModule::new(identity.clone())));
        identity_repository = Some(identity);

        let discovery = PgDiscoveryRepository::connect(&database_url).await?;
        modules.push(Box::new(DiscoveryModule::new(discovery.clone())));
        discovery_repository = Some(discovery);

        let sync = PgSyncRepository::connect(&database_url).await?;
        sync_repository = Some(sync);

        let audit = PgAuditRepository::connect(&database_url).await?;
        modules.push(Box::new(AuditModule::new(audit.clone())));
        audit_repository = Some(audit);
    }

    let mut kernel = ModuleOrchestrator::new(modules, &granted)?;
    kernel.start().await?;

    let state = AppState {
        kernel: Arc::new(Mutex::new(kernel)),
        started_at: Instant::now(),
        identity: identity_repository,
        inventory: inventory_repository,
        discovery: discovery_repository,
        audit: audit_repository,
        sync: sync_repository,
    };
    let app = build_router(state.clone());
    let (sync_shutdown_tx, sync_shutdown_rx) = oneshot::channel::<()>();
    let sync_task = state.sync.clone().map(|sync| {
        tokio::spawn(async move {
            let mut shutdown = sync_shutdown_rx;
            let mut ticker = tokio::time::interval(std::time::Duration::from_secs(1));
            'worker: loop {
                tokio::select! {
                    _ = &mut shutdown => {
                        info!("domain event consumer stopped");
                        break;
                    }
                    _ = ticker.tick() => {
                        for _ in 0..100 {
                            // Do not cancel an in-flight database transaction.
                            // Check the stop signal between individual events.
                            if shutdown.try_recv().is_ok() {
                                info!("domain event consumer stopped between transactions");
                                break 'worker;
                            }
                            match sync.process_next("local_archive").await {
                                Ok(Some(_event)) => {}
                                Ok(None) => break,
                                Err(error) => {
                                    warn!(%error, "domain event consumer paused; event remains pending");
                                    break;
                                }
                            }
                        }
                    }
                }
            }
        })
    });
    let scheduler_task = state.audit.clone().map(|audit| {
        tokio::spawn(async move {
            let mut ticker = tokio::time::interval(std::time::Duration::from_secs(30));
            loop {
                ticker.tick().await;
                for _ in 0..5 {
                    match audit.execute_one_due_report().await {
                        Ok(Some(run)) if run.status == "failed" => warn!(run_id = %run.id, "scheduled report failed; archive contains a safe diagnostic"),
                        Ok(Some(run)) => info!(run_id = %run.id, "scheduled report archived"),
                        Ok(None) => break,
                        Err(error) => {
                            warn!(%error, "scheduled report execution failed");
                            break;
                        },
                    }
                }
            }
        })
    });

    let listener = TcpListener::bind(config.bind_address).await?;
    info!(
        address = %listener.local_addr()?,
        "School Asset Intelligence server listening"
    );

    let result = axum::serve(listener, app)
        .with_graceful_shutdown(shutdown_signal())
        .await;

    // Stop the consumer cooperatively. If shutdown arrives during a database
    // transaction, process_next is allowed to commit or roll back before this
    // task exits; unprocessed events remain durable in PostgreSQL.
    let _ = sync_shutdown_tx.send(());
    if let Some(task) = scheduler_task {
        task.abort();
    }
    if let Some(task) = sync_task
        && let Err(error) = task.await
    {
        warn!(%error, "domain event consumer task did not stop cleanly");
    }
    let shutdown_result = state.kernel.lock().await.shutdown().await;
    if let Err(errors) = shutdown_result {
        for error in errors {
            warn!(%error, "module shutdown reported an error");
        }
    }

    result?;
    Ok(())
}

async fn shutdown_signal() {
    if let Err(error) = tokio::signal::ctrl_c().await {
        warn!(%error, "failed to install Ctrl-C handler");
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::body::to_bytes;
    use tower::ServiceExt;

    async fn test_app() -> Router {
        let granted = [Capability::ReadConfiguration].into_iter().collect();
        let mut kernel =
            ModuleOrchestrator::new(vec![Box::new(SystemModule::new())], &granted).unwrap();
        kernel.start().await.unwrap();
        build_router(AppState {
            kernel: Arc::new(Mutex::new(kernel)),
            started_at: Instant::now(),
            identity: None,
            inventory: None,
            discovery: None,
            audit: None,
            sync: None,
        })
    }

    async fn database_test_app(database_url: &str) -> (Router, String, String) {
        let identity = PgIdentityRepository::connect(database_url).await.unwrap();
        let inventory = PgInventoryRepository::connect(database_url).await.unwrap();
        let discovery = PgDiscoveryRepository::connect(database_url).await.unwrap();
        let sync = PgSyncRepository::connect(database_url).await.unwrap();
        let audit = PgAuditRepository::connect(database_url).await.unwrap();
        let email = "integration-admin@school.test".to_owned();
        let password = "Integration-Only-Password-2026!".to_owned();

        assert!(
            identity
                .bootstrap_first_administrator(&email, "Integration Test Admin", &password)
                .await
                .unwrap()
        );

        let granted = [Capability::ReadConfiguration].into_iter().collect();
        let mut kernel =
            ModuleOrchestrator::new(vec![Box::new(SystemModule::new())], &granted).unwrap();
        kernel.start().await.unwrap();

        let app = build_router(AppState {
            kernel: Arc::new(Mutex::new(kernel)),
            started_at: Instant::now(),
            identity: Some(identity),
            inventory: Some(inventory),
            discovery: Some(discovery),
            audit: Some(audit),
            sync: Some(sync),
        });
        (app, email, password)
    }

    #[test]
    fn constellation_groups_registered_assets_by_department_and_location() {
        let now = chrono::Utc::now();
        let make_asset = |id, code: &str, department: &str, location: &str| Asset {
            id,
            asset_code: code.into(),
            name: format!("Laptop {code}"),
            category: "Laptop".into(),
            manufacturer: None,
            model: None,
            department: department.into(),
            location: location.into(),
            condition: AssetCondition::Good,
            lifecycle: AssetLifecycle::Active,
            created_at: now,
            updated_at: now,
        };

        let snapshot = build_constellation(
            vec![
                make_asset(Uuid::new_v4(), "LAB-001", "Computer Science", "Lab A"),
                make_asset(Uuid::new_v4(), "LAB-002", "Computer Science", "Lab A"),
                make_asset(Uuid::new_v4(), "LAB-003", "Electrical Engineering", "Lab B"),
            ],
            Vec::new(),
            Vec::new(),
        );

        assert_eq!(snapshot.total_assets, 3);
        assert_eq!(snapshot.groups.len(), 2);
        assert_eq!(snapshot.groups[0].nodes.len(), 2);
        assert_eq!(snapshot.groups[0].nodes[0].node_kind, "registered_asset");
    }

    #[test]
    fn constellation_keeps_discovery_candidates_distinct_from_assets() {
        let candidate = LatestAgentObservation {
            agent_id: Uuid::new_v4(),
            agent_name: "CS-LAB-001".into(),
            department: "Computer Science".into(),
            location: "ICT Laboratory".into(),
            observed_at: chrono::Utc::now(),
            hostname: "CS-LAB-001".into(),
            manufacturer: None,
            model: None,
            os_name: Some("Windows".into()),
            os_version: Some("11".into()),
            cpu_name: Some("Test CPU".into()),
            memory_bytes: 16 * 1024 * 1024 * 1024,
            storage_bytes: 512 * 1024 * 1024 * 1024,
            last_seen_at: Some(chrono::Utc::now()),
        };

        let snapshot = build_constellation(Vec::new(), vec![candidate], Vec::new());
        assert_eq!(snapshot.registered_assets, 0);
        assert_eq!(snapshot.discovered_candidates, 1);
        assert_eq!(snapshot.groups.len(), 1);
        assert_eq!(
            snapshot.groups[0].nodes[0].node_kind,
            "discovered_candidate"
        );
        assert!(snapshot.groups[0].nodes[0].asset_code.is_none());
        assert_eq!(
            snapshot.groups[0].nodes[0].hostname.as_deref(),
            Some("CS-LAB-001")
        );
    }

    #[test]
    fn constellation_marks_linked_devices_missing_after_seven_days() {
        let now = chrono::Utc::now();
        let asset_id = Uuid::new_v4();
        let asset = Asset {
            id: asset_id,
            asset_code: "LAB-OLD-001".into(),
            name: "Older laptop".into(),
            category: "Laptop".into(),
            manufacturer: None,
            model: None,
            department: "Computer Science".into(),
            location: "ICT Laboratory".into(),
            condition: AssetCondition::Good,
            lifecycle: AssetLifecycle::Active,
            created_at: now,
            updated_at: now,
        };
        let linked = LinkedAgentObservation {
            asset_id,
            agent_id: Uuid::new_v4(),
            agent_name: "LAB-OLD-001".into(),
            observed_at: Some(now - chrono::Duration::days(8)),
            hostname: Some("LAB-OLD-001".into()),
            manufacturer: None,
            model: None,
            os_name: None,
            os_version: None,
            cpu_name: None,
            memory_bytes: None,
            storage_bytes: None,
            last_seen_at: Some(now - chrono::Duration::days(8)),
            revoked_at: None,
        };

        let snapshot = build_constellation(vec![asset], Vec::new(), vec![linked]);
        assert_eq!(snapshot.missing_devices, 1);
        assert_eq!(snapshot.stale_devices, 0);
        assert_eq!(snapshot.groups[0].nodes[0].discovery_state, Some("missing"));
        assert_eq!(
            snapshot.groups[0].nodes[0].hostname.as_deref(),
            Some("LAB-OLD-001")
        );
    }

    #[tokio::test]
    async fn auth_endpoint_reports_backend_unavailable_without_database() {
        let response = test_app()
            .await
            .oneshot(
                axum::http::Request::builder()
                    .uri("/api/v1/auth/me")
                    .header(axum::http::header::AUTHORIZATION, "Bearer example-token")
                    .body(axum::body::Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();

        assert_eq!(response.status(), StatusCode::SERVICE_UNAVAILABLE);
    }

    #[tokio::test]
    async fn liveness_endpoint_reports_process_health() {
        let response = test_app()
            .await
            .oneshot(
                axum::http::Request::builder()
                    .uri("/health/live")
                    .body(axum::body::Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();

        assert_eq!(response.status(), StatusCode::OK);
    }

    #[tokio::test]
    async fn readiness_endpoint_reports_ready_modules() {
        let response = test_app()
            .await
            .oneshot(
                axum::http::Request::builder()
                    .uri("/health/ready")
                    .body(axum::body::Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();

        assert_eq!(response.status(), StatusCode::OK);
        let body = to_bytes(response.into_body(), usize::MAX).await.unwrap();
        let payload: serde_json::Value = serde_json::from_slice(&body).unwrap();
        assert_eq!(payload["status"], "ready");
        assert_eq!(payload["modules"][0]["module_id"], "system");
    }

    #[tokio::test]
    async fn metrics_endpoint_exposes_runtime_gauges() {
        let response = test_app()
            .await
            .oneshot(
                axum::http::Request::builder()
                    .uri("/metrics")
                    .body(axum::body::Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();

        assert_eq!(response.status(), StatusCode::OK);
        let body = to_bytes(response.into_body(), usize::MAX).await.unwrap();
        let payload = String::from_utf8(body.to_vec()).unwrap();
        assert!(payload.contains("sai_modules_registered 1"));
        assert!(payload.contains("sai_modules_ready 1"));
    }

    #[tokio::test]
    async fn module_endpoint_lists_registered_runtime_modules() {
        let response = test_app()
            .await
            .oneshot(
                axum::http::Request::builder()
                    .uri("/api/v1/system/modules")
                    .body(axum::body::Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();

        assert_eq!(response.status(), StatusCode::OK);
        let body = to_bytes(response.into_body(), usize::MAX).await.unwrap();
        let payload: serde_json::Value = serde_json::from_slice(&body).unwrap();
        assert_eq!(payload[0]["state"], "ready");
    }

    #[tokio::test]
    async fn database_backed_inventory_qr_staff_and_report_api_round_trip() {
        let Ok(database_url) = env::var("SAI_API_TEST_DATABASE_URL") else {
            return;
        };
        let (app, email, password) = database_test_app(&database_url).await;

        let login_response = app
            .clone()
            .oneshot(
                axum::http::Request::builder()
                    .method("POST")
                    .uri("/api/v1/auth/login")
                    .header(axum::http::header::CONTENT_TYPE, "application/json")
                    .body(axum::body::Body::from(
                        json!({"email": email, "password": password}).to_string(),
                    ))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(login_response.status(), StatusCode::OK);
        let login_body = to_bytes(login_response.into_body(), usize::MAX)
            .await
            .unwrap();
        let login_payload: serde_json::Value = serde_json::from_slice(&login_body).unwrap();
        let access_token = login_payload["access_token"]
            .as_str()
            .expect("login response must contain an access token")
            .to_owned();
        let authorization = format!("Bearer {access_token}");

        let me_response = app
            .clone()
            .oneshot(
                axum::http::Request::builder()
                    .uri("/api/v1/auth/me")
                    .header(axum::http::header::AUTHORIZATION, authorization.as_str())
                    .body(axum::body::Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(me_response.status(), StatusCode::OK);

        let asset_code = format!("API-{}", Uuid::new_v4().simple());
        let create_response = app
            .clone()
            .oneshot(
                axum::http::Request::builder()
                    .method("POST")
                    .uri("/api/v1/inventory/assets")
                    .header(axum::http::header::AUTHORIZATION, authorization.as_str())
                    .header(axum::http::header::CONTENT_TYPE, "application/json")
                    .body(axum::body::Body::from(
                        json!({
                            "asset_code": asset_code.clone(),
                            "name": "API integration laptop",
                            "category": "Laptop",
                            "manufacturer": "Test Manufacturer",
                            "model": "CI Test Model",
                            "department": "Information Technology",
                            "location": "Integration Lab",
                            "condition": "good",
                            "reason": "Automated API integration test"
                        })
                        .to_string(),
                    ))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(create_response.status(), StatusCode::CREATED);
        let create_body = to_bytes(create_response.into_body(), usize::MAX)
            .await
            .unwrap();
        let created_asset: serde_json::Value = serde_json::from_slice(&create_body).unwrap();
        let asset_id = created_asset["id"]
            .as_str()
            .expect("created asset must contain an id")
            .to_owned();
        assert_eq!(
            created_asset["asset_code"].as_str(),
            Some(asset_code.as_str())
        );

        let list_response = app
            .clone()
            .oneshot(
                axum::http::Request::builder()
                    .uri(format!("/api/v1/inventory/assets?search={asset_code}"))
                    .header(axum::http::header::AUTHORIZATION, authorization.as_str())
                    .body(axum::body::Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(list_response.status(), StatusCode::OK);
        let list_body = to_bytes(list_response.into_body(), usize::MAX)
            .await
            .unwrap();
        let listed_assets: serde_json::Value = serde_json::from_slice(&list_body).unwrap();
        assert!(
            listed_assets
                .as_array()
                .unwrap()
                .iter()
                .any(|asset| asset["asset_code"].as_str() == Some(asset_code.as_str()))
        );

        let qr_response = app
            .clone()
            .oneshot(
                axum::http::Request::builder()
                    .method("POST")
                    .uri(format!("/api/v1/inventory/assets/{asset_id}/qr"))
                    .header(axum::http::header::AUTHORIZATION, authorization.as_str())
                    .header(axum::http::header::CONTENT_TYPE, "application/json")
                    .body(axum::body::Body::from(
                        json!({"reason": "Automated API integration test"}).to_string(),
                    ))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(qr_response.status(), StatusCode::CREATED);
        let qr_body = to_bytes(qr_response.into_body(), usize::MAX).await.unwrap();
        let qr_payload: serde_json::Value = serde_json::from_slice(&qr_body).unwrap();
        let qr_token = qr_payload["token"]
            .as_str()
            .expect("issued QR label must contain a token")
            .to_owned();

        let resolve_response = app
            .clone()
            .oneshot(
                axum::http::Request::builder()
                    .method("POST")
                    .uri("/api/v1/qr/resolve")
                    .header(axum::http::header::AUTHORIZATION, authorization.as_str())
                    .header(axum::http::header::CONTENT_TYPE, "application/json")
                    .body(axum::body::Body::from(
                        json!({"token": qr_token}).to_string(),
                    ))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(resolve_response.status(), StatusCode::OK);
        let resolve_body = to_bytes(resolve_response.into_body(), usize::MAX)
            .await
            .unwrap();
        let resolved_asset: serde_json::Value = serde_json::from_slice(&resolve_body).unwrap();
        assert_eq!(resolved_asset["id"].as_str(), Some(asset_id.as_str()));

        let staff_response = app
            .clone()
            .oneshot(
                axum::http::Request::builder()
                    .uri("/api/v1/staff")
                    .header(axum::http::header::AUTHORIZATION, authorization.as_str())
                    .body(axum::body::Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(staff_response.status(), StatusCode::OK);

        let trends_response = app
            .clone()
            .oneshot(
                axum::http::Request::builder()
                    .uri("/api/v1/reports/trends")
                    .header(axum::http::header::AUTHORIZATION, authorization.as_str())
                    .body(axum::body::Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(trends_response.status(), StatusCode::OK);

        let findings_response = app
            .oneshot(
                axum::http::Request::builder()
                    .uri("/api/v1/audit/findings")
                    .header(axum::http::header::AUTHORIZATION, authorization.as_str())
                    .body(axum::body::Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(findings_response.status(), StatusCode::OK);
    }
}
