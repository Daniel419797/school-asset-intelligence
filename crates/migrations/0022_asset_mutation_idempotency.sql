-- Stable receipts make at-least-once PWA mutation delivery safe.
CREATE TABLE asset_mutation_receipts (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    staff_id UUID NOT NULL REFERENCES staff_users(id) ON DELETE RESTRICT,
    operation TEXT NOT NULL CHECK (operation IN ('condition', 'location', 'lifecycle')),
    mutation_id UUID NOT NULL,
    asset_id UUID NOT NULL REFERENCES inventory_assets(id) ON DELETE RESTRICT,
    request_hash BYTEA NOT NULL CHECK (octet_length(request_hash) = 32),
    response JSONB NOT NULL,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    CONSTRAINT asset_mutation_receipts_staff_operation_key
        UNIQUE (staff_id, operation, mutation_id)
);

CREATE INDEX asset_mutation_receipts_created_at_idx
    ON asset_mutation_receipts (created_at DESC);

CREATE FUNCTION prevent_asset_mutation_receipt_change()
RETURNS TRIGGER AS $$
BEGIN
    RAISE EXCEPTION 'asset mutation receipts are immutable';
END;
$$ LANGUAGE plpgsql;

CREATE TRIGGER asset_mutation_receipts_immutable
BEFORE UPDATE OR DELETE ON asset_mutation_receipts
FOR EACH ROW EXECUTE FUNCTION prevent_asset_mutation_receipt_change();
