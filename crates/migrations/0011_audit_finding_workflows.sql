CREATE TABLE audit_finding_workflows (
    finding_key TEXT PRIMARY KEY CHECK (char_length(finding_key) BETWEEN 1 AND 500),
    status VARCHAR(16) NOT NULL CHECK (status IN ('open', 'acknowledged', 'resolved')),
    updated_by_staff_id UUID NOT NULL REFERENCES staff_users(id),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    latest_reason VARCHAR(500) NOT NULL CHECK (char_length(latest_reason) BETWEEN 1 AND 500)
);

CREATE TABLE audit_finding_events (
    id UUID PRIMARY KEY,
    finding_key TEXT NOT NULL CHECK (char_length(finding_key) BETWEEN 1 AND 500),
    actor_staff_id UUID NOT NULL REFERENCES staff_users(id),
    action VARCHAR(32) NOT NULL CHECK (action IN ('acknowledged', 'resolved', 'reopened')),
    reason VARCHAR(500) NOT NULL CHECK (char_length(reason) BETWEEN 1 AND 500),
    recorded_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

CREATE INDEX audit_finding_events_key_time_idx
    ON audit_finding_events (finding_key, recorded_at DESC);

CREATE FUNCTION reject_audit_finding_event_mutation()
RETURNS trigger
LANGUAGE plpgsql
AS $$
BEGIN
    RAISE EXCEPTION 'audit finding review history is append-only';
END;
$$;

CREATE TRIGGER audit_finding_events_immutable
BEFORE UPDATE OR DELETE ON audit_finding_events
FOR EACH ROW EXECUTE FUNCTION reject_audit_finding_event_mutation();
