# ADR 0002: Local-first operation with asynchronous synchronization

- **Status:** Accepted for initial implementation
- **Date:** 2026-12-05
- **Decision owners:** Project maintainers

## Context

The school has a Wi-Fi/LAN network, but internet availability and the project owner's physical presence at school cannot be assumed. Core inventory work must not stop because a cloud service is unavailable.

## Decision

The school LAN is the primary operational environment. The central service and authoritative school database should run on a stable host at the school for the initial deployment. Agents retain observations durably until the local service acknowledges them.

Remote access and off-site synchronization are optional capabilities. When configured, they operate asynchronously and must not be required for ordinary LAN operations.

The developer's personal laptop is a development and test host, not the long-term production host.

## Consequences

- The school needs a stable host and backup plan before production rollout.
- A reserved LAN address or stable local DNS name is required.
- Agents need bounded durable queues, retry with backoff, and explicit acknowledgement.
- Remote synchronization needs idempotency, checkpoints, and conflict handling.
- Internet loss must not block LAN workflows.
- A school LAN/router failure may still interrupt access to the local service; offline agent queues protect collected observations until connectivity returns.

## Open questions

- Which machine will be the permanent school host?
- Will the host run Linux or Windows?
- What remote access method is acceptable to the school?
- What retention and backup policy will the school approve?
