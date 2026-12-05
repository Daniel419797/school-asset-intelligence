# Duplicate-device investigation

Duplicate-hostname and similar-hardware-profile findings are evidence signals, not identity decisions. Shared model, CPU, memory, or storage specifications are common in school fleets and must never trigger an automatic merge.

## Decision classifications

- `same_physical_device`: staff physically or otherwise reliably verified that the observations refer to one physical laptop. This records the conclusion only; it does not merge agents or inventory records.
- `distinct_devices`: staff verified that the candidates are separate physical laptops.
- `false_positive`: the alert was produced by misleading or insufficient evidence.
- `physical_inspection_required`: the available evidence is inconclusive and an inspection is required.

Each decision requires a reason (1–500 characters). A follow-up-required decision also requires a follow-up timestamp. The current decision is stored separately from append-only decision events so the latest state can be queried without losing prior reviews.

## Persistence and integrity

Migration `0012_duplicate_investigations.sql` creates the current-decision and event-history tables. Events capture the finding key, actor, classification, status, reason, optional follow-up date, and timestamp. Database triggers reject event updates and deletes.

The finding key is intentionally not a foreign key to `audit_run_findings`: the same stable finding can appear in multiple immutable audit runs. The application layer must validate that a key exists in a persisted run before accepting a decision.

## API and dashboard implementation

The following authenticated endpoints are implemented:

- `POST /api/v1/audit/duplicates/review` — submit or revise a decision.
- `GET /api/v1/audit/duplicates/{finding_key}` — retrieve the current decision.
- `GET /api/v1/audit/duplicates/{finding_key}/history` — retrieve append-only decision history.

The Next.js dashboard proxies these endpoints and exposes outcome controls on duplicate-hostname and similar-hardware findings. Only staff roles with asset-update permission (administrator, inventory manager, technician) may submit an investigation; viewers may read. Writes use the authenticated staff identity, validate that the finding is a duplicate candidate in a persisted audit run, require a reason, and append an event in the same transaction.

The dashboard still needs a side-by-side candidate evidence comparison and a visible event-history panel. That comparison must show the complete candidate set and available observations, including hostname, department, location, last-seen time, manufacturer/model, CPU, memory, and storage. Missing values must be shown as unavailable rather than inferred. It must not offer an automatic merge action.
