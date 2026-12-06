"use client";

import { useEffect, useMemo, useState } from "react";
import type { FormEvent } from "react";
import type { Asset, AuditSummary, ConstellationSnapshot, ScanRunSummary, Staff } from "@/lib/types";

type ReportRow = Asset & { networkState: string };

type ReportSchedule = {
  id: string;
  name: string;
  interval_minutes: number;
  enabled: boolean;
  created_at: string;
  next_run_at: string;
  last_run_at: string | null;
};

type ReportExportEvent = {
  id: string;
  actor_staff_id: string;
  export_type: string;
  record_count: number;
  filters: Record<string, unknown>;
  recorded_at: string;
};

type ArchiveAccessEvent = {
  id: string;
  report_run_id: string;
  actor_staff_id: string;
  action: string;
  recorded_at: string;
};

type ScheduledReportRun = {
  id: string;
  schedule_id: string;
  schedule_name: string;
  interval_minutes: number;
  scheduled_for: string;
  status: "succeeded" | "failed";
  error_message: string | null;
  total_findings: number;
  high_findings: number;
  medium_findings: number;
  low_findings: number;
  started_at: string;
  completed_at: string;
};

type OperationalTrends = {
  days: number;
  lifecycle: { day: string; entered_active: number; entered_in_repair: number; entered_retired: number }[];
  audit: { day: string; high_findings: number; medium_findings: number; low_findings: number; total_findings: number }[];
};

type SyncStatus = {
  pending_events: number;
  archived_events: number;
  aggregate_streams: number;
  consumer_checkpoints: number;
  last_processed_at: string | null;
  oldest_pending_at: string | null;
  pending_age_seconds: number | null;
  stalled: boolean;
  integrity_issues: number;
  integrity_streams: { aggregate_type: string; aggregate_id: string; issue: string; current_version: number | null; event_count: number; first_event_version: number | null; last_event_version: number | null }[];
};

async function fetchAllAssets(): Promise<Asset[]> {
  const all: Asset[] = [];
  let offset = 0;
  while (offset < 10_000) {
    const response = await fetch("/api/inventory/assets?limit=200&offset=" + offset, { cache: "no-store" });
    if (!response.ok) throw new Error("Unable to load inventory records for the report.");
    const page = (await response.json()) as Asset[];
    all.push(...page);
    if (page.length < 200) break;
    offset += page.length;
  }
  return all;
}

