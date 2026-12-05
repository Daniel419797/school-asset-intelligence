"use client";

import { useEffect, useMemo, useState } from "react";
import type { Asset, AuditSummary, ConstellationSnapshot, ScanRunSummary, Staff } from "@/lib/types";

type ReportRow = Asset & { networkState: string };

type OperationalTrends = {
  days: number;
  lifecycle: { day: string; entered_active: number; entered_in_repair: number; entered_retired: number }[];
  audit: { day: string; high_findings: number; medium_findings: number; low_findings: number; total_findings: number }[];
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

  const rows = useMemo<ReportRow[]>(() => {
    const network = new Map<string, string>();
    for (const group of snapshot?.groups ?? []) {
      for (const node of group.nodes) {
        if (node.node_kind === "registered_asset") network.set(node.id, node.discovery_state ?? "unmonitored");
      }
    }
    return assets.map((asset) => ({ ...asset, networkState: network.get(asset.id) ?? "unmonitored" }));
  }, [assets, snapshot]);

  async function recordExport(exportType: "asset_csv" | "audit_csv" | "management_pdf", recordCount: number) {
    const response = await fetch("/api/reports/exports", {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify({
        export_type: exportType,
        record_count: recordCount,
        filters: { scope: "current_report_snapshot", generated_at: generatedAt },
      }),
    });
    if (!response.ok) throw new Error("The export could not be audited. No file was generated.");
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
