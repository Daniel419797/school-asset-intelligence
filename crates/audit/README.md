# Audit intelligence

The audit crate computes a live, read-only audit snapshot from canonical inventory records, scanner observations, and manual agent-to-asset links.

## Initial finding types

- **New device:** latest observation from an active agent that has not been reconciled to an asset.
- **Possible duplicate:** multiple active agents report the same normalized hostname. This is a review signal, not proof of duplicate physical hardware.
- **Stale device:** a linked device has not reported a new observation for 24 hours.
- **Missing device:** a linked device has not reported a new observation for seven days.
- **Never observed:** a linked agent has not submitted any hardware observation.
- **Damaged asset:** a canonical asset is marked damaged by staff.

The first version does not infer physical damage from telemetry and does not automatically merge or delete records. It intentionally does not use serial numbers, MAC addresses, hardware UUIDs, or broad hardware fingerprints. A duplicate-hostname finding must be reviewed by staff.

Findings are recomputed from current source data on request. Persisted audit runs, assignment/acknowledgement, resolution history, and configurable freshness thresholds are future work.
