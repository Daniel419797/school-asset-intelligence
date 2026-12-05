"use client";

import { useCallback, useEffect, useMemo, useState } from "react";
import type {
  AuditFinding,
  DuplicateInvestigation,
  DuplicateCandidateEvidence,
  DuplicateInvestigationEvent,
  AuditFindingException,
  AuditFindingExceptionEvent,
  AuditFindingEvent,
  AuditFindingWorkflow,
  AuditRunDetail,
  AuditRunSummary,
  AuditSummary,
  Staff,
} from "@/lib/types";

type WorkflowMap = Record<string, AuditFindingWorkflow | null>;
type HistoryMap = Record<string, AuditFindingEvent[]>;
type DuplicateEvidenceMap = Record<string, DuplicateCandidateEvidence[]>;
type DuplicateHistoryMap = Record<string, DuplicateInvestigationEvent[]>;
type ExceptionMap = Record<string, AuditFindingException | null>;
type ExceptionHistoryMap = Record<string, AuditFindingExceptionEvent[]>;

export default function AuditPage() {
  const [staff, setStaff] = useState<Staff | null>(null);
  const [authLoading, setAuthLoading] = useState(true);
  const [summary, setSummary] = useState<AuditSummary | null>(null);
  const [runs, setRuns] = useState<AuditRunSummary[]>([]);
  const [selectedRun, setSelectedRun] = useState<AuditRunDetail | null>(null);
  const [workflows, setWorkflows] = useState<WorkflowMap>({});
  const [history, setHistory] = useState<HistoryMap>({});
  const [duplicateReviews, setDuplicateReviews] = useState<Record<string, DuplicateInvestigation | null>>({});
  const [duplicateClassifications, setDuplicateClassifications] = useState<Record<string, string>>({});
  const [duplicateReasons, setDuplicateReasons] = useState<Record<string, string>>({});
  const [duplicateFollowUps, setDuplicateFollowUps] = useState<Record<string, string>>({});
  const [busyDuplicate, setBusyDuplicate] = useState<string | null>(null);
  const [duplicateEvidence, setDuplicateEvidence] = useState<DuplicateEvidenceMap>({});
  const [duplicateHistory, setDuplicateHistory] = useState<DuplicateHistoryMap>({});
  const [expandedDuplicate, setExpandedDuplicate] = useState<string | null>(null);
  const [loadingDuplicate, setLoadingDuplicate] = useState<string | null>(null);
  const [expandedHistory, setExpandedHistory] = useState<string | null>(null);
  const [reasons, setReasons] = useState<Record<string, string>>({});
  const [loading, setLoading] = useState(true);
  const [savingRun, setSavingRun] = useState(false);
  const [busyFinding, setBusyFinding] = useState<string | null>(null);
  const [error, setError] = useState("");
  const [notice, setNotice] = useState("");
  const [filter, setFilter] = useState("all");
  const [exceptions, setExceptions] = useState<ExceptionMap>({});
  const [exceptionReasons, setExceptionReasons] = useState<Record<string, string>>({});
  const [exceptionExpiry, setExceptionExpiry] = useState<Record<string, string>>({});
  const [exceptionHistory, setExceptionHistory] = useState<ExceptionHistoryMap>({});
  const [expandedException, setExpandedException] = useState<string | null>(null);
  const [busyException, setBusyException] = useState<string | null>(null);

  const canManage = staff?.role === "administrator" || staff?.role === "inventory_manager";
  const canAcknowledge = staff?.role !== "viewer";

  const loadRuns = useCallback(async () => {
    const response = await fetch("/api/audit/runs?limit=50", { cache: "no-store" });
    const result = await response.json();
    if (!response.ok) throw new Error(result.error ?? "Unable to load saved audit runs.");
    setRuns(result as AuditRunSummary[]);
  }, []);

  const loadWorkflowStates = useCallback(async (findings: AuditFinding[]) => {
    const entries = await Promise.all(findings.map(async (finding) => {
      try {
        const response = await fetch("/api/audit/findings/" + encodeURIComponent(finding.id) + "/workflow", { cache: "no-store" });
        if (!response.ok) return [finding.id, null] as const;
        return [finding.id, await response.json() as AuditFindingWorkflow | null] as const;
      } catch {
        return [finding.id, null] as const;
      }
    }));
    setWorkflows(Object.fromEntries(entries));
    const exceptionEntries = await Promise.all(findings.map(async (finding) => {
      try {
        const response = await fetch("/api/audit/exceptions/" + encodeURIComponent(finding.id), { cache: "no-store" });
        return [finding.id, response.ok ? await response.json() as AuditFindingException | null : null] as const;
      } catch {
        return [finding.id, null] as const;
      }
    }));
    setExceptions(Object.fromEntries(exceptionEntries));

    const duplicateEntries = await Promise.all(findings
      .filter((finding) => finding.finding_type === "possible_duplicate_hostname" || finding.finding_type === "similar_hardware_profile")
      .map(async (finding) => {
        try {
          const response = await fetch("/api/audit/duplicates/" + encodeURIComponent(finding.id), { cache: "no-store" });
          return [finding.id, response.ok ? await response.json() as DuplicateInvestigation | null : null] as const;
        } catch {
          return [finding.id, null] as const;
        }
      }));
    setDuplicateReviews(Object.fromEntries(duplicateEntries));
  }, []);

  const loadLive = useCallback(async () => {
    const response = await fetch("/api/audit/findings", { cache: "no-store" });
    const result = await response.json();
    if (!response.ok) throw new Error(result.error ?? "Unable to load live audit findings.");
    setSummary(result as AuditSummary);
    setSelectedRun(null);
    await loadWorkflowStates((result as AuditSummary).findings);
  }, [loadWorkflowStates]);

  const refreshWorkspace = useCallback(async () => {
    setLoading(true);
    setError("");
    try {
      await Promise.all([loadLive(), loadRuns()]);
    } catch (caught) {
      setError(caught instanceof Error ? caught.message : "Unable to load audit workspace.");
    } finally {
      setLoading(false);
    }
  }, [loadLive, loadRuns]);

  useEffect(() => {
    fetch("/api/session/me", { cache: "no-store" })
      .then(async (response) => response.ok ? await response.json() as Staff : null)
      .then(setStaff)
      .catch(() => setStaff(null))
      .finally(() => setAuthLoading(false));
  }, []);

  useEffect(() => {
    if (staff) void refreshWorkspace();
    else setLoading(false);
  }, [staff, refreshWorkspace]);

  const findings = useMemo(() => {
    const source = selectedRun?.findings ?? summary?.findings ?? [];
    return source.filter((finding) =>
      filter === "all" ||
      finding.severity === filter ||
      finding.finding_type === filter
    );
  }, [selectedRun, summary, filter]);

  async function openRun(runId: string) {
    setLoading(true);
    setError("");
    setNotice("");
    try {
      const response = await fetch("/api/audit/runs/" + encodeURIComponent(runId), { cache: "no-store" });
      const result = await response.json();
      if (!response.ok) throw new Error(result.error ?? "Unable to open audit snapshot.");
      const detail = result as AuditRunDetail;
      setSelectedRun(detail);
      await loadWorkflowStates(detail.findings);
      setExpandedHistory(null);
    } catch (caught) {
      setError(caught instanceof Error ? caught.message : "Unable to open audit snapshot.");
    } finally {
      setLoading(false);
    }
  }

  async function createRun() {
    setSavingRun(true);
    setError("");
    setNotice("");
    try {
      const response = await fetch("/api/audit/runs", { method: "POST" });
      const result = await response.json();
      if (!response.ok) throw new Error(result.error ?? "Unable to save audit snapshot.");
      const detail = result as AuditRunDetail;
      setSelectedRun(detail);
      await loadWorkflowStates(detail.findings);
      await loadRuns();
      setNotice("Audit snapshot saved. Findings in this run can now be reviewed.");
    } catch (caught) {
      setError(caught instanceof Error ? caught.message : "Unable to save audit snapshot.");
    } finally {
      setSavingRun(false);
    }
  }

  async function updateFinding(finding: AuditFinding, status: "acknowledged" | "resolved" | "open") {
    const reason = (reasons[finding.id] ?? "").trim();
    if (!reason) {
      setError("Enter a review reason before changing a finding.");
      return;
    }
    setBusyFinding(finding.id);
    setError("");
    setNotice("");
    try {
      const response = await fetch("/api/audit/findings/workflow", {
        method: "POST",
        headers: { "Content-Type": "application/json" },
        body: JSON.stringify({ finding_key: finding.id, status, reason }),
      });
      const result = await response.json();
      if (!response.ok) throw new Error(result.error ?? "Unable to update finding review.");
      setWorkflows((current) => ({ ...current, [finding.id]: result as AuditFindingWorkflow }));
      setReasons((current) => ({ ...current, [finding.id]: "" }));
      await loadHistory(finding.id);
      setNotice("Finding review updated.");
    } catch (caught) {
      setError(caught instanceof Error ? caught.message : "Unable to update finding review.");
    } finally {
      setBusyFinding(null);
    }
  }

  async function toggleDuplicateEvidence(findingKey: string) {
    if (expandedDuplicate === findingKey) {
      setExpandedDuplicate(null);
      return;
    }
    setExpandedDuplicate(findingKey);
    if (duplicateEvidence[findingKey] && duplicateHistory[findingKey]) return;
    setLoadingDuplicate(findingKey);
    try {
      const [evidenceResponse, historyResponse] = await Promise.all([
        fetch("/api/audit/duplicates/" + encodeURIComponent(findingKey) + "/evidence", { cache: "no-store" }),
        fetch("/api/audit/duplicates/" + encodeURIComponent(findingKey) + "/history", { cache: "no-store" }),
      ]);
      const [evidence, events] = await Promise.all([evidenceResponse.json(), historyResponse.json()]);
      if (!evidenceResponse.ok) throw new Error(evidence.error ?? "Unable to load candidate evidence.");
      if (!historyResponse.ok) throw new Error(events.error ?? "Unable to load investigation history.");
      setDuplicateEvidence((current) => ({ ...current, [findingKey]: evidence as DuplicateCandidateEvidence[] }));
      setDuplicateHistory((current) => ({ ...current, [findingKey]: events as DuplicateInvestigationEvent[] }));
    } catch (caught) {
      setError(caught instanceof Error ? caught.message : "Unable to load duplicate evidence.");
    } finally {
      setLoadingDuplicate(null);
    }
  }

  function formatCapacity(bytes: number | null) {
    if (bytes === null || !Number.isFinite(bytes) || bytes <= 0) return "Unavailable";
    const units = ["B", "KB", "GB", "TB"];
    let value = bytes;
    let unit = 0;
    while (value >= 1024 && unit < units.length - 1) {
      value /= 1024;
      unit += 1;
    }
    return value.toFixed(1) + " " + units[unit];
  }

  async function saveException(finding: AuditFinding) {
    const reason = (exceptionReasons[finding.id] ?? "").trim();
    const expiry = exceptionExpiry[finding.id] ?? "";
    if (!reason || !expiry) { setError("An exception requires a reason and an expiry date."); return; }
    const expiresAt = new Date(expiry);
    if (!Number.isFinite(expiresAt.getTime()) || expiresAt <= new Date()) { setError("Choose an expiry date and time in the future."); return; }
    setBusyException(finding.id); setError(""); setNotice("");
    try {
      const response = await fetch("/api/audit/exceptions", { method: "POST", headers: { "Content-Type": "application/json" }, body: JSON.stringify({ finding_key: finding.id, reason, expires_at: expiresAt.toISOString() }) });
      const result = await response.json();
      if (!response.ok) throw new Error(result.error ?? "Unable to save audit exception.");
      setExceptions((current) => ({ ...current, [finding.id]: result as AuditFindingException }));
      setExceptionReasons((current) => ({ ...current, [finding.id]: "" }));
      setNotice("Time-bounded exception saved. The underlying finding remains visible.");
    } catch (caught) { setError(caught instanceof Error ? caught.message : "Unable to save audit exception."); }
    finally { setBusyException(null); }
  }

  async function revokeException(findingKey: string) {
    const reason = (exceptionReasons[findingKey] ?? "").trim();
    if (!reason) { setError("Enter a reason before revoking this exception."); return; }
    setBusyException(findingKey); setError("");
    try {
      const response = await fetch("/api/audit/exceptions/" + encodeURIComponent(findingKey) + "/revoke", { method: "POST", headers: { "Content-Type": "application/json" }, body: JSON.stringify({ reason }) });
      const result = await response.json();
      if (!response.ok) throw new Error(result.error ?? "Unable to revoke audit exception.");
      setExceptions((current) => ({ ...current, [findingKey]: result as AuditFindingException }));
      setExceptionReasons((current) => ({ ...current, [findingKey]: "" }));
      setNotice("Audit exception revoked.");
    } catch (caught) { setError(caught instanceof Error ? caught.message : "Unable to revoke audit exception."); }
    finally { setBusyException(null); }
  }

  async function toggleExceptionHistory(findingKey: string) {
    if (expandedException === findingKey) { setExpandedException(null); return; }
    setExpandedException(findingKey);
    try {
      const response = await fetch("/api/audit/exceptions/" + encodeURIComponent(findingKey) + "/history", { cache: "no-store" });
      const result = await response.json();
      if (!response.ok) throw new Error(result.error ?? "Unable to load exception history.");
      setExceptionHistory((current) => ({ ...current, [findingKey]: result as AuditFindingExceptionEvent[] }));
    } catch (caught) { setError(caught instanceof Error ? caught.message : "Unable to load exception history."); }
  }

  async function submitDuplicateReview(finding: AuditFinding) {
    const classification = duplicateClassifications[finding.id] ?? "physical_inspection_required";
    const reason = (duplicateReasons[finding.id] ?? "").trim();
    const followUp = duplicateFollowUps[finding.id] ?? "";
    if (!reason) {
      setError("Enter the evidence and reason for this duplicate-device decision.");
      return;
    }
    if (classification === "physical_inspection_required" && !followUp) {
      setError("Set a follow-up date for the required physical inspection.");
      return;
    }
    setBusyDuplicate(finding.id);
    setError("");
    setNotice("");
    try {
      const response = await fetch("/api/audit/duplicates/review", {
        method: "POST",
        headers: { "Content-Type": "application/json" },
        body: JSON.stringify({
          finding_key: finding.id,
          classification,
          status: classification === "physical_inspection_required" ? "follow_up_required" : "reviewed",
          reason,
          follow_up_at: classification === "physical_inspection_required" ? new Date(followUp).toISOString() : null,
        }),
      });
      const result = await response.json();
      if (!response.ok) throw new Error(result.error ?? "Unable to save duplicate investigation.");
      setDuplicateReviews((current) => ({ ...current, [finding.id]: result as DuplicateInvestigation }));
      setDuplicateReasons((current) => ({ ...current, [finding.id]: "" }));
      if (expandedDuplicate === finding.id) {
        const historyResponse = await fetch("/api/audit/duplicates/" + encodeURIComponent(finding.id) + "/history", { cache: "no-store" });
        if (historyResponse.ok) {
          const events = await historyResponse.json() as DuplicateInvestigationEvent[];
          setDuplicateHistory((current) => ({ ...current, [finding.id]: events }));
        }
      }
      setNotice("Duplicate-device investigation saved. No devices were merged.");
    } catch (caught) {
      setError(caught instanceof Error ? caught.message : "Unable to save duplicate investigation.");
    } finally {
      setBusyDuplicate(null);
    }
  }

  async function loadHistory(findingKey: string) {
    const response = await fetch("/api/audit/findings/" + encodeURIComponent(findingKey) + "/history", { cache: "no-store" });
    const result = await response.json();
    if (!response.ok) throw new Error(result.error ?? "Unable to load review history.");
    setHistory((current) => ({ ...current, [findingKey]: result as AuditFindingEvent[] }));
  }

  async function toggleHistory(findingKey: string) {
    if (expandedHistory === findingKey) {
      setExpandedHistory(null);
      return;
    }
    setExpandedHistory(findingKey);
    try {
      await loadHistory(findingKey);
    } catch (caught) {
      setError(caught instanceof Error ? caught.message : "Unable to load review history.");
    }
  }

  if (authLoading) return <main className="staff-page"><p>Checking session…</p></main>;
  if (!staff) return <main className="staff-page"><a href="/">← Return to sign in</a><p>Sign in to review audit findings.</p></main>;

  const currentRun = selectedRun?.run ?? null;
  const currentCounts = currentRun
    ? { total: currentRun.total_findings, high: currentRun.high_findings, medium: currentRun.medium_findings, low: currentRun.low_findings }
    : { total: summary?.total_findings ?? 0, high: summary?.high ?? 0, medium: summary?.medium ?? 0, low: summary?.low ?? 0 };

  return (
    <main className="staff-page audit-page">
      <header className="staff-page-header">
        <div>
          <a href="/">← Back to inventory</a>
          <p className="eyebrow">INVENTORY CONTROL / AUDIT INTELLIGENCE</p>
          <h1>Audit findings</h1>
          <p>Inspect live signals, preserve point-in-time evidence, and record accountable staff decisions. Findings never trigger automatic asset merges or deletions.</p>
          <p><a href="/notifications">Open actionable notification inbox</a></p>
        </div>
        <span className="admin-tag">{currentRun ? "SAVED SNAPSHOT" : "LIVE REVIEW"}</span>
      </header>

      {error && <p className="form-error" role="alert">{error}</p>}
      {notice && <p className="audit-notice" role="status">{notice}</p>}

      <section className="audit-run-toolbar">
        <div>
          <span className="eyebrow">AUDIT HISTORY</span>
          <strong>{runs.length} saved run{runs.length === 1 ? "" : "s"}</strong>
          <small>{currentRun ? "Viewing " + new Date(currentRun.generated_at).toLocaleString() : "Live findings are recalculated from current inventory evidence."}</small>
        </div>
        <div className="audit-run-controls">
          <select aria-label="Open saved audit run" value={currentRun?.id ?? "live"} onChange={(event) => {
            if (event.target.value === "live") void loadLive().catch((caught) => setError(caught instanceof Error ? caught.message : "Unable to load live findings."));
            else void openRun(event.target.value);
          }}>
            <option value="live">Current live findings</option>
            {runs.map((run) => <option key={run.id} value={run.id}>{new Date(run.generated_at).toLocaleString()} · {run.total_findings} findings</option>)}
          </select>
          {canManage && <button className="primary-button" onClick={() => void createRun()} disabled={savingRun}>{savingRun ? "Saving snapshot…" : "Save audit snapshot"}</button>}
          <button className="secondary-button" onClick={() => void refreshWorkspace()} disabled={loading}>Refresh</button>
        </div>
      </section>

      <section className="audit-summary">
        <div><span>ALL FINDINGS</span><strong>{loading ? "…" : currentCounts.total}</strong></div>
        <div><span>HIGH</span><strong className="severity-high">{currentCounts.high}</strong></div>
        <div><span>MEDIUM</span><strong className="severity-medium">{currentCounts.medium}</strong></div>
        <div><span>LOW</span><strong className="severity-low">{currentCounts.low}</strong></div>
      </section>

      <section className="audit-findings">
        <div className="section-heading">
          <div><span className="eyebrow">{currentRun ? "PERSISTED EVIDENCE" : "CURRENT REVIEW QUEUE"}</span><h2>{currentRun ? "Snapshot findings" : "Live findings"}</h2></div>
          <select value={filter} onChange={(event) => setFilter(event.target.value)} aria-label="Filter audit findings">
            <option value="all">All findings</option>
            <option value="high">High severity</option>
            <option value="medium">Medium severity</option>
            <option value="low">Low severity</option>
            <option value="new_device">New devices</option>
            <option value="possible_duplicate_hostname">Possible duplicates</option>
            <option value="similar_hardware_profile">Similar hardware profiles</option>
            <option value="hardware_profile_changed">Hardware profile changes</option>
            <option value="stale_device">Stale devices</option>
            <option value="missing_device">Missing devices</option>
            <option value="damaged_asset">Damaged assets</option>
            <option value="never_observed">Never observed</option>
          </select>
        </div>
        {loading ? <p className="muted-copy">Loading audit evidence…</p> : findings.map((finding) => {
          const workflow = workflows[finding.id] ?? null;
          const status = workflow?.status ?? "open";
          const canChange = Boolean(currentRun) && (canAcknowledge || canManage);
          const isBusy = busyFinding === finding.id;
          return (
            <article className="audit-finding" key={finding.id}>
              <div className={"severity-mark severity-mark-" + finding.severity} />
              <div className="audit-finding-main">
                <div className="audit-finding-meta">
                  <span className={"severity-label severity-" + finding.severity}>{finding.severity}</span>
                  <span>{finding.finding_type.replaceAll("_", " ")}</span>
                  <span className={"audit-status audit-status-" + status}>{status.replaceAll("_", " ")}</span>
                  <time>{new Date(finding.detected_at).toLocaleString()}</time>
                </div>
                <h3>{finding.title}</h3>
                <p>{finding.description}</p>
                {(finding.finding_type === "possible_duplicate_hostname" || finding.finding_type === "similar_hardware_profile") && (
                  <section className="audit-duplicate-review">
                    <strong>Duplicate-device investigation</strong>
                    <button className="audit-history-toggle" onClick={() => void toggleDuplicateEvidence(finding.id)}>
                      {expandedDuplicate === finding.id ? "Hide candidate comparison" : "Compare candidate devices"}
                    </button>
                    {loadingDuplicate === finding.id && <p className="muted-copy">Loading latest device evidence…</p>}
                    {expandedDuplicate === finding.id && duplicateEvidence[finding.id] && (
                      <div className="duplicate-evidence-grid">
                        {duplicateEvidence[finding.id].length === 0 ? <p>No current agent evidence is available for this finding.</p> : duplicateEvidence[finding.id].map((candidate) => (
                          <article className="duplicate-evidence-card" key={candidate.agent_id}>
                            <header><strong>{candidate.agent_name}</strong><small>{candidate.agent_id}</small></header>
                            <dl>
                              <div><dt>Hostname</dt><dd>{candidate.hostname ?? "Unavailable"}</dd></div>
                              <div><dt>Department</dt><dd>{candidate.department || "Unavailable"}</dd></div>
                              <div><dt>Location</dt><dd>{candidate.location || "Unavailable"}</dd></div>
                              <div><dt>Last seen</dt><dd>{candidate.last_seen_at ? new Date(candidate.last_seen_at).toLocaleString() : "Unavailable"}</dd></div>
                              <div><dt>Latest observation</dt><dd>{candidate.observed_at ? new Date(candidate.observed_at).toLocaleString() : "Unavailable"}</dd></div>
                              <div><dt>Manufacturer / model</dt><dd>{[candidate.manufacturer, candidate.model].filter(Boolean).join(" / ") || "Unavailable"}</dd></div>
                              <div><dt>Operating system</dt><dd>{[candidate.os_name, candidate.os_version].filter(Boolean).join(" ") || "Unavailable"}</dd></div>
                              <div><dt>CPU</dt><dd>{candidate.cpu_name ?? "Unavailable"}</dd></div>
                              <div><dt>Memory</dt><dd>{formatCapacity(candidate.memory_bytes)}</dd></div>
                              <div><dt>Storage</dt><dd>{formatCapacity(candidate.storage_bytes)}</dd></div>
                              <div><dt>Linked inventory asset</dt><dd>{candidate.linked_asset_code ? candidate.linked_asset_code + " — " + (candidate.linked_asset_name ?? "") : "Not linked"}</dd></div>
                            </dl>
                            <a href={"/?agentId=" + candidate.agent_id}>Open agent record</a>
                          </article>
                        ))}
                      </div>
                    )}
                    {expandedDuplicate === finding.id && duplicateHistory[finding.id] && (
                      <div className="audit-history-list">
                        <strong>Investigation history</strong>
                        {duplicateHistory[finding.id].length === 0 ? <p>No investigation decisions recorded.</p> : duplicateHistory[finding.id].map((event) => (
                          <div key={event.id}>
                            <strong>{event.classification.replaceAll("_", " ")} · {event.status.replaceAll("_", " ")}</strong>
                            <time>{new Date(event.recorded_at).toLocaleString()}</time>
                            <p>{event.reason}</p>
                            <small>Staff ID: {event.actor_staff_id}{event.follow_up_at ? " · Follow-up: " + new Date(event.follow_up_at).toLocaleString() : ""}</small>
                          </div>
                        ))}
                      </div>
                    )}
                    {duplicateReviews[finding.id] && (
                      <p className="audit-review-note">
                        Decision: {duplicateReviews[finding.id]?.classification.replaceAll("_", " ")} · {duplicateReviews[finding.id]?.status.replaceAll("_", " ")}
                        {duplicateReviews[finding.id]?.follow_up_at ? " · Follow-up " + new Date(duplicateReviews[finding.id]!.follow_up_at!).toLocaleString() : ""}
                        <br />{duplicateReviews[finding.id]?.reason}
                      </p>
                    )}
                    {canAcknowledge ? (
                      <div className="audit-review-controls">
                        <label className="audit-reason-label">
                          <span>Investigation outcome</span>
                          <select value={duplicateClassifications[finding.id] ?? "physical_inspection_required"} onChange={(event) => setDuplicateClassifications((current) => ({ ...current, [finding.id]: event.target.value }))}>
                            <option value="physical_inspection_required">Physical inspection required</option>
                            <option value="same_physical_device">Same physical device</option>
                            <option value="distinct_devices">Distinct physical devices</option>
                            <option value="false_positive">False positive</option>
                          </select>
                        </label>
                        {(duplicateClassifications[finding.id] ?? "physical_inspection_required") === "physical_inspection_required" && (
                          <label className="audit-reason-label"><span>Follow-up date</span><input type="datetime-local" value={duplicateFollowUps[finding.id] ?? ""} onChange={(event) => setDuplicateFollowUps((current) => ({ ...current, [finding.id]: event.target.value }))} /></label>
                        )}
                        <label className="audit-reason-label"><span>Evidence and decision reason</span><textarea rows={2} maxLength={500} value={duplicateReasons[finding.id] ?? ""} onChange={(event) => setDuplicateReasons((current) => ({ ...current, [finding.id]: event.target.value }))} placeholder="Describe what was verified and how…" /></label>
                        <button className="secondary-button" disabled={busyDuplicate === finding.id} onClick={() => void submitDuplicateReview(finding)}>{busyDuplicate === finding.id ? "Saving investigation…" : "Save investigation"}</button>
                      </div>
                    ) : <p className="muted-copy">Your role can view this candidate but cannot record an investigation.</p>}
                  </section>
                )}
                <div className="audit-identifiers">
                  {finding.asset_code && <span>Asset: {finding.asset_code}</span>}
                  {finding.hostname && <span>Host: {finding.hostname}</span>}
                  {finding.agent_ids.length > 0 && <span>{finding.agent_ids.length} scanner agent{finding.agent_ids.length === 1 ? "" : "s"}</span>}
                </div>
                {workflow && <p className="audit-review-note">Last review: {workflow.latest_reason} · {new Date(workflow.updated_at).toLocaleString()}</p>}
                {canChange ? (
                  <div className="audit-review-controls">
                    <label className="audit-reason-label">
                      <span>Review reason</span>
                      <textarea value={reasons[finding.id] ?? ""} maxLength={500} rows={2} placeholder="Record what was checked, assigned, or corrected…" onChange={(event) => setReasons((current) => ({ ...current, [finding.id]: event.target.value }))} />
                    </label>
                    <div className="audit-review-buttons">
                      {status === "open" && canAcknowledge && <button className="secondary-button" disabled={isBusy} onClick={() => void updateFinding(finding, "acknowledged")}>Acknowledge</button>}
                      {status !== "resolved" && canManage && <button className="primary-button" disabled={isBusy} onClick={() => void updateFinding(finding, "resolved")}>Resolve finding</button>}
                      {status !== "open" && canManage && <button className="secondary-button" disabled={isBusy} onClick={() => void updateFinding(finding, "open")}>Reopen</button>}
                      {isBusy && <span className="muted-copy">Saving…</span>}
                    </div>
                  </div>
                ) : (
                  <p className="audit-review-note">{currentRun ? "Your role can view this finding but cannot change its review state." : "Save an audit snapshot before recording a review decision."}</p>
                )}
                <button className="audit-history-toggle" onClick={() => void toggleHistory(finding.id)}>{expandedHistory === finding.id ? "Hide review history" : "View review history"}</button>
                {expandedHistory === finding.id && (
                  <div className="audit-history-list">
                    {(history[finding.id] ?? []).length === 0 ? <p>No review events recorded.</p> : (history[finding.id] ?? []).map((event) => (
                      <div key={event.id}><strong>{event.action.replaceAll("_", " ")}</strong><time>{new Date(event.recorded_at).toLocaleString()}</time><p>{event.reason}</p><small>Staff ID: {event.actor_staff_id}</small></div>
                    ))}
                  </div>
                )}
              </div>
              <section className="audit-exception-panel">
  <strong>Finding exception</strong>
  {exceptions[finding.id] && (
    <p className="audit-review-note">
      {exceptions[finding.id]?.is_active ? "Active until " + new Date(exceptions[finding.id]!.expires_at).toLocaleString() : exceptions[finding.id]?.status === "revoked" ? "Revoked" : "Expired"}
      {" · "}{exceptions[finding.id]?.reason}
    </p>
  )}
  {canManage && (
    <div className="audit-review-controls">
      <label className="audit-reason-label"><span>Exception reason</span><textarea rows={2} maxLength={500} value={exceptionReasons[finding.id] ?? ""} onChange={(event) => setExceptionReasons((current) => ({ ...current, [finding.id]: event.target.value }))} placeholder="Why is this finding temporarily accepted?" /></label>
      <label className="audit-reason-label"><span>Expiry date and time</span><input type="datetime-local" value={exceptionExpiry[finding.id] ?? ""} onChange={(event) => setExceptionExpiry((current) => ({ ...current, [finding.id]: event.target.value }))} /></label>
      <div className="audit-review-actions">
        <button className="secondary-button" disabled={busyException === finding.id} onClick={() => void saveException(finding)}>{exceptions[finding.id] ? "Renew exception" : "Create exception"}</button>
        {exceptions[finding.id]?.is_active && <button className="secondary-button" disabled={busyException === finding.id} onClick={() => void revokeException(finding.id)}>Revoke exception</button>}
      </div>
    </div>
  )}
  <button className="audit-history-toggle" onClick={() => void toggleExceptionHistory(finding.id)}>{expandedException === finding.id ? "Hide exception history" : "View exception history"}</button>
  {expandedException === finding.id && (
    <div className="audit-history-list">
      {(exceptionHistory[finding.id] ?? []).length === 0 ? <p>No exception events recorded.</p> : exceptionHistory[finding.id].map((event) => (
        <div key={event.id}><strong>{event.action}</strong><time>{new Date(event.recorded_at).toLocaleString()}</time><p>{event.reason}</p><small>Staff ID: {event.actor_staff_id}{event.expires_at ? " · Expires: " + new Date(event.expires_at).toLocaleString() : ""}</small></div>
      ))}
    </div>
  )}
</section>
<div className="audit-finding-actions">
                {finding.asset_id && <a className="secondary-button" href={"/?assetId=" + finding.asset_id}>Open asset</a>}
                {finding.agent_ids.map((agentId) => <a className="secondary-button" key={agentId} href={"/?agentId=" + agentId}>Review agent</a>)}
              </div>
            </article>
          );
        })}
        {!loading && findings.length === 0 && <div className="empty-state">No findings match this filter.</div>}
      </section>

      <p className="audit-footnote">
        {currentRun ? "This is an immutable historical snapshot. " : "Live findings may change as devices report in. "}
        {summary ? "Live snapshot generated " + new Date(summary.generated_at).toLocaleString() + ". " : ""}
        Duplicate hardware-profile and hostname matches are human-review signals, not proof of duplicate physical devices.
      </p>
    </main>
  );
}
