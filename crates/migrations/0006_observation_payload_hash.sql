ALTER TABLE device_observations
    ADD COLUMN payload_hash BYTEA NOT NULL
    DEFAULT decode(repeat('00', 32), 'hex');

ALTER TABLE device_observations
    ALTER COLUMN payload_hash DROP DEFAULT;
