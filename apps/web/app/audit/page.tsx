"use client";

import { useEffect, useState } from "react";
import type { AuditSummary, Staff } from "@/lib/types";

export default function AuditPage() {
  const [staff, setStaff] = useState<Staff | null>(null);
  const [authLoading, setAuthLoading] = useState(true);
  const [summary, setSummary] = useState<AuditSummary | null>(null);
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState("");
  const [filter, setFilter] = useState("all");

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
    fetch("/api/audit/findings", { cache: "no-store" })
      .then(async (response) => {
        const result = await response.json();
        if (!response.ok) throw new Error(result.error ?? "Unable to load audit findings.");
        return result as AuditSummary;
      })
      .then((result) => { if (active) setSummary(result); })
      .catch((caught) => {
        if (active) setError(caught instanceof Error ? caught.message : "Unable to load audit findings.");
      })
      .finally(() => { if (active) setLoading(false); });
    return () => { active = false; };
  }, [staff]);

  if (authLoading) return <main className="staff-page"><p>Checking session…</p></main>;
  if (!staff) return <main className="staff-page"><a href="/">← Return to sign in</a><p>Sign in to review audit findings.</p></main>;

  const findings = (summary?.findings ?? []).filter((finding) =>
    filter === "all" || finding.severity === filter || finding.finding_type === filter
  );

  return (
    <main className="staff-page audit-page">
      <header className="staff-page-header">
        <div><a href="/">← Back to inventory</a><p className="eyebrow">INVENTORY CONTROL / AUDIT INTELLIGENCE</p><h1>Audit findings</h1><p>Live findings computed from registered assets, scanner observations, and reconciliation links. Findings are review signals; no records are automatically merged or deleted.</p></div>
        <span className="admin-tag">LIVE SNAPSHOT</span>
      </header>

      {error && <p className="form-error" role="alert">{error}</p>}
      <section className="audit-summary">
        <div><span>ALL FINDINGS</span><strong>{summary?.total_findings ?? "—"}</strong></div>
        <div><span>HIGH</span><strong className="severity-high">{summary?.high ?? "—"}</strong></div>
        <div><span>MEDIUM</span><strong className="severity-medium">{summary?.medium ?? "—"}</strong></div>
        <div><span>LOW</span><strong className="severity-low">{summary?.low ?? "—"}</strong></div>
      </section>

      <section className="audit-findings">
        <div className="section-heading">
          <div><span className="eyebrow">CURRENT REVIEW QUEUE</span><h2>Findings</h2></div>
          <select value={filter} onChange={(event) => setFilter(event.target.value)} aria-label="Filter audit findings">
            <option value="all">All findings</option>
            <option value="high">High severity</option>
            <option value="medium">Medium severity</option>
            <option value="low">Low severity</option>
            <option value="new_device">New devices</option>
            <option value="possible_duplicate_hostname">Possible duplicates</option>
            <option value="stale_device">Stale devices</option>
            <option value="missing_device">Missing devices</option>
            <option value="damaged_asset">Damaged assets</option>
            <option value="never_observed">Never observed</option>
          </select>
        </div>
        {loading ? <p className="muted-copy">Computing current findings…</p> : findings.map((finding) => (
          <article className="audit-finding" key={finding.id}>
            <div className={"severity-mark severity-mark-" + finding.severity} />
            <div className="audit-finding-main">
              <div className="audit-finding-meta"><span className={"severity-label severity-" + finding.severity}>{finding.severity}</span><span>{finding.finding_type.replaceAll("_", " ")}</span><time>{new Date(finding.detected_at).toLocaleString()}</time></div>
              <h3>{finding.title}</h3>
              <p>{finding.description}</p>
              <div className="audit-identifiers">
                {finding.asset_code && <span>Asset: {finding.asset_code}</span>}
                {finding.hostname && <span>Host: {finding.hostname}</span>}
                {finding.agent_ids.length > 0 && <span>{finding.agent_ids.length} scanner agent{finding.agent_ids.length === 1 ? "" : "s"}</span>}
              </div>
            </div>
            <div className="audit-finding-actions">
              {finding.asset_id && <a className="secondary-button" href={"/?assetId=" + finding.asset_id}>Open asset</a>}
              {finding.agent_ids.map((agentId) => <a className="secondary-button" key={agentId} href={"/?agentId=" + agentId}>Review agent</a>)}
            </div>
          </article>
        ))}
        {!loading && findings.length === 0 && <div className="empty-state">No findings match this filter.</div>}
      </section>

      <p className="audit-footnote">Snapshot generated {summary ? new Date(summary.generated_at).toLocaleString() : "—"}. Duplicate-hostname findings are review signals, not proof of duplicate physical hardware. Freshness thresholds are currently fixed at 24 hours and seven days.</p>
    </main>
  );
}
