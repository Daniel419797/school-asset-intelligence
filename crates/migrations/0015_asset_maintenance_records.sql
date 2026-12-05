-- Immutable maintenance and repair records tied to canonical assets.
CREATE TABLE asset_maintenance_records (
    id UUID PRIMARY KEY,
    asset_id UUID NOT NULL REFERENCES inventory_assets(id) ON DELETE RESTRICT,
    maintenance_type VARCHAR(24) NOT NULL
        CHECK (maintenance_type IN ('inspection', 'preventive', 'repair', 'replacement', 'other')),
    description VARCHAR(2000) NOT NULL
        CHECK (char_length(btrim(description)) BETWEEN 1 AND 2000),
    performed_by VARCHAR(160),
    vendor VARCHAR(160),
    cost_minor_units BIGINT CHECK (cost_minor_units IS NULL OR cost_minor_units >= 0),
    currency CHAR(3) NOT NULL DEFAULT 'NGN'
        CHECK (currency ~ '^[A-Z]{3}$'),
    occurred_at TIMESTAMPTZ NOT NULL,
    recorded_by_staff_id UUID NOT NULL REFERENCES staff_users(id),
    recorded_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

CREATE INDEX asset_maintenance_records_asset_time_idx
    ON asset_maintenance_records (asset_id, occurred_at DESC, id DESC);

CREATE FUNCTION reject_asset_maintenance_record_mutation()
RETURNS trigger
LANGUAGE plpgsql
AS $$
BEGIN
    RAISE EXCEPTION 'asset maintenance records are append-only';
END;
$$;

CREATE TRIGGER asset_maintenance_records_immutable
BEFORE UPDATE OR DELETE ON asset_maintenance_records
FOR EACH ROW EXECUTE FUNCTION reject_asset_maintenance_record_mutation();
