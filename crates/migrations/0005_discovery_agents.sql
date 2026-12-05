CREATE TABLE discovery_agents (
    id UUID PRIMARY KEY,
    name VARCHAR(120) NOT NULL,
    token_hash BYTEA NOT NULL UNIQUE,
    enrolled_by UUID NOT NULL REFERENCES staff_users(id),
    enrollment_reason VARCHAR(500) NOT NULL CHECK (char_length(enrollment_reason) BETWEEN 1 AND 500),
    agent_version VARCHAR(80),
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    last_seen_at TIMESTAMPTZ,
    revoked_at TIMESTAMPTZ,
    revoked_by UUID REFERENCES staff_users(id),
    revocation_reason VARCHAR(500)
);

CREATE UNIQUE INDEX discovery_agents_name_ci_idx ON discovery_agents (LOWER(name));

CREATE TABLE discovery_scan_runs (
    id UUID PRIMARY KEY,
    agent_id UUID NOT NULL REFERENCES discovery_agents(id),
    external_run_id UUID NOT NULL,
    status VARCHAR(16) NOT NULL DEFAULT 'running'
        CHECK (status IN ('running', 'completed', 'partial', 'failed')),
    started_at TIMESTAMPTZ NOT NULL,
    completed_at TIMESTAMPTZ,
    accepted_count INTEGER NOT NULL DEFAULT 0 CHECK (accepted_count >= 0),
    duplicate_count INTEGER NOT NULL DEFAULT 0 CHECK (duplicate_count >= 0),
    rejected_count INTEGER NOT NULL DEFAULT 0 CHECK (rejected_count >= 0),
    UNIQUE (agent_id, external_run_id)
);

CREATE INDEX discovery_scan_runs_agent_time_idx
    ON discovery_scan_runs (agent_id, started_at DESC);

CREATE TABLE device_observations (
    id UUID PRIMARY KEY,
    agent_id UUID NOT NULL REFERENCES discovery_agents(id),
    scan_run_id UUID NOT NULL REFERENCES discovery_scan_runs(id),
    idempotency_key UUID NOT NULL,
    observed_at TIMESTAMPTZ NOT NULL,
    hostname VARCHAR(255) NOT NULL,
    manufacturer VARCHAR(120),
    model VARCHAR(120),
    os_name VARCHAR(120),
    os_version VARCHAR(120),
    cpu_name VARCHAR(180),
    memory_bytes BIGINT NOT NULL CHECK (memory_bytes > 0),
    storage_bytes BIGINT NOT NULL CHECK (storage_bytes >= 0),
    received_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    UNIQUE (agent_id, idempotency_key)
);

CREATE INDEX device_observations_scan_time_idx
    ON device_observations (scan_run_id, observed_at DESC);

CREATE INDEX device_observations_agent_time_idx
    ON device_observations (agent_id, observed_at DESC);
