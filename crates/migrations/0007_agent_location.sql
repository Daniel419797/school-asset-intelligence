ALTER TABLE discovery_agents
    ADD COLUMN department VARCHAR(120) NOT NULL DEFAULT 'Unassigned';

ALTER TABLE discovery_agents
    ADD COLUMN location VARCHAR(120) NOT NULL DEFAULT 'Unassigned';

CREATE INDEX discovery_agents_department_location_idx
    ON discovery_agents (department, location);
