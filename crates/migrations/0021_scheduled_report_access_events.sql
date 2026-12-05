CREATE TABLE scheduled_report_access_events (
    id UUID PRIMARY KEY,
    report_run_id UUID NOT NULL REFERENCES scheduled_report_runs(id) ON DELETE RESTRICT,
    actor_staff_id UUID NOT NULL REFERENCES staff_users(id),
    action VARCHAR(24) NOT NULL CHECK (action IN ('retrieve')),
    recorded_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

CREATE INDEX scheduled_report_access_events_time_idx
    ON scheduled_report_access_events (recorded_at DESC);

CREATE INDEX scheduled_report_access_events_actor_idx
    ON scheduled_report_access_events (actor_staff_id, recorded_at DESC);

CREATE FUNCTION reject_scheduled_report_access_mutation()
RETURNS trigger
LANGUAGE plpgsql
AS $$
BEGIN
    RAISE EXCEPTION 'scheduled report access history is immutable';
END;
$$;

CREATE TRIGGER scheduled_report_access_events_immutable
BEFORE UPDATE OR DELETE ON scheduled_report_access_events
FOR EACH ROW EXECUTE FUNCTION reject_scheduled_report_access_mutation();
