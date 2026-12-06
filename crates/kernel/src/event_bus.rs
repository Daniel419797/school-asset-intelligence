//! Bounded in-process event dispatch for built-in modules.
//!
//! This bus is ephemeral: it does not provide persistence, replay, or delivery
//! across process restarts. Those guarantees belong to a database-backed
//! outbox/inbox implementation.

use std::time::{SystemTime, UNIX_EPOCH};

use tokio::sync::broadcast;
use uuid::Uuid;

use sai_contracts::{EventEnvelope, ModuleId};

#[derive(Debug, Clone)]
pub struct EventBus {
    sender: broadcast::Sender<EventEnvelope<serde_json::Value>>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PublishError {
    NoActiveSubscribers,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ReceiveError {
    Lagged(u64),
    Closed,
}

pub struct EventSubscription {
    receiver: broadcast::Receiver<EventEnvelope<serde_json::Value>>,
}

impl EventBus {
    pub fn new(capacity: usize) -> Self {
        let (sender, _) = broadcast::channel(capacity.max(1));
        Self { sender }
    }

    pub fn subscribe(&self) -> EventSubscription {
        EventSubscription {
            receiver: self.sender.subscribe(),
        }
    }

    /// Successful publication means at least one receiver accepted the event.
    /// It is not a durable acknowledgement.
    pub fn publish(
        &self,
        event_type: impl Into<String>,
        schema_version: u16,
        producer_module: ModuleId,
        correlation_id: Uuid,
        causation_id: Option<Uuid>,
        payload: serde_json::Value,
    ) -> Result<Uuid, PublishError> {
        let event_id = Uuid::new_v4();
        let millis = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_millis();

        let event = EventEnvelope {
            event_id,
            event_type: event_type.into(),
            schema_version,
            occurred_at: format!("unix-ms:{millis}"),
            producer_module,
            correlation_id,
            causation_id,
            payload,
        };

        self.sender
            .send(event)
            .map(|_| event_id)
            .map_err(|_| PublishError::NoActiveSubscribers)
    }

    pub fn subscriber_count(&self) -> usize {
        self.sender.receiver_count()
    }
}

impl EventSubscription {
    pub async fn recv(&mut self) -> Result<EventEnvelope<serde_json::Value>, ReceiveError> {
        self.receiver.recv().await.map_err(|error| match error {
            broadcast::error::RecvError::Lagged(count) => ReceiveError::Lagged(count),
            broadcast::error::RecvError::Closed => ReceiveError::Closed,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn delivers_events_to_subscribers() {
        let bus = EventBus::new(8);
        let mut subscription = bus.subscribe();
        let correlation_id = Uuid::new_v4();

        let event_id = bus
            .publish(
                "inventory.asset_registered",
                1,
                ModuleId("inventory".into()),
                correlation_id,
                None,
                serde_json::json!({"asset_id": "asset-test-001"}),
            )
            .expect("subscriber is active");

        let received = subscription.recv().await.expect("event should arrive");
        assert_eq!(received.event_id, event_id);
        assert_eq!(received.event_type, "inventory.asset_registered");
        assert_eq!(received.schema_version, 1);
        assert_eq!(received.correlation_id, correlation_id);
    }

    #[test]
    fn publication_without_subscribers_is_not_reported_as_success() {
        let bus = EventBus::new(4);
        let result = bus.publish(
            "inventory.asset_registered",
            1,
            ModuleId("inventory".into()),
            Uuid::new_v4(),
            None,
            serde_json::json!({}),
        );
        assert_eq!(result, Err(PublishError::NoActiveSubscribers));
    }
}
