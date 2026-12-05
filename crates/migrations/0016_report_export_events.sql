-- Immutable audit trail for report and data exports.
CREATE TABLE report_export_events (
    id UUID PRIMARY KEY,
    actor_staff_id UUID NOT NULL REFERENCES staff_users(id),
    export_type VARCHAR(32) NOT NULL CHECK (export_type IN ('asset_csv', 'audit_csv', 'management_pdf')),
    record_count INTEGER NOT NULL CHECK (record_count >= 0),
    filters JSONB NOT NULL DEFAULT '{}'::jsonb,
    recorded_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

CREATE INDEX report_export_events_actor_time_idx
    ON report_export_events (actor_staff_id, recorded_at DESC);

CREATE FUNCTION reject_report_export_event_mutation()
RETURNS trigger
LANGUAGE plpgsql
AS $$
BEGIN
    RAISE EXCEPTION 'report export events are append-only';
END;
$$;

CREATE TRIGGER report_export_events_immutable
BEFORE UPDATE OR DELETE ON report_export_events
FOR EACH ROW EXECUTE FUNCTION reject_report_export_event_mutation();
