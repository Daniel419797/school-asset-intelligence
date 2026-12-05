# Scheduled reporting and archive operations

## Schedule definitions

Inventory managers and administrators can create, pause, and resume report schedules. All staff can read schedule definitions and archived run summaries.

The first release uses a UTC interval scheduler rather than local wall-clock times:

- Hourly: 60 minutes (minimum supported interval).
- Daily: 1,440 minutes.
- Weekly: 10,080 minutes.
- The API accepts any interval from 60 to 10,080 minutes.

The first run is due on the next scheduler tick after schedule creation or re-enabling (normally within 30 seconds). Subsequent runs follow the selected interval from the previous execution. Schedules are stored in PostgreSQL, so they survive server restarts.

## Execution

The Rust server starts a background scheduler when PostgreSQL-backed audit services are configured. It checks for due work every 30 seconds and processes up to five schedules per tick. PostgreSQL row locks with `SKIP LOCKED` prevent two server instances from executing the same due schedule concurrently.

If the server is offline when a schedule becomes due, it executes after the service returns. Missed intervals are coalesced into one run; the scheduler does not generate a burst of historical reports for every missed interval. The next due time is advanced from the later of the current time and the previous due time.

Each successful archive contains:
- Schema version and generation timestamp.
- Inventory totals by condition and lifecycle.
- A newly persisted immutable audit run and its full point-in-time finding evidence. High/medium findings also enter the staff notification inbox through the existing deduplicated workflow.
- Thirty-day lifecycle transition and audit trend data.

Failed runs are recorded with an error message and no report payload. The scheduler never marks a failed run as successful.

## Archive and access auditing

Scheduled run records are append-only at the database layer. The schedule definition remains mutable so managers can pause or resume it; a schedule cannot be deleted while archived runs reference it.

All authenticated staff can list run summaries and retrieve a report archive. Every successful archive retrieval writes an immutable access event with the staff account, run identifier, action, and timestamp. Inventory managers and administrators can inspect the access history.

Downloading a JSON archive from the dashboard also records a report export event before the browser receives the file. The export type is `scheduled_archive_json`.

## API

- `GET /api/v1/reports/schedules`
- `POST /api/v1/reports/schedules` (manager/admin)
- `PATCH /api/v1/reports/schedules/{schedule_id}/enabled` (manager/admin)
- `GET /api/v1/reports/scheduled-runs?limit=50`
- `GET /api/v1/reports/scheduled-runs/{run_id}` (retrieval is audited)
- `GET /api/v1/reports/archive-access?limit=50` (manager/admin)

Migrations `0019_scheduled_report_archives.sql`, `0020_scheduled_archive_export_type.sql`, and `0021_scheduled_report_access_events.sql` add schedule definitions, immutable run archives, audited archive export classification, and immutable retrieval history. The dashboard exposes schedule creation, pause/resume, run history, JSON archive downloads, and manager-only access history.

## Format boundary

The archive is a structured JSON snapshot, not a server-rendered PDF. Staff can use the existing management report's browser print-to-PDF workflow for a formatted document. A future reporting renderer can consume the versioned JSON archive without changing the scheduler or historical evidence model.
