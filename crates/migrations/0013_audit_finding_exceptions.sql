-- Time-bounded audit finding exceptions. Exceptions annotate accepted/known risks;
-- they never delete, rewrite, or suppress the underlying audit evidence.

CREATE TABLE audit_finding_exceptions (
    finding_key VARCHAR(500) PRIMARY KEY,
    status VARCHAR(16) NOT NULL DEFAULT 'active'
        CHECK (status IN ('active', 'revoked')),
    reason VARCHAR(500) NOT NULL CHECK (char_length(reason) BETWEEN 1 AND 500),
    created_by_staff_id UUID NOT NULL REFERENCES staff_users(id),
    updated_by_staff_id UUID NOT NULL REFERENCES staff_users(id),
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    expires_at TIMESTAMPTZ NOT NULL,
    revoked_at TIMESTAMPTZ,
    CHECK (
        (status = 'active' AND revoked_at IS NULL)
        OR (status = 'revoked' AND revoked_at IS NOT NULL)
    )
);

CREATE INDEX audit_finding_exceptions_expiry_idx
    ON audit_finding_exceptions (expires_at)
    WHERE status = 'active';

CREATE TABLE audit_finding_exception_events (
    id UUID PRIMARY KEY,
    finding_key VARCHAR(500) NOT NULL,
    actor_staff_id UUID NOT NULL REFERENCES staff_users(id),
    action VARCHAR(16) NOT NULL CHECK (action IN ('created', 'renewed', 'revoked')),
    reason VARCHAR(500) NOT NULL CHECK (char_length(reason) BETWEEN 1 AND 500),
    expires_at TIMESTAMPTZ,
    recorded_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

CREATE INDEX audit_finding_exception_events_finding_time_idx
    ON audit_finding_exception_events (finding_key, recorded_at DESC, id DESC);

CREATE FUNCTION reject_audit_finding_exception_event_mutation()
RETURNS trigger
LANGUAGE plpgsql
AS $$
BEGIN
    RAISE EXCEPTION 'audit finding exception history is append-only';
END;
$$;

CREATE TRIGGER audit_finding_exception_events_immutable
BEFORE UPDATE OR DELETE ON audit_finding_exception_events
FOR EACH ROW EXECUTE FUNCTION reject_audit_finding_exception_event_mutation();
