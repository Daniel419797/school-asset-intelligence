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

## Required API and dashboard behaviour

The next implementation increment must expose authenticated read/update/history endpoints and a dashboard comparison view. Only technicians, inventory managers, and administrators may submit an investigation; viewers may read. Every write must use the authenticated staff identity, validate the finding type is `possible_duplicate_hostname` or `similar_hardware_profile`, require a reason, and append an event transactionally.

The comparison view must show the complete candidate set and its available observations side by side, including hostname, department, location, last-seen time, manufacturer/model, CPU, memory, and storage. Missing values must be shown as unavailable rather than inferred. It must not offer an automatic merge action.
