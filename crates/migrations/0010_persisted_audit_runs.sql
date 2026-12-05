CREATE TABLE audit_runs (
    id UUID PRIMARY KEY,
    generated_at TIMESTAMPTZ NOT NULL,
    total_findings INTEGER NOT NULL CHECK (total_findings >= 0),
    high_findings INTEGER NOT NULL CHECK (high_findings >= 0),
    medium_findings INTEGER NOT NULL CHECK (medium_findings >= 0),
    low_findings INTEGER NOT NULL CHECK (low_findings >= 0),
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

CREATE INDEX audit_runs_generated_at_idx ON audit_runs (generated_at DESC);

CREATE TABLE audit_run_findings (
    id UUID PRIMARY KEY,
    run_id UUID NOT NULL REFERENCES audit_runs(id),
    finding_key TEXT NOT NULL,
    finding_type VARCHAR(80) NOT NULL,
    severity VARCHAR(16) NOT NULL CHECK (severity IN ('high', 'medium', 'low')),
    finding JSONB NOT NULL,
    recorded_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    UNIQUE (run_id, finding_key)
);

CREATE INDEX audit_run_findings_run_severity_idx
    ON audit_run_findings (run_id, severity);

CREATE FUNCTION reject_audit_snapshot_mutation()
RETURNS trigger
LANGUAGE plpgsql
AS $$
BEGIN
    RAISE EXCEPTION 'audit run snapshots are immutable';
END;
$$;

CREATE TRIGGER audit_runs_immutable
BEFORE UPDATE OR DELETE ON audit_runs
FOR EACH ROW EXECUTE FUNCTION reject_audit_snapshot_mutation();

CREATE TRIGGER audit_run_findings_immutable
BEFORE UPDATE OR DELETE ON audit_run_findings
FOR EACH ROW EXECUTE FUNCTION reject_audit_snapshot_mutation();
