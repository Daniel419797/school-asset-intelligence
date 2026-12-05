"use client";

import type { ConstellationGroup, ConstellationNode } from "@/lib/types";

type Props = {
  groups: ConstellationGroup[];
  selectedId: string | null;
  onSelect: (node: ConstellationNode) => void;
};

function nodeTone(node: ConstellationNode) {
  if (node.discovery_state === "missing") return "#d76b6b";
  if (node.discovery_state === "stale") return "#d99a45";
  if (node.discovery_state === "new") return "#a28bd5";
  if (node.discovery_state === "online") return "#69b7a4";
  if (node.discovery_state === "revoked") return "#778196";
  if (node.lifecycle === "retired") return "#778196";
  if (node.lifecycle === "in_repair") return "#d99a45";
  if (node.condition === "damaged") return "#d76b6b";
  if (node.condition === "poor") return "#c9a45b";
  if (node.condition === "fair") return "#7ca7c9";
  return "#72c6b2";
}

export function ConstellationMap({ groups, selectedId, onSelect }: Props) {
  const groupWidth = 300;
  const width = Math.max(760, groups.length * groupWidth + 180);
  const maxRows = Math.max(1, ...groups.map((group) => Math.ceil(group.nodes.length / 6)));
  const height = Math.max(420, 145 + maxRows * 58);
  const groupX = (index: number) => 90 + groupWidth * index + groupWidth / 2;

  return (
    <div className="map-scroll">
      <svg
        className="constellation-map"
        viewBox={`0 0 ${width} ${height}`}
        role="group"
        aria-label="Registered school assets grouped by department and location. Select a device node to open its record."
      >
        <defs>
          <filter id="nodeGlow" x="-100%" y="-100%" width="300%" height="300%">
            <feGaussianBlur stdDeviation="5" result="blur" />
            <feMerge><feMergeNode in="blur" /><feMergeNode in="SourceGraphic" /></feMerge>
          </filter>
        </defs>
        {groups.map((group, groupIndex) => {
          const x = groupX(groupIndex);
          return (
            <g key={`${group.department}:${group.location}`}>
              <line x1={x} y1="66" x2={x} y2={height - 30} className="group-spine" />
              <circle cx={x} cy="66" r="4" className="group-anchor" />
              <text x={x} y="28" textAnchor="middle" className="map-group-title">
                {group.department}
              </text>
              <text x={x} y="47" textAnchor="middle" className="map-group-subtitle">
                {group.location} · {group.nodes.length} devices
              </text>
              {group.nodes.map((node, nodeIndex) => {
                const column = nodeIndex % 6;
                const row = Math.floor(nodeIndex / 6);
                const nodeX = x + (column - 2.5) * 42;
                const y = 112 + row * 58;
                const selected = node.id === selectedId;
                const tone = nodeTone(node);
                return (
                  <g
                    key={node.id}
                    className={`map-node ${selected ? "is-selected" : ""}`}
                    role="button"
                    tabIndex={0}
                    aria-label={`${node.asset_code ?? node.name}, ${node.name}, ${node.node_kind === "discovered_candidate" ? "newly discovered candidate" : "condition " + node.condition + ", lifecycle " + node.lifecycle}`}
                    onClick={() => onSelect(node)}
                    onKeyDown={(event) => {
                      if (event.key === "Enter" || event.key === " ") {
                        event.preventDefault();
                        onSelect(node);
                      }
                    }}
                  >
                    <line x1={x} y1="66" x2={nodeX} y2={y - 14} className="node-link" />
                    <circle cx={nodeX} cy={y} r={selected ? 12 : 8} fill={tone} className="node-orb" />
                    {selected && <circle cx={nodeX} cy={y} r="17" className="node-selection-ring" />}
                    <text x={nodeX} y={y + 21} textAnchor="middle" className="map-node-code">
                      {(node.asset_code ?? node.name).length > 10 ? (node.asset_code ?? node.name).slice(-10) : (node.asset_code ?? node.name)}
                    </text>
                    <text x={nodeX} y={y + 33} textAnchor="middle" className="map-node-state">
                      {node.discovery_state === "missing" ? "MISSING" : node.discovery_state === "stale" ? "STALE" : node.discovery_state === "new" ? "NEW DEVICE" : node.discovery_state === "online" ? "ONLINE" : node.discovery_state === "revoked" ? "REVOKED" : node.discovery_state === "never_seen" ? "NEVER SEEN" : node.lifecycle === "retired" ? "RETIRED" : node.lifecycle === "in_repair" ? "REPAIR" : node.condition?.toUpperCase()}
                    </text>
                  </g>
                );
              })}
            </g>
          );
        })}
      </svg>
      {groups.length === 0 && (
        <div className="empty-state">No registered devices match the current filters.</div>
      )}
    </div>
  );
}
