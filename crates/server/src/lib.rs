//! HTTP host for the School Asset Intelligence kernel.

pub mod config;

use std::{net::SocketAddr, sync::Arc, time::Instant};

use axum::{
    extract::State,
    http::StatusCode,
    routing::{get, post},
    Json, Router,
};
use sai_contracts::{Capability, ModuleId, ModuleManifest};
use sai_identity::{IssuedSession, PgIdentityRepository, StaffPrincipal};
use sai_inventory::PgInventoryRepository;
use sai_kernel::{
    module::{KernelModule, ModuleError, ModuleHealth, ModuleState},
    ModuleOrchestrator,
};
use serde::{Deserialize, Serialize};
use std::env;
use tokio::{net::TcpListener, sync::Mutex};
use tracing::{info, warn};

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
    database_url: String,
    repository: Option<PgInventoryRepository>,
}

impl InventoryModule {
    fn new(database_url: String) -> Self {
        Self {
            manifest: ModuleManifest {
                id: ModuleId("inventory".into()),
                name: "Inventory Persistence".into(),
                version: env!("CARGO_PKG_VERSION").into(),
                core_api_version: sai_kernel::CORE_API_VERSION.into(),
                required_capabilities: vec![Capability::ReadConfiguration, Capability::WriteInventory],
                dependencies: vec![ModuleId("system".into())],
            },
            database_url,
            repository: None,
        }
    }
}

#[async_trait::async_trait]
impl KernelModule for InventoryModule {
    fn manifest(&self) -> &ModuleManifest {
        &self.manifest
    }

    async fn initialize(&mut self) -> Result<(), ModuleError> {
        let repository = PgInventoryRepository::connect(&self.database_url)
            .await
            .map_err(|error| ModuleError::Initialization(error.to_string()))?;
        self.repository = Some(repository);
        info!("inventory persistence initialized and migrations applied");
        Ok(())
    }

    async fn start(&mut self) -> Result<(), ModuleError> {
        if self.repository.is_none() {
            return Err(ModuleError::Startup("inventory database is not initialized".into()));
        }
        info!("inventory persistence started");
        Ok(())
    }

    async fn health(&self) -> ModuleHealth {
        if self.repository.is_some() {
            ModuleHealth::new(ModuleState::Ready)
        } else {
            ModuleHealth::with_message(
                ModuleState::Failed,
                "inventory database connection is unavailable",
            )
        }
    }

    async fn shutdown(&mut self) -> Result<(), ModuleError> {
        self.repository = None;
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
        if ready { StatusCode::OK } else { StatusCode::SERVICE_UNAVAILABLE },
        Json(response),
    )
}

async fn list_modules(State(state): State<AppState>) -> Json<Vec<ModuleStatusDto>> {
    let kernel = state.kernel.lock().await;
    Json(module_statuses(&kernel))
}

async fn metrics(State(state): State<AppState>) -> (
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


#[derive(Debug, Deserialize)]
struct LoginRequest {
    email: String,
    password: String,
}

#[derive(Debug, Serialize)]
struct LoginResponse {
    access_token: String,
    token_type: &'static str,
    expires_at: chrono::DateTime<chrono::Utc>,
    staff: StaffPrincipal,
}

impl From<IssuedSession> for LoginResponse {
    fn from(session: IssuedSession) -> Self {
        Self {
            access_token: session.token,
            token_type: "Bearer",
            expires_at: session.expires_at,
            staff: session.principal,
        }
    }
}

fn bearer_token(headers: &axum::http::HeaderMap) -> Option<&str> {
    let value = headers.get(axum::http::header::AUTHORIZATION)?.to_str().ok()?;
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
) -> Result<Json<LoginResponse>, StatusCode> {
    let repository = state.identity.as_ref().ok_or(StatusCode::SERVICE_UNAVAILABLE)?;
    let session = repository
        .login(&request.email, &request.password)
        .await
        .map_err(|_| StatusCode::UNAUTHORIZED)?;
    Ok(Json(session.into()))
}

async fn logout(
    State(state): State<AppState>,
    headers: axum::http::HeaderMap,
) -> StatusCode {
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
    let repository = state.identity.as_ref().ok_or(StatusCode::SERVICE_UNAVAILABLE)?;
    let token = bearer_token(&headers).ok_or(StatusCode::UNAUTHORIZED)?;
    let principal = repository
        .authenticate_session(token)
        .await
        .map_err(|_| StatusCode::UNAUTHORIZED)?;
    Ok(Json(principal))
}

fn build_router(state: AppState) -> Router {
    Router::new()
        .route("/api/v1/auth/login", post(login))
        .route("/api/v1/auth/logout", post(logout))
        .route("/api/v1/auth/me", get(current_staff))
        .route("/health/live", get(liveness))
        .route("/health/ready", get(readiness))
        .route("/metrics", get(metrics))
        .route("/api/v1/system/modules", get(list_modules))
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
    ]
    .into_iter()
    .collect();

    let mut modules: Vec<Box<dyn KernelModule>> = vec![Box::new(SystemModule::new())];
    let mut identity_repository = None;
    if let Some(database_url) = config.database_url.clone() {
        modules.push(Box::new(InventoryModule::new(database_url.clone())));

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
    }

    let mut kernel = ModuleOrchestrator::new(modules, &granted)?;
    kernel.start().await?;

    let state = AppState {
        kernel: Arc::new(Mutex::new(kernel)),
        started_at: Instant::now(),
        identity: identity_repository,
    };
    let app = build_router(state.clone());

    let listener = TcpListener::bind(config.bind_address).await?;
    info!(
        address = %listener.local_addr()?,
        "School Asset Intelligence server listening"
    );

    let result = axum::serve(listener, app)
        .with_graceful_shutdown(shutdown_signal())
        .await;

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
        let mut kernel = ModuleOrchestrator::new(
            vec![Box::new(SystemModule::new())],
            &granted,
        )
        .unwrap();
        kernel.start().await.unwrap();
        build_router(AppState {
            kernel: Arc::new(Mutex::new(kernel)),
            started_at: Instant::now(),
            identity: None,
        })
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
}
