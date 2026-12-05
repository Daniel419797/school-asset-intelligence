//! HTTP host for the School Asset Intelligence kernel.

pub mod config;

use std::{net::SocketAddr, sync::Arc};

use axum::{
    extract::State,
    http::StatusCode,
    routing::get,
    Json, Router,
};
use sai_contracts::{Capability, ModuleId, ModuleManifest};
use sai_kernel::{
    module::{KernelModule, ModuleError, ModuleHealth, ModuleState},
    ModuleOrchestrator,
};
use serde::Serialize;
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

fn build_router(state: AppState) -> Router {
    Router::new()
        .route("/health/live", get(liveness))
        .route("/health/ready", get(readiness))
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
    ]
    .into_iter()
    .collect();

    let mut kernel = ModuleOrchestrator::new(
        vec![Box::new(SystemModule::new())],
        &granted,
    )?;
    kernel.start().await?;

    let state = AppState {
        kernel: Arc::new(Mutex::new(kernel)),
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
        })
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
