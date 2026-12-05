# Temporal hardware profile change detection

The audit engine compares the two most recent observations for each active scanner agent. It evaluates manufacturer, model, CPU, memory capacity, and storage capacity. Operating-system changes are excluded because routine updates and reinstallations should not be interpreted as hardware identity changes.

A field is compared only when both observations contain usable values. Empty manufacturer/model/CPU values and non-positive capacity values are ignored rather than treated as changes. The finding includes both observation timestamps, previous and current values, the changed field names, and the agent identity. Its stable finding key includes the latest observation UUID so a later change produces a distinct review item.

## Heuristic confidence

- One changed hardware field: low severity / low heuristic confidence.
- Two changed hardware fields: medium severity / medium heuristic confidence.
- Three or more changed fields: high severity / high heuristic confidence.

This is a triage heuristic, not a calibrated statistical probability. It does not prove a device was replaced, modified, or cloned. Staff must verify the physical device before changing canonical inventory identity. No automatic relinking, replacement, or merge is performed.

## Data semantics

The comparison uses the latest two persisted observations, not every intermediate scan. If an agent has fewer than two observations, no temporal comparison is possible. If a field was previously unavailable, the first later known value establishes a baseline rather than generating a change alert.
