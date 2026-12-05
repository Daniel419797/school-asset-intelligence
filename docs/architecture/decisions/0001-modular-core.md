# ADR 0001: Microkernel-inspired modular monolith

- **Status:** Accepted for initial implementation
- **Date:** 2026-12-05
- **Decision owners:** Project maintainers

## Context

The system needs clear separation between inventory, device discovery, audit intelligence, QR workflows, reporting, maintenance, and synchronization. The architecture should allow capabilities to evolve independently without imposing the operational cost of a distributed system on the first school deployment.

## Decision

Use a microkernel-inspired modular monolith.

A small core provides shared mechanisms such as module registration, authorization enforcement, configuration, API routing, and event dispatch. Domain modules own their business rules and data boundaries. The initial modules run in one deployable service and communicate through explicit interfaces and versioned events.

The architecture is inspired by microkernel principles; it is not an operating-system kernel.

Future extension isolation may use WebAssembly/WASI. Arbitrary native dynamic-library loading is not part of the initial design because ABI compatibility, memory safety, and privilege boundaries would be difficult to guarantee.

## Consequences

### Positive

- Clear ownership and testable boundaries.
- One service to deploy and operate at the school.
- Lower network and operational complexity than microservices.
- Modules can be extracted later if a measured need emerges.
- Contracts make dependencies explicit.

### Trade-offs

- A modular monolith requires discipline to prevent hidden coupling.
- A shared process is not a fault-isolation boundary.
- Module registration does not automatically make a module safe.
- Database boundaries and migrations need explicit ownership.
- Event delivery requires idempotency and transactional outbox patterns for important changes.

## Rejected alternatives

**Microservices from day one:** Rejected because independent deployment, network failure handling, service discovery, and distributed observability would add cost without a demonstrated need.

**Unstructured monolith:** Rejected because direct cross-domain dependencies and shared-table writes would make future change risky.

**Native plugin loading from arbitrary binaries:** Deferred due to ABI, security, and lifecycle complexity.
