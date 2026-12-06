//! Minimal microkernel-inspired host runtime.
//!
//! Built-in modules are compiled into the application. The registry validates
//! manifests and dependency order; module execution is handled by the kernel's
//! lifecycle contract. No arbitrary native library loading is supported.

pub mod event_bus;
pub mod module;
pub mod orchestrator;

pub use orchestrator::{ModuleOrchestrator, ModuleRuntimeStatus, OrchestratorError};

use std::collections::{HashMap, HashSet};

use sai_contracts::{Capability, ModuleId, ModuleManifest};
use thiserror::Error;

pub const CORE_API_VERSION: &str = "0.1";

#[derive(Debug, Error, PartialEq, Eq)]
pub enum RegistryError {
    #[error("module identifier is empty")]
    EmptyId,
    #[error("module identifier must not contain surrounding whitespace: {0}")]
    NonCanonicalId(String),
    #[error("module name is empty for {0}")]
    EmptyName(String),
    #[error("module version is empty for {0}")]
    EmptyVersion(String),
    #[error("module {module} targets unsupported core API {api}")]
    UnsupportedCoreApi { module: String, api: String },
    #[error("duplicate module identifier: {0}")]
    Duplicate(String),
    #[error("module {module} declares missing dependency {dependency}")]
    MissingDependency { module: String, dependency: String },
    #[error("module {module} depends on itself")]
    SelfDependency { module: String },
    #[error("module {module} declares dependency {dependency} more than once")]
    DuplicateDependency { module: String, dependency: String },
    #[error("module {module} requests capability not granted by host policy: {capability:?}")]
    CapabilityDenied {
        module: String,
        capability: Capability,
    },
    #[error("module dependency cycle detected")]
    DependencyCycle,
}

#[derive(Debug, Default)]
pub struct ModuleRegistry {
    manifests: HashMap<ModuleId, ModuleManifest>,
}

impl ModuleRegistry {
    /// Structural validation only. Use register_all_with_policy for authorization.
    pub fn register_all(
        &mut self,
        manifests: impl IntoIterator<Item = ModuleManifest>,
    ) -> Result<(), RegistryError> {
        self.register_validated(manifests, None)
    }

    /// Atomically register modules while enforcing the host capability allowlist.
    pub fn register_all_with_policy(
        &mut self,
        manifests: impl IntoIterator<Item = ModuleManifest>,
        granted: &HashSet<Capability>,
    ) -> Result<(), RegistryError> {
        self.register_validated(manifests, Some(granted))
    }

    fn register_validated(
        &mut self,
        manifests: impl IntoIterator<Item = ModuleManifest>,
        granted: Option<&HashSet<Capability>>,
    ) -> Result<(), RegistryError> {
        let mut candidate = self.manifests.clone();

        for manifest in manifests {
            let raw_id = &manifest.id.0;
            let id = raw_id.trim();
            if id.is_empty() {
                return Err(RegistryError::EmptyId);
            }
            if id != raw_id {
                return Err(RegistryError::NonCanonicalId(raw_id.clone()));
            }
            if manifest.name.trim().is_empty() {
                return Err(RegistryError::EmptyName(id.to_owned()));
            }
            if manifest.version.trim().is_empty() {
                return Err(RegistryError::EmptyVersion(id.to_owned()));
            }
            if manifest.core_api_version != CORE_API_VERSION {
                return Err(RegistryError::UnsupportedCoreApi {
                    module: id.to_owned(),
                    api: manifest.core_api_version,
                });
            }
            if candidate.contains_key(&manifest.id) {
                return Err(RegistryError::Duplicate(id.to_owned()));
            }
            if let Some(granted) = granted {
                for capability in &manifest.required_capabilities {
                    if !granted.contains(capability) {
                        return Err(RegistryError::CapabilityDenied {
                            module: id.to_owned(),
                            capability: capability.clone(),
                        });
                    }
                }
            }
            candidate.insert(manifest.id.clone(), manifest);
        }

        validate_dependencies(&candidate)?;
        self.manifests = candidate;
        Ok(())
    }

    /// Return a deterministic dependency-first order for module initialization.
    pub fn startup_order(&self) -> Vec<ModuleId> {
        fn visit(
            id: &ModuleId,
            manifests: &HashMap<ModuleId, ModuleManifest>,
            visited: &mut HashSet<ModuleId>,
            ordered: &mut Vec<ModuleId>,
        ) {
            if !visited.insert(id.clone()) {
                return;
            }
            if let Some(manifest) = manifests.get(id) {
                let mut dependencies = manifest.dependencies.clone();
                dependencies.sort_by(|a, b| a.0.cmp(&b.0));
                for dependency in dependencies {
                    visit(&dependency, manifests, visited, ordered);
                }
            }
            ordered.push(id.clone());
        }

        let mut ids: Vec<_> = self.manifests.keys().cloned().collect();
        ids.sort_by(|a, b| a.0.cmp(&b.0));
        let mut visited = HashSet::new();
        let mut ordered = Vec::with_capacity(ids.len());
        for id in ids {
            visit(&id, &self.manifests, &mut visited, &mut ordered);
        }
        ordered
    }

