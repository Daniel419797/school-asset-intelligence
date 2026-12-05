"use client";

import { FormEvent, useEffect, useState } from "react";
import { QRCodeSVG } from "qrcode.react";
import { enqueueOfflineMutation } from "@/lib/offline-mutations";
import type { Asset, AssetCondition, AssetHistory, AssetLifecycle, AssetMaintenanceRecord, Staff } from "@/lib/types";

type Props = {
  asset: Asset | null;
  history: AssetHistory[];
  staff: Staff;
  onClose: () => void;
  onUpdated: () => void;
};

const conditionOptions: AssetCondition[] = ["good", "fair", "poor", "damaged"];
const lifecycleOptions: AssetLifecycle[] = ["active", "in_repair", "retired"];

type QrEvent = { id: string; action: string; reason: string; recorded_at: string };
type IssuedQr = { token: string };

export function AssetDetailPanel({ asset, history, staff, onClose, onUpdated }: Props) {
  const [condition, setCondition] = useState<AssetCondition>("good");
  const [lifecycle, setLifecycle] = useState<AssetLifecycle>("active");
  const [location, setLocation] = useState("");
  const [reason, setReason] = useState("");
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState("");
  const [notice, setNotice] = useState("");
  const [qrHistory, setQrHistory] = useState<QrEvent[]>([]);
  const [qrLabel, setQrLabel] = useState<IssuedQr | null>(null);
  const [qrReason, setQrReason] = useState("");
  const [qrBusy, setQrBusy] = useState(false);
  const [qrError, setQrError] = useState("");
  const [qrNotice, setQrNotice] = useState("");
  const [maintenance, setMaintenance] = useState<AssetMaintenanceRecord[]>([]);
  const [maintenanceType, setMaintenanceType] = useState<AssetMaintenanceRecord["maintenance_type"]>("repair");
  const [maintenanceDescription, setMaintenanceDescription] = useState("");
  const [maintenancePerformer, setMaintenancePerformer] = useState("");
  const [maintenanceVendor, setMaintenanceVendor] = useState("");
  const [maintenanceCost, setMaintenanceCost] = useState("");
  const [maintenanceOccurredAt, setMaintenanceOccurredAt] = useState(() => new Date(Date.now() - new Date().getTimezoneOffset() * 60000).toISOString().slice(0, 16));
  const [maintenanceBusy, setMaintenanceBusy] = useState(false);
  const [maintenanceError, setMaintenanceError] = useState("");
  const [maintenanceNotice, setMaintenanceNotice] = useState("");

  useEffect(() => {
    if (!asset) return;
    setCondition(asset.condition);
    setLifecycle(asset.lifecycle);
    setLocation(asset.location);
    setReason("");
    setError("");
    setNotice("");
    setQrLabel(null);
    setQrReason("");
    setQrError("");
    setQrNotice("");
    setMaintenance([]);
    setMaintenanceError("");
    setMaintenanceNotice("");
    fetch("/api/inventory/assets/" + asset.id + "/maintenance", { cache: "no-store" })
      .then(async (response) => response.ok ? (await response.json()) as AssetMaintenanceRecord[] : [])
      .then(setMaintenance)
      .catch(() => setMaintenance([]));
    fetch("/api/inventory/assets/" + asset.id + "/qr/history", { cache: "no-store" })
      .then(async (response) => response.ok ? (await response.json()) as QrEvent[] : [])
      .then(setQrHistory)
      .catch(() => setQrHistory([]));
  }, [asset]);

  if (!asset) {
    return (
      <aside className="detail-panel detail-empty">
        <span className="eyebrow">DEVICE RECORD</span>
        <p>Select a device node to inspect its record and audit timeline.</p>
      </aside>
    );
  }

  const selectedAsset = asset;

  const canUpdate = ["administrator", "inventory_manager", "technician"].includes(staff.role);

  async function update(path: "condition" | "lifecycle" | "location", value: string) {
    if (!reason.trim()) {
      setError("A reason is required for every change.");
      return;
    }
    setBusy(true);
    setError("");
    setNotice("");

    const mutation = {
      id: crypto.randomUUID(),
      asset_id: selectedAsset.id,
      kind: path,
      value,
      reason: reason.trim(),
      expected_updated_at: selectedAsset.updated_at,
    };

    async function queueLocally() {
      await enqueueOfflineMutation(mutation);
      if (path === "condition") setCondition(value as AssetCondition);
      if (path === "lifecycle") setLifecycle(value as AssetLifecycle);
      if (path === "location") setLocation(value);
      setReason("");
      setNotice("Saved on this device. It will sync when the school network returns. Version checks will surface conflicting edits.");
    }

    try {
      if (!navigator.onLine) {
        await queueLocally();
        return;
      }

      const response = await fetch(`/api/inventory/assets/${selectedAsset.id}/${path}`, {
        method: "PATCH",
        headers: { "Content-Type": "application/json" },
        body: JSON.stringify(
          path === "condition"
            ? { mutation_id: mutation.id, condition: value, reason: mutation.reason, expected_updated_at: selectedAsset.updated_at }
            : path === "lifecycle"
              ? { mutation_id: mutation.id, lifecycle: value, reason: mutation.reason, expected_updated_at: selectedAsset.updated_at }
              : { mutation_id: mutation.id, location: value, reason: mutation.reason, expected_updated_at: selectedAsset.updated_at },
        ),
      });

      if (response.status >= 500) {
        await queueLocally();
        return;
      }
      const result = await response.json();
      if (!response.ok) throw new Error(result.error ?? "Update failed.");
      setReason("");
      setNotice("Change saved to the asset history.");
      onUpdated();
    } catch (caught) {
      if (caught instanceof TypeError) {
        try {
          await queueLocally();
        } catch (queueError) {
          setError(queueError instanceof Error ? queueError.message : "Unable to save the change locally.");
        }
      } else {
        setError(caught instanceof Error ? caught.message : "Update failed.");
      }
    } finally {
      setBusy(false);
    }
  }

  async function recordMaintenance(event: FormEvent<HTMLFormElement>) {
    event.preventDefault();
    if (!maintenanceDescription.trim()) {
      setMaintenanceError("Describe the work performed.");
      return;
    }
    let costMinorUnits: number | null = null;
    if (maintenanceCost.trim()) {
      const match = maintenanceCost.trim().match(/^(\d+)(?:\.(\d{1,2}))?$/);
      if (!match) {
        setMaintenanceError("Enter a valid NGN amount with up to two decimal places.");
        return;
      }
      const whole = Number(match[1]);
      const fraction = Number((match[2] ?? "").padEnd(2, "0"));
      costMinorUnits = whole * 100 + fraction;
      if (!Number.isSafeInteger(costMinorUnits)) {
        setMaintenanceError("The maintenance cost is too large.");
        return;
      }
    }

    const occurredAt = new Date(maintenanceOccurredAt);
    if (!Number.isFinite(occurredAt.getTime())) {
      setMaintenanceError("Enter a valid date and time for the work.");
      return;
    }

    setMaintenanceBusy(true);
    setMaintenanceError("");
    setMaintenanceNotice("");
    try {
      const response = await fetch("/api/inventory/assets/" + selectedAsset.id + "/maintenance", {
        method: "POST",
        headers: { "Content-Type": "application/json" },
        body: JSON.stringify({
          maintenance_type: maintenanceType,
          description: maintenanceDescription.trim(),
          performed_by: maintenancePerformer.trim() || null,
          vendor: maintenanceVendor.trim() || null,
          cost_minor_units: costMinorUnits,
          currency: "NGN",
          occurred_at: occurredAt.toISOString(),
        }),
      });
      const result = await response.json();
      if (!response.ok) throw new Error(result.error ?? "Unable to record maintenance.");
      setMaintenance((current) => [result as AssetMaintenanceRecord, ...current].sort(
        (left, right) => right.occurred_at.localeCompare(left.occurred_at),
      ));
      setMaintenanceDescription("");
      setMaintenancePerformer("");
      setMaintenanceVendor("");
      setMaintenanceCost("");
      setMaintenanceNotice("Maintenance record saved to the permanent asset history.");
    } catch (caught) {
      setMaintenanceError(caught instanceof Error ? caught.message : "Unable to record maintenance.");
    } finally {
      setMaintenanceBusy(false);
    }
  }

  const canManageQr = ["administrator", "inventory_manager"].includes(staff.role);
  const qrIsActive = qrHistory.length > 0 && qrHistory[0].action === "qr.created";
  const qrUrl = qrLabel && typeof window !== "undefined"
    ? window.location.origin + "/#qr=" + qrLabel.token
    : "";

  async function issueQr() {
    if (!qrReason.trim()) {
      setQrError("A reason is required to issue a QR label.");
      return;
    }
    setQrBusy(true);
    setQrError("");
    setQrNotice("");
    try {
      const response = await fetch("/api/inventory/assets/" + selectedAsset.id + "/qr", {
        method: "POST",
        headers: { "Content-Type": "application/json" },
        body: JSON.stringify({ reason: qrReason }),
      });
      const result = await response.json();
      if (!response.ok) throw new Error(result.error ?? "Unable to issue QR label.");
      setQrLabel({ token: result.token as string });
      setQrReason("");
      setQrNotice("New QR label issued. Any previous label has been revoked.");
      const historyResponse = await fetch("/api/inventory/assets/" + selectedAsset.id + "/qr/history", { cache: "no-store" });
      if (historyResponse.ok) setQrHistory((await historyResponse.json()) as QrEvent[]);
    } catch (caught) {
      setQrError(caught instanceof Error ? caught.message : "Unable to issue QR label.");
    } finally {
      setQrBusy(false);
    }
  }

  async function revokeQr() {
    if (!qrReason.trim()) {
      setQrError("A reason is required to revoke the QR label.");
      return;
    }
    setQrBusy(true);
    setQrError("");
    setQrNotice("");
    try {
      const response = await fetch("/api/inventory/assets/" + selectedAsset.id + "/qr", {
        method: "DELETE",
        headers: { "Content-Type": "application/json" },
        body: JSON.stringify({ reason: qrReason }),
      });
      const result = response.status === 204 ? {} : await response.json();
      if (!response.ok) throw new Error(result.error ?? "Unable to revoke QR label.");
      setQrLabel(null);
      setQrReason("");
      setQrNotice("QR label revoked. Scans using this label will no longer resolve.");
      const historyResponse = await fetch("/api/inventory/assets/" + selectedAsset.id + "/qr/history", { cache: "no-store" });
      if (historyResponse.ok) setQrHistory((await historyResponse.json()) as QrEvent[]);
    } catch (caught) {
      setQrError(caught instanceof Error ? caught.message : "Unable to revoke QR label.");
    } finally {
      setQrBusy(false);
    }
  }

  return (
    <aside className="detail-panel">
      <div className="detail-heading">
        <div>
          <span className="eyebrow">CANONICAL ASSET RECORD</span>
          <h2>{selectedAsset.asset_code}</h2>
        </div>
        <button className="icon-button" onClick={onClose} aria-label="Close asset details">×</button>
      </div>
      <p className="asset-name">{selectedAsset.name}</p>
      <dl className="asset-facts">
        <div><dt>Department</dt><dd>{selectedAsset.department}</dd></div>
        <div><dt>Location</dt><dd>{selectedAsset.location}</dd></div>
        <div><dt>Category</dt><dd>{selectedAsset.category}</dd></div>
        <div><dt>Manufacturer</dt><dd>{selectedAsset.manufacturer ?? "Not recorded"}</dd></div>
        <div><dt>Model</dt><dd>{selectedAsset.model ?? "Not recorded"}</dd></div>
        <div><dt>Condition</dt><dd><span className={`status-pill status-${selectedAsset.condition}`}>{selectedAsset.condition}</span></dd></div>
        <div><dt>Lifecycle</dt><dd>{selectedAsset.lifecycle.replace("_", " ")}</dd></div>
        <div><dt>Last updated</dt><dd>{new Date(selectedAsset.updated_at).toLocaleString()}</dd></div>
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
          <button className="secondary-button" disabled={busy || condition === selectedAsset.condition} onClick={() => update("condition", condition)}>
            Save condition
          </button>
          <label>
            Lifecycle
            <select value={lifecycle} onChange={(event) => setLifecycle(event.target.value as AssetLifecycle)}>
              {lifecycleOptions.map((value) => <option key={value} value={value}>{value.replace("_", " ")}</option>)}
            </select>
          </label>
          <button className="secondary-button" disabled={busy || lifecycle === selectedAsset.lifecycle} onClick={() => update("lifecycle", lifecycle)}>
            Save lifecycle
          </button>
          <label>
            Physical location
            <input value={location} onChange={(event) => setLocation(event.target.value)} maxLength={120} placeholder="Building, laboratory, or room" />
          </label>
          <button className="secondary-button" disabled={busy || location.trim() === selectedAsset.location} onClick={() => update("location", location)}>
            Save location
          </button>
          <label>
            Reason for change
            <textarea value={reason} onChange={(event) => setReason(event.target.value)} maxLength={500} rows={2} placeholder="Describe the inspection or reason for this change." />
          </label>
          {error && <p className="form-error" role="alert">{error}</p>}
          {notice && <p className="form-success" role="status">{notice}</p>}
        </section>
      )}

      {canManageQr && (
        <section className="qr-management">
          <div className="section-heading"><div><span className="eyebrow">PHYSICAL IDENTIFICATION</span><h3>QR label</h3></div><span className={qrIsActive ? "account-state active" : "account-state"}>{qrIsActive ? "Active" : "No active label"}</span></div>
          <p>Labels contain an opaque, revocable identifier. They do not expose asset details until an authenticated staff member resolves the code.</p>
          <label>Reason for issuing or revoking
            <textarea value={qrReason} onChange={(event) => setQrReason(event.target.value)} maxLength={500} rows={2} placeholder="Describe the label issue, replacement, or revocation." />
          </label>
          <div className="qr-actions">
            <button className="secondary-button" disabled={qrBusy} onClick={() => void issueQr()}>{qrBusy ? "Working…" : qrIsActive ? "Replace QR label" : "Generate QR label"}</button>
            {qrIsActive && <button className="secondary-button" disabled={qrBusy} onClick={() => void revokeQr()}>Revoke label</button>}
          </div>
          {qrError && <p className="form-error" role="alert">{qrError}</p>}
          {qrNotice && <p className="form-success" role="status">{qrNotice}</p>}
          {qrLabel && (
            <div className="print-qr-label">
              <QRCodeSVG value={qrUrl} size={190} level="H" includeMargin />
              <strong>{selectedAsset.asset_code}</strong>
              <span>{selectedAsset.name}</span>
              <small>{selectedAsset.department} · {selectedAsset.location}</small>
              <button className="secondary-button no-print" onClick={() => window.print()}>Print label</button>
              <p className="qr-secret-note no-print">This label's raw token is shown only once. Print or securely save it now; a replacement revokes this one.</p>
            </div>
          )}
          {qrHistory.length > 0 && (
            <details className="qr-history">
              <summary>QR event history ({qrHistory.length})</summary>
              {qrHistory.map((event) => <p key={event.id}><strong>{event.action.replace(".", " ")}</strong> · {event.reason} · {new Date(event.recorded_at).toLocaleString()}</p>)}
            </details>
          )}
        </section>
      )}

      <section className="maintenance-section">
        <div className="section-heading">
          <div><span className="eyebrow">SERVICE & REPAIR</span><h3>Maintenance history</h3></div>
          <span className="count-label">{maintenance.length} records</span>
        </div>
        {canUpdate && (
          <form className="staff-create-form maintenance-form" onSubmit={(event) => void recordMaintenance(event)}>
            <label>Work type
              <select value={maintenanceType} onChange={(event) => setMaintenanceType(event.target.value as AssetMaintenanceRecord["maintenance_type"])}>
                <option value="inspection">Inspection</option>
                <option value="preventive">Preventive maintenance</option>
                <option value="repair">Repair</option>
                <option value="replacement">Part replacement</option>
                <option value="other">Other</option>
              </select>
            </label>
            <label>Description<textarea value={maintenanceDescription} onChange={(event) => setMaintenanceDescription(event.target.value)} maxLength={2000} rows={3} required placeholder="Fault found, inspection result, work performed, or parts replaced." /></label>
            <label>Performed by<input value={maintenancePerformer} onChange={(event) => setMaintenancePerformer(event.target.value)} maxLength={160} placeholder="Technician or staff member" /></label>
            <label>Vendor / service centre<input value={maintenanceVendor} onChange={(event) => setMaintenanceVendor(event.target.value)} maxLength={160} placeholder="Optional" /></label>
            <label>Cost (NGN)<input inputMode="decimal" value={maintenanceCost} onChange={(event) => setMaintenanceCost(event.target.value)} placeholder="Optional, e.g. 12500.00" /></label>
            <label>Date performed<input type="datetime-local" value={maintenanceOccurredAt} onChange={(event) => setMaintenanceOccurredAt(event.target.value)} required /></label>
            {maintenanceError && <p className="form-error" role="alert">{maintenanceError}</p>}
            {maintenanceNotice && <p className="form-success" role="status">{maintenanceNotice}</p>}
            <button className="primary-button" type="submit" disabled={maintenanceBusy}>{maintenanceBusy ? "Saving record…" : "Add maintenance record"}</button>
          </form>
        )}
        {maintenance.length === 0 ? <p className="muted-copy">No maintenance or repair records have been recorded.</p> : (
          <ol className="history-list maintenance-list">
            {maintenance.map((entry) => (
              <li key={entry.id}>
                <span className="history-dot" />
                <div>
                  <strong>{entry.maintenance_type.replace("_", " ")}</strong>
                  <p>{entry.description}</p>
                  <time>{new Date(entry.occurred_at).toLocaleString()}</time>
                  {(entry.performed_by || entry.vendor) && <small>{[entry.performed_by, entry.vendor].filter(Boolean).join(" · ")}</small>}
                  {entry.cost_minor_units !== null && <small>{new Intl.NumberFormat("en-NG", { style: "currency", currency: entry.currency }).format(entry.cost_minor_units / 100)}</small>}
                </div>
              </li>
            ))}
          </ol>
        )}
        <p className="audit-footnote">Maintenance records are append-only. Correct an inaccurate entry by adding a new record that explains the correction.</p>
      </section>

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
