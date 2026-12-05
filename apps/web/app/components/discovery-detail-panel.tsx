"use client";

import { FormEvent, useEffect, useState } from "react";
import type { Asset, ConstellationNode } from "@/lib/types";

type Observation = {
  id: string;
  observed_at: string;
  hostname: string;
  os_name: string | null;
  os_version: string | null;
};

type LinkEvent = {
  id: string;
  action: string;
  reason: string;
  recorded_at: string;
};

type Props = {
  candidate: ConstellationNode;
  department: string;
  location: string;
  canLink: boolean;
  onClose: () => void;
  onLinked: (assetId: string) => void;
};

function formatBytes(value: number | null) {
  if (value === null) return "Not reported";
  const units = ["B", "KB", "MB", "GB", "TB"];
  let amount = value;
  let index = 0;
  while (amount >= 1024 && index < units.length - 1) {
    amount /= 1024;
    index += 1;
  }
  return amount.toFixed(index > 1 ? 1 : 0) + " " + units[index];
}

export function DiscoveryDetailPanel({
  candidate,
  department,
  location,
  canLink,
  onClose,
  onLinked,
}: Props) {
  const [assets, setAssets] = useState<Asset[]>([]);
  const [observations, setObservations] = useState<Observation[]>([]);
  const [linkEvents, setLinkEvents] = useState<LinkEvent[]>([]);
  const [assetId, setAssetId] = useState("");
  const [reason, setReason] = useState("");
  const [loading, setLoading] = useState(true);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState("");

  useEffect(() => {
    let active = true;
    async function load() {
      setLoading(true);
      try {
        const responses = await Promise.all([
          fetch("/api/inventory/assets?limit=200&offset=0", { cache: "no-store" }),
          fetch("/api/agents/" + candidate.source_agent_id + "/observations", { cache: "no-store" }),
          fetch("/api/agents/" + candidate.source_agent_id + "/link-history", { cache: "no-store" }),
        ]);
        const [assetResponse, observationResponse, historyResponse] = responses;
        const [assetData, observationData, historyData] = await Promise.all([
          assetResponse.json(),
          observationResponse.json(),
          historyResponse.json(),
        ]);
        if (!active) return;
        if (assetResponse.ok) setAssets(assetData as Asset[]);
        if (observationResponse.ok) setObservations(observationData as Observation[]);
        if (historyResponse.ok) setLinkEvents(historyData as LinkEvent[]);
        if (!assetResponse.ok) setError(assetData.error ?? "Unable to load inventory assets.");
      } catch {
        if (active) setError("Unable to load discovery details.");
      } finally {
        if (active) setLoading(false);
      }
    }
    void load();
    return () => { active = false; };
  }, [candidate.source_agent_id]);

  async function linkCandidate(event: FormEvent<HTMLFormElement>) {
    event.preventDefault();
    if (!assetId || !reason.trim()) {
      setError("Choose an inventory asset and provide a reconciliation reason.");
      return;
    }
    setBusy(true);
    setError("");
    try {
      const response = await fetch("/api/agents/" + candidate.source_agent_id + "/link", {
        method: "POST",
        headers: { "Content-Type": "application/json" },
        body: JSON.stringify({ asset_id: assetId, reason }),
      });
      const result = await response.json();
      if (!response.ok) throw new Error(result.error ?? "Unable to link the discovered device.");
      onLinked(result.asset_id as string);
    } catch (caught) {
      setError(caught instanceof Error ? caught.message : "Unable to link the discovered device.");
    } finally {
      setBusy(false);
    }
  }

  return (
    <aside className="detail-panel">
      <div className="detail-heading">
        <div><span className="eyebrow">UNMATCHED DISCOVERY</span><h2>{candidate.name}</h2></div>
        <button className="icon-button" onClick={onClose} aria-label="Close discovery details">×</button>
      </div>
      <div className="candidate-state">NEW DEVICE · AWAITING INVENTORY REVIEW</div>
      <dl className="asset-facts">
        <div><dt>Department</dt><dd>{department}</dd></div>
        <div><dt>Location</dt><dd>{location}</dd></div>
        <div><dt>Manufacturer</dt><dd>{candidate.manufacturer ?? "Not reported"}</dd></div>
        <div><dt>Model</dt><dd>{candidate.model ?? "Not reported"}</dd></div>
        <div><dt>Operating system</dt><dd>{candidate.os_name ?? "Not reported"}</dd></div>
        <div><dt>OS version</dt><dd>{candidate.os_version ?? "Not reported"}</dd></div>
        <div><dt>Processor</dt><dd>{candidate.cpu_name ?? "Not reported"}</dd></div>
        <div><dt>Memory</dt><dd>{formatBytes(candidate.memory_bytes)}</dd></div>
        <div><dt>Storage</dt><dd>{formatBytes(candidate.storage_bytes)}</dd></div>
        <div><dt>Last observed</dt><dd>{new Date(candidate.last_updated_at).toLocaleString()}</dd></div>
        <div><dt>Agent ID</dt><dd>{candidate.source_agent_id?.slice(0, 8) ?? "—"}</dd></div>
      </dl>

      {canLink && (
        <section className="reconcile-panel">
          <span className="eyebrow">MANUAL RECONCILIATION</span>
          <h3>Link to an existing asset</h3>
          <p>Confirm that this scanner belongs to an already registered device. The link is recorded in an immutable history.</p>
          <form onSubmit={linkCandidate}>
            <label>Inventory asset
              <select value={assetId} onChange={(event) => setAssetId(event.target.value)} required>
                <option value="">Choose an asset…</option>
                {assets.map((asset) => <option key={asset.id} value={asset.id}>{asset.asset_code} — {asset.name}</option>)}
              </select>
            </label>
            <label>Reconciliation reason
              <textarea value={reason} onChange={(event) => setReason(event.target.value)} maxLength={500} rows={2} placeholder="How was this device identity confirmed?" required />
            </label>
            <button className="primary-button" type="submit" disabled={busy || loading || !assets.length}>{busy ? "Linking…" : "Link to asset"}</button>
          </form>
        </section>
      )}

      <section className="discovery-history">
        <div className="section-heading"><div><span className="eyebrow">OBSERVATION HISTORY</span><h3>Scanner reports</h3></div><span className="count-label">{observations.length}</span></div>
        {loading ? <p className="muted-copy">Loading observation history…</p> : observations.slice(0, 10).map((observation) => (
          <article className="observation-row" key={observation.id}>
            <strong>{observation.hostname}</strong>
            <span>{observation.os_name ?? "OS unknown"} {observation.os_version ?? ""}</span>
            <time>{new Date(observation.observed_at).toLocaleString()}</time>
          </article>
        ))}
        {!loading && observations.length === 0 && <p className="muted-copy">No observation history is available.</p>}
      </section>

      {linkEvents.length > 0 && (
        <section className="discovery-history">
          <div className="section-heading"><div><span className="eyebrow">RECONCILIATION HISTORY</span><h3>Previous links</h3></div></div>
          {linkEvents.map((event) => (
            <article className="observation-row" key={event.id}>
              <strong>{event.action.replace(".", " ")}</strong>
              <span>{event.reason}</span>
              <time>{new Date(event.recorded_at).toLocaleString()}</time>
            </article>
          ))}
        </section>
      )}

      {error && <p className="form-error" role="alert">{error}</p>}
      <div className="discovery-notice">
        <strong>This is not yet an inventory asset.</strong>
        <p>The scanner has reported this device. Review the observation and reconcile it with an existing asset, or register it separately. Discovery data is never auto-promoted.</p>
      </div>
    </aside>
  );
}
