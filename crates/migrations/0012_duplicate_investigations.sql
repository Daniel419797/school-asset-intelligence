-- Durable, reason-bearing decisions for possible duplicate-device findings.
-- A finding remains a signal; this workflow never merges inventory assets or agents.

CREATE TABLE duplicate_investigations (
    finding_key VARCHAR(500) PRIMARY KEY,
    classification VARCHAR(40) NOT NULL CHECK (
        classification IN (
            'same_physical_device',
            'distinct_devices',
            'false_positive',
            'physical_inspection_required'
        )
    ),
    status VARCHAR(24) NOT NULL DEFAULT 'reviewed'
        CHECK (status IN ('reviewed', 'follow_up_required')),
    reviewed_by_staff_id UUID NOT NULL REFERENCES staff_users(id),
    reviewed_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    reason VARCHAR(500) NOT NULL CHECK (char_length(reason) BETWEEN 1 AND 500),
    follow_up_at TIMESTAMPTZ,
    CHECK (
        (status = 'follow_up_required' AND follow_up_at IS NOT NULL)
        OR status = 'reviewed'
    )
);

CREATE INDEX duplicate_investigations_follow_up_idx
    ON duplicate_investigations (follow_up_at)
    WHERE status = 'follow_up_required';

CREATE TABLE duplicate_investigation_events (
    id UUID PRIMARY KEY,
    finding_key VARCHAR(500) NOT NULL,
    actor_staff_id UUID NOT NULL REFERENCES staff_users(id),
    classification VARCHAR(40) NOT NULL CHECK (
        classification IN (
            'same_physical_device',
            'distinct_devices',
            'false_positive',
            'physical_inspection_required'
        )
    ),
    status VARCHAR(24) NOT NULL CHECK (status IN ('reviewed', 'follow_up_required')),
    reason VARCHAR(500) NOT NULL CHECK (char_length(reason) BETWEEN 1 AND 500),
    follow_up_at TIMESTAMPTZ,
    recorded_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

CREATE INDEX duplicate_investigation_events_finding_time_idx
    ON duplicate_investigation_events (finding_key, recorded_at DESC, id DESC);

CREATE FUNCTION reject_duplicate_investigation_event_mutation()
RETURNS trigger
LANGUAGE plpgsql
AS $$
BEGIN
    RAISE EXCEPTION 'duplicate investigation history is append-only';
END;
$$;

CREATE TRIGGER duplicate_investigation_events_immutable
BEFORE UPDATE OR DELETE ON duplicate_investigation_events
FOR EACH ROW EXECUTE FUNCTION reject_duplicate_investigation_event_mutation();
