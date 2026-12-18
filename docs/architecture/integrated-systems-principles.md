# Integrated Systems Engineering Principles

**Status:** Proposed engineering policy  
**Applies to:** School Asset Intelligence  
**Architecture baseline:** Rust-first, microkernel-inspired modular monolith  
**Last reviewed:** 18 December 2026

## 1. Purpose

This document records the long-term architectural direction discussed for School Asset Intelligence and establishes rules for deciding which architectural capabilities are worth implementing.

The goal is to build a coordinated system whose modules work together efficiently, safely, and predictably. The inspiration is systems-level co-design: specialised components, deliberate resource management, efficient communication, fault containment, and software that is designed around the platform it runs on.

This is a set of engineering principles, not a commitment to implement every capability described here. The existing product requirements, architecture overview, implementation roadmap, security requirements, and measured operational needs remain authoritative.

## 2. The governing idea

**Optimise the system as a whole, without making the core unnecessarily large.**

A collection of modules is not automatically an integrated system. Integration requires clear ownership, stable contracts, coordinated execution, consistent security enforcement, observable behaviour, and reliable failure handling.

At the same time, integration must not become tight coupling. Modules should remain replaceable and testable behind explicit interfaces.

The target is a small, dependable core with specialised domain modules—not a general-purpose operating system hidden inside an asset-management application.

## 3. What the current architecture already provides

The repository already describes and implements meaningful parts of this direction:

- A Rust-first microkernel-inspired modular monolith, deliberately deployed as a single service rather than a collection of microservices.
- A kernel/module host with module manifests, capability-policy validation, dependency ordering, lifecycle and health reporting.
- Versioned event envelopes and bounded in-process event notification.
- Domain ownership boundaries and transactional domain-event outbox/inbox infrastructure.
- Durable consumer receipts, per-aggregate checkpoints, idempotency, and event-stream integrity checks.
- PostgreSQL as the central source of truth and SQLite for durable scanner-side queued work.
- Local-first workflows that do not require a cloud round trip.
- Structured tracing, health endpoints, and basic process/module metrics.
- Human-reviewed audit findings and explicit controls against automatic, unsafe asset reconciliation.

These are existing architectural foundations. Their presence in code does not by itself mean every operational acceptance gate has passed; consult the implementation roadmap and current CI evidence.

## 4. Capabilities to evolve deliberately

The following are potential extensions of the current architecture. They should be introduced only when a concrete requirement or measured limitation justifies them.

### 4.1 Resource accounting and management

First make resource use visible and bounded:

- Track process and module-level CPU time where practical.
- Track memory use and queue growth.
- Bound queues, payload sizes, concurrency, and retry activity.
- Apply timeouts and cancellation to work that can become stuck.
- Expose resource exhaustion and backpressure clearly.

Do not begin by building a complex global resource allocator. The first objective is safe limits and useful measurements.

### 4.2 Workload scheduling

Use explicit task priorities and bounded concurrency where workloads compete.

Potential policies include:

- Keep interactive staff operations responsive.
- Bound concurrent scanner ingestion and audit work.
- Defer non-urgent report generation during heavy ingestion.
- Respect task dependencies, deadlines, cancellation, and retry limits.
- Apply backpressure rather than allowing unbounded queues.

Start with Tokio primitives and simple, testable policies. Consider adaptive scheduling only after production-like measurements demonstrate that static policies are insufficient.

### 4.3 Efficient data exchange

Reduce avoidable data copying and repeated work without weakening ownership or isolation.

Investigate, when profiling supports it:

- Reusable buffers and bounded payloads.
- Efficient serialization and event schemas.
- Query projections and caching with explicit invalidation rules.
- Memory mapping for suitable file-based workloads.
- Zero-copy techniques only on demonstrated hot paths.

Message passing and owned data remain the default when they make module boundaries safer and easier to reason about. Shared memory is not automatically faster once synchronization, complexity, and safety costs are included.

### 4.4 Platform and hardware abstraction

Keep platform-specific discovery and operating-system integration behind narrow interfaces.

For example, domain logic should consume normalized device observations rather than depend directly on Windows CIM, SMBIOS, or a particular host API.

Do not create speculative abstractions for hardware platforms or operating systems that the product has no credible requirement to support.

### 4.5 Fault containment and extension isolation

The existing module lifecycle and capability model should be strengthened with clear failure semantics:

