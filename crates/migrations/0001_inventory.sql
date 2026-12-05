CREATE TYPE asset_condition AS ENUM (
    'good',
    'fair',
    'poor',
    'damaged'
);

CREATE TYPE asset_lifecycle AS ENUM (
    'active',
    'in_repair',
    'retired'
);

CREATE TABLE inventory_assets (
    id UUID PRIMARY KEY,
    asset_code VARCHAR(64) NOT NULL UNIQUE,
    name VARCHAR(160) NOT NULL,
    category VARCHAR(80) NOT NULL,
    manufacturer VARCHAR(120),
    model VARCHAR(120),
    department VARCHAR(120) NOT NULL,
    location VARCHAR(120) NOT NULL,
    condition asset_condition NOT NULL DEFAULT 'good',
    lifecycle asset_lifecycle NOT NULL DEFAULT 'active',
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

CREATE UNIQUE INDEX inventory_assets_asset_code_ci_idx ON inventory_assets (LOWER(asset_code));
CREATE INDEX inventory_assets_department_idx ON inventory_assets (department);
CREATE INDEX inventory_assets_location_idx ON inventory_assets (location);
CREATE INDEX inventory_assets_lifecycle_idx ON inventory_assets (lifecycle);
CREATE INDEX inventory_assets_updated_at_idx ON inventory_assets (updated_at DESC);

CREATE TABLE inventory_asset_history (
    id UUID PRIMARY KEY,
    asset_id UUID NOT NULL REFERENCES inventory_assets(id),
    actor_kind VARCHAR(16) NOT NULL CHECK (actor_kind IN ('system', 'staff', 'agent')),
    actor_id UUID,
    action VARCHAR(64) NOT NULL,
    previous_state JSONB,
    new_state JSONB NOT NULL,
    recorded_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

CREATE INDEX inventory_asset_history_asset_time_idx
    ON inventory_asset_history (asset_id, recorded_at DESC);

-- Application code only appends history. This trigger prevents accidental
-- mutation of historical evidence by ordinary database operations.
CREATE FUNCTION reject_inventory_history_mutation()
RETURNS trigger
LANGUAGE plpgsql
AS $$
BEGIN
    RAISE EXCEPTION 'inventory asset history is append-only';
END;
$$;

CREATE TRIGGER inventory_asset_history_immutable
BEFORE UPDATE OR DELETE ON inventory_asset_history
FOR EACH ROW EXECUTE FUNCTION reject_inventory_history_mutation();
