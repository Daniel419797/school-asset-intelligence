# Device Constellation

The Device Constellation is a functional visualization and operational navigation surface over authoritative inventory, discovery, and audit data. It is not an independent database and must not invent state for visual effect.

## Data inputs

- Inventory module: canonical asset ID, department, laboratory, location, lifecycle status, and approved condition state.
- Discovery module: scan session, observed device candidate, observation timestamp, match confidence, and scanner provenance.
- Audit Intelligence: audit scope, finding type, evidence, review status, and last-observed context.
- Audit Timeline: authorized changes and linked event/history references.

## Node lifecycle

A node represents one of the following explicitly distinguished entities:

1. **Registered asset:** linked to a canonical asset ID and asset profile.
2. **Newly discovered candidate:** an observation without a sufficiently confident asset match; shown as provisional and awaiting review.
3. **Not observed in audit:** a registered asset not observed within a completed audit scope; shown with last-seen and audit details, never as proof of permanent loss.
4. **Condition flagged:** a registered asset with an authorized condition report, with the source and date available.
5. **Stale observation:** data older than the configured freshness threshold, distinguished from a current live observation.

A single asset may carry more than one state (for example, stale and condition-flagged). The UI must avoid collapsing these independent dimensions into one ambiguous status.

## Interaction requirements

- Group nodes by department, laboratory, or physical location.
- Support search and filters for status, location, department, audit, and discovery state.
- Selecting a node opens the canonical asset detail view and its complete history.
- Selecting a provisional candidate opens its observation evidence and a controlled review/matching workflow.
- Live scan events update the current scan overlay progressively; show progress, timestamps, errors, and partial completion.
- Users can switch to a searchable accessible list that exposes the same data and actions.
- Provide keyboard navigation, accessible labels, sufficient contrast, and a reduced-motion mode.
- For large inventories, use clustering, canvas/WebGL or DOM virtualization as appropriate. Performance must be measured with a representative 100+ device dataset and larger synthetic datasets.

## Consistency and safety

- The Constellation is a read model/projection, not a second source of truth.
- Node selection resolves by stable asset or observation identifier, never by visual position.
- A scan event is not equivalent to a confirmed asset registration.
- Network reachability, last observation, audit absence, and physical condition are separate facts.
- The UI must show when data is stale or when a live scan is incomplete.
- Visual state changes must be traceable to persisted events or records.

## Current implementation boundary\n\nThe authenticated `GET /api/v1/constellation` projection groups canonical assets and the latest observations from active scanner agents by department and location. Registered nodes carry canonical asset IDs, condition, and lifecycle. Discovery nodes carry hardware/OS facts and remain explicitly unmatched until staff review. Inventory managers can manually reconcile an agent to one canonical asset; the link is one-to-one and link/unlink reasons are retained in immutable history. Linked assets become stale after 24 hours and missing after seven days without a new observation. The Next.js client renders new, online, stale, and missing states, and opens observation history for unmatched candidates. Duplicate hostname and similar hardware profile detection, persisted audit runs, reason-bearing review workflows, and duplicate investigations are implemented. Automated asset reconciliation remains intentionally human-controlled.\n\n## Acceptance criteria

- A synthetic dataset groups devices correctly by department, laboratory, and location.
- A completed audit makes not-observed assets visually distinguishable and exposes last-seen context.
- A new unmatched observation appears as a provisional candidate, not a trusted registered asset.
- An authorized condition report produces a condition indicator with provenance.
- Selecting a registered node opens the correct asset profile and full timeline.
- During a simulated batch scan, newly received observations update progress and the visual surface without page reload.
- Filters and search return the same results as the accessible list view.
- Stale data, partial scans, and disconnected agents are visually distinguishable.
- The interface remains usable with at least 120 synthetic assets and supports reduced motion and keyboard operation.


## Evidence and reporting shortcuts

The main workspace places a compact evidence navigation strip beneath the inventory metrics. It links the current discovery/missing/stale signals to the audit workspace, unread alerts to the notification inbox, active runs to scan history, and trend/export/archive evidence to management reports. The links are operational routes, not decorative cards.
