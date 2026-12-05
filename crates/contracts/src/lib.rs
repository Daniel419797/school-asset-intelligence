use serde::{Deserialize, Serialize};
use uuid::Uuid;

/// Stable identity for a registered module.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct ModuleId(pub String);

/// Versioned event envelope. Payload schemas are owned by the event producer.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EventEnvelope<T> {
    pub event_id: Uuid,
    pub event_type: String,
    pub schema_version: u16,
    pub occurred_at: String,
    pub producer_module: ModuleId,
    pub correlation_id: Uuid,
    pub causation_id: Option<Uuid>,
    pub payload: T,
}

/// Capabilities a module may request from the host kernel.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Capability {
    ReadConfiguration,
    PublishEvents,
    SubscribeEvents,
    RegisterHttpRoutes,
    ReadAssetSummaries,
    WriteInventory,
    ManageIdentity,
    ManageDiscoveryAgents,
    RunAudits,
}

/// Static description used by the registry to validate a built-in module.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ModuleManifest {
    pub id: ModuleId,
    pub name: String,
    pub version: String,
    pub core_api_version: String,
    pub required_capabilities: Vec<Capability>,
    pub dependencies: Vec<ModuleId>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn module_ids_are_value_objects() {
        assert_eq!(ModuleId("inventory".into()), ModuleId("inventory".into()));
    }

    #[test]
    fn capabilities_can_be_used_in_policy_sets() {
        let mut granted = std::collections::HashSet::new();
        granted.insert(Capability::PublishEvents);
        assert!(granted.contains(&Capability::PublishEvents));
    }
}
