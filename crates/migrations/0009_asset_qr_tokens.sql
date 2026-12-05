CREATE TABLE inventory_asset_qr_tokens (
    id UUID PRIMARY KEY,
    asset_id UUID NOT NULL REFERENCES inventory_assets(id),
    token_hash BYTEA NOT NULL UNIQUE,
    created_by UUID NOT NULL REFERENCES staff_users(id),
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    revoked_at TIMESTAMPTZ,
    revoked_by UUID REFERENCES staff_users(id),
    revocation_reason VARCHAR(500)
);

CREATE UNIQUE INDEX inventory_asset_qr_tokens_active_asset_idx
    ON inventory_asset_qr_tokens (asset_id)
    WHERE revoked_at IS NULL;

CREATE TABLE inventory_asset_qr_events (
    id UUID PRIMARY KEY,
    qr_token_id UUID NOT NULL REFERENCES inventory_asset_qr_tokens(id),
    asset_id UUID NOT NULL REFERENCES inventory_assets(id),
    actor_staff_id UUID NOT NULL REFERENCES staff_users(id),
    action VARCHAR(32) NOT NULL CHECK (action IN ('qr.created', 'qr.revoked')),
    reason VARCHAR(500) NOT NULL CHECK (char_length(reason) BETWEEN 1 AND 500),
    recorded_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

CREATE INDEX inventory_asset_qr_events_asset_time_idx
    ON inventory_asset_qr_events (asset_id, recorded_at DESC);

CREATE FUNCTION reject_inventory_asset_qr_event_mutation()
RETURNS trigger
LANGUAGE plpgsql
AS $$
BEGIN
    RAISE EXCEPTION 'asset QR event history is append-only';
END;
$$;

CREATE TRIGGER inventory_asset_qr_events_immutable
BEFORE UPDATE OR DELETE ON inventory_asset_qr_events
FOR EACH ROW EXECUTE FUNCTION reject_inventory_asset_qr_event_mutation();
