"use client";

import { useCallback, useEffect, useState } from "react";
import type { AuditFinding, AuditFindingEvent, Staff } from "@/lib/types";

type Notification = {
  id: string;
  finding_key: string;
  run_id: string;
  severity: "high" | "medium";
  finding: AuditFinding;
  created_at: string;
  read_at: string | null;
  workflow_status: "open" | "acknowledged" | "resolved" | null;
};

export default function NotificationsPage() {
  const [staff, setStaff] = useState<Staff | null>(null);
  const [items, setItems] = useState<Notification[]>([]);
  const [history, setHistory] = useState<Record<string, AuditFindingEvent[]>>({});
  const [expanded, setExpanded] = useState<string | null>(null);
  const [reasons, setReasons] = useState<Record<string, string>>({});
  const [busy, setBusy] = useState<string | null>(null);
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState("");
  const [notice, setNotice] = useState("");

  const canManage = staff?.role === "administrator" || staff?.role === "inventory_manager";
  const canAcknowledge = staff?.role !== "viewer";

  const refresh = useCallback(async () => {
    const response = await fetch("/api/notifications?limit=100", { cache: "no-store" });
    const result = await response.json();
    if (!response.ok) throw new Error(result.error ?? "Unable to load notifications.");
    setItems(result as Notification[]);
  }, []);

  useEffect(() => {
    fetch("/api/session/me", { cache: "no-store" })
      .then(async (response) => response.ok ? await response.json() as Staff : null)
      .then(setStaff)
      .catch(() => setStaff(null))
      .finally(() => setLoading(false));
  }, []);

  useEffect(() => {
    if (!staff) return;
    setLoading(true);
    refresh()
      .catch((caught) => setError(caught instanceof Error ? caught.message : "Unable to load notifications."))
      .finally(() => setLoading(false));
  }, [staff, refresh]);

  async function markRead(item: Notification) {
    if (item.read_at) return;
    const response = await fetch("/api/notifications/" + encodeURIComponent(item.id) + "/read", { method: "POST" });
    if (!response.ok) throw new Error("Unable to mark notification as read.");
    setItems((current) => current.map((entry) => entry.id === item.id ? { ...entry, read_at: new Date().toISOString() } : entry));
  }

  async function updateFinding(item: Notification, status: "acknowledged" | "resolved" | "open") {
    const reason = (reasons[item.id] ?? "").trim();
    if (!reason) { setError("Enter a reason before changing the finding state."); return; }
    setBusy(item.id);
    setError("");
    setNotice("");
    try {
      const response = await fetch("/api/audit/findings/workflow", {
        method: "POST",
        headers: { "Content-Type": "application/json" },
        body: JSON.stringify({ finding_key: item.finding_key, status, reason }),
      });
      const result = await response.json();
      if (!response.ok) throw new Error(result.error ?? "Unable to update finding.");
      setItems((current) => current.map((entry) => entry.id === item.id ? { ...entry, workflow_status: result.status } : entry));
      setReasons((current) => ({ ...current, [item.id]: "" }));
      await loadHistory(item.finding_key);
      setNotice("Finding status updated and recorded in its audit history.");
    } catch (caught) {
      setError(caught instanceof Error ? caught.message : "Unable to update finding.");
    } finally {
      setBusy(null);
    }
  }

  async function loadHistory(findingKey: string) {
    const response = await fetch("/api/audit/findings/" + encodeURIComponent(findingKey) + "/history", { cache: "no-store" });
    const result = await response.json();
    if (!response.ok) throw new Error(result.error ?? "Unable to load finding history.");
    setHistory((current) => ({ ...current, [findingKey]: result as AuditFindingEvent[] }));
  }

  async function toggleHistory(item: Notification) {
    if (expanded === item.finding_key) { setExpanded(null); return; }
    setExpanded(item.finding_key);
    try {
      await markRead(item);
      await loadHistory(item.finding_key);
    } catch (caught) {
      setError(caught instanceof Error ? caught.message : "Unable to load notification history.");
    }
  }

  if (loading) return <main className="staff-page"><p>Loading notification inbox…</p></main>;
  if (!staff) return <main className="staff-page"><a href="/">← Return to sign in</a><p>Sign in to view staff notifications.</p></main>;

  const unread = items.filter((item) => !item.read_at).length;
  const unresolved = items.filter((item) => (item.workflow_status ?? "open") !== "resolved").length;

  return (
    <main className="staff-page audit-page">
      <header className="staff-page-header">
        <div>
          <a href="/">← Back to inventory</a>
          <p className="eyebrow">INVENTORY CONTROL / OPERATIONS</p>
          <h1>Notification inbox</h1>
          <p>Actionable high- and medium-severity audit findings. Each item links to its source evidence and uses the existing reason-bearing review history.</p>
          <p><a href="/audit">Open audit workspace</a></p>
        </div>
        <span className="admin-tag">{unread} UNREAD</span>
      </header>

      {error && <p className="form-error" role="alert">{error}</p>}
      {notice && <p className="audit-notice" role="status">{notice}</p>}

      <section className="audit-summary">
        <div><span>INBOX</span><strong>{items.length}</strong></div>
        <div><span>UNREAD</span><strong>{unread}</strong></div>
        <div><span>UNRESOLVED</span><strong>{unresolved}</strong></div>
      </section>

      <section className="audit-findings">
        <div className="section-heading">
          <div><span className="eyebrow">PERSISTED ALERTS</span><h2>Requires attention</h2></div>
          <button className="secondary-button" onClick={() => void refresh().catch((caught) => setError(caught instanceof Error ? caught.message : "Refresh failed."))}>Refresh inbox</button>
        </div>
        {items.map((item) => {
          const finding = item.finding;
          const status = item.workflow_status ?? "open";
          const isBusy = busy === item.id;
          return (
            <article className="audit-finding" key={item.id}>
              <div className={"severity-mark severity-mark-" + item.severity} />
              <div className="audit-finding-main">
                <div className="audit-finding-meta">
                  <span className={"severity-label severity-" + item.severity}>{item.severity}</span>
                  <span>{finding.finding_type.replaceAll("_", " ")}</span>
                  <span className={"audit-status audit-status-" + status}>{status.replaceAll("_", " ")}</span>
                  <time>{new Date(item.created_at).toLocaleString()}</time>
                  {!item.read_at && <strong>UNREAD</strong>}
                </div>
                <h3>{finding.title}</h3>
                <p>{finding.description}</p>
                <div className="audit-identifiers">
                  {finding.asset_code && <span>Asset: {finding.asset_code}</span>}
                  {finding.hostname && <span>Host: {finding.hostname}</span>}
                  {finding.agent_ids.length > 0 && <span>{finding.agent_ids.length} scanner agent(s)</span>}
                </div>
                <div className="audit-finding-actions">
                  {finding.asset_id && <a className="secondary-button" href={"/?assetId=" + finding.asset_id}>Open asset</a>}
                  {finding.agent_ids.map((agentId) => <a className="secondary-button" key={agentId} href={"/?agentId=" + agentId}>Review agent</a>)}
                  <button className="audit-history-toggle" onClick={() => void toggleHistory(item)}>{expanded === item.finding_key ? "Hide review history" : "Read and view history"}</button>
                </div>
                {expanded === item.finding_key && (
                  <div className="audit-history-list">
                    {(history[item.finding_key] ?? []).length === 0 ? <p>No review events recorded.</p> : history[item.finding_key].map((event) => (
                      <div key={event.id}><strong>{event.action.replaceAll("_", " ")}</strong><time>{new Date(event.recorded_at).toLocaleString()}</time><p>{event.reason}</p><small>Staff ID: {event.actor_staff_id}</small></div>
                    ))}
                  </div>
                )}
                {status !== "resolved" && (
                  <div className="audit-review-controls">
                    <label className="audit-reason-label">
                      <span>Decision reason</span>
                      <textarea rows={2} maxLength={500} value={reasons[item.id] ?? ""} onChange={(event) => setReasons((current) => ({ ...current, [item.id]: event.target.value }))} placeholder="Record the action taken or evidence reviewed…" />
                    </label>
                    <div className="audit-review-buttons">
                      {status === "open" && canAcknowledge && <button className="secondary-button" disabled={isBusy} onClick={() => void updateFinding(item, "acknowledged")}>Acknowledge</button>}
                      {canManage && <button className="primary-button" disabled={isBusy} onClick={() => void updateFinding(item, "resolved")}>Resolve</button>}
                      {isBusy && <span className="muted-copy">Saving…</span>}
                    </div>
                  </div>
                )}
                {status === "resolved" && canManage && (
                  <div className="audit-review-controls">
                    <label className="audit-reason-label"><span>Reopen reason</span><textarea rows={2} maxLength={500} value={reasons[item.id] ?? ""} onChange={(event) => setReasons((current) => ({ ...current, [item.id]: event.target.value }))} /></label>
                    <button className="secondary-button" disabled={isBusy} onClick={() => void updateFinding(item, "open")}>Reopen finding</button>
                  </div>
                )}
              </div>
            </article>
          );
        })}
        {items.length === 0 && <div className="empty-state">No actionable notifications yet. Save an audit snapshot to generate inbox entries for high- and medium-severity findings.</div>}
      </section>
    </main>
  );
}