export default function ReportsPage() {
  const [staff, setStaff] = useState<Staff | null>(null);
  const [authLoading, setAuthLoading] = useState(true);
  const [assets, setAssets] = useState<Asset[]>([]);
  const [snapshot, setSnapshot] = useState<ConstellationSnapshot | null>(null);
  const [audit, setAudit] = useState<AuditSummary | null>(null);
  const [scanRuns, setScanRuns] = useState<ScanRunSummary[]>([]);
  const [trends, setTrends] = useState<OperationalTrends | null>(null);
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState("");
  const [generatedAt, setGeneratedAt] = useState("");
  const [reportSchedules, setReportSchedules] = useState<ReportSchedule[]>([]);
  const [scheduledRuns, setScheduledRuns] = useState<ScheduledReportRun[]>([]);
  const [archiveAccess, setArchiveAccess] = useState<ArchiveAccessEvent[]>([]);
  const [exportHistory, setExportHistory] = useState<ReportExportEvent[]>([]);
  const [syncStatus, setSyncStatus] = useState<SyncStatus | null>(null);
  const [recoveryReasons, setRecoveryReasons] = useState<Record<string, string>>({});
  const [recoveryBusy, setRecoveryBusy] = useState("");
  const [recoveryError, setRecoveryError] = useState("");
  const [recoveryNotice, setRecoveryNotice] = useState("");
  const [scheduleName, setScheduleName] = useState("Weekly management report");
  const [scheduleInterval, setScheduleInterval] = useState(10080);
  const [scheduleBusy, setScheduleBusy] = useState(false);
  const [scheduleError, setScheduleError] = useState("");
  const [scheduleNotice, setScheduleNotice] = useState("");

  useEffect(() => {
    fetch("/api/session/me", { cache: "no-store" })
      .then(async (response) => response.ok ? (await response.json()) as Staff : null)
      .then(setStaff)
      .catch(() => setStaff(null))
      .finally(() => setAuthLoading(false));
  }, []);

  useEffect(() => {
    if (!staff) {
      setLoading(false);
      return;
    }
    let active = true;
    async function load() {
      setLoading(true);
      setError("");
      try {
        const [assetRows, constellationResponse, auditResponse, scanResponse, trendsResponse] = await Promise.all([
          fetchAllAssets(),
          fetch("/api/constellation", { cache: "no-store" }),
          fetch("/api/audit/findings", { cache: "no-store" }),
          fetch("/api/scans?limit=10", { cache: "no-store" }),
          fetch("/api/reports/trends?days=30", { cache: "no-store" }),
        ]);
        if (!constellationResponse.ok || !auditResponse.ok || !scanResponse.ok || !trendsResponse.ok) {
          throw new Error("Unable to load the current Constellation, audit snapshot, scanner history, or operational trends.");
        }
        const [constellation, auditSnapshot, recentScans, operationalTrends] = await Promise.all([
          constellationResponse.json() as Promise<ConstellationSnapshot>,
          auditResponse.json() as Promise<AuditSummary>,
          scanResponse.json() as Promise<ScanRunSummary[]>,
          trendsResponse.json() as Promise<OperationalTrends>,
        ]);
        if (!active) return;
        setAssets(assetRows);
        setSnapshot(constellation);
        setAudit(auditSnapshot);
        setScanRuns(recentScans);
        setTrends(operationalTrends);
        setGeneratedAt(new Date().toLocaleString());
      } catch (caught) {
        if (active) setError(caught instanceof Error ? caught.message : "Unable to generate report.");
      } finally {
        if (active) setLoading(false);
      }
    }
    void load();
    return () => { active = false; };
  }, [staff]);

  useEffect(() => {
    if (!staff) return;
    let active = true;
    const refreshSchedules = async () => {
      try {
        const isManager = staff.role === "administrator" || staff.role === "inventory_manager";
        const accessRequest = isManager
          ? fetch("/api/reports/archive-access?limit=50", { cache: "no-store" })
          : Promise.resolve(null);
        const exportRequest = isManager
          ? fetch("/api/reports/exports?limit=50", { cache: "no-store" })
          : Promise.resolve(null);
        const [scheduleResponse, runResponse, accessResponse, exportResponse] = await Promise.all([
          fetch("/api/reports/schedules", { cache: "no-store" }),
          fetch("/api/reports/scheduled-runs?limit=50", { cache: "no-store" }),
          accessRequest,
          exportRequest,
        ]);
        if (!scheduleResponse.ok || !runResponse.ok || (accessResponse && !accessResponse.ok) || (exportResponse && !exportResponse.ok)) throw new Error("Unable to load scheduled report history.");
        const [schedules, runs, accessEvents, exports] = await Promise.all([
          scheduleResponse.json() as Promise<ReportSchedule[]>,
          runResponse.json() as Promise<ScheduledReportRun[]>,
          accessResponse ? accessResponse.json() as Promise<ArchiveAccessEvent[]> : Promise.resolve([]),
          exportResponse ? exportResponse.json() as Promise<ReportExportEvent[]> : Promise.resolve([]),
        ]);
        if (active) {
          setReportSchedules(schedules);
          setScheduledRuns(runs);
          setArchiveAccess(accessEvents);
          setExportHistory(exports);
        }
      } catch (caught) {
        if (active) setScheduleError(caught instanceof Error ? caught.message : "Unable to load scheduled reports.");
      }
    };
    void refreshSchedules();
    const interval = window.setInterval(() => void refreshSchedules(), 60_000);
    return () => { active = false; window.clearInterval(interval); };
  }, [staff]);

  useEffect(() => {
    const canViewSync = staff?.role === "administrator" || staff?.role === "inventory_manager";
    if (!canViewSync) return;
    let active = true;
    const refreshSyncStatus = async () => {
      try {
        const response = await fetch("/api/sync/status", { cache: "no-store" });
        if (!response.ok) return;
        const status = await response.json() as SyncStatus;
        if (active) setSyncStatus(status);
      } catch {
        // Keep the last successful status visible during transient network failures.
      }
    };
    void refreshSyncStatus();
    const interval = window.setInterval(() => void refreshSyncStatus(), 15_000);
    return () => { active = false; window.clearInterval(interval); };
  }, [staff]);

  async function recoverSyncStream(stream: SyncStatus["integrity_streams"][number]) {
    const key = stream.aggregate_type + ":" + stream.aggregate_id;
    const reason = recoveryReasons[key]?.trim() ?? "";
    if (reason.length < 10) { setRecoveryError("Enter a recovery reason of at least 10 characters."); return; }
    setRecoveryBusy(key); setRecoveryError(""); setRecoveryNotice("");
    try {
      const response = await fetch("/api/sync/recover-stream", { method: "POST", headers: { "Content-Type": "application/json" }, body: JSON.stringify({ aggregate_type: stream.aggregate_type, aggregate_id: stream.aggregate_id, expected_current_version: stream.current_version, reason }) });
      if (!response.ok) { const body = await response.json().catch(() => null) as { error?: string; message?: string } | null; throw new Error(body?.message ?? body?.error ?? "Stream recovery was rejected. Refresh diagnostics and inspect the event history."); }
      const result = await response.json() as { restored_version: number; recovery_event_id: string };
      setRecoveryNotice("Recovered " + stream.aggregate_type + " at version " + result.restored_version + ". Recovery event: " + result.recovery_event_id);
      setRecoveryReasons((current) => ({ ...current, [key]: "" }));
      const statusResponse = await fetch("/api/sync/status", { cache: "no-store" });
      if (statusResponse.ok) setSyncStatus(await statusResponse.json() as SyncStatus);
    } catch (caught) { setRecoveryError(caught instanceof Error ? caught.message : "Stream recovery failed."); }
    finally { setRecoveryBusy(""); }
  }
  const rows = useMemo<ReportRow[]>(() => {
    const network = new Map<string, string>();
    for (const group of snapshot?.groups ?? []) {
      for (const node of group.nodes) {
        if (node.node_kind === "registered_asset") network.set(node.id, node.discovery_state ?? "unmonitored");
      }
    }
    return assets.map((asset) => ({ ...asset, networkState: network.get(asset.id) ?? "unmonitored" }));
  }, [assets, snapshot]);

  async function recordExport(
    exportType: "asset_csv" | "audit_csv" | "management_pdf" | "scheduled_archive_json",
    recordCount: number,
    filters: Record<string, unknown> = { scope: "current_report_snapshot", generated_at: generatedAt },
  ) {
    const response = await fetch("/api/reports/exports", {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify({
        export_type: exportType,
        record_count: recordCount,
        filters,
      }),
    });
    if (!response.ok) throw new Error("The export could not be audited. No file was generated.");
  }

  const canManageReports = staff?.role === "administrator" || staff?.role === "inventory_manager";

  async function createSchedule(event: FormEvent<HTMLFormElement>) {
    event.preventDefault();
    setScheduleBusy(true);
    setScheduleError("");
    setScheduleNotice("");
    try {
      const response = await fetch("/api/reports/schedules", {
        method: "POST",
        headers: { "Content-Type": "application/json" },
        body: JSON.stringify({ name: scheduleName, interval_minutes: scheduleInterval }),
      });
      const result = await response.json();
      if (!response.ok) throw new Error(result.error ?? "Unable to create report schedule.");
      setReportSchedules((current) => [result as ReportSchedule, ...current]);
      setScheduleNotice("Schedule created. The first archive is queued for the next scheduler tick; later runs follow the selected interval.");
    } catch (caught) {
      setScheduleError(caught instanceof Error ? caught.message : "Unable to create report schedule.");
    } finally {
      setScheduleBusy(false);
    }
  }

  async function toggleSchedule(schedule: ReportSchedule) {
    setScheduleBusy(true);
    setScheduleError("");
    setScheduleNotice("");
    try {
      const response = await fetch("/api/reports/schedules/" + encodeURIComponent(schedule.id) + "/enabled", {
        method: "PATCH",
        headers: { "Content-Type": "application/json" },
        body: JSON.stringify({ enabled: !schedule.enabled }),
      });
      const result = await response.json();
      if (!response.ok) throw new Error(result.error ?? "Unable to update report schedule.");
      setReportSchedules((current) => current.map((item) => item.id === schedule.id ? result as ReportSchedule : item));
      setScheduleNotice(schedule.enabled ? "Schedule paused." : "Schedule resumed.");
    } catch (caught) {
      setScheduleError(caught instanceof Error ? caught.message : "Unable to update report schedule.");
    } finally {
      setScheduleBusy(false);
    }
  }

  async function downloadScheduledArchive(run: ScheduledReportRun) {
    setScheduleBusy(true);
    setScheduleError("");
    try {
      await recordExport("scheduled_archive_json", 1, { scope: "scheduled_report_archive", report_run_id: run.id });
      const response = await fetch("/api/reports/scheduled-runs/" + encodeURIComponent(run.id), { cache: "no-store" });
      const archive = await response.json();
      if (!response.ok) throw new Error(archive.error ?? "Unable to retrieve archived report.");
      const blob = new Blob([JSON.stringify(archive, null, 2)], { type: "application/json" });
      const url = URL.createObjectURL(blob);
      const anchor = document.createElement("a");
      anchor.href = url;
      anchor.download = "school-asset-report-" + run.id + ".json";
      document.body.appendChild(anchor);
      anchor.click();
      anchor.remove();
      window.setTimeout(() => URL.revokeObjectURL(url), 1000);
    } catch (caught) {
      setScheduleError(caught instanceof Error ? caught.message : "Unable to download report archive.");
    } finally {
      setScheduleBusy(false);
    }
  }

  async function handleExport(action: () => Promise<void>) {
    try {
      setError("");
      await action();
    } catch (caught) {
      setError(caught instanceof Error ? caught.message : "Unable to record report export.");
    }
  }

  async function downloadAuditCsv() {
    const findings = audit?.findings ?? [];
    if (findings.length === 0) return;
    await recordExport("audit_csv", findings.length);
    const headers = ["finding_id", "finding_type", "severity", "title", "description", "asset_id", "asset_code", "agent_ids", "hostname", "detected_at"];
    const escapeCell = (value: unknown) => '"' + String(value ?? "").replaceAll('"', '""') + '"';
    const data = [
      headers,
      ...findings.map((finding) => [
        finding.id,
        finding.finding_type,
        finding.severity,
        finding.title,
        finding.description,
        finding.asset_id,
        finding.asset_code,
        finding.agent_ids.join("; "),
        finding.hostname,
        finding.detected_at,
      ]),
    ];
    const csv = "\uFEFF" + data.map((row) => row.map(escapeCell).join(",")).join("\r\n");
    const url = URL.createObjectURL(new Blob([csv], { type: "text/csv;charset=utf-8" }));
    const link = document.createElement("a");
    link.href = url;
    link.download = "school-asset-audit-findings-" + new Date().toISOString().slice(0, 10) + ".csv";
    document.body.appendChild(link);
    link.click();
    link.remove();
    URL.revokeObjectURL(url);
  }

  async function downloadCsv() {
    await recordExport("asset_csv", rowsForExport.length);
    const headers = ["asset_code", "name", "category", "department", "location", "condition", "lifecycle", "network_state", "updated_at"];
    const escapeCell = (value: unknown) => '"' + String(value ?? "").replaceAll('"', '""') + '"';
    const rows = [
      headers,
      ...rowsForExport.map((asset) => [
        asset.asset_code,
        asset.name,
        asset.category,
        asset.department,
        asset.location,
        asset.condition,
        asset.lifecycle,
        asset.networkState,
        asset.updated_at,
      ]),
    ];
    const csv = "\uFEFF" + rows.map((row) => row.map(escapeCell).join(",")).join("\r\n");
    const url = URL.createObjectURL(new Blob([csv], { type: "text/csv;charset=utf-8" }));
    const link = document.createElement("a");
    link.href = url;
    link.download = "school-asset-inventory-" + new Date().toISOString().slice(0, 10) + ".csv";
    document.body.appendChild(link);
    link.click();
    link.remove();
    URL.revokeObjectURL(url);
  }

  const rowsForExport = useMemo(() => rows, [rows]);

  const departments = useMemo(() => {
    const counts = new Map<string, number>();
    for (const asset of assets) counts.set(asset.department, (counts.get(asset.department) ?? 0) + 1);
    return [...counts.entries()].sort((a, b) => a[0].localeCompare(b[0]));
  }, [assets]);

  const conditions = useMemo(() => {
    const counts = new Map<string, number>();
    for (const asset of assets) counts.set(asset.condition, (counts.get(asset.condition) ?? 0) + 1);
    return counts;
  }, [assets]);

  const lifecycleCounts = useMemo(() => {
    const counts = new Map<string, number>();
    for (const asset of assets) counts.set(asset.lifecycle, (counts.get(asset.lifecycle) ?? 0) + 1);
    return counts;
  }, [assets]);

  const networkCounts = useMemo(() => {
    const counts = new Map<string, number>();
    for (const asset of rows) counts.set(asset.networkState, (counts.get(asset.networkState) ?? 0) + 1);
    return counts;
  }, [rows]);

  if (authLoading) return <main className="staff-page"><p>Checking session…</p></main>;
  if (!staff) return <main className="staff-page"><a href="/">← Return to sign in</a><p>Sign in to generate inventory reports.</p></main>;

  return (
    <main className="staff-page report-page">
      <header className="staff-page-header no-print">
        <div><a href="/">← Back to inventory</a><p className="eyebrow">INVENTORY CONTROL / REPORTING</p><h1>Inventory report</h1><p>Print-ready snapshot of registered devices, network freshness, and current audit findings.</p></div>
        <div className="report-actions"><button className="secondary-button" onClick={() => void handleExport(downloadCsv)} disabled={loading || rows.length === 0}>Asset CSV</button><button className="secondary-button" onClick={() => void handleExport(downloadAuditCsv)} disabled={loading || (audit?.findings.length ?? 0) === 0}>Audit CSV</button><button className="primary-button" onClick={() => void handleExport(async () => { await recordExport("management_pdf", rows.length); window.print(); })} disabled={loading || rows.length === 0}>Print / Save as PDF</button></div>
      </header>

      {error && <p className="form-error no-print" role="alert">{error}</p>}
      {canManageReports && syncStatus && (
        <section className="report-section no-print" aria-label="Synchronization pipeline status">
          <h2>Synchronization pipeline</h2>
          <p>Transactional domain events awaiting local archive processing and durable consumer checkpoints.</p>
          <div className="report-summary-grid">
            <div><span>PENDING EVENTS</span><strong>{syncStatus.pending_events}</strong></div>
            <div><span>ARCHIVED EVENTS</span><strong>{syncStatus.archived_events}</strong></div>
            <div><span>AGGREGATE STREAMS</span><strong>{syncStatus.aggregate_streams}</strong></div>
            <div><span>CONSUMER CHECKPOINTS</span><strong>{syncStatus.consumer_checkpoints}</strong></div>
          </div>
          {syncStatus.integrity_issues > 0 && (
            <p className="form-error" role="alert">
              {syncStatus.integrity_issues} event stream(s) failed integrity checks. This includes version gaps, orphaned streams, and event-envelope hash mismatches. Do not skip events or attempt metadata recovery when an event hash is invalid; investigate against an authoritative backup.
            </p>
          )}
          {syncStatus.integrity_streams.length > 0 && (
            <div className="report-table-wrap">
              <table className="report-table">
                <thead><tr><th>Aggregate</th><th>Issue</th><th>Stream version</th><th>Stored events</th><th>Observed range</th><th>Recovery</th></tr></thead>
                <tbody>{syncStatus.integrity_streams.map((stream) => {
                  const key = stream.aggregate_type + ":" + stream.aggregate_id;
                  const safeSequence = stream.issue !== "event_hash_mismatch" && stream.event_count > 0 && stream.first_event_version === 1 && stream.last_event_version === stream.event_count;
                  const issueLabel = stream.issue === "event_hash_mismatch" ? "Event envelope hash mismatch" : stream.issue === "orphaned_event_stream" ? "Orphaned event stream" : "Stream version mismatch";
                  return (
                    <tr key={key}>
                      <td><strong>{stream.aggregate_type}</strong><br /><code>{stream.aggregate_id}</code></td>
                      <td>{issueLabel}</td>
                      <td>{stream.current_version ?? "No stream row"}</td>
                      <td>{stream.event_count}</td>
                      <td>{stream.first_event_version ?? "—"}–{stream.last_event_version ?? "—"}</td>
                      <td>{safeSequence ? (
                        <form onSubmit={(event) => { event.preventDefault(); void recoverSyncStream(stream); }}>
                          <label className="sr-only" htmlFor={"recovery-" + key}>Reason for repairing {stream.aggregate_type}</label>
                          <input id={"recovery-" + key} value={recoveryReasons[key] ?? ""} minLength={10} maxLength={1000} onChange={(event) => setRecoveryReasons((current) => ({ ...current, [key]: event.target.value }))} placeholder="Recovery reason (10+ chars)" required />
                          <button type="submit" disabled={recoveryBusy !== "" || (recoveryReasons[key]?.trim().length ?? 0) < 10}>{recoveryBusy === key ? "Recovering…" : "Repair metadata"}</button>
                        </form>
                      ) : <span className="muted-copy">Manual investigation required; event history is not safe for automatic recovery.</span>}</td>
                    </tr>
                  );
                })}</tbody>
              </table>
              {recoveryError && <p className="form-error" role="alert">{recoveryError}</p>}
              {recoveryNotice && <p className="muted-copy" role="status">{recoveryNotice}</p>}
              {syncStatus.integrity_issues > syncStatus.integrity_streams.length && (
                <p className="muted-copy">Showing the first {syncStatus.integrity_streams.length} affected streams.</p>
              )}
            </div>
          )}
          <p className={syncStatus.stalled ? "form-error" : "muted-copy"} role={syncStatus.stalled ? "alert" : undefined}>
            {syncStatus.stalled
              ? `Processing appears stalled: the oldest pending event is ${Math.floor((syncStatus.pending_age_seconds ?? 0) / 60)}m ${(syncStatus.pending_age_seconds ?? 0) % 60}s old.`
              : syncStatus.pending_events > 0
                ? `Oldest pending event: ${syncStatus.oldest_pending_at ? new Date(syncStatus.oldest_pending_at).toLocaleString() : "age unavailable"}.`
                : "No events are waiting for archive processing."}
            {" "}Last processed: {syncStatus.last_processed_at ? new Date(syncStatus.last_processed_at).toLocaleString() : "No events processed yet"} · Refreshes every 15 seconds.
          </p>
        </section>
      )}
      {loading ? <p className="muted-copy no-print">Preparing the report from current inventory data…</p> : (
        <article className="report-document">
          <header className="report-document-header">
            <div><p className="eyebrow">SCHOOL ASSET INTELLIGENCE</p><h1>Institutional device inventory</h1><p>Management snapshot · Generated {generatedAt}</p></div>
            <div className="report-document-mark">SAI</div>
          </header>

          <section className="report-kpis">
            <div><span>REGISTERED ASSETS</span><strong>{assets.length}</strong></div>
            <div><span>NEW DISCOVERIES</span><strong>{snapshot?.discovered_candidates ?? 0}</strong></div>
            <div><span>MISSING</span><strong>{snapshot?.missing_devices ?? 0}</strong></div>
            <div><span>STALE</span><strong>{snapshot?.stale_devices ?? 0}</strong></div>
            <div><span>DAMAGED</span><strong>{conditions.get("damaged") ?? 0}</strong></div>
            <div><span>OPEN FINDINGS</span><strong>{audit?.total_findings ?? 0}</strong></div>
          </section>

          <section className="report-section">
            <h2>Condition summary</h2>
            <div className="report-summary-grid">
              {["good", "fair", "poor", "damaged"].map((condition) => (
                <div key={condition}><span>{condition}</span><strong>{conditions.get(condition) ?? 0}</strong></div>
              ))}
            </div>
          </section>

          <section className="report-section">
            <h2>Lifecycle and network status</h2>
            <div className="report-summary-grid">
              {["active", "in_repair", "retired"].map((state) => (
                <div key={state}><span>Lifecycle · {state.replace("_", " ")}</span><strong>{lifecycleCounts.get(state) ?? 0}</strong></div>
              ))}
              {["online", "stale", "missing", "never_seen", "revoked", "unmonitored"].map((state) => (
                <div key={state}><span>Network · {state.replace("_", " ")}</span><strong>{networkCounts.get(state) ?? 0}</strong></div>
              ))}
            </div>
          </section>

          <section className="report-section report-trends">
            <h2>Operational trends · last {trends?.days ?? 30} days</h2>
            <p>Lifecycle charts count recorded transitions by day. Audit charts show the latest saved snapshot for each day, avoiding double-counting multiple runs on the same date.</p>
            <div className="trend-panel">
              <h3>Lifecycle transitions</h3>
              {(trends?.lifecycle.length ?? 0) === 0 ? <p>No lifecycle transitions have been recorded in this period.</p> : (
                <div className="trend-chart" role="img" aria-label="Daily lifecycle transitions into active, in repair, and retired states">
                  {trends!.lifecycle.map((point) => {
                    const total = point.entered_active + point.entered_in_repair + point.entered_retired;
                    const maximum = Math.max(1, ...trends!.lifecycle.map((row) => row.entered_active + row.entered_in_repair + row.entered_retired));
                    return <div className="trend-column" key={point.day} title={new Date(point.day).toLocaleDateString() + ": " + total + " transitions"}>
                      <div className="trend-bars">
                        <span className="trend-bar trend-bar-active" style={{ height: (point.entered_active === 0 ? 0 : Math.max(2, point.entered_active / maximum * 100)) + "%" }} />
                        <span className="trend-bar trend-bar-repair" style={{ height: (point.entered_in_repair === 0 ? 0 : Math.max(2, point.entered_in_repair / maximum * 100)) + "%" }} />
                        <span className="trend-bar trend-bar-retired" style={{ height: (point.entered_retired === 0 ? 0 : Math.max(2, point.entered_retired / maximum * 100)) + "%" }} />
                      </div>
                      <small>{new Date(point.day).toLocaleDateString(undefined, { day: "numeric", month: "short" })}</small>
                    </div>;
                  })}
                </div>
              )}
              <div className="trend-legend"><span><i className="trend-bar-active" />Active</span><span><i className="trend-bar-repair" />In repair</span><span><i className="trend-bar-retired" />Retired</span></div>
            </div>
            <div className="trend-panel">
              <h3>Audit finding volume</h3>
              {(trends?.audit.length ?? 0) === 0 ? <p>No saved audit snapshots in this period. Save a snapshot from the audit workspace to begin tracking this trend.</p> : (
                <div className="trend-chart" role="img" aria-label="Daily high, medium, and low findings in the latest saved audit snapshot for each day">
                  {trends!.audit.map((point) => {
                    const maximum = Math.max(1, ...trends!.audit.map((row) => row.total_findings));
                    return <div className="trend-column" key={point.day} title={new Date(point.day).toLocaleDateString() + ": " + point.total_findings + " findings"}>
                      <div className="trend-bars">
                        <span className="trend-bar trend-bar-high" style={{ height: (point.high_findings === 0 ? 0 : Math.max(2, point.high_findings / maximum * 100)) + "%" }} />
                        <span className="trend-bar trend-bar-medium" style={{ height: (point.medium_findings === 0 ? 0 : Math.max(2, point.medium_findings / maximum * 100)) + "%" }} />
                        <span className="trend-bar trend-bar-low" style={{ height: (point.low_findings === 0 ? 0 : Math.max(2, point.low_findings / maximum * 100)) + "%" }} />
                      </div>
                      <small>{new Date(point.day).toLocaleDateString(undefined, { day: "numeric", month: "short" })}</small>
                    </div>;
                  })}
                </div>
              )}
              <div className="trend-legend"><span><i className="trend-bar-high" />High</span><span><i className="trend-bar-medium" />Medium</span><span><i className="trend-bar-low" />Low</span></div>
            </div>
          </section>

          <section className="report-section scheduled-reports-section">
            <div className="section-heading">
              <div><p className="eyebrow">AUTOMATED REPORTING</p><h2>Schedules and archive</h2></div>
              <span className="muted-copy">UTC interval · immutable run history</span>
            </div>
            <p>Schedules run automatically while the server is online. Each run archives inventory totals, current audit evidence, and 30-day operational trends as a JSON report snapshot.</p>
            {scheduleError && <p className="form-error" role="alert">{scheduleError}</p>}
            {scheduleNotice && <p className="audit-notice" role="status">{scheduleNotice}</p>}
            {canManageReports && (
              <form className="schedule-create-form" onSubmit={(event) => void createSchedule(event)}>
                <label>Schedule name<input value={scheduleName} maxLength={120} onChange={(event) => setScheduleName(event.target.value)} required /></label>
                <label>Frequency<select value={scheduleInterval} onChange={(event) => setScheduleInterval(Number(event.target.value))}>
                  <option value={1440}>Every 24 hours</option>
                  <option value={10080}>Every 7 days</option>
                  <option value={60}>Every hour</option>
                </select></label>
                <button className="primary-button" type="submit" disabled={scheduleBusy}>Create schedule</button>
              </form>
            )}
            <h3>Report schedules</h3>
            <div className="report-table-wrap"><table className="report-table">
              <thead><tr><th>Name</th><th>Frequency</th><th>Status</th><th>Next run (UTC)</th><th>Last run</th>{canManageReports && <th>Control</th>}</tr></thead>
              <tbody>{reportSchedules.map((schedule) => <tr key={schedule.id}>
                <td>{schedule.name}</td><td>{schedule.interval_minutes === 1440 ? "Every 24 hours" : schedule.interval_minutes === 10080 ? "Every 7 days" : schedule.interval_minutes === 60 ? "Every hour" : schedule.interval_minutes + " min"}</td>
                <td>{schedule.enabled ? "Enabled" : "Paused"}</td><td>{new Date(schedule.next_run_at).toLocaleString(undefined, { timeZone: "UTC" })}</td>
                <td>{schedule.last_run_at ? new Date(schedule.last_run_at).toLocaleString() : "Not run yet"}</td>
                {canManageReports && <td><button className="secondary-button" disabled={scheduleBusy} onClick={() => void toggleSchedule(schedule)}>{schedule.enabled ? "Pause" : "Resume"}</button></td>}
              </tr>)}</tbody>
            </table></div>
            {reportSchedules.length === 0 && <p>No schedules have been created.</p>}
            <h3>Archived report runs</h3>
            <div className="report-table-wrap"><table className="report-table">
              <thead><tr><th>Completed</th><th>Schedule</th><th>Status</th><th>Total findings</th><th>High</th><th>Medium</th><th>Low</th><th>Archive</th></tr></thead>
              <tbody>{scheduledRuns.map((run) => <tr key={run.id}>
                <td>{new Date(run.completed_at).toLocaleString()}</td><td>{run.schedule_name}</td><td>{run.status === "failed" ? (run.error_message ?? "Failed") : "Succeeded"}</td>
                <td>{run.total_findings}</td><td>{run.high_findings}</td><td>{run.medium_findings}</td><td>{run.low_findings}</td>
                <td>{run.status === "succeeded" ? <button className="secondary-button" disabled={scheduleBusy} onClick={() => void downloadScheduledArchive(run)}>Download JSON</button> : "Unavailable"}</td>
              </tr>)}</tbody>
            </table></div>
            {scheduledRuns.length === 0 && <p>No scheduled reports have been archived yet. The archive will populate after the first scheduled run.</p>}
            {canManageReports && <>
              <h3>Archive access history</h3>
              <div className="report-table-wrap"><table className="report-table">
                <thead><tr><th>Accessed</th><th>Staff account ID</th><th>Report run</th><th>Action</th></tr></thead>
                <tbody>{archiveAccess.map((event) => <tr key={event.id}><td>{new Date(event.recorded_at).toLocaleString()}</td><td>{event.actor_staff_id}</td><td>{event.report_run_id}</td><td>{event.action}</td></tr>)}</tbody>
              </table></div>
              {archiveAccess.length === 0 && <p>No archived report retrievals have been recorded.</p>}
              <h3>Export audit history</h3>
              <div className="report-table-wrap"><table className="report-table">
                <thead><tr><th>Exported</th><th>Staff account ID</th><th>Export type</th><th>Records</th><th>Recorded scope</th></tr></thead>
                <tbody>{exportHistory.map((event) => <tr key={event.id}><td>{new Date(event.recorded_at).toLocaleString()}</td><td>{event.actor_staff_id}</td><td>{event.export_type.replaceAll("_", " ")}</td><td>{event.record_count}</td><td>{String(event.filters.report_run_id ?? event.filters.scope ?? "—")}</td></tr>)}</tbody>
              </table></div>
              {exportHistory.length === 0 && <p>No report exports have been recorded.</p>}
            </>}
          </section>

          <section className="report-section">
            <h2>Assets by department</h2>
            <table className="report-table">
              <thead><tr><th>Department</th><th>Registered devices</th></tr></thead>
              <tbody>{departments.map(([department, count]) => <tr key={department}><td>{department}</td><td>{count}</td></tr>)}</tbody>
            </table>
          </section>

          <section className="report-section">
            <h2>Recent scanner activity</h2>
            <table className="report-table">
              <thead><tr><th>Agent</th><th>Department / location</th><th>Status</th><th>Accepted</th><th>Duplicates</th><th>Rejected</th><th>Started</th></tr></thead>
              <tbody>{scanRuns.map((run) => <tr key={run.id}><td>{run.agent_name}</td><td>{run.department} / {run.location}</td><td>{run.status}</td><td>{run.accepted_count}</td><td>{run.duplicate_count}</td><td>{run.rejected_count}</td><td>{new Date(run.started_at).toLocaleString()}</td></tr>)}</tbody>
            </table>
            {scanRuns.length === 0 && <p>No scanner runs have been recorded yet.</p>}
          </section>

          <section className="report-section">
            <h2>Current audit findings</h2>
            <table className="report-table">
              <thead><tr><th>Severity</th><th>Finding</th><th>Asset / host</th><th>Details</th></tr></thead>
              <tbody>{(audit?.findings ?? []).map((finding) => <tr key={finding.id}><td>{finding.severity.toUpperCase()}</td><td>{finding.finding_type.replaceAll("_", " ")}</td><td>{finding.asset_code ?? finding.hostname ?? "—"}</td><td>{finding.description}</td></tr>)}</tbody>
            </table>
            {(audit?.findings.length ?? 0) === 0 && <p>No current audit findings.</p>}
          </section>

          <section className="report-section">
            <h2>Asset register</h2>
            <table className="report-table">
              <thead><tr><th>Asset code</th><th>Name</th><th>Department</th><th>Location</th><th>Condition</th><th>Lifecycle</th><th>Network state</th></tr></thead>
              <tbody>{rows.map((asset) => <tr key={asset.id}><td>{asset.asset_code}</td><td>{asset.name}</td><td>{asset.department}</td><td>{asset.location}</td><td>{asset.condition}</td><td>{asset.lifecycle.replace("_", " ")}</td><td>{asset.networkState.replace("_", " ")}</td></tr>)}</tbody>
            </table>
          </section>

          <footer className="report-footer">Generated by School Asset Intelligence · Freshness thresholds: stale after 24 hours; missing after seven days. Absence is a review signal, not proof of loss.</footer>
        </article>
      )}
    </main>
  );
}
