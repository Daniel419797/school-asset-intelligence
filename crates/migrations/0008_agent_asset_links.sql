CREATE TABLE inventory_agent_links (
    agent_id UUID PRIMARY KEY REFERENCES discovery_agents(id),
    asset_id UUID NOT NULL UNIQUE REFERENCES inventory_assets(id),
    linked_by UUID NOT NULL REFERENCES staff_users(id),
    reason VARCHAR(500) NOT NULL CHECK (char_length(reason) BETWEEN 1 AND 500),
    linked_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

CREATE TABLE inventory_agent_link_events (
    id UUID PRIMARY KEY,
    agent_id UUID NOT NULL REFERENCES discovery_agents(id),
    asset_id UUID NOT NULL REFERENCES inventory_assets(id),
    actor_staff_id UUID NOT NULL REFERENCES staff_users(id),
    action VARCHAR(32) NOT NULL CHECK (action IN ('agent.linked', 'agent.unlinked')),
    reason VARCHAR(500) NOT NULL CHECK (char_length(reason) BETWEEN 1 AND 500),
    recorded_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

CREATE INDEX inventory_agent_link_events_agent_time_idx
    ON inventory_agent_link_events (agent_id, recorded_at DESC);

CREATE INDEX inventory_agent_link_events_asset_time_idx
    ON inventory_agent_link_events (asset_id, recorded_at DESC);

CREATE FUNCTION reject_inventory_agent_link_event_mutation()
RETURNS trigger
LANGUAGE plpgsql
AS $$
BEGIN
    RAISE EXCEPTION 'agent-to-asset link history is append-only';
END;
$$;

CREATE TRIGGER inventory_agent_link_events_immutable
BEFORE UPDATE OR DELETE ON inventory_agent_link_events
FOR EACH ROW EXECUTE FUNCTION reject_inventory_agent_link_event_mutation();
