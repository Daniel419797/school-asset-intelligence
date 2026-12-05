# Scan-run history and live progress

Authenticated staff can retrieve recent scanner runs through `GET /api/v1/scans?limit=50`. The endpoint clamps the requested limit to 1–200 and returns each run with its scanner identity, department, location, status, start/completion timestamps, and accepted, duplicate, and rejected observation counts.

The `/scans` dashboard page polls this endpoint every five seconds while open. It displays running/completed/partial/failed states, elapsed duration, per-run counts, and links to the scanner record. Each run can be expanded to retrieve and inspect its accepted observations, including hostname, manufacturer/model, CPU, memory, storage, and observation time, through `GET /api/v1/scans/{scan_run_id}/observations`. The top-level counters are explicitly scoped to the latest 100 runs shown by the page.

A running scan's counts are incremental because observation batches update the persisted run counters. The current agent protocol does not send an expected device count, so the UI intentionally does not invent a percentage-complete indicator. Full batch progress still needs an expected target, multi-agent batch grouping, and a clear partial-failure rollup.
