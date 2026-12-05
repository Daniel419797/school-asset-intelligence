CREATE TABLE staff_admin_events (
    id UUID PRIMARY KEY,
    actor_staff_id UUID NOT NULL REFERENCES staff_users(id),
    target_staff_id UUID NOT NULL REFERENCES staff_users(id),
    action VARCHAR(64) NOT NULL,
    reason VARCHAR(500) NOT NULL CHECK (char_length(reason) BETWEEN 1 AND 500),
    previous_state JSONB,
    new_state JSONB NOT NULL,
    recorded_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

CREATE INDEX staff_admin_events_target_time_idx
    ON staff_admin_events (target_staff_id, recorded_at DESC);

CREATE FUNCTION reject_staff_admin_event_mutation()
RETURNS trigger
LANGUAGE plpgsql
AS $$
BEGIN
    RAISE EXCEPTION 'staff administration history is append-only';
END;
$$;

CREATE TRIGGER staff_admin_events_immutable
BEFORE UPDATE OR DELETE ON staff_admin_events
FOR EACH ROW EXECUTE FUNCTION reject_staff_admin_event_mutation();
