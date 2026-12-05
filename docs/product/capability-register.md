# Product capability register

**Status:** Approved product scope — initial and planned capabilities  
**Purpose:** This register is the source of truth for capabilities explicitly requested for the school inventory project. A capability is not implemented until its acceptance criteria are tested.

| Capability | Product behaviour | Initial acceptance evidence |
|---|---|---|
| Intelligent Discovery | Identify previously unknown laptops from approved network/device observations. | Synthetic audit demonstrates a newly observed device without auto-registering it as trusted. |
| Device Fingerprinting | Correlate observations with an asset using multiple hardware identifiers. | Tests cover renamed devices, missing attributes, replaced components, duplicate candidates, and low-confidence matches. |
| Audit Intelligence | Detect and explain missing, duplicate, new, and changed devices. | Synthetic audit fixture produces expected findings with evidence and review state. |
| QR Identity | Give each laptop a unique scannable physical identity. | QR resolves to the correct asset; QR possession alone cannot authorize edits. |
| Mobile Operations | Let authorized staff scan QR labels and update device records by phone. | Mobile browser workflow performs an authenticated, auditable update. |
| Batch Scanner | Collect observations from multiple laptops without manual per-device submission. | Batch run reports per-device success/failure and safely retries interrupted submissions. |
| Audit Timeline | Record who changed what, when, and why. | Asset history shows actor, action, timestamp, reason, and correlation reference. |
| Evidence-Based Reports | Generate PDF reports backed by inventory and audit evidence. | Report totals reconcile to a defined audit scope and include generation time and filters. |
| Network Monitor | Show scanner connectivity and collection progress. | Dashboard reports last-seen, agent version, queue depth, and batch progress with stale-state indicators. |
| Device Constellation | Interactive, functional visual map of registered and discovered devices, grouped by department, laboratory, or location. | Nodes reflect live persisted state; filters/grouping work; scan events update the view; selecting a node opens the canonical asset profile and history. |

## Device Constellation — functional requirements

The Constellation is an operational inventory interface, not a decorative network animation.

- Every registered laptop is represented by a selectable node linked to its canonical asset ID.
- Nodes are grouped by department, laboratory, or physical location using inventory metadata.
- Newly discovered devices appear as provisional/unmatched nodes and remain visibly distinct until reviewed and associated with an asset.
- Devices marked not observed in a completed audit are visually distinguishable, with last-seen time and audit scope. A device must not be labelled permanently missing solely because it was not seen.
- Damaged condition indicators come from authorized human inspection records, not guesses from hardware telemetry.
- Selecting a node opens the asset's canonical profile, status, observations, and complete audit timeline.
- During a scan, incoming discovery observations update the view progressively and show scan progress, last update time, and partial failures.
- Filters and grouping must operate on actual inventory attributes. Users must be able to move between visual overview and a searchable accessible list.
- The interface must handle large inventories without requiring every node to be rendered as an expensive animated object. Clustering, virtualization, and reduced-motion modes should be considered.
- Node colour must not be the sole way to convey state; use labels, shapes, icons, and accessible text.
- The Constellation must clearly distinguish live observation, last-known state, stale state, and inferred audit finding.

## Product rules

- Findings must be explainable and reviewable; absence from one scan is not proof of theft or permanent loss.
- Device fingerprints are probabilistic matching evidence, not immutable identity.
- Physical damage is recorded by an authorized human inspection, not inferred from ordinary hardware telemetry.
- QR codes contain opaque identifiers, not sensitive hardware data.
- Batch collection must expose partial failure; it must never report a fully successful run when devices were skipped or rejected.
- Reports must state their audit scope and distinguish observed facts from unresolved findings.
- Network status must distinguish connected, stale, unreachable, queued, and synchronized states.
- The Device Constellation is a view over authoritative inventory, discovery, and audit data; it must not create a competing source of truth.

## Scope discipline

This register preserves all ten requested capabilities, including the Device Constellation. Their implementation is staged across the roadmap; none should be silently dropped when milestones are reorganized.
