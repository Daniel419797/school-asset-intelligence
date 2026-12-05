"use client";

import { FormEvent, useEffect, useState } from "react";
import type { Asset, AssetCondition, AssetHistory, AssetLifecycle, Staff } from "@/lib/types";

type Props = {
  asset: Asset | null;
  history: AssetHistory[];
  staff: Staff;
  onClose: () => void;
  onUpdated: () => void;
};

const conditionOptions: AssetCondition[] = ["good", "fair", "poor", "damaged"];
const lifecycleOptions: AssetLifecycle[] = ["active", "in_repair", "retired"];

export function AssetDetailPanel({ asset, history, staff, onClose, onUpdated }: Props) {
  const [condition, setCondition] = useState<AssetCondition>("good");
  const [lifecycle, setLifecycle] = useState<AssetLifecycle>("active");
  const [reason, setReason] = useState("");
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState("");
  const [notice, setNotice] = useState("");

  useEffect(() => {
    if (!asset) return;
    setCondition(asset.condition);
    setLifecycle(asset.lifecycle);
    setReason("");
    setError("");
    setNotice("");
  }, [asset]);

  if (!asset) {
    return (
      <aside className="detail-panel detail-empty">
        <span className="eyebrow">DEVICE RECORD</span>
        <p>Select a device node to inspect its record and audit timeline.</p>
      </aside>
    );
  }

  const canUpdate = ["administrator", "inventory_manager", "technician"].includes(staff.role);

  async function update(path: "condition" | "lifecycle", value: string) {
    if (!reason.trim()) {
      setError("A reason is required for every change.");
      return;
    }
    setBusy(true);
    setError("");
    setNotice("");
    try {
      const response = await fetch(`/api/inventory/assets/${asset.id}/${path}`, {
        method: "PATCH",
        headers: { "Content-Type": "application/json" },
        body: JSON.stringify(path === "condition" ? { condition: value, reason } : { lifecycle: value, reason }),
      });
      const result = await response.json();
      if (!response.ok) throw new Error(result.error ?? "Update failed.");
      setReason("");
      setNotice("Change saved to the asset history.");
      onUpdated();
    } catch (caught) {
      setError(caught instanceof Error ? caught.message : "Update failed.");
    } finally {
      setBusy(false);
    }
  }

  return (
    <aside className="detail-panel">
      <div className="detail-heading">
        <div>
          <span className="eyebrow">CANONICAL ASSET RECORD</span>
          <h2>{asset.asset_code}</h2>
        </div>
        <button className="icon-button" onClick={onClose} aria-label="Close asset details">×</button>
      </div>
      <p className="asset-name">{asset.name}</p>
      <dl className="asset-facts">
        <div><dt>Department</dt><dd>{asset.department}</dd></div>
        <div><dt>Location</dt><dd>{asset.location}</dd></div>
        <div><dt>Category</dt><dd>{asset.category}</dd></div>
        <div><dt>Manufacturer</dt><dd>{asset.manufacturer ?? "Not recorded"}</dd></div>
        <div><dt>Model</dt><dd>{asset.model ?? "Not recorded"}</dd></div>
        <div><dt>Condition</dt><dd><span className={`status-pill status-${asset.condition}`}>{asset.condition}</span></dd></div>
        <div><dt>Lifecycle</dt><dd>{asset.lifecycle.replace("_", " ")}</dd></div>
        <div><dt>Last updated</dt><dd>{new Date(asset.updated_at).toLocaleString()}</dd></div>
      </dl>

      {canUpdate && (
        <section className="change-section">
          <span className="eyebrow">RECORD AN UPDATE</span>
          <label>
            Condition
            <select value={condition} onChange={(event) => setCondition(event.target.value as AssetCondition)}>
              {conditionOptions.map((value) => <option key={value} value={value}>{value}</option>)}
            </select>
          </label>
          <button className="secondary-button" disabled={busy || condition === asset.condition} onClick={() => update("condition", condition)}>
            Save condition
          </button>
          <label>
            Lifecycle
            <select value={lifecycle} onChange={(event) => setLifecycle(event.target.value as AssetLifecycle)}>
              {lifecycleOptions.map((value) => <option key={value} value={value}>{value.replace("_", " ")}</option>)}
            </select>
          </label>
          <button className="secondary-button" disabled={busy || lifecycle === asset.lifecycle} onClick={() => update("lifecycle", lifecycle)}>
            Save lifecycle
          </button>
          <label>
            Reason for change
            <textarea value={reason} onChange={(event) => setReason(event.target.value)} maxLength={500} rows={2} placeholder="Describe the inspection or reason for this change." />
          </label>
          {error && <p className="form-error" role="alert">{error}</p>}
          {notice && <p className="form-success" role="status">{notice}</p>}
        </section>
      )}

      <section className="history-section">
        <div className="section-heading">
          <span className="eyebrow">AUDIT TIMELINE</span>
          <span className="count-label">{history.length} events</span>
        </div>
        {history.length === 0 ? <p className="muted-copy">No history has been recorded.</p> : (
          <ol className="history-list">
            {history.map((entry) => (
              <li key={entry.id}>
                <span className="history-dot" />
                <div>
                  <strong>{entry.action.replaceAll(".", " ")}</strong>
                  <p>{entry.reason}</p>
                  <time dateTime={entry.recorded_at}>{new Date(entry.recorded_at).toLocaleString()}</time>
                  <small>{entry.actor_kind}{entry.actor_id ? ` · ${entry.actor_id.slice(0, 8)}` : ""}</small>
                </div>
              </li>
            ))}
          </ol>
        )}
      </section>
    </aside>
  );
}