- A module's failure should be visible and should not silently corrupt unrelated domains.
- Critical operations must have explicit timeout, retry, and recovery behaviour.
- A module restart must not duplicate non-idempotent effects.
- Permissions must be least-privilege and explicit.
- External or independently developed extensions may eventually run in a stronger isolation boundary.

WebAssembly/WASI is a candidate for selected untrusted or third-party extensions—not a mandatory execution format for every built-in module. Introduce it only when an actual extension or isolation requirement exists.

### 4.6 Observability and performance intelligence

Use structured logs, metrics, traces, health signals, and operational dashboards to answer concrete questions:

- Which operation is slow?
- Which queue is growing?
- Which module is failing?
- How old is the oldest pending item?
- Are retries making progress?
- Is the database or network the bottleneck?

Metrics must have an operational owner and a response. Avoid collecting high-cardinality or sensitive data without a clear purpose.

### 4.7 Durable event history

Retain events when auditability, recovery, or integration requires them. Preserve immutable evidence and make consumers idempotent.

Do not force every table or domain into full event sourcing. Canonical relational state plus a transactional outbox and selected immutable histories may be simpler and more appropriate.

## 5. Target conceptual model

The following is a conceptual model for how responsibilities can fit together. It is not a claim that every box is a separate service or that all proposed capabilities are implemented.

```mermaid
flowchart TB
    UI["Staff Dashboard and PWA"]
    subgraph CORE["Small Integrated Core"]
        HOST["Kernel / Module Host"]
        REG["Module Registry and Lifecycle"]
        CAP["Identity, Authorization and Capabilities"]
        BUS["Versioned Event Dispatch"]
        LIMITS["Resource Limits and Backpressure"]
        OBS["Health and Observability"]
    end
    subgraph DOMAIN["Domain Modules"]
        INV["Inventory"]
        DISC["Discovery"]
        AUD["Audit Intelligence"]
        QR["QR Identity"]
        SYNC["Synchronization"]
        REP["Reporting"]
    end
    subgraph PLATFORM["Platform Interfaces"]
        DB["PostgreSQL / SQLite"]
        OS["Operating-System Adapters"]
        NET["Network Interfaces"]
    end
    UI --> HOST
    HOST --> REG
    HOST --> CAP
    HOST --> BUS
    HOST --> LIMITS
    HOST --> OBS
    REG --> DOMAIN
    BUS <--> DOMAIN
    LIMITS --> DOMAIN
    DOMAIN --> PLATFORM
```

The core supplies shared mechanisms and enforces boundaries. Domain modules own business rules and domain data. Platform adapters isolate environmental details. The first deployment remains a single service with a local-first operational model.

## 6. Engineering rules: complexity must be earned

These rules apply to architecture proposals, implementation plans, code reviews, and roadmap changes.

1. **Start with a requirement.** Every new subsystem must identify the user, operational, security, or reliability problem it solves.
2. **Prefer the simplest sufficient design.** Choose the least complex approach that meets the requirement and its acceptance criteria.
3. **Keep the core small.** Put domain behaviour in domain modules. The kernel coordinates and enforces shared mechanisms; it must not become a dumping ground.
4. **Preserve module ownership.** A module must not reach into another module's private tables or implementation. Use explicit interfaces, contracts, or events.
5. **Do not distribute prematurely.** Keep modules in the modular monolith unless independent deployment, scaling, trust, or availability requirements justify a process/network boundary.
6. **Do not abstract speculatively.** An abstraction must protect a real boundary or support a credible requirement—not merely anticipate every imaginable future.
7. **Measure before optimising.** Establish a baseline, identify the bottleneck, and benchmark the change. Do not claim performance benefits from intuition alone.
8. **Use bounded work.** Queues, concurrency, payloads, retries, and resource consumption must have defensible limits and observable backpressure.
9. **Make failure semantics explicit.** Define timeout, retry, idempotency, cancellation, partial failure, and recovery behaviour for important workflows.
10. **Default to safe ownership and message passing.** Use shared memory, unsafe code, lock-free structures, or zero-copy paths only when profiling justifies their complexity and safety review is complete.
11. **Make advanced execution optional.** WebAssembly/WASI or other isolation runtimes must solve a real trust or extension problem; built-in modules do not need them by default.
12. **Do not build an AI scheduler without evidence.** Begin with deterministic priorities and standard runtime primitives. Add adaptive or learned decisions only if they measurably improve outcomes and remain explainable and controllable.
13. **Avoid duplicate sources of truth.** Every important entity must have a clear owner. Caches and projections must have documented freshness and rebuild behaviour.
14. **Keep security central.** Every module and interface must follow least privilege, explicit capabilities, input validation, secret handling, and audit requirements.
15. **Make observability actionable.** Every metric or alert must help diagnose a known failure mode or guide an operational decision.
16. **Test realistic failure modes.** Include duplicate delivery, restarts, outages, concurrency, partial failure, invalid input, and recovery—not only happy paths.
17. **Document operational cost.** New infrastructure must account for deployment, monitoring, backup, upgrades, incident response, and maintainer knowledge.
18. **Preserve portability.** Do not couple the system to a developer machine, personal path, fixed address, or one-off environment.
19. **Avoid premature performance targets.** Define targets from real school workflows and representative datasets; do not optimise for impressive but irrelevant benchmarks.
20. **Remove complexity that no longer pays for itself.** Revisit unused abstractions, redundant paths, unnecessary dependencies, and unowned metrics. Simplification is valid engineering work.

