# Coordinated scanner batches

School Asset Intelligence supports durable multi-agent scan batches.

## Workflow

1. An administrator or inventory manager selects enrolled agents in **Scanner agents → Run a scanner batch**.
2. The server creates one batch and one durable job per selected agent in a single database transaction.
3. Each agent authenticates with its own bearer credential and polls `POST /api/v1/agent/jobs/next`.
4. The server leases a queued job to that agent for three minutes. Expired leases can be reclaimed; after five attempts an expired job is marked failed.
5. The agent uses the job ID as the scan run's external idempotency ID, uploads observations through the existing bounded batch API, and completes the scan.
6. The agent acknowledges the job through `POST /api/v1/agent/jobs/{job_id}/complete`.
7. Batch progress is aggregated from job states and is available to staff through the dashboard and read APIs.

## API

- `POST /api/v1/scan-batches` — administrator/inventory-manager; body: `{ "name": "...", "reason": "...", "agent_ids": ["..."] }`.
- `GET /api/v1/scan-batches` — staff; returns the latest 50 batches.
- `GET /api/v1/scan-batches/{batch_id}/jobs` — staff; returns per-agent job state.
- `POST /api/v1/agent/jobs/next` — agent-authenticated; returns a claimed job or JSON `null`.
- `POST /api/v1/agent/jobs/{job_id}/complete` — agent-authenticated; body: `{ "scan_run_id": "...", "succeeded": true }`.

Batch states are `queued`, `running`, `completed`, and `partial`. Job states are `queued`, `leased`, `completed`, and `failed`. A partial batch means at least one targeted agent failed after its retry budget. A scan run can itself be partial when one or more observations were rejected; it still records that the agent completed its assigned scan attempt.

## Agent check-in cadence and limitations

The Windows scheduled-task installer defaults to a 15-minute check-in interval. A queued batch is therefore not an immediate push notification: an offline computer cannot receive work, and a connected computer claims its job on its next scheduled check-in. The job lease is three minutes and the retry budget is five claims. Agents retain observations locally in SQLite when the server cannot be reached.

If an agent crashes after a scan run has completed but before acknowledging its job, the next attempt reuses the same external run ID. The agent detects the already-closed run and acknowledges the job without trying to append observations to a closed scan.

This is a pull-based LAN orchestration design, not remote execution. The server never opens inbound connections to school laptops. The agent initiates authenticated outbound requests to the configured inventory server.

## Operational security

- Only active enrolled agent credentials can claim or complete jobs.
- Raw agent tokens are not stored in the batch tables.
- Batch creation is reason-bearing and restricted to inventory managers and administrators.
- Jobs are scoped to their enrolled agent; a different agent cannot claim or complete them.
- Completion is accepted only for a scan run owned by the same agent and only while the job lease is still valid.


Batch progress reads also reconcile expired leases across the fleet. If the final lease expires after an agent disappears, opening or refreshing the batch list marks the exhausted job failed and updates the batch to `partial` instead of leaving it indefinitely `running`.
