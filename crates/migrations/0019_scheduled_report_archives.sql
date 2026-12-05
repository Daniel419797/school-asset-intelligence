CREATE TABLE scheduled_report_schedules (
    id UUID PRIMARY KEY,
    name VARCHAR(120) NOT NULL,
    interval_minutes INTEGER NOT NULL CHECK (interval_minutes BETWEEN 60 AND 10080),
    enabled BOOLEAN NOT NULL DEFAULT TRUE,
    created_by_staff_id UUID NOT NULL REFERENCES staff_users(id),
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    next_run_at TIMESTAMPTZ NOT NULL,
    last_run_at TIMESTAMPTZ
);

CREATE INDEX scheduled_report_schedules_due_idx
    ON scheduled_report_schedules (next_run_at, id)
    WHERE enabled = TRUE;

CREATE TABLE scheduled_report_runs (
    id UUID PRIMARY KEY,
    schedule_id UUID NOT NULL REFERENCES scheduled_report_schedules(id) ON DELETE RESTRICT,
    schedule_name VARCHAR(120) NOT NULL,
    interval_minutes INTEGER NOT NULL,
    scheduled_for TIMESTAMPTZ NOT NULL,
    status VARCHAR(16) NOT NULL CHECK (status IN ('succeeded', 'failed')),
    payload JSONB,
    error_message VARCHAR(1000),
    total_findings INTEGER NOT NULL DEFAULT 0 CHECK (total_findings >= 0),
    high_findings INTEGER NOT NULL DEFAULT 0 CHECK (high_findings >= 0),
    medium_findings INTEGER NOT NULL DEFAULT 0 CHECK (medium_findings >= 0),
    low_findings INTEGER NOT NULL DEFAULT 0 CHECK (low_findings >= 0),
    started_at TIMESTAMPTZ NOT NULL,
    completed_at TIMESTAMPTZ NOT NULL,
    CHECK (
        (status = 'succeeded' AND payload IS NOT NULL AND error_message IS NULL)
        OR
        (status = 'failed' AND payload IS NULL AND error_message IS NOT NULL)
    )
);

CREATE INDEX scheduled_report_runs_schedule_time_idx
    ON scheduled_report_runs (schedule_id, completed_at DESC);

CREATE INDEX scheduled_report_runs_recent_idx
    ON scheduled_report_runs (completed_at DESC);

CREATE FUNCTION reject_scheduled_report_run_mutation()
RETURNS trigger
LANGUAGE plpgsql
AS $$
BEGIN
    RAISE EXCEPTION 'scheduled report archives are immutable';
END;
$$;

CREATE TRIGGER scheduled_report_runs_immutable
BEFORE UPDATE OR DELETE ON scheduled_report_runs
FOR EACH ROW EXECUTE FUNCTION reject_scheduled_report_run_mutation();
