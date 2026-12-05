"use client";

import type { ConstellationGroup } from "@/lib/types";

type Props = {
  groups: ConstellationGroup[];
  selectedId: string | null;
  onSelect: (assetId: string) => void;
};

function nodeTone(condition: string, lifecycle: string) {
  if (lifecycle === "retired") return "#778196";
  if (lifecycle === "in_repair") return "#d99a45";
  if (condition === "damaged") return "#d76b6b";
  if (condition === "poor") return "#c9a45b";
  if (condition === "fair") return "#7ca7c9";
  return "#72c6b2";
}

export function ConstellationMap({ groups, selectedId, onSelect }: Props) {
  const width = Math.max(760, groups.length * 250);
  const maxNodes = Math.max(1, ...groups.map((group) => group.nodes.length));
  const height = Math.max(420, 150 + maxNodes * 76);
  const groupX = (index: number) => ((index + 1) * width) / (groups.length + 1);

  return (
    <div className="map-scroll">
      <svg
        className="constellation-map"
        viewBox={`0 0 ${width} ${height}`}
        role="img"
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
                const y = 118 + nodeIndex * 76;
                const selected = node.id === selectedId;
                const tone = nodeTone(node.condition, node.lifecycle);
                return (
                  <g
                    key={node.id}
                    className={`map-node ${selected ? "is-selected" : ""}`}
                    role="button"
                    tabIndex={0}
                    aria-label={`${node.asset_code}, ${node.name}, condition ${node.condition}, lifecycle ${node.lifecycle}`}
                    onClick={() => onSelect(node.id)}
                    onKeyDown={(event) => {
                      if (event.key === "Enter" || event.key === " ") {
                        event.preventDefault();
                        onSelect(node.id);
                      }
                    }}
                  >
                    <line x1={x} y1="66" x2={x} y2={y - 20} className="node-link" />
                    <circle cx={x} cy={y} r={selected ? 15 : 11} fill={tone} className="node-orb" />
                    {selected && <circle cx={x} cy={y} r="22" className="node-selection-ring" />}
                    <text x={x} y={y + 34} textAnchor="middle" className="map-node-code">
                      {node.asset_code}
                    </text>
                    <text x={x} y={y + 49} textAnchor="middle" className="map-node-state">
                      {node.condition} · {node.lifecycle.replace("_", " ")}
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
