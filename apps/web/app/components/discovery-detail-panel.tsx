"use client";

import type { ConstellationNode } from "@/lib/types";

type Props = { candidate: ConstellationNode; department: string; location: string; onClose: () => void };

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

export function DiscoveryDetailPanel({ candidate, department, location, onClose }: Props) {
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
      <div className="discovery-notice">
        <strong>This is not yet an inventory asset.</strong>
        <p>The scanner has reported this device. Review the observation and register it as a canonical asset when its identity and ownership are confirmed. Discovery data is never auto-promoted.</p>
      </div>
    </aside>
  );
}
