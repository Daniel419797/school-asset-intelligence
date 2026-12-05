# Operational trend reporting

The management report exposes two daily time series over a selectable 7–365 day window (default 30 days).

## Lifecycle transitions

The lifecycle series reads append-only `inventory_asset_history` events where `action = 'asset.lifecycle_changed'`. It groups transitions by UTC day and counts the destination state recorded in `new_state.lifecycle`:

- `entered_active`
- `entered_in_repair`
- `entered_retired`

These are transition counts, not daily asset totals. Initial asset registration is not counted as a lifecycle transition.

## Audit finding volume

The audit series uses the latest saved immutable audit snapshot per UTC day. It reports high, medium, low, and total finding counts. Selecting only the latest run per day prevents multiple manual snapshots on one day from inflating the trend. Days without a saved audit snapshot are omitted; this is not interpreted as zero findings.

## API and interface

- `GET /api/v1/reports/trends?days=30` returns both time series to authenticated staff.
- The Next.js proxy is `/api/reports/trends`.
- The management report renders separate lifecycle and audit charts with legends and accessible descriptions.

The lifecycle chart is based on historical state transitions; the current lifecycle distribution remains available in the report's summary section. Audit trend coverage begins when saved audit snapshots are created. The query window is clamped to 7–365 days. Migration `0018_lifecycle_trend_index.sql` adds a partial index for lifecycle-history aggregation.

Database-backed integration tests and CircleCI validation remain in the post-build validation phase.
