# Report export audit trail

Every report export is recorded before the browser receives a CSV download or opens the print dialog.

Supported export types:
- `asset_csv`
- `audit_csv`
- `management_pdf`

Each event records the authenticated staff identity, export type, record count, a bounded JSON filter/snapshot descriptor, and database timestamp. The event table rejects updates and deletes at the database layer.

The staff-facing export endpoint is `POST /api/v1/reports/exports`. Inventory managers and administrators can review the latest events through `GET /api/v1/reports/exports?limit=50`; ordinary staff cannot inspect the export history.

The report UI deliberately blocks file generation if the server cannot record the event. This makes export auditing fail closed rather than silently producing an untracked export. The PDF event is recorded when the print dialog is opened; the application cannot verify whether the user subsequently saves the print output as a PDF.

The event records describe the report snapshot and count, not the exported file contents. They do not record file bytes, destination, or whether the user shared the resulting file.
