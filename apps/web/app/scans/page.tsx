"use client";

import { useCallback, useEffect, useState } from "react";
import type { DeviceObservation, ScanRunSummary, Staff } from "@/lib/types";

function formatDuration(startedAt: string, completedAt: string | null) {
  const end = completedAt ? new Date(completedAt).getTime() : Date.now();
  const seconds = Math.max(0, Math.floor((end - new Date(startedAt).getTime()) / 1000));
  if (seconds < 60) return seconds + "s";
  if (seconds < 3600) return Math.floor(seconds / 60) + "m " + (seconds % 60) + "s";
  return Math.floor(seconds / 3600) + "h " + Math.floor((seconds % 3600) / 60) + "m";
}

export default function ScanHistoryPage() {
  const [staff, setStaff] = useState<Staff | null>(null);
  const [authLoading, setAuthLoading] = useState(true);
  const [runs, setRuns] = useState<ScanRunSummary[]>([]);
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState("");
  const [lastUpdated, setLastUpdated] = useState<string | null>(null);
  const [expandedRun, setExpandedRun] = useState<string | null>(null);
  const [observations, setObservations] = useState<Record<string, DeviceObservation[]>>({});
  const [loadingObservations, setLoadingObservations] = useState<string | null>(null);

  const loadRuns = useCallback(async (silent = false) => {
    if (!silent) setLoading(true);
    try {
      const response = await fetch("/api/scans?limit=100", { cache: "no-store" });
      const result = await response.json();
      if (!response.ok) throw new Error(result.error ?? "Unable to load scan history.");
      setRuns(result as ScanRunSummary[]);
      setLastUpdated(new Date().toISOString());
      setError("");
    } catch (caught) {
      setError(caught instanceof Error ? caught.message : "Unable to load scan history.");
    } finally {
      setLoading(false);
    }
  }, []);

  useEffect(() => {
    fetch("/api/session/me", { cache: "no-store" })
      .then(async (response) => response.ok ? await response.json() as Staff : null)
      .then(setStaff)
      .catch(() => setStaff(null))
      .finally(() => setAuthLoading(false));
  }, []);

  useEffect(() => {
    if (!staff) return;
    void loadRuns();
    const interval = window.setInterval(() => void loadRuns(true), 5000);
    return () => window.clearInterval(interval);
  }, [staff, loadRuns]);

  async function toggleObservations(runId: string) {
    if (expandedRun === runId) { setExpandedRun(null); return; }
    setExpandedRun(runId);
    if (observations[runId]) return;
    setLoadingObservations(runId);
    try {
      const response = await fetch("/api/scans/" + encodeURIComponent(runId) + "/observations", { cache: "no-store" });
      const result = await response.json();
      if (!response.ok) throw new Error(result.error ?? "Unable to load scan observations.");
      setObservations((current) => ({ ...current, [runId]: result as DeviceObservation[] }));
    } catch (caught) {
      setError(caught instanceof Error ? caught.message : "Unable to load scan observations.");
    } finally {
      setLoadingObservations(null);
    }
  }

  function capacity(bytes: number) {
    if (!Number.isFinite(bytes) || bytes <= 0) return "Unavailable";
    const units = ["B", "KB", "GB", "TB"];
    let value = bytes;
    let unit = 0;
    while (value >= 1024 && unit < units.length - 1) { value /= 1024; unit += 1; }
    return value.toFixed(1) + " " + units[unit];
  }

  if (authLoading) return <main className="staff-page"><p>Checking session…</p></main>;
  if (!staff) return <main className="staff-page"><a href="/">← Return to sign in</a><p>Sign in to review scan activity.</p></main>;

  const running = runs.filter((run) => run.status === "running").length;
  const accepted = runs.reduce((sum, run) => sum + run.accepted_count, 0);
  const duplicates = runs.reduce((sum, run) => sum + run.duplicate_count, 0);
  const rejected = runs.reduce((sum, run) => sum + run.rejected_count, 0);

  return (
    <main className="staff-page scan-history-page">
      <header className="staff-page-header">
        <div>
          <a href="/">← Back to inventory</a>
          <p className="eyebrow">DISCOVERY / COLLECTION OPERATIONS</p>
          <h1>Scan activity</h1>
          <p>Monitor scanner runs, received observations, duplicate submissions, and rejected records across the school network.</p>
        </div>
        <button className="secondary-button" onClick={() => void loadRuns()}>Refresh</button>
      </header>

      {error && <div className="form-error" role="alert">{error}</div>}

      <section className="scan-summary-grid" aria-label="Scan summary">
        <article><span>Active runs</span><strong>{running}</strong></article>
        <article><span>Accepted · last 100 runs</span><strong>{accepted.toLocaleString()}</strong></article>
        <article><span>Duplicates · last 100 runs</span><strong>{duplicates.toLocaleString()}</strong></article>
        <article><span>Rejected · last 100 runs</span><strong>{rejected.toLocaleString()}</strong></article>
      </section>

      <section className="scan-runs-section">
        <div className="section-heading">
          <div><span className="eyebrow">LATEST 100 RUNS</span><h2>Collection history</h2></div>
          <span className="muted-copy">{lastUpdated ? "Updated " + new Date(lastUpdated).toLocaleTimeString() : "Waiting for first refresh"}</span>
        </div>
        {loading ? <p className="muted-copy">Loading scan runs…</p> : runs.length === 0 ? (
          <div className="empty-state">No scanner runs have been recorded yet. Enrolled agents will appear here after their first scan.</div>
        ) : (
          <div className="scan-run-list">
            {runs.map((run) => (
              <article className="scan-run-row" key={run.id}>
                <div className="scan-run-main">
                  <div className="scan-run-title">
                    <strong>{run.agent_name}</strong>
                    <span className={"scan-run-status scan-run-status-" + run.status}>{run.status}</span>
                  </div>
                  <p>{run.department} · {run.location}</p>
                  <small>Started {new Date(run.started_at).toLocaleString()} · Duration {formatDuration(run.started_at, run.completed_at)}</small>
                  <small>Run ID: {run.id}</small>
                </div>
                <div className="scan-run-counts">
                  <span><strong>{run.accepted_count}</strong> accepted</span>
                  <span><strong>{run.duplicate_count}</strong> duplicates</span>
                  <span><strong>{run.rejected_count}</strong> rejected</span>
                </div>
                <div className="scan-run-actions">
                  <button className="audit-history-toggle" onClick={() => void toggleObservations(run.id)}>{expandedRun === run.id ? "Hide observations" : "View observations"}</button>
                  <a href={"/?agentId=" + run.agent_id}>Open agent</a>
                </div>
                {loadingObservations === run.id && <p className="muted-copy">Loading observations…</p>}
                {expandedRun === run.id && observations[run.id] && (
                  <div className="scan-observation-list">
                    {observations[run.id].length === 0 ? <p>No observations were accepted in this run.</p> : observations[run.id].map((observation) => (
                      <div key={observation.id}>
                        <strong>{observation.hostname}</strong>
                        <span>{[observation.manufacturer, observation.model].filter(Boolean).join(" ") || "Model unavailable"}</span>
                        <span>{observation.cpu_name ?? "CPU unavailable"}</span>
                        <span>{capacity(observation.memory_bytes)} RAM · {capacity(observation.storage_bytes)} storage</span>
                        <small>{new Date(observation.observed_at).toLocaleString()}</small>
                      </div>
                    ))}
                  </div>
                )}
              </article>
            ))}
          </div>
        )}
      </section>

      <p className="muted-copy scan-history-note">This page refreshes every five seconds while open. Running totals reflect observations accepted by the server so far; they are not a percentage because the agent does not currently report an expected device count.</p>
    </main>
  );
}
