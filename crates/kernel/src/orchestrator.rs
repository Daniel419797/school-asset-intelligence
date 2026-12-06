//! Coordinates built-in module initialization, startup, health and shutdown.
//!
//! The orchestrator is deliberately sequential in this first release. The
//! dependency graph defines a deterministic order, making failures predictable
//! and shutdown safe. Parallel startup can be considered only after real
//! module dependencies and resource contention are understood.

use std::collections::{HashMap, HashSet};

use sai_contracts::{Capability, ModuleId, ModuleManifest};
use thiserror::Error;

use crate::{
    ModuleRegistry, RegistryError,
    module::{KernelModule, ModuleError, ModuleHealth, ModuleState},
};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ModuleRuntimeStatus {
    pub module_id: ModuleId,
    pub state: ModuleState,
    pub health_message: Option<String>,
}

#[derive(Debug, Error)]
pub enum OrchestratorError {
    #[error("module registry rejected startup: {0}")]
    Registry(#[from] RegistryError),
    #[error("module {module_id} failed during initialization: {source}")]
    Initialization {
        module_id: String,
        source: ModuleError,
    },
    #[error("module {module_id} failed during startup: {source}")]
    Startup {
        module_id: String,
        source: ModuleError,
    },
    #[error("module orchestrator has already attempted startup")]
    AlreadyStarted,
    #[error("module {module_id} failed during shutdown: {source}")]
    Shutdown {
        module_id: String,
        source: ModuleError,
    },
}

pub struct ModuleOrchestrator {
    modules: HashMap<ModuleId, Box<dyn KernelModule>>,
    order: Vec<ModuleId>,
    states: HashMap<ModuleId, ModuleState>,
    health_messages: HashMap<ModuleId, Option<String>>,
    startup_attempted: bool,
}

impl ModuleOrchestrator {
    /// Validate all modules against the host's explicit capability policy.
    /// No module code is executed unless the complete set passes validation.
    pub fn new(
        modules: Vec<Box<dyn KernelModule>>,
        granted_capabilities: &HashSet<Capability>,
    ) -> Result<Self, RegistryError> {
        let manifests: Vec<ModuleManifest> = modules
            .iter()
            .map(|module| module.manifest().clone())
            .collect();

        let mut registry = ModuleRegistry::default();
        registry.register_all_with_policy(manifests, granted_capabilities)?;
        let order = registry.startup_order();

        let mut by_id = HashMap::with_capacity(modules.len());
        for module in modules {
            by_id.insert(module.manifest().id.clone(), module);
        }

        let states = order
            .iter()
            .cloned()
            .map(|id| (id, ModuleState::Registered))
            .collect();
        let health_messages = order.iter().cloned().map(|id| (id, None)).collect();

        Ok(Self {
            modules: by_id,
            order,
            states,
            health_messages,
            startup_attempted: false,
        })
    }

    /// Initialize every module in dependency order, then start every module
    /// in the same order. A failure triggers best-effort reverse cleanup.
    pub async fn start(&mut self) -> Result<(), OrchestratorError> {
        if self.startup_attempted {
            return Err(OrchestratorError::AlreadyStarted);
        }
        self.startup_attempted = true;

        for id in self.order.clone() {
            self.states.insert(id.clone(), ModuleState::Initializing);
            let result = self
                .modules
                .get_mut(&id)
                .expect("validated module exists")
                .initialize()
                .await;
            if let Err(source) = result {
                self.states.insert(id.clone(), ModuleState::Failed);
                self.cleanup_after_failed_start().await;
                return Err(OrchestratorError::Initialization {
                    module_id: id.0,
                    source,
                });
            }
            self.states.insert(id, ModuleState::Initialized);
        }

        for id in self.order.clone() {
            self.states.insert(id.clone(), ModuleState::Starting);
            let result = self
                .modules
                .get_mut(&id)
                .expect("validated module exists")
                .start()
                .await;
            if let Err(source) = result {
                self.states.insert(id.clone(), ModuleState::Failed);
                self.cleanup_after_failed_start().await;
                return Err(OrchestratorError::Startup {
                    module_id: id.0,
                    source,
                });
            }
            self.states.insert(id.clone(), ModuleState::Ready);
            self.refresh_health_for(&id).await;
        }
        Ok(())
    }

