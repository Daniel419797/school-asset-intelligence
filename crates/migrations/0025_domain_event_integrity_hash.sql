-- Persist a database-computed SHA-256 digest for each immutable event envelope.
-- pgcrypto supplies digest(); the digest is computed from a stable JSONB array
-- containing every event field, with occurred_at represented as epoch seconds.
CREATE EXTENSION IF NOT EXISTS pgcrypto;

CREATE FUNCTION domain_event_integrity_hash(
    p_event_id UUID,
    p_aggregate_type VARCHAR,
    p_aggregate_id UUID,
    p_aggregate_version BIGINT,
    p_event_type VARCHAR,
    p_schema_version INTEGER,
    p_occurred_at TIMESTAMPTZ,
    p_actor_kind VARCHAR,
    p_actor_id UUID,
    p_causation_id UUID,
    p_correlation_id UUID,
    p_payload JSONB
)
RETURNS BYTEA
LANGUAGE SQL
IMMUTABLE
AS $$
    SELECT digest(
        convert_to(
            jsonb_build_array(
                p_event_id,
                p_aggregate_type,
                p_aggregate_id,
                p_aggregate_version,
                p_event_type,
                p_schema_version,
                extract(epoch FROM p_occurred_at),
                p_actor_kind,
                p_actor_id,
                p_causation_id,
                p_correlation_id,
                p_payload
            )::text,
            'UTF8'
        ),
        'sha256'
    );
$$;

ALTER TABLE domain_events ADD COLUMN event_hash BYTEA;

-- Temporarily remove the append-only trigger only to backfill existing rows.
DROP TRIGGER domain_events_immutable ON domain_events;

UPDATE domain_events
SET event_hash = domain_event_integrity_hash(
    event_id, aggregate_type, aggregate_id, aggregate_version,
    event_type, schema_version, occurred_at, actor_kind, actor_id,
    causation_id, correlation_id, payload
)
WHERE event_hash IS NULL;

ALTER TABLE domain_events
    ALTER COLUMN event_hash SET NOT NULL,
    ADD CONSTRAINT domain_events_event_hash_length
        CHECK (octet_length(event_hash) = 32);

CREATE FUNCTION set_domain_event_integrity_hash()
RETURNS TRIGGER AS $$
BEGIN
    NEW.event_hash := domain_event_integrity_hash(
        NEW.event_id, NEW.aggregate_type, NEW.aggregate_id,
        NEW.aggregate_version, NEW.event_type, NEW.schema_version,
        NEW.occurred_at, NEW.actor_kind, NEW.actor_id,
        NEW.causation_id, NEW.correlation_id, NEW.payload
    );
    RETURN NEW;
END;
$$ LANGUAGE plpgsql;

CREATE TRIGGER domain_events_set_integrity_hash
BEFORE INSERT ON domain_events
FOR EACH ROW EXECUTE FUNCTION set_domain_event_integrity_hash();

CREATE TRIGGER domain_events_immutable
BEFORE UPDATE OR DELETE ON domain_events
FOR EACH ROW EXECUTE FUNCTION prevent_domain_event_change();
