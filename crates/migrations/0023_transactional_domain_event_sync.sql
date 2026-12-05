-- Immutable transactional event log with per-aggregate versions.
CREATE TABLE domain_event_streams (
    aggregate_type VARCHAR(80) NOT NULL,
    aggregate_id UUID NOT NULL,
    current_version BIGINT NOT NULL CHECK (current_version > 0),
    PRIMARY KEY (aggregate_type, aggregate_id)
);

CREATE TABLE domain_events (
    event_id UUID PRIMARY KEY,
    aggregate_type VARCHAR(80) NOT NULL,
    aggregate_id UUID NOT NULL,
    aggregate_version BIGINT NOT NULL CHECK (aggregate_version > 0),
    event_type VARCHAR(120) NOT NULL,
    schema_version INTEGER NOT NULL CHECK (schema_version > 0),
    occurred_at TIMESTAMPTZ NOT NULL DEFAULT clock_timestamp(),
    actor_kind VARCHAR(16) NOT NULL CHECK (actor_kind IN ('system', 'staff', 'agent')),
    actor_id UUID,
    causation_id UUID,
    correlation_id UUID,
    payload JSONB NOT NULL,
    CONSTRAINT domain_events_aggregate_version_key
        UNIQUE (aggregate_type, aggregate_id, aggregate_version)
);

CREATE INDEX domain_events_pending_order_idx
    ON domain_events (occurred_at, event_id);

CREATE FUNCTION prevent_domain_event_change()
RETURNS TRIGGER AS $$
BEGIN
    RAISE EXCEPTION 'domain events are immutable';
END;
$$ LANGUAGE plpgsql;

CREATE TRIGGER domain_events_immutable
BEFORE UPDATE OR DELETE ON domain_events
FOR EACH ROW EXECUTE FUNCTION prevent_domain_event_change();

-- A consumer inbox is the durable acknowledgement record for an event.
-- The source envelope remains available in domain_events for replay/rebuild.
CREATE TABLE sync_consumer_inbox (
    consumer_name VARCHAR(100) NOT NULL,
    event_id UUID NOT NULL REFERENCES domain_events(event_id) ON DELETE RESTRICT,
    aggregate_type VARCHAR(80) NOT NULL,
    aggregate_id UUID NOT NULL,
    aggregate_version BIGINT NOT NULL CHECK (aggregate_version > 0),
    payload_hash BYTEA NOT NULL CHECK (octet_length(payload_hash) = 32),
    processed_at TIMESTAMPTZ NOT NULL DEFAULT clock_timestamp(),
    PRIMARY KEY (consumer_name, event_id),
    UNIQUE (consumer_name, aggregate_type, aggregate_id, aggregate_version)
);

CREATE FUNCTION prevent_sync_inbox_change()
RETURNS TRIGGER AS $$
BEGIN
    RAISE EXCEPTION 'consumer inbox receipts are immutable';
END;
$$ LANGUAGE plpgsql;

CREATE TRIGGER sync_consumer_inbox_immutable
BEFORE UPDATE OR DELETE ON sync_consumer_inbox
FOR EACH ROW EXECUTE FUNCTION prevent_sync_inbox_change();

CREATE TABLE sync_consumer_checkpoints (
    consumer_name VARCHAR(100) NOT NULL,
    aggregate_type VARCHAR(80) NOT NULL,
    aggregate_id UUID NOT NULL,
    last_version BIGINT NOT NULL CHECK (last_version > 0),
    last_event_id UUID NOT NULL REFERENCES domain_events(event_id) ON DELETE RESTRICT,
    updated_at TIMESTAMPTZ NOT NULL DEFAULT clock_timestamp(),
    PRIMARY KEY (consumer_name, aggregate_type, aggregate_id)
);

CREATE INDEX sync_consumer_checkpoints_updated_idx
    ON sync_consumer_checkpoints (consumer_name, updated_at DESC);