    /// Refresh health without allowing a module to overwrite kernel lifecycle
    /// state. A reported degraded state marks a ready module as degraded.
    pub async fn refresh_health(&mut self) -> Vec<ModuleRuntimeStatus> {
        for id in self.order.clone() {
            self.refresh_health_for(&id).await;
        }
        self.status()
    }

    async fn refresh_health_for(&mut self, id: &ModuleId) {
        let health: ModuleHealth = self
            .modules
            .get(id)
            .expect("validated module exists")
            .health()
            .await;

        self.health_messages.insert(id.clone(), health.message);
        if matches!(
            self.states.get(id),
            Some(ModuleState::Ready | ModuleState::Degraded)
        ) && health.state == ModuleState::Failed
        {
            self.states.insert(id.clone(), ModuleState::Failed);
        } else if self.states.get(id) == Some(&ModuleState::Ready)
            && health.state == ModuleState::Degraded
        {
            self.states.insert(id.clone(), ModuleState::Degraded);
        } else if self.states.get(id) == Some(&ModuleState::Degraded)
            && health.state == ModuleState::Ready
        {
            self.states.insert(id.clone(), ModuleState::Ready);
        }
    }

    pub fn status(&self) -> Vec<ModuleRuntimeStatus> {
        self.order
            .iter()
            .map(|id| ModuleRuntimeStatus {
                module_id: id.clone(),
                state: *self.states.get(id).unwrap_or(&ModuleState::Registered),
                health_message: self.health_messages.get(id).cloned().flatten(),
            })
            .collect()
    }

    /// Stop modules in reverse dependency order. Continue attempting shutdown
    /// after an individual failure so one bad module cannot block the rest.
    pub async fn shutdown(&mut self) -> Result<(), Vec<OrchestratorError>> {
        let mut errors = Vec::new();
        for id in self.order.clone().into_iter().rev() {
            let state = self
                .states
                .get(&id)
                .copied()
                .unwrap_or(ModuleState::Registered);
            if !matches!(
                state,
                ModuleState::Ready
                    | ModuleState::Degraded
                    | ModuleState::Failed
                    | ModuleState::Initialized
            ) {
                continue;
            }
            self.states.insert(id.clone(), ModuleState::Stopping);
            let result = self
                .modules
                .get_mut(&id)
                .expect("validated module exists")
                .shutdown()
                .await;
            match result {
                Ok(()) => {
                    self.states.insert(id, ModuleState::Stopped);
                }
                Err(source) => {
                    self.states.insert(id.clone(), ModuleState::Failed);
                    errors.push(OrchestratorError::Shutdown {
                        module_id: id.0,
                        source,
                    });
                }
            }
        }
        if errors.is_empty() {
            Ok(())
        } else {
            Err(errors)
        }
    }