    pub fn contains(&self, id: &ModuleId) -> bool {
        self.manifests.contains_key(id)
    }

    pub fn len(&self) -> usize {
        self.manifests.len()
    }

    pub fn is_empty(&self) -> bool {
        self.manifests.is_empty()
    }
}

fn validate_dependencies(
    manifests: &HashMap<ModuleId, ModuleManifest>,
) -> Result<(), RegistryError> {
    for manifest in manifests.values() {
        let mut seen = HashSet::new();
        for dependency in &manifest.dependencies {
            if dependency == &manifest.id {
                return Err(RegistryError::SelfDependency {
                    module: manifest.id.0.clone(),
                });
            }
            if !seen.insert(dependency) {
                return Err(RegistryError::DuplicateDependency {
                    module: manifest.id.0.clone(),
                    dependency: dependency.0.clone(),
                });
            }
            if !manifests.contains_key(dependency) {
                return Err(RegistryError::MissingDependency {
                    module: manifest.id.0.clone(),
                    dependency: dependency.0.clone(),
                });
            }
        }
    }

    fn visit(
        id: &ModuleId,
        manifests: &HashMap<ModuleId, ModuleManifest>,
        visiting: &mut HashSet<ModuleId>,
        visited: &mut HashSet<ModuleId>,
    ) -> Result<(), RegistryError> {
        if visited.contains(id) {
            return Ok(());
        }
        if !visiting.insert(id.clone()) {
            return Err(RegistryError::DependencyCycle);
        }
        if let Some(manifest) = manifests.get(id) {
            for dependency in &manifest.dependencies {
                visit(dependency, manifests, visiting, visited)?;
            }
        }
        visiting.remove(id);
        visited.insert(id.clone());
        Ok(())
    }

    let mut visiting = HashSet::new();
    let mut visited = HashSet::new();
    for id in manifests.keys() {
        visit(id, manifests, &mut visiting, &mut visited)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn manifest(id: &str, dependencies: &[&str]) -> ModuleManifest {
        ModuleManifest {
            id: ModuleId(id.into()),
            name: id.into(),
            version: "0.1.0".into(),
            core_api_version: CORE_API_VERSION.into(),
            required_capabilities: vec![Capability::PublishEvents],
            dependencies: dependencies
                .iter()
                .map(|value| ModuleId((*value).into()))
                .collect(),
        }
    }

    #[test]
    fn registers_valid_modules() {
        let mut registry = ModuleRegistry::default();
        registry
            .register_all([
                manifest("inventory", &[]),
                manifest("audit", &["inventory"]),
            ])
            .unwrap();
        assert_eq!(registry.len(), 2);
    }

    #[test]
    fn rejects_missing_dependencies_without_partial_registration() {
        let mut registry = ModuleRegistry::default();
        let result = registry.register_all([manifest("audit", &["inventory"])]);
        assert!(matches!(
            result,
            Err(RegistryError::MissingDependency { .. })
        ));
        assert!(registry.is_empty());
    }

    #[test]
    fn rejects_dependency_cycles() {
        let mut registry = ModuleRegistry::default();
        let result = registry.register_all([
            manifest("inventory", &["audit"]),
            manifest("audit", &["inventory"]),
        ]);
        assert_eq!(result, Err(RegistryError::DependencyCycle));
        assert!(registry.is_empty());
    }

    #[test]
    fn rejects_duplicate_ids() {
        let mut registry = ModuleRegistry::default();
        let result =
            registry.register_all([manifest("inventory", &[]), manifest("inventory", &[])]);
        assert_eq!(result, Err(RegistryError::Duplicate("inventory".into())));
    }

    #[test]
    fn rejects_duplicate_dependencies() {
        let mut registry = ModuleRegistry::default();
        let result = registry.register_all([
            manifest("inventory", &[]),
            manifest("audit", &["inventory", "inventory"]),
        ]);
        assert!(matches!(
            result,
            Err(RegistryError::DuplicateDependency { .. })
        ));
    }

    #[test]
    fn rejects_ungranted_capabilities_atomically() {
        let mut registry = ModuleRegistry::default();
        let result =
            registry.register_all_with_policy([manifest("inventory", &[])], &HashSet::new());
        assert!(matches!(
            result,
            Err(RegistryError::CapabilityDenied { .. })
        ));
        assert!(registry.is_empty());
    }

    #[test]
    fn startup_order_is_dependency_first_and_deterministic() {
        let mut registry = ModuleRegistry::default();
        registry
            .register_all([
                manifest("reports", &["audit"]),
                manifest("audit", &["inventory"]),
                manifest("inventory", &[]),
            ])
            .unwrap();
        let names: Vec<String> = registry
            .startup_order()
            .into_iter()
            .map(|id| id.0)
            .collect();
        assert_eq!(
            names,
            vec![
                "inventory".to_owned(),
                "audit".to_owned(),
                "reports".to_owned()
            ]
        );
    }
}
