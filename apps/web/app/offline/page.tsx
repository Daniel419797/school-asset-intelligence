"use client";

import { useCallback, useEffect, useState } from "react";
import { flushOfflineMutations, getOfflineMutations, removeOfflineMutation, type OfflineMutation } from "@/lib/offline-mutations";
import type { Staff } from "@/lib/types";

export default function OfflineQueuePage() {
  const [staff, setStaff] = useState<Staff | null>(null);
  const [authLoading, setAuthLoading] = useState(true);
  const [entries, setEntries] = useState<OfflineMutation[]>([]);
  const [loading, setLoading] = useState(true);
  const [syncing, setSyncing] = useState(false);
  const [error, setError] = useState("");
  const [online, setOnline] = useState(false);

  const refresh = useCallback(async () => {
    try {
      setEntries(await getOfflineMutations());
      setError("");
    } catch (caught) {
      setError(caught instanceof Error ? caught.message : "Unable to read this device's offline queue.");
    } finally {
      setLoading(false);
    }
  }, []);

  useEffect(() => {
    fetch("/api/session/me", { cache: "no-store" })
      .then(async (response) => response.ok ? (await response.json()) as Staff : null)
      .then(setStaff)
      .catch(() => setStaff(null))
      .finally(() => setAuthLoading(false));
  }, []);

  useEffect(() => {
    setOnline(navigator.onLine);
    const onOnline = () => setOnline(true);
    const onOffline = () => setOnline(false);
    window.addEventListener("online", onOnline);
    window.addEventListener("offline", onOffline);
    return () => {
      window.removeEventListener("online", onOnline);
      window.removeEventListener("offline", onOffline);
    };
  }, []);

  useEffect(() => {
    void refresh();
    window.addEventListener("sai:offline-queue-changed", refresh);
    return () => window.removeEventListener("sai:offline-queue-changed", refresh);
  }, [refresh]);

  async function retrySync() {
    setSyncing(true);
    setError("");
    try {
      const result = await flushOfflineMutations();
      await refresh();
      if (result.synced === 0 && result.conflicts === 0 && !navigator.onLine) {
        setError("This device is offline. Changes remain saved locally.");
      }
    } catch (caught) {
      setError(caught instanceof Error ? caught.message : "Unable to synchronize changes.");
    } finally {
      setSyncing(false);
    }
  }

  async function discard(entry: OfflineMutation) {
    if (!window.confirm("Remove this locally queued change? This cannot be undone.")) return;
    await removeOfflineMutation(entry.id);
    await refresh();
  }

  if (authLoading) return <main className="staff-page"><p>Checking session…</p></main>;
  if (!staff) return <main className="staff-page"><a href="/">← Return to sign in</a><p>Sign in to manage this device's offline queue.</p></main>;

  const pending = entries.filter((entry) => entry.status === "pending").length;
  const conflicts = entries.filter((entry) => entry.status === "conflict").length;

  return (
    <main className="staff-page offline-page">
      <header className="staff-page-header">
        <div><a href="/">← Back to inventory</a><p className="eyebrow">FIELD OPERATIONS / LOCAL DEVICE</p><h1>Offline change queue</h1><p>Pending edits are stored in this browser on this device. They are not shared with other staff until synchronized.</p></div>
        <button className="primary-button" onClick={() => void retrySync()} disabled={syncing || pending === 0 || !online}>{syncing ? "Synchronizing…" : "Retry synchronization"}</button>
      </header>

      <section className="audit-summary offline-summary">
        <div><span>QUEUED</span><strong>{pending}</strong></div>
        <div><span>CONFLICTS</span><strong className="severity-high">{conflicts}</strong></div>
        <div><span>CONNECTION</span><strong className={online ? "severity-low" : "severity-medium"}>{online ? "Online" : "Offline"}</strong></div>
        <div><span>DEVICE STORAGE</span><strong>Local</strong></div>
      </section>

      {error && <p className="form-error" role="alert">{error}</p>}
      <section className="audit-findings">
        <div className="section-heading"><div><span className="eyebrow">LOCAL MUTATIONS</span><h2>Saved edits</h2></div><span className="count-label">{entries.length}</span></div>
        {loading ? <p className="muted-copy">Reading local queue…</p> : entries.map((entry) => (
          <article className="offline-entry" key={entry.id}>
            <div>
              <div className="audit-finding-meta"><span className={"severity-label " + (entry.status === "conflict" ? "severity-high" : "severity-medium")}>{entry.status}</span><span>{entry.kind}</span><time>{new Date(entry.created_at).toLocaleString()}</time></div>
              <h3>{entry.kind} → {entry.value}</h3>
              <p>{entry.reason}</p>
              {entry.last_error && <p className="form-error">{entry.last_error}</p>}
            </div>
            <div className="offline-entry-actions">
              <a className="secondary-button" href={"/?assetId=" + entry.asset_id}>Review asset</a>
              <button className="secondary-button" onClick={() => void discard(entry)}>Remove</button>
            </div>
          </article>
        ))}
        {!loading && entries.length === 0 && <div className="empty-state">No local edits are waiting to synchronize.</div>}
      </section>
      <p className="audit-footnote">Updates include the asset version seen when the edit was made. If another staff member changes the asset before synchronization, the queued edit is preserved as a conflict instead of silently overwriting newer data. Review the current asset before removing or re-entering a conflicting change.</p>
    </main>
  );
}
