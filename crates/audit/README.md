# Audit intelligence

The audit crate computes explainable findings from canonical inventory records, scanner observations, and manual agent-to-asset links. It also persists immutable audit snapshots and reason-bearing review evidence.

## Finding types

- **New device:** latest observation from an active agent that has not been reconciled to a canonical asset.
- **Possible duplicate hostname:** multiple active agents report the same normalized hostname.
- **Similar hardware profile:** distinct agents report matching manufacturer/model/CPU/memory/storage specifications. This is a low-severity review candidate, never proof of duplicate physical devices.
- **Hardware profile changed:** an agent's latest two observations differ in one or more comparable hardware fields. OS updates are excluded; confidence/severity is a heuristic.
- **Stale device:** a linked device has not reported for 24 hours.
- **Missing device:** a linked device has not reported for seven days.
- **Never observed:** a linked agent has not submitted a hardware observation.
- **Damaged asset:** a canonical asset is marked damaged by staff.

Absence is a freshness signal, not proof of loss. The audit engine does not infer physical damage from telemetry and does not automatically merge or delete assets.

## Persisted review

- Audit runs store immutable point-in-time finding snapshots.
- Finding acknowledgement, resolution, and reopening require a reason and append immutable events.
- Duplicate-device investigations record a human decision, evidence, and follow-up history; no automatic merge is performed.
- Time-bounded exceptions are manager-controlled, reason-bearing, and do not suppress the underlying finding.

## Actionable notifications

When a saved audit run is created, high- and medium-severity findings are promoted into a persistent staff inbox. Stable finding keys prevent duplicate inbox entries across repeated snapshots. Each staff member has an independent read receipt; finding acknowledgement and resolution use the existing role-controlled workflow and append-only event history.

See [actionable notifications](../../docs/actionable-notifications.md) for inbox behavior and API details.

## Operational trends

The repository exposes daily lifecycle transition counts and the latest saved audit snapshot per day for reporting. Scheduled reports persist inventory condition/lifecycle totals, a newly saved immutable audit run, and 30-day operational trends as versioned JSON archives. Schedule execution is coordinated by PostgreSQL row locks; archive retrieval and downloads are audited. See [operational trends](../../docs/operational-trends.md) and [scheduled reporting](../../docs/scheduled-reporting.md).

## Data boundaries

The audit engine uses the approved inventory and scanner evidence fields. It does not depend on serial numbers, MAC addresses, hardware UUIDs, or broad hardware fingerprints. Duplicate-hostname and similar-hardware findings must be reviewed by staff.
