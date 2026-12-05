"use client";

import { FormEvent, useEffect, useState } from "react";
import type { DiscoveryAgent, Staff } from "@/lib/types";

type Enrollment = { token: string; agent: DiscoveryAgent };

export default function AgentsPage() {
  const [staff, setStaff] = useState<Staff | null>(null);
  const [authLoading, setAuthLoading] = useState(true);
  const [agents, setAgents] = useState<DiscoveryAgent[]>([]);
  const [enrollment, setEnrollment] = useState<Enrollment | null>(null);
  const [reasons, setReasons] = useState<Record<string, string>>({});
  const [loading, setLoading] = useState(true);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState("");
  const [notice, setNotice] = useState("");
  const [copied, setCopied] = useState(false);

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
    if (staff?.role === "administrator") void loadAgents();
    else if (staff) setLoading(false);
  }, [staff]);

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

  if (authLoading) return <main className="staff-page"><p>Checking administrator access…</p></main>;
  if (!staff) return <main className="staff-page"><a href="/">← Return to sign in</a><p>Sign in with an administrator account to manage scanner agents.</p></main>;
  if (staff.role !== "administrator") return <main className="staff-page"><a href="/">← Back to inventory</a><h1>Access restricted</h1><p>Only administrators can enroll or revoke scanner agents.</p></main>;

  return (
    <main className="staff-page">
      <header className="staff-page-header">
        <div><a href="/">← Back to inventory</a><p className="eyebrow">DEVICE DISCOVERY / AGENT FLEET</p><h1>Scanner agents</h1><p>Enroll one scanner identity per managed device. Agent tokens are shown once and stored only as hashes by the server.</p></div>
        <span className="admin-tag">ADMINISTRATOR</span>
      </header>

      {error && <p className="form-error" role="alert">{error}</p>}
      {notice && <p className="form-success" role="status">{notice}</p>}

      <section className="staff-create">
        <div className="section-heading"><div><span className="eyebrow">NEW SCANNER IDENTITY</span><h2>Enroll an agent</h2></div></div>
        <form className="staff-create-form" onSubmit={enroll}>
          <label>Agent name<input name="name" required maxLength={120} placeholder="e.g. CS-LAB-DEVICE-001" /></label>
          <label>Department<input name="department" required maxLength={120} placeholder="Computer Science" /></label>
          <label>Location<input name="location" required maxLength={120} placeholder="ICT Laboratory" /></label>
          <label className="staff-reason">Enrollment reason<textarea name="reason" required maxLength={500} rows={2} placeholder="Why is this device being enrolled for discovery?" /></label>
          <button className="primary-button" type="submit" disabled={busy}>{busy ? "Enrolling…" : "Enroll scanner agent"}</button>
        </form>
      </section>

      {enrollment && (
        <section className="token-panel">
          <div><span className="eyebrow">ONE-TIME AGENT CREDENTIAL</span><h2>{enrollment.agent.name}</h2><p>Copy this token into the scanner's secure configuration. Closing or refreshing this page loses access to the raw token.</p></div>
          <textarea readOnly rows={3} value={enrollment.token} aria-label="New agent token" />
          <div className="token-actions"><button className="primary-button" onClick={() => void copyToken()}>{copied ? "Copied" : "Copy token"}</button><button className="secondary-button" onClick={() => setEnrollment(null)}>Hide token</button></div>
        </section>
      )}

      <section className="staff-list-section">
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
      </section>
    </main>
  );
}
