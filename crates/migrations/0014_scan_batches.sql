CREATE TABLE discovery_scan_batches (
    id UUID PRIMARY KEY,
    name VARCHAR(120) NOT NULL CHECK (char_length(name) BETWEEN 1 AND 120),
    reason VARCHAR(500) NOT NULL CHECK (char_length(reason) BETWEEN 1 AND 500),
    status VARCHAR(16) NOT NULL DEFAULT 'queued'
        CHECK (status IN ('queued', 'running', 'completed', 'partial')),
    expected_agents INTEGER NOT NULL CHECK (expected_agents BETWEEN 1 AND 500),
    completed_agents INTEGER NOT NULL DEFAULT 0 CHECK (completed_agents >= 0),
    failed_agents INTEGER NOT NULL DEFAULT 0 CHECK (failed_agents >= 0),
    created_by UUID NOT NULL REFERENCES staff_users(id),
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    completed_at TIMESTAMPTZ
);

CREATE TABLE discovery_scan_jobs (
    id UUID PRIMARY KEY,
    batch_id UUID NOT NULL REFERENCES discovery_scan_batches(id),
    agent_id UUID NOT NULL REFERENCES discovery_agents(id),
    status VARCHAR(16) NOT NULL DEFAULT 'queued'
        CHECK (status IN ('queued', 'leased', 'completed', 'failed')),
    attempts INTEGER NOT NULL DEFAULT 0 CHECK (attempts BETWEEN 0 AND 5),
    lease_expires_at TIMESTAMPTZ,
    scan_run_id UUID REFERENCES discovery_scan_runs(id),
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    completed_at TIMESTAMPTZ,
    UNIQUE (batch_id, agent_id)
);

CREATE INDEX discovery_scan_jobs_agent_queue_idx
    ON discovery_scan_jobs (agent_id, status, lease_expires_at, created_at);

CREATE INDEX discovery_scan_batches_created_idx
    ON discovery_scan_batches (created_at DESC);
