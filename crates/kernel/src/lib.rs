//! Minimal microkernel-inspired host runtime.
//!
//! The kernel validates module manifests and exposes bounded in-process
//! communication and lifecycle contracts. It does not load arbitrary native
//! plugins or claim durable event delivery.

pub mod event_bus;
pub mod module;

use std::collections::{HashMap, HashSet};

use sai_contracts::{ModuleId, ModuleManifest};
use thiserror::Error;

pub const CORE_API_VERSION: &str = "0.1";

#[derive(Debug, Error, PartialEq, Eq)]
pub enum RegistryError {
    #[error("module identifier is empty")]
    EmptyId,
    #[error("module name is empty for {0}")]
    EmptyName(String),
    #[error("module {module} targets unsupported core API {api}")]
    UnsupportedCoreApi { module: String, api: String },
    #[error("duplicate module identifier: {0}")]
    Duplicate(String),
    #[error("module {module} declares missing dependency {dependency}")]
    MissingDependency { module: String, dependency: String },
    #[error("module {module} depends on itself")]
    SelfDependency { module: String },
    #[error("module dependency cycle detected")]
    DependencyCycle,
}

#[derive(Debug, Default)]
pub struct ModuleRegistry {
    manifests: HashMap<ModuleId, ModuleManifest>,
}

impl ModuleRegistry {
    pub fn register_all(
        &mut self,
        manifests: impl IntoIterator<Item = ModuleManifest>,
    ) -> Result<(), RegistryError> {
        let incoming: Vec<_> = manifests.into_iter().collect();
        let mut candidate = self.manifests.clone();

        for manifest in incoming {
            let id = manifest.id.0.trim();
            if id.is_empty() {
                return Err(RegistryError::EmptyId);
            }
            if manifest.name.trim().is_empty() {
                return Err(RegistryError::EmptyName(id.to_owned()));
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
            candidate.insert(manifest.id.clone(), manifest);
        }

        validate_dependencies(&candidate)?;
        self.manifests = candidate;
        Ok(())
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
        for dependency in &manifest.dependencies {
            if dependency == &manifest.id {
                return Err(RegistryError::SelfDependency {
                    module: manifest.id.0.clone(),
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
    use sai_contracts::Capability;

    fn manifest(id: &str, dependencies: &[&str]) -> ModuleManifest {
        ModuleManifest {
            id: ModuleId(id.into()),
            name: id.into(),
            version: "0.1.0".into(),
            core_api_version: CORE_API_VERSION.into(),
            required_capabilities: vec![Capability::PublishEvents],
            dependencies: dependencies.iter().map(|value| ModuleId((*value).into())).collect(),
        }
    }

    #[test]
    fn registers_valid_modules() {
        let mut registry = ModuleRegistry::default();
        registry.register_all([manifest("inventory", &[]), manifest("audit", &["inventory"])]).unwrap();
        assert_eq!(registry.len(), 2);
    }

    #[test]
    fn rejects_missing_dependencies_without_partial_registration() {
        let mut registry = ModuleRegistry::default();
        let result = registry.register_all([manifest("audit", &["inventory"])]);
        assert!(matches!(result, Err(RegistryError::MissingDependency { .. })));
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
        let result = registry.register_all([manifest("inventory", &[]), manifest("inventory", &[])]);
        assert_eq!(result, Err(RegistryError::Duplicate("inventory".into())));
    }
}
