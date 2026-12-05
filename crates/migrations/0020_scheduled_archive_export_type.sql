ALTER TABLE report_export_events
    DROP CONSTRAINT report_export_events_export_type_check;

ALTER TABLE report_export_events
    ADD CONSTRAINT report_export_events_export_type_check
    CHECK (export_type IN ('asset_csv', 'audit_csv', 'management_pdf', 'scheduled_archive_json'));
