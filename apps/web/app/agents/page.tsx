"use client";

import { FormEvent, useEffect, useState } from "react";
import type { DiscoveryAgent, ScanBatchJob, ScanBatchSummary, Staff } from "@/lib/types";

type Enrollment = { token: string; agent: DiscoveryAgent };

export default function AgentsPage() {
  const [staff, setStaff] = useState<Staff | null>(null);
  const [authLoading, setAuthLoading] = useState(true);
  const [agents, setAgents] = useState<DiscoveryAgent[]>([]);
  const [scanBatches, setScanBatches] = useState<ScanBatchSummary[]>([]);
  const [selectedBatchId, setSelectedBatchId] = useState("");
  const [selectedBatchJobs, setSelectedBatchJobs] = useState<ScanBatchJob[]>([]);
  const [selectedAgentIds, setSelectedAgentIds] = useState<string[]>([]);
  const [enrollment, setEnrollment] = useState<Enrollment | null>(null);
  const [batchEnrollments, setBatchEnrollments] = useState<Enrollment[]>([]);
  const [reasons, setReasons] = useState<Record<string, string>>({});
  const [loading, setLoading] = useState(true);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState("");
  const [notice, setNotice] = useState("");
  const [copied, setCopied] = useState(false);
  const canManageAgents = staff?.role === "administrator";
  const canRunBatches = canManageAgents || staff?.role === "inventory_manager";

  async function loadScanBatches() {
    try {
      const response = await fetch("/api/scan-batches", { cache: "no-store" });
      const result = await response.json();
      if (response.ok) setScanBatches(result as ScanBatchSummary[]);
    } catch { /* Progress refreshes on the next poll. */ }
  }

  async function loadBatchJobs(batchId: string) {
    try {
      const response = await fetch("/api/scan-batches/" + encodeURIComponent(batchId) + "/jobs", { cache: "no-store" });
      const result = await response.json();
      if (response.ok) setSelectedBatchJobs(result as ScanBatchJob[]);
    } catch { setSelectedBatchJobs([]); }
  }

  async function loadAgents() {
    setLoading(true);
    setError("");
    try {
      const response = await fetch("/api/agents", { cache: "no-store" });
      const result = await response.json();
      if (!response.ok) throw new Error(result.error ?? "Unable to load scanner agents.");
      setAgents(result as DiscoveryAgent[]);
    } catch (caught) {
      setError(caught instanceof Error ? caught.message : "Unable to load scanner agents.");
    } finally {
      setLoading(false);
    }
  }

  useEffect(() => {
    fetch("/api/session/me", { cache: "no-store" })
      .then(async (response) => response.ok ? (await response.json()) as Staff : null)
      .then(setStaff)
      .catch(() => setStaff(null))
      .finally(() => setAuthLoading(false));
  }, []);

  useEffect(() => {
    if (canRunBatches) { void loadAgents(); void loadScanBatches(); }
    else if (staff) setLoading(false);
  }, [canRunBatches, staff]);

  useEffect(() => {
    if (!canRunBatches) return;
    const timer = window.setInterval(() => {
      void loadScanBatches();
      if (selectedBatchId) void loadBatchJobs(selectedBatchId);
    }, 5000);
    return () => window.clearInterval(timer);
  }, [canRunBatches, selectedBatchId]);

  async function createScanBatch(event: FormEvent<HTMLFormElement>) {
    event.preventDefault();
    const formElement = event.currentTarget;
    const form = new FormData(formElement);
    const name = String(form.get("batchName") ?? "").trim();
    const reason = String(form.get("batchReason") ?? "").trim();
    if (!name || !reason || selectedAgentIds.length === 0) {
      setError("Enter a batch name and reason, then select at least one active agent.");
      return;
    }
    setBusy(true);
    setError("");
    setNotice("");
    try {
      const response = await fetch("/api/scan-batches", {
        method: "POST",
        headers: { "Content-Type": "application/json" },
        body: JSON.stringify({ name, reason, agent_ids: selectedAgentIds }),
      });
      const result = await response.json();
      if (!response.ok) throw new Error(result.error ?? "Unable to create scan batch.");
      const batch = result as ScanBatchSummary;
      setNotice("Scan batch queued. Selected agents will claim their jobs when their scanners next check in.");
      setSelectedAgentIds([]);
      setSelectedBatchId(batch.id);
      await loadScanBatches();
      await loadBatchJobs(batch.id);
      formElement.reset();
    } catch (caught) {
      setError(caught instanceof Error ? caught.message : "Unable to create scan batch.");
    } finally { setBusy(false); }
  }

  async function enroll(event: FormEvent<HTMLFormElement>) {
    event.preventDefault();
    const formElement = event.currentTarget;
    const form = new FormData(formElement);
    setBusy(true);
    setError("");
    setNotice("");
    try {
      const response = await fetch("/api/agents", {
        method: "POST",
        headers: { "Content-Type": "application/json" },
        body: JSON.stringify({
          name: String(form.get("name") ?? ""),
          department: String(form.get("department") ?? ""),
          location: String(form.get("location") ?? ""),
          reason: String(form.get("reason") ?? ""),
        }),
      });
      const result = await response.json();
      if (!response.ok) throw new Error(result.error ?? "Agent enrollment failed.");
      setEnrollment(result as Enrollment);
      setCopied(false);
      formElement.reset();
      setNotice("Agent enrolled. Copy its token now; it cannot be retrieved again.");
      await loadAgents();
    } catch (caught) {
      setError(caught instanceof Error ? caught.message : "Agent enrollment failed.");
    } finally {
      setBusy(false);
    }
  }

  async function enrollBatch(event: FormEvent<HTMLFormElement>) {
    event.preventDefault();
    const formElement = event.currentTarget;
    const form = new FormData(formElement);
    const reason = String(form.get("batchReason") ?? "").trim();
    const rows = String(form.get("devices") ?? "")
      .split(/\r?\n/)
      .map((line) => line.split("\t").map((value) => value.trim()))
      .filter((columns) => columns.some(Boolean));

    if (rows.length === 0 || rows.length > 100 || rows.some((columns) => columns.length !== 3 || columns.some((value) => !value))) {
      setError("Paste 1–100 tab-separated rows with exactly: agent name, department, location.");
      return;
    }
    if (!reason) {
      setError("A batch enrollment reason is required.");
      return;
    }

    setBusy(true);
    setError("");
    setNotice("");
    try {
      const response = await fetch("/api/agents/batch", {
        method: "POST",
        headers: { "Content-Type": "application/json" },
        body: JSON.stringify({
          agents: rows.map(([name, department, location]) => ({ name, department, location, reason })),
        }),
      });
      const result = await response.json();
      if (!response.ok) throw new Error(result.error ?? "Batch enrollment failed.");
      setBatchEnrollments(result as Enrollment[]);
      setEnrollment(null);
      setCopied(false);
      setNotice(rows.length + " scanner agents enrolled. Copy or download these one-time credentials now.");
      formElement.reset();
      await loadAgents();
    } catch (caught) {
      setError(caught instanceof Error ? caught.message : "Batch enrollment failed.");
    } finally {
      setBusy(false);
    }
  }

  async function copyBatchTokens() {
    const rows = [
      ["ComputerName", "AgentName", "Department", "Location", "AgentToken"],
      ...batchEnrollments.map(({ agent, token }) => [agent.name, agent.name, agent.department, agent.location, token]),
    ];
    await navigator.clipboard.writeText(rows.map((row) => row.join("\t")).join("\n"));
    setCopied(true);
  }

  function downloadBatchTokens() {
    const escapeCell = (value: string) => '"' + value.replaceAll('"', '""') + '"';
    const rows = [
      ["ComputerName", "AgentName", "Department", "Location", "AgentToken"],
      ...batchEnrollments.map(({ agent, token }) => [agent.name, agent.name, agent.department, agent.location, token]),
    ];
    const csv = "\uFEFF" + rows.map((row) => row.map(escapeCell).join(",")).join("\r\n");
    const url = URL.createObjectURL(new Blob([csv], { type: "text/csv;charset=utf-8" }));
    const link = document.createElement("a");
    link.href = url;
    link.download = "sai-agent-enrollment-" + new Date().toISOString().slice(0, 10) + ".csv";
    document.body.appendChild(link);
    link.click();
    link.remove();
    URL.revokeObjectURL(url);
  }

  async function revoke(agent: DiscoveryAgent) {
    const reason = reasons[agent.id]?.trim();
    if (!reason) {
      setError("A revocation reason is required.");
      return;
    }
    setBusy(true);
    setError("");
    setNotice("");
    try {
      const response = await fetch("/api/agents/" + agent.id + "/revoke", {
        method: "POST",
        headers: { "Content-Type": "application/json" },
        body: JSON.stringify({ reason }),
      });
      const result = await response.json();
      if (!response.ok) throw new Error(result.error ?? "Agent revocation failed.");
      setNotice("Agent revoked. Its credential will no longer be accepted.");
      setReasons((previous) => ({ ...previous, [agent.id]: "" }));
      await loadAgents();
    } catch (caught) {
      setError(caught instanceof Error ? caught.message : "Agent revocation failed.");
    } finally {
      setBusy(false);
    }
  }

  async function copyToken() {
    if (!enrollment) return;
    await navigator.clipboard.writeText(enrollment.token);
    setCopied(true);
  }

  if (authLoading) return <main className="staff-page"><p>Checking staff access…</p></main>;
  if (!staff) return <main className="staff-page"><a href="/">← Return to sign in</a><p>Sign in with an authorized staff account to manage scanner batches.</p></main>;
  if (!canRunBatches) return <main className="staff-page"><a href="/">← Back to inventory</a><h1>Access restricted</h1><p>Inventory managers and administrators can run coordinated scanner batches.</p></main>;

  return (
    <main className="staff-page">
      <header className="staff-page-header">
        <div><a href="/">← Back to inventory</a><p className="eyebrow">DEVICE DISCOVERY / AGENT FLEET</p><h1>Scanner agents</h1><p>Coordinate enrolled scanners over the school LAN. Administrator-only controls are available for agent enrollment and revocation.</p></div>
        <span className="admin-tag">{canManageAgents ? "ADMINISTRATOR" : "INVENTORY MANAGER"}</span>
      </header>

      {error && <p className="form-error" role="alert">{error}</p>}
      {notice && <p className="form-success" role="status">{notice}</p>}

      {canManageAgents && <section className="staff-create">
        <div className="section-heading"><div><span className="eyebrow">NEW SCANNER IDENTITY</span><h2>Enroll an agent</h2></div></div>
        <form className="staff-create-form" onSubmit={enroll}>
          <label>Agent name<input name="name" required maxLength={120} placeholder="e.g. CS-LAB-DEVICE-001" /></label>
          <label>Department<input name="department" required maxLength={120} placeholder="Computer Science" /></label>
          <label>Location<input name="location" required maxLength={120} placeholder="ICT Laboratory" /></label>
          <label className="staff-reason">Enrollment reason<textarea name="reason" required maxLength={500} rows={2} placeholder="Why is this device being enrolled for discovery?" /></label>
          <button className="primary-button" type="submit" disabled={busy}>{busy ? "Enrolling…" : "Enroll scanner agent"}</button>
        </form>
      </section>}

      {canManageAgents && <section className="staff-create batch-enrollment">
        <div className="section-heading"><div><span className="eyebrow">FLEET PROVISIONING</span><h2>Enroll multiple devices</h2></div><span className="count-label">Up to 100</span></div>
        <p>Paste tab-separated rows from a spreadsheet: <strong>Agent name · Department · Location</strong>. One token is generated for each device, in a single transaction.</p>
        <form className="staff-create-form" onSubmit={enrollBatch}>
          <label className="staff-reason">Device rows<textarea name="devices" required rows={6} placeholder={"CS-LAB-001\tComputer Science\tICT Laboratory\nCS-LAB-002\tComputer Science\tICT Laboratory"} /></label>
          <label className="staff-reason">Batch enrollment reason<textarea name="batchReason" required maxLength={500} rows={2} placeholder="Reason for enrolling this device batch." /></label>
          <button className="primary-button" type="submit" disabled={busy}>{busy ? "Enrolling fleet…" : "Enroll device batch"}</button>
        </form>
      </section>}

      {canManageAgents && batchEnrollments.length > 0 && (
        <section className="token-panel">
          <div><span className="eyebrow">ONE-TIME FLEET CREDENTIALS</span><h2>{batchEnrollments.length} device tokens created</h2><p>Download this CSV for the LAN deployment script. It contains bearer credentials; store it securely and delete it after installation.</p></div>
          <div className="token-actions"><button className="primary-button" onClick={() => void copyBatchTokens()}>{copied ? "Copied TSV" : "Copy TSV"}</button><button className="secondary-button" onClick={downloadBatchTokens}>Download deployment CSV</button><button className="secondary-button" onClick={() => setBatchEnrollments([])}>Hide tokens</button></div>
          <div className="batch-token-list">{batchEnrollments.map(({ agent }) => <div key={agent.id}><strong>{agent.name}</strong><span>{agent.department} · {agent.location}</span></div>)}</div>
        </section>
      )}

      {canManageAgents && enrollment && (
        <section className="token-panel">
          <div><span className="eyebrow">ONE-TIME AGENT CREDENTIAL</span><h2>{enrollment.agent.name}</h2><p>Copy this token into the scanner's secure configuration. Closing or refreshing this page loses access to the raw token.</p></div>
          <textarea readOnly rows={3} value={enrollment.token} aria-label="New agent token" />
          <div className="token-actions"><button className="primary-button" onClick={() => void copyToken()}>{copied ? "Copied" : "Copy token"}</button><button className="secondary-button" onClick={() => setEnrollment(null)}>Hide token</button></div>
        </section>
      )}

      <section className="staff-create scan-batch-section">
        <div className="section-heading"><div><span className="eyebrow">COORDINATED DISCOVERY</span><h2>Run a scanner batch</h2></div><span className="count-label">{scanBatches.length} recent batches</span></div>
        <p>Create a job for selected scanners. Agents claim work using authenticated, expiring leases; batch progress updates as each agent reports completion.</p>
        <form className="staff-create-form" onSubmit={createScanBatch}>
          <label>Batch name<input name="batchName" required maxLength={120} placeholder="Computer Science lab inventory sweep" /></label>
          <label className="staff-reason">Reason<textarea name="batchReason" required maxLength={500} rows={2} placeholder="Why is this coordinated scan being run?" /></label>
          <div className="scan-agent-picker">
            <div className="scan-agent-picker-header"><strong>Select active agents</strong><span>{selectedAgentIds.length} selected</span></div>
            {agents.filter((agent) => !agent.revoked_at).map((agent) => (
              <label className="scan-agent-option" key={agent.id}>
                <input type="checkbox" checked={selectedAgentIds.includes(agent.id)} onChange={(event) => setSelectedAgentIds((current) => event.target.checked ? [...current, agent.id] : current.filter((id) => id !== agent.id))} />
                <span><strong>{agent.name}</strong><small>{agent.department} · {agent.location}</small></span>
                <small>{agent.last_seen_at ? "Seen " + new Date(agent.last_seen_at).toLocaleString() : "Never connected"}</small>
              </label>
            ))}
            {agents.filter((agent) => !agent.revoked_at).length === 0 && <p className="muted-copy">Enroll active scanner agents before creating a batch.</p>}
          </div>
          <button className="primary-button" type="submit" disabled={busy || selectedAgentIds.length === 0}>{busy ? "Queueing batch…" : "Queue scan batch"}</button>
        </form>
        <div className="scan-batch-list">
          {scanBatches.map((batch) => (
            <button type="button" className={"scan-batch-row" + (selectedBatchId === batch.id ? " selected" : "")} key={batch.id} onClick={() => { setSelectedBatchId(batch.id); void loadBatchJobs(batch.id); }}>
              <span><strong>{batch.name}</strong><small>{batch.reason}</small></span>
              <span className="scan-batch-progress">{batch.completed_agents}/{batch.expected_agents} complete · {batch.failed_agents} failed</span>
              <span className={"account-state " + (batch.status === "completed" ? "active" : "")}>{batch.status}</span>
            </button>
          ))}
          {scanBatches.length === 0 && <p className="muted-copy">No coordinated scan batches have been created.</p>}
        </div>
        {selectedBatchId && selectedBatchJobs.length > 0 && (
          <div className="scan-job-list"><strong>Agent job state</strong>{selectedBatchJobs.map((job) => {
            const agent = agents.find((item) => item.id === job.agent_id);
            return <div key={job.id}><span>{agent?.name ?? job.agent_id}</span><span>{job.status} · {job.attempts}/5 attempts</span></div>;
          })}</div>
        )}
      </section>

      {canManageAgents && <section className="staff-list-section">
        <div className="section-heading"><div><span className="eyebrow">ENROLLED DEVICES</span><h2>Agent registry</h2></div><span className="count-label">{agents.length} agents</span></div>
        {loading ? <p className="muted-copy">Loading agents…</p> : (
          <div className="staff-list">
            {agents.map((agent) => (
              <article className="staff-row" key={agent.id}>
                <div className="staff-main"><span className="avatar">⌘</span><div><strong>{agent.name}</strong><small>{agent.department} · {agent.location}</small></div></div>
                <div className="staff-role-control"><span className={agent.revoked_at ? "account-state" : "account-state active"}>{agent.revoked_at ? "Revoked" : "Enrolled"}</span><small>{agent.last_seen_at ? "Last seen " + new Date(agent.last_seen_at).toLocaleString() : "Never connected"}</small></div>
                <div className="staff-actions">
                  <input value={reasons[agent.id] ?? ""} onChange={(event) => setReasons((previous) => ({ ...previous, [agent.id]: event.target.value }))} placeholder="Revocation reason" maxLength={500} disabled={!!agent.revoked_at} />
                  <button className="secondary-button" disabled={busy || !!agent.revoked_at} onClick={() => void revoke(agent)}>Revoke</button>
                </div>
              </article>
            ))}
            {agents.length === 0 && <div className="empty-state">No scanner agents have been enrolled.</div>}
          </div>
        )}
      </section>}
    </main>
  );
}
