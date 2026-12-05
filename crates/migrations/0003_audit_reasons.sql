ALTER TABLE inventory_asset_history
    ADD COLUMN reason TEXT;

UPDATE inventory_asset_history
SET reason = 'Not recorded (before reason tracking was introduced)'
WHERE reason IS NULL;

ALTER TABLE inventory_asset_history
    ALTER COLUMN reason SET NOT NULL;

ALTER TABLE inventory_asset_history
    ADD CONSTRAINT inventory_asset_history_reason_length
    CHECK (char_length(reason) BETWEEN 1 AND 500);
