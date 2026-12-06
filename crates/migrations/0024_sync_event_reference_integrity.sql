-- Ensure inbox receipts and checkpoints always reference the exact event
-- envelope they claim to have processed, not merely an existing event UUID.
ALTER TABLE domain_events
    ADD CONSTRAINT domain_events_event_aggregate_version_key
    UNIQUE (event_id, aggregate_type, aggregate_id, aggregate_version);

ALTER TABLE sync_consumer_inbox
    ADD CONSTRAINT sync_consumer_inbox_event_envelope_fk
    FOREIGN KEY (event_id, aggregate_type, aggregate_id, aggregate_version)
    REFERENCES domain_events (event_id, aggregate_type, aggregate_id, aggregate_version)
    ON DELETE RESTRICT;

ALTER TABLE sync_consumer_checkpoints
    ADD CONSTRAINT sync_consumer_checkpoints_event_envelope_fk
    FOREIGN KEY (last_event_id, aggregate_type, aggregate_id, last_version)
    REFERENCES domain_events (event_id, aggregate_type, aggregate_id, aggregate_version)
    ON DELETE RESTRICT;
