# ADR 0003: In-process event dispatch for the first runtime

- **Status:** Accepted for M1
- **Date:** 2026-12-05
- **Decision owners:** Project maintainers

## Context

Built-in modules need a low-coupling way to publish domain events and react to events from other modules. The first deployment is a single service on a school host. Introducing a message broker before there is a demonstrated need would add deployment and operational burden.

## Decision

Use a bounded Tokio broadcast channel for ephemeral in-process event notifications between built-in modules during the initial kernel implementation.

The event envelope includes an event ID, type, schema version, occurrence marker, producer module, correlation ID, optional causation ID, and JSON payload.

The API explicitly reports:
- Publication with no active subscribers.
- Subscriber lag when a receiver cannot keep up with the bounded buffer.
- Closed subscriptions.

The in-process bus is a notification mechanism, not a durable queue. Successful publication does not mean the event was persisted or processed.

## Durability path

Before inventory, audit, or synchronization workflows rely on recoverable event delivery, implement a database-backed transactional outbox and consumer inbox:

1. Commit domain state and outbox event in one database transaction.
2. Dispatch persisted events with retry and backoff.
3. Deduplicate consumer processing using event IDs or equivalent idempotency keys.
4. Quarantine poison events with operator-visible diagnostics.
5. Define per-aggregate ordering where business rules require it.

The local broadcast bus may remain useful for low-latency in-process notifications after durable persistence is introduced.

## Consequences

### Positive

- No external broker required for the first single-host deployment.
- Strongly typed envelope contract is shared across modules.
- Bounded memory use.
- Slow subscribers receive an explicit lag signal rather than silently assuming complete delivery.

### Trade-offs

- Events are lost on process restart.
- Subscribers can miss events when they lag beyond buffer capacity.
- No replay, persistence, or cross-process delivery.
- Consumers must not use this bus as the sole record of important state transitions.

## Rejected alternatives

**External broker from day one:** Deferred until deployment scale or independent module processes justify the operational cost.

**Unbounded in-memory queue:** Rejected because a stalled consumer could cause unbounded memory growth.
