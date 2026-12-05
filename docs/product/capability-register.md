# Product capability register

**Status:** Approved product scope — initial and planned capabilities  
**Purpose:** This register is the source of truth for the capabilities explicitly requested for the school inventory project. A capability is not considered implemented until its acceptance criteria are tested.

| Capability | Product behaviour | Initial acceptance evidence |
|---|---|---|
| Intelligent Discovery | Identify previously unknown laptops from approved network/device observations. | Synthetic audit demonstrates a newly observed device without auto-registering it as trusted. |
| Device Fingerprinting | Correlate observations with an asset using multiple hardware identifiers. | Tests cover renamed devices, missing attributes, replaced components, duplicate candidates, and low-confidence matches. |
| Audit Intelligence | Detect and explain missing, duplicate, new, and changed devices. | Synthetic audit fixture produces the expected findings with evidence and review state. |
| QR Identity | Give each laptop a unique scannable physical identity. | QR resolves to the correct asset; QR possession alone cannot authorize edits. |
| Mobile Operations | Let authorized staff scan QR labels and update device records by phone. | Mobile browser workflow performs an authenticated, auditable update. |
| Batch Scanner | Collect observations from multiple laptops without manual per-device submission. | Batch run reports per-device success/failure and safely retries interrupted submissions. |
| Audit Timeline | Record who changed what, when, and why. | Asset history shows actor, action, timestamp, reason, and correlation reference. |
| Evidence-Based Reports | Generate PDF reports backed by inventory and audit evidence. | Report totals reconcile to a defined audit scope and include generation time and filters. |
| Network Monitor | Show scanner connectivity and collection progress. | Dashboard reports last-seen, agent version, queue depth, and batch progress with stale-state indicators. |

## Product rules

- Findings must be explainable and reviewable; absence from one scan is not proof of theft or permanent loss.
- Device fingerprints are probabilistic matching evidence, not immutable identity.
- Physical damage is recorded by an authorized human inspection, not inferred from ordinary hardware telemetry.
- QR codes contain opaque identifiers, not sensitive hardware data.
- Batch collection must expose partial failure; it must never report a fully successful run when devices were skipped or rejected.
- Reports must state their audit scope and distinguish observed facts from unresolved findings.
- Network status must distinguish connected, stale, unreachable, queued, and synchronized states.

## Scope discipline

This register preserves all nine requested capabilities. Their implementation is staged across the roadmap; none should be silently dropped when milestones are reorganized.