    async fn cleanup_after_failed_start(&mut self) {
        for id in self.order.clone().into_iter().rev() {
            let state = self
                .states
                .get(&id)
                .copied()
                .unwrap_or(ModuleState::Registered);
            if matches!(
                state,
                ModuleState::Initialized | ModuleState::Ready | ModuleState::Degraded
            ) {
                self.states.insert(id.clone(), ModuleState::Stopping);
                let result = self
                    .modules
                    .get_mut(&id)
                    .expect("validated module exists")
                    .shutdown()
                    .await;
                self.states.insert(
                    id,
                    if result.is_ok() {
                        ModuleState::Stopped
                    } else {
                        ModuleState::Failed
                    },
                );
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use async_trait::async_trait;
    use sai_contracts::{ModuleId, ModuleManifest};
    use std::sync::{Arc, Mutex};

    struct TestModule {
        manifest: ModuleManifest,
        events: Arc<Mutex<Vec<String>>>,
        fail_start: bool,
    }

    #[async_trait]
    impl KernelModule for TestModule {
        fn manifest(&self) -> &ModuleManifest {
            &self.manifest
        }
        async fn initialize(&mut self) -> Result<(), ModuleError> {
            self.events
                .lock()
                .unwrap()
                .push(format!("init:{}", self.manifest.id.0));
            Ok(())
        }
        async fn start(&mut self) -> Result<(), ModuleError> {
            self.events
                .lock()
                .unwrap()
                .push(format!("start:{}", self.manifest.id.0));
            if self.fail_start {
                Err(ModuleError::Startup("simulated failure".into()))
            } else {
                Ok(())
            }
        }
        async fn health(&self) -> ModuleHealth {
            ModuleHealth::new(ModuleState::Ready)
        }
        async fn shutdown(&mut self) -> Result<(), ModuleError> {
            self.events
                .lock()
                .unwrap()
                .push(format!("stop:{}", self.manifest.id.0));
            Ok(())
        }
    }

    fn test_module(
        id: &str,
        dependencies: &[&str],
        events: Arc<Mutex<Vec<String>>>,
        fail_start: bool,
    ) -> Box<dyn KernelModule> {
        Box::new(TestModule {
            manifest: ModuleManifest {
                id: ModuleId(id.into()),
                name: id.into(),
                version: "0.1.0".into(),
                core_api_version: crate::CORE_API_VERSION.into(),
                required_capabilities: vec![Capability::PublishEvents],
                dependencies: dependencies
                    .iter()
                    .map(|value| ModuleId((*value).into()))
                    .collect(),
            },
            events,
            fail_start,
        })
    }

    #[tokio::test]
    async fn starts_in_dependency_order_and_stops_in_reverse() {
        let events = Arc::new(Mutex::new(Vec::new()));
        let modules = vec![
            test_module("audit", &["inventory"], events.clone(), false),
            test_module("inventory", &[], events.clone(), false),
        ];
        let mut orchestrator =
            ModuleOrchestrator::new(modules, &[Capability::PublishEvents].into_iter().collect())
                .unwrap();

        orchestrator.start().await.unwrap();
        assert!(
            orchestrator
                .status()
                .iter()
                .all(|item| item.state == ModuleState::Ready)
        );
        orchestrator.shutdown().await.unwrap();

        assert_eq!(
            *events.lock().unwrap(),
            vec![
                "init:inventory",
                "init:audit",
                "start:inventory",
                "start:audit",
                "stop:audit",
                "stop:inventory",
            ]
        );
    }

    #[tokio::test]
    async fn startup_failure_cleans_up_initialized_modules() {
        let events = Arc::new(Mutex::new(Vec::new()));
        let modules = vec![
            test_module("inventory", &[], events.clone(), false),
            test_module("audit", &["inventory"], events.clone(), true),
        ];
        let mut orchestrator =
            ModuleOrchestrator::new(modules, &[Capability::PublishEvents].into_iter().collect())
                .unwrap();

        assert!(orchestrator.start().await.is_err());
        assert!(matches!(
            orchestrator.start().await,
            Err(OrchestratorError::AlreadyStarted)
        ));
        assert_eq!(
            *events.lock().unwrap(),
            vec![
                "init:inventory",
                "init:audit",
                "start:inventory",
                "start:audit",
                "stop:inventory",
            ]
        );
    }

    #[test]
    fn rejects_modules_without_granted_capabilities_before_execution() {
        let events = Arc::new(Mutex::new(Vec::new()));
        let modules = vec![test_module("inventory", &[], events.clone(), false)];
        let result = ModuleOrchestrator::new(modules, &HashSet::new());
        assert!(result.is_err());
        assert!(events.lock().unwrap().is_empty());
    }
}
