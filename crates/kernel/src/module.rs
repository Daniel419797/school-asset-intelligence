//! Lifecycle contract for built-in kernel modules.

use async_trait::async_trait;
use thiserror::Error;

use sai_contracts::ModuleManifest;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ModuleState {
    Registered,
    Initializing,
    Initialized,
    Starting,
    Ready,
    Degraded,
    Failed,
    Stopping,
    Stopped,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ModuleHealth {
    pub state: ModuleState,
    pub message: Option<String>,
}

impl ModuleHealth {
    pub fn new(state: ModuleState) -> Self {
        Self {
            state,
            message: None,
        }
    }

    pub fn with_message(state: ModuleState, message: impl Into<String>) -> Self {
        Self {
            state,
            message: Some(message.into()),
        }
    }

    pub fn is_ready(&self) -> bool {
        self.state == ModuleState::Ready
    }
}

#[derive(Debug, Error)]
pub enum ModuleError {
    #[error("module initialization failed: {0}")]
    Initialization(String),
    #[error("module startup failed: {0}")]
    Startup(String),
    #[error("module shutdown failed: {0}")]
    Shutdown(String),
}

#[async_trait]
pub trait KernelModule: Send + Sync {
    fn manifest(&self) -> &ModuleManifest;
    async fn initialize(&mut self) -> Result<(), ModuleError>;
    async fn start(&mut self) -> Result<(), ModuleError>;
    async fn health(&self) -> ModuleHealth;
    async fn shutdown(&mut self) -> Result<(), ModuleError>;
}