## 7. Architecture decision gate

A substantial architectural addition must have a short Architecture Decision Record (ADR) before implementation.

Each ADR must answer:

- What concrete problem exists?
- What evidence demonstrates the problem?
- What is the simplest viable option?
- What alternatives were considered, including doing nothing?
- Why is the chosen option better?
- What complexity, dependencies, security exposure, and operational burden does it add?
- How will success be measured?
- How can the decision be reversed or the component replaced?
- What evidence would cause us to reconsider the decision?

A proposal should be deferred if it cannot answer these questions clearly.

## 8. When a design is overengineered

Treat a design as overengineered when one or more of these conditions apply:

- Its complexity exceeds the demonstrated problem.
- It adds more operational burden than measurable benefit.
- It introduces a new service, database, queue, runtime, or deployment dependency without a real need.
- It duplicates a capability already provided reliably by the language, framework, database, or operating system.
- It optimises a path that is not a measured bottleneck.
- It makes routine development, debugging, deployment, or recovery materially harder.
- It creates abstractions with no current consumer or credible near-term requirement.
- It requires the team to maintain infrastructure that does not improve product outcomes.

Examples:

| Useful engineering | Likely overengineering |
|---|---|
| Bounded Tokio task concurrency | A custom general-purpose scheduler before a bottleneck exists |
| A small resource-usage dashboard | A predictive resource-allocation engine without workload evidence |
| Versioned events and idempotent consumers | A distributed message broker for an in-process single-service workflow |
| Narrow Windows discovery adapters | A universal hardware abstraction for unsupported platforms |
| WebAssembly for untrusted extensions | Running every built-in module in a WASM sandbox without a requirement |
| Buffer reuse on a profiled hot path | Unsafe shared-memory infrastructure throughout the codebase |
| Immutable audit records for important actions | Full event sourcing for every table without a recovery or audit need |

## 9. Practical decision checklist

Before adding a capability, reviewers should be able to answer:

- [ ] Is there a specific requirement or observed failure?
- [ ] Is the problem supported by evidence?
- [ ] Have we considered a simpler implementation?
- [ ] Does the change preserve module ownership and security boundaries?
- [ ] Are resource use and failure behaviour bounded?
- [ ] Can we test it, observe it, deploy it, and recover it?
- [ ] Is the operational and maintenance cost acceptable?
- [ ] Is there a clear success measure and a way to reverse the decision?
- [ ] Have the relevant documentation, tests, and roadmap status been updated?

If the answers are mostly unknown, do not build the infrastructure yet. Prototype or measure first.

## 10. Relationship to the implementation roadmap

This document does not create a new implementation milestone and does not authorize a broad rewrite.

The current roadmap remains the source of truth for implementation status and delivery order. In particular:

- Complete and verify the existing kernel/module-host acceptance gates.
- Keep CircleCI as the required CI provider and require current-head evidence.
- Prioritise existing scanner, deployment, security, backup/restore, synchronization, and school-pilot acceptance work.
- Add resource limits, scheduling improvements, data-exchange optimisations, or stronger isolation incrementally when a concrete requirement or measured bottleneck warrants them.
- Do not delay core product acceptance to pursue speculative runtime sophistication.

## 11. Long-term direction

The long-term ambition is a coordinated execution environment in which adding a module extends a coherent platform rather than creating another disconnected subsystem.

The platform should provide dependable shared mechanisms for lifecycle, identity, authorization, communication, resource limits, observability, and recovery. Specialised modules should remain independently understandable and replaceable.

**The governing rule is simple: build the smallest reliable core that supports the complexity the product actually needs. Complexity must be justified by evidence, and every added mechanism must earn its maintenance cost.**
