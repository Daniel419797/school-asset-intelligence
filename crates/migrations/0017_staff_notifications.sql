-- Persistent staff inbox entries derived from immutable audit findings.
-- A stable finding key prevents repeated audit snapshots from spamming the inbox.
CREATE TABLE staff_notifications (
    id UUID PRIMARY KEY,
    finding_key TEXT NOT NULL UNIQUE CHECK (char_length(finding_key) BETWEEN 1 AND 500),
    run_id UUID NOT NULL REFERENCES audit_runs(id),
    severity VARCHAR(16) NOT NULL CHECK (severity IN ('high', 'medium')),
    finding JSONB NOT NULL,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

CREATE INDEX staff_notifications_created_idx
    ON staff_notifications (severity, created_at DESC);

CREATE TABLE staff_notification_receipts (
    notification_id UUID NOT NULL REFERENCES staff_notifications(id) ON DELETE CASCADE,
    staff_id UUID NOT NULL REFERENCES staff_users(id) ON DELETE CASCADE,
    read_at TIMESTAMPTZ,
    PRIMARY KEY (notification_id, staff_id)
);

CREATE INDEX staff_notification_receipts_staff_read_idx
    ON staff_notification_receipts (staff_id, read_at);
