"use client";

import {
  useCallback,
  useEffect,
  useId,
  useMemo,
  useRef,
  useState,
  memo,
  type KeyboardEvent as ReactKeyboardEvent,
  type PointerEvent as ReactPointerEvent,
} from "react";
import type { ConstellationGroup, ConstellationNode } from "@/lib/types";
import {
  ICON_H,
  ICON_W,
  STATUS_META,
  displayName,
  layoutConstellation,
  secondaryLabel,
  statusLabel,
  statusOf,
  truncate,
  type DeviceStatus,
  type GroupBy,
  type MapMode,
  type PlacedEdge,
  type PlacedGroup,
  type PlacedNode,
} from "./constellation-layout";

type Props = {
  groups: ConstellationGroup[];
  selectedId: string | null;
  onSelect: (node: ConstellationNode) => void;
};

type ViewState = { x: number; y: number; k: number };

const MODE_STORAGE_KEY = "sai.constellation.mode.v1";
const GROUP_STORAGE_KEY = "sai.constellation.group.v1";

const MODES: { id: MapMode; label: string; description: string }[] = [
  {
    id: "hybrid",
    label: "Blueprint + Command",
    description: "Drafting-sheet zones with an operational summary and room focus.",
  },
  {
    id: "blueprint",
    label: "Blueprint Atlas",
    description: "Warm drafting-sheet zones with fine membership cables.",
  },
  {
    id: "campus",
    label: "Campus Map",
    description: "A room-by-room physical map, always grouped by location.",
  },
  {
    id: "signal",
    label: "Signal Rail",
    description: "Dense group rails built for large inventories.",
  },
  {
    id: "command",
    label: "Command Centre",
    description: "Cluster cards with the operational summary in view.",
  },
  {
    id: "topology",
    label: "Physical Topology",
    description: "A branch tree from each group anchor to every laptop.",
  },
  {
    id: "orbit",
    label: "Topology Orbit",
    description: "Radial group clusters for spatial scanning.",
  },
];

const GROUP_OPTIONS: { id: GroupBy; label: string }[] = [
  { id: "segment", label: "Department + room" },
  { id: "department", label: "Department" },
  { id: "location", label: "Location" },
];

const STATUS_ORDER: DeviceStatus[] = ["online", "warning", "critical", "offline"];

const clamp = (value: number, min: number, max: number) =>
  Math.min(max, Math.max(min, value));

function groupCounts(nodes: PlacedNode[]): Record<DeviceStatus, number> {
  const counts: Record<DeviceStatus, number> = {
    online: 0,
    offline: 0,
    warning: 0,
    critical: 0,
  };
  for (const placed of nodes) counts[statusOf(placed.node)] += 1;
  return counts;
}

export function ConstellationMap({ groups, selectedId, onSelect }: Props) {
  const [mode, setMode] = useState<MapMode>("hybrid");
  const [groupBy, setGroupBy] = useState<GroupBy>("segment");
  const [view, setView] = useState<ViewState>({ x: 0, y: 0, k: 1 });
  const [size, setSize] = useState({ w: 900, h: 580 });
  const canvasRef = useRef<HTMLDivElement>(null);
  const dragRef = useRef<{
    pointerId: number;
    startX: number;
    startY: number;
    viewX: number;
    viewY: number;
  } | null>(null);
  const pointersRef = useRef(new Map<number, { x: number; y: number }>());
  const pinchRef = useRef<{
    pointerIds: [number, number];
    startDistance: number;
    startK: number;
    worldX: number;
    worldY: number;
  } | null>(null);
  const modePersistRef = useRef(false);
  const groupPersistRef = useRef(false);
  const idPrefix = useId().replace(/[^a-zA-Z0-9_-]/g, "");
  const laptopId = `cm-laptop-${idPrefix}`;
  const gridId = `cm-grid-${idPrefix}`;
  const instructionsId = `cm-instructions-${idPrefix}`;

  const layout = useMemo(
    () => layoutConstellation(groups, mode, groupBy),
    [groups, mode, groupBy],
  );

  const activeMode = MODES.find((item) => item.id === mode) ?? MODES[0];

  const stats = useMemo(() => {
    const counts: Record<DeviceStatus, number> = {
      online: 0,
      offline: 0,
      warning: 0,
      critical: 0,
    };
    let candidates = 0;
    for (const placed of layout.nodes) {
      counts[statusOf(placed.node)] += 1;
      if (placed.node.node_kind === "discovered_candidate") candidates += 1;
    }
    return {
      ...counts,
      total: layout.nodes.length,
      candidates,
      groups: layout.groups.length,
    };
  }, [layout.nodes, layout.groups.length]);

  const countsByGroup = useMemo(() => {
    const map = new Map<string, Record<DeviceStatus, number>>();
    for (const group of layout.groups) {
      map.set(group.group.key, groupCounts(layout.nodes.filter((node) => node.groupKey === group.group.key)));
    }
    return map;
  }, [layout.groups, layout.nodes]);

  const selectedGroupKey = useMemo(() => {
    if (!selectedId) return null;
    return layout.nodes.find((node) => node.node.id === selectedId)?.groupKey ?? null;
  }, [layout.nodes, selectedId]);

  const selectedNode = useMemo(
    () => layout.nodes.find((node) => node.node.id === selectedId) ?? null,
    [layout.nodes, selectedId],
  );

  useEffect(() => {
    try {
      const savedMode = window.localStorage.getItem(MODE_STORAGE_KEY);
      if (savedMode && MODES.some((item) => item.id === savedMode)) {
        setMode(savedMode as MapMode);
      }
      const savedGroup = window.localStorage.getItem(GROUP_STORAGE_KEY);
      if (savedGroup && GROUP_OPTIONS.some((item) => item.id === savedGroup)) {
        setGroupBy(savedGroup as GroupBy);
      }
    } catch {
      // Storage can be unavailable in private or embedded contexts.
    }
  }, []);

  useEffect(() => {
    if (!modePersistRef.current) {
      modePersistRef.current = true;
      return;
    }
    try {
      window.localStorage.setItem(MODE_STORAGE_KEY, mode);
    } catch {
      // Keep the current session usable even if persistence is blocked.
    }
  }, [mode]);

  useEffect(() => {
    if (!groupPersistRef.current) {
      groupPersistRef.current = true;
      return;
    }
    try {
      window.localStorage.setItem(GROUP_STORAGE_KEY, groupBy);
    } catch {
      // Keep the current session usable even if persistence is blocked.
    }
  }, [groupBy]);

  const fit = useCallback(() => {
    const element = canvasRef.current;
    if (!element) return;
    const width = element.clientWidth;
    const height = element.clientHeight;
    if (!width || !height || !layout.width || !layout.height) return;
    const padding = 28;
    const k = clamp(
      Math.min(
        (width - padding * 2) / layout.width,
        (height - padding * 2) / layout.height,
        1.1,
      ),
      0.08,
      1.1,
    );
    setView({
      k,
      x: (width - layout.width * k) / 2,
      y: Math.max(12, (height - layout.height * k) / 2),
    });
  }, [layout.height, layout.width]);

  useEffect(() => {
    const element = canvasRef.current;
    if (!element) return;
    const measure = () => {
      setSize({ w: element.clientWidth, h: element.clientHeight });
    };
    measure();
    if (typeof ResizeObserver === "undefined") {
      window.addEventListener("resize", measure);
      return () => window.removeEventListener("resize", measure);
    }
    const observer = new ResizeObserver(measure);
    observer.observe(element);
    return () => observer.disconnect();
  }, []);

  useEffect(() => {
    fit();
  }, [fit, size.w, size.h, mode, groupBy]);

  const zoomAt = useCallback((factor: number, px?: number, py?: number) => {
    const element = canvasRef.current;
    if (!element) return;
    const centerX = px ?? element.clientWidth / 2;
    const centerY = py ?? element.clientHeight / 2;
    setView((current) => {
      const next = clamp(current.k * factor, 0.1, 2.8);
      const worldX = (centerX - current.x) / current.k;
      const worldY = (centerY - current.y) / current.k;
      return {
        k: next,
        x: centerX - worldX * next,
        y: centerY - worldY * next,
      };
    });
  }, []);

  useEffect(() => {
    const element = canvasRef.current;
    if (!element) return;
    const handleWheel = (event: WheelEvent) => {
      event.preventDefault();
      const rect = element.getBoundingClientRect();
      zoomAt(event.deltaY < 0 ? 1.1 : 0.9, event.clientX - rect.left, event.clientY - rect.top);
    };
    element.addEventListener("wheel", handleWheel, { passive: false });
    return () => element.removeEventListener("wheel", handleWheel);
  }, [zoomAt]);

  const focusGroup = useCallback((placed: PlacedGroup) => {
    const element = canvasRef.current;
    if (!element) return;
    const width = element.clientWidth;
    const height = element.clientHeight;
    const padding = 42;
    const k = clamp(
      Math.min(
        (width - padding * 2) / placed.focus.w,
        (height - padding * 2) / placed.focus.h,
        2.1,
      ),
      0.4,
      2.1,
    );
    setView({
      k,
      x: (width - placed.focus.w * k) / 2 - placed.focus.x * k,
      y: (height - placed.focus.h * k) / 2 - placed.focus.y * k,
    });
  }, []);

  function handlePointerDown(event: ReactPointerEvent<HTMLDivElement>) {
    if (event.button !== 0) return;
    const target = event.target as Element;
    if (target.closest(".cm-node, .cm-group-header")) return;
    const element = event.currentTarget;
    pointersRef.current.set(event.pointerId, { x: event.clientX, y: event.clientY });

    if (pointersRef.current.size === 2) {
      const [[firstId, first], [secondId, second]] = Array.from(pointersRef.current.entries());
      const rect = element.getBoundingClientRect();
      const midX = (first.x + second.x) / 2 - rect.left;
      const midY = (first.y + second.y) / 2 - rect.top;
      pinchRef.current = {
        pointerIds: [firstId, secondId],
        startDistance: Math.max(1, Math.hypot(first.x - second.x, first.y - second.y)),
        startK: view.k,
        worldX: (midX - view.x) / view.k,
        worldY: (midY - view.y) / view.k,
      };
      dragRef.current = null;
      try {
        element.setPointerCapture(event.pointerId);
      } catch {
        // Synthetic pointers cannot be captured; real touch pointers can.
      }
      return;
    }

    try {
      element.setPointerCapture(event.pointerId);
    } catch {
      // Synthetic pointers cannot be captured; real touch pointers can.
    }
    dragRef.current = {
      pointerId: event.pointerId,
      startX: event.clientX,
      startY: event.clientY,
      viewX: view.x,
      viewY: view.y,
    };
  }

  function handlePointerMove(event: ReactPointerEvent<HTMLDivElement>) {
    const points = pointersRef.current;
    if (points.has(event.pointerId)) {
      points.set(event.pointerId, { x: event.clientX, y: event.clientY });
    }

    const pinch = pinchRef.current;
    if (
      pinch &&
      points.has(pinch.pointerIds[0]) &&
      points.has(pinch.pointerIds[1])
    ) {
      const first = points.get(pinch.pointerIds[0])!;
      const second = points.get(pinch.pointerIds[1])!;
      const rect = event.currentTarget.getBoundingClientRect();
      const midX = (first.x + second.x) / 2 - rect.left;
      const midY = (first.y + second.y) / 2 - rect.top;
      const distance = Math.max(1, Math.hypot(first.x - second.x, first.y - second.y));
      const nextK = clamp(pinch.startK * (distance / pinch.startDistance), 0.1, 2.8);
      setView({
        k: nextK,
        x: midX - pinch.worldX * nextK,
        y: midY - pinch.worldY * nextK,
      });
      return;
    }

    const drag = dragRef.current;
    if (!drag || drag.pointerId !== event.pointerId) return;
    setView((current) => ({
      ...current,
      x: drag.viewX + event.clientX - drag.startX,
      y: drag.viewY + event.clientY - drag.startY,
    }));
  }

  function stopDragging(event: ReactPointerEvent<HTMLDivElement>) {
    pointersRef.current.delete(event.pointerId);
    if (pinchRef.current) {
      pinchRef.current = null;
      dragRef.current = null;
      return;
    }
    if (dragRef.current?.pointerId === event.pointerId) dragRef.current = null;
  }

  function handleCanvasKeyDown(event: ReactKeyboardEvent<HTMLDivElement>) {
    const target = event.target as Element;
    if (target.closest(".cm-node, .cm-group-header")) return;
    if (event.key === "ArrowLeft") {
      event.preventDefault();
      setView((current) => ({ ...current, x: current.x + 30 }));
    } else if (event.key === "ArrowRight") {
      event.preventDefault();
      setView((current) => ({ ...current, x: current.x - 30 }));
    } else if (event.key === "ArrowUp") {
      event.preventDefault();
      setView((current) => ({ ...current, y: current.y + 30 }));
    } else if (event.key === "ArrowDown") {
      event.preventDefault();
      setView((current) => ({ ...current, y: current.y - 30 }));
    } else if (event.key === "+" || event.key === "=") {
      event.preventDefault();
      zoomAt(1.12);
    } else if (event.key === "-") {
      event.preventDefault();
      zoomAt(0.89);
    } else if (event.key === "0") {
      event.preventDefault();
      fit();
    }
  }

  const hasNodes = layout.nodes.length > 0;
  const linkNote =
    mode === "campus"
      ? "Lines connect each laptop to its saved room record; they do not imply peer traffic."
      : mode === "topology"
        ? "Branches show saved group membership, not discovered switch topology."
        : "Lines show saved department/location membership, not peer traffic or switch discovery.";

  return (
    <div className={`cm-shell cm-theme-${layout.theme}`}>
      <div className="cm-toolbar">
        <label className="cm-field">
          <span>MAP VIEW</span>
          <select
            aria-label="Map view style"
            value={mode}
            onChange={(event) => setMode(event.target.value as MapMode)}
          >
            {MODES.map((item) => (
              <option key={item.id} value={item.id} title={item.description}>
                {item.label}
              </option>
            ))}
          </select>
        </label>
        {mode === "campus" ? (
          <div className="cm-fixed-field">
            <span>GROUPING</span>
            <strong>By room</strong>
          </div>
        ) : (
          <label className="cm-field">
            <span>GROUP BY</span>
            <select
              aria-label="Group devices"
              value={groupBy}
              onChange={(event) => setGroupBy(event.target.value as GroupBy)}
            >
              {GROUP_OPTIONS.map((item) => (
                <option key={item.id} value={item.id}>
                  {item.label}
                </option>
              ))}
            </select>
          </label>
        )}
        <span className="cm-toolbar-spacer" />
        <div className="cm-zoom" role="group" aria-label="Map zoom controls">
          <span className="cm-zoom-readout">
            {Math.round(view.k * 100)}%
          </span>
          <button type="button" className="cm-tool" aria-label="Zoom out" onClick={() => zoomAt(0.85)}>
            −
          </button>
          <button type="button" className="cm-tool" aria-label="Zoom in" onClick={() => zoomAt(1.18)}>
            ＋
          </button>
          <button type="button" className="cm-tool cm-tool-fit" onClick={fit}>
            Fit
          </button>
        </div>
      </div>

      {(mode === "command" || mode === "hybrid") && (
        <div className="cm-summary" aria-label="Operational summary for the devices currently shown">
          <SummaryCell label="SHOWN" value={stats.total} hint="filtered devices" />
          <SummaryCell label="ONLINE" value={stats.online} hint="fresh scanner evidence" tone="online" />
          <SummaryCell label="NO SIGNAL" value={stats.offline} hint="offline or unmonitored" tone="offline" />
          <SummaryCell label="ATTENTION" value={stats.warning} hint="stale, fair, repair or new" tone="warning" />
          <SummaryCell label="CRITICAL" value={stats.critical} hint="missing or damaged" tone="critical" />
          <SummaryCell label="NEW" value={stats.candidates} hint="unmatched discoveries" tone="candidate" />
        </div>
      )}

      <div
        ref={canvasRef}
        className="cm-canvas"
        role="region"
        tabIndex={0}
        aria-label={`${activeMode.label} device map. ${layout.nodes.length} devices in ${layout.groups.length} groups.`}
        aria-describedby={instructionsId}
        onPointerDown={handlePointerDown}
        onPointerMove={handlePointerMove}
        onPointerUp={stopDragging}
        onPointerCancel={stopDragging}
        onKeyDown={handleCanvasKeyDown}
      >
        <svg className="cm-svg" role="group" aria-label="Interactive device map">
          <defs>
            <pattern id={gridId} width="28" height="28" patternUnits="userSpaceOnUse">
              <path d="M28 0H0V28" className="cm-grid-line" />
            </pattern>
            <symbol id={laptopId} viewBox="0 0 48 34">
              <rect className="cm-laptop-lid" x="8" y="3.5" width="32" height="22" rx="2.2" />
              <rect className="cm-laptop-screen" x="10.5" y="6.5" width="27" height="15.5" rx="0.8" />
              <path className="cm-laptop-base" d="M4.5 26.2h39l-2.8 3.2H7.2z" />
              <circle className="cm-laptop-camera" cx="24" cy="27.5" r="0.9" />
              <path className="cm-laptop-glint" d="M13 14.5h8M13 17.5h5" />
            </symbol>
          </defs>
          <rect className="cm-canvas-bg" width="100%" height="100%" />
          <rect width="100%" height="100%" fill={`url(#${gridId})`} />
          <g
            className="cm-content"
            transform={`translate(${view.x.toFixed(2)} ${view.y.toFixed(2)}) scale(${view.k.toFixed(4)})`}
          >
            {layout.groups.map((placed) => (
              <GroupOrnaments
                key={`ornament:${placed.group.key}`}
                placed={placed}
                mode={mode}
                selected={selectedGroupKey === placed.group.key}
                counts={countsByGroup.get(placed.group.key)}
                onFocus={focusGroup}
              />
            ))}
            {layout.edges.map((edge) => (
              <MapCable
                key={edge.id}
                edge={edge}
                selected={edge.nodeId === selectedId}
              />
            ))}
            {layout.groups.map((placed) => (
              <GroupMarker key={`marker:${placed.group.key}`} placed={placed} mode={mode} />
            ))}
            {layout.nodes.map((placed) => (
              <DeviceNode
                key={`${placed.groupKey}:${placed.node.id}`}
                placed={placed}
                laptopId={laptopId}
                selected={placed.node.id === selectedId}
                compact={mode === "orbit"}
                onSelect={onSelect}
              />
            ))}
          </g>
        </svg>
        {!hasNodes && (
          <div className="cm-empty">
            <span className="eyebrow">NO DEVICES SHOWN</span>
            <p>No registered or discovered devices match the current filters.</p>
          </div>
        )}
        <span className="cm-pan-hint" aria-hidden="true">
          Drag to pan · Scroll or pinch to zoom
        </span>
      </div>

      {selectedNode && (
        <div className="cm-context" aria-live="polite">
          <span>SELECTED</span>
          <strong>{displayName(selectedNode.node)}</strong>
          <span>
            {selectedNode.node.department} / {selectedNode.node.location}
          </span>
          <span className={`cm-context-status cm-context-status--${statusOf(selectedNode.node)}`}>
            {statusLabel(statusOf(selectedNode.node))}
          </span>
        </div>
      )}

      <div className="cm-footer">
        <div className="cm-legend" aria-label="Device status legend">
          {STATUS_ORDER.map((status) => (
            <span className="cm-legend-item" key={status}>
              <i className={`cm-legend-mark cm-legend-mark--${status}`} aria-hidden="true" />
              {STATUS_META[status].label}
            </span>
          ))}
        </div>
        <span className="cm-mode-note">
          <strong>{activeMode.label}</strong> · {activeMode.description}
        </span>
        <span className="cm-link-note">{linkNote}</span>
      </div>

      <p id={instructionsId} className="cm-sr-only">
        Device map. Drag the map to pan, scroll or pinch with two fingers to zoom, or use the arrow
        keys to pan, plus and minus to zoom, and zero to fit the map. Every laptop is a button that
        opens the existing device details panel. Group headings are buttons that focus that group.
      </p>
    </div>
  );
}

function SummaryCell({
  label,
  value,
  hint,
  tone,
}: {
  label: string;
  value: number;
  hint: string;
  tone?: DeviceStatus | "candidate";
}) {
  return (
    <div className={`cm-summary-cell${tone ? ` cm-summary-cell--${tone}` : ""}`}>
      <span>{label}</span>
      <strong>{value}</strong>
      <small>{hint}</small>
    </div>
  );
}

const MapCable = memo(function MapCable({ edge, selected }: { edge: PlacedEdge; selected: boolean }) {
  return <path d={edge.d} className={`cm-cable${selected ? " is-selected" : ""}`} />;
});

const GroupOrnaments = memo(function GroupOrnaments({
  placed,
  mode,
  selected,
  counts,
  onFocus,
}: {
  placed: PlacedGroup;
  mode: MapMode;
  selected: boolean;
  counts?: Record<DeviceStatus, number>;
  onFocus: (placed: PlacedGroup) => void;
}) {
  const { group, x, y, w, h } = placed;
  const classes = `cm-group-header${selected ? " is-selected" : ""}`;
  const handleKeyDown = (event: ReactKeyboardEvent<SVGGElement>) => {
    if (event.key === "Enter" || event.key === " ") {
      event.preventDefault();
      onFocus(placed);
    }
  };

  if (mode === "orbit") {
    const center = placed.center ?? { x: x + w / 2, y: y + h / 2 };
    const outer = placed.rings && placed.rings.length ? placed.rings[placed.rings.length - 1] : 64;
    return (
      <g className="cm-orbit-zone" data-group={group.key}>
        <circle
          cx={center.x}
          cy={center.y}
          r={outer + 14}
          className={`cm-orbit-halo${selected ? " is-selected" : ""}`}
        />
        {(placed.rings ?? []).map((radius) => (
          <circle
            key={`${group.key}:ring:${radius}`}
            cx={center.x}
            cy={center.y}
            r={radius}
            className={`cm-orbit-ring${selected ? " is-selected" : ""}`}
          />
        ))}
        <g
          className={classes}
          role="button"
          tabIndex={0}
          aria-label={`Focus ${group.label}, ${group.nodes.length} devices`}
          onClick={() => onFocus(placed)}
          onKeyDown={handleKeyDown}
        >
          <rect x={x} y={y} width={w} height={58} className="cm-header-hit" />
          <text x={center.x} y={y + 14} textAnchor="middle" className="cm-tag">
            {group.tag}
          </text>
          <text x={center.x} y={y + 33} textAnchor="middle" className="cm-label">
            {truncate(group.label, 30)}
          </text>
          <text x={center.x} y={y + 44} textAnchor="middle" className="cm-sub">
            {truncate(group.sublabel, 42)} · {group.nodes.length} devices
          </text>
        </g>
      </g>
    );
  }

  if (mode === "signal") {
    return (
      <g className={`cm-rail-zone${selected ? " is-selected" : ""}`} data-group={group.key}>
        <rect x={x} y={y} width={w} height={h} className={`cm-band${selected ? " is-selected" : ""}`} />
        <g
          className={classes}
          role="button"
          tabIndex={0}
          aria-label={`Focus ${group.label}, ${group.nodes.length} devices`}
          onClick={() => onFocus(placed)}
          onKeyDown={handleKeyDown}
        >
          <rect x={x} y={y} width={w} height={54} className="cm-header-hit" />
          <text x={x + 24} y={y + 13} className="cm-tag">
            {group.tag}
          </text>
          <text x={x + 24} y={y + 31} className="cm-label">
            {truncate(group.label, 40)}
          </text>
          <text x={x + 24} y={y + 44} className="cm-sub">
            {truncate(group.sublabel, 54)} · {group.nodes.length} devices
          </text>
          {counts && <HeaderCounts counts={counts} x={x + w - 24} y={y + 19} />}
        </g>
        <path d={`M${x + 24} ${y + 54}H${x + w - 24}`} className="cm-rule" />
      </g>
    );
  }

  if (mode === "campus") {
    return (
      <g className={`cm-campus-zone${selected ? " is-selected" : ""}`} data-group={group.key}>
        <rect x={x} y={y} width={w} height={h} className={`cm-room${selected ? " is-selected" : ""}`} />
        <path d={`M${x + 1} ${y + 56}H${x + w - 1}`} className="cm-rule" />
        <g
          className={classes}
          role="button"
          tabIndex={0}
          aria-label={`Focus room ${group.label}, ${group.nodes.length} devices`}
          onClick={() => onFocus(placed)}
          onKeyDown={handleKeyDown}
        >
          <rect x={x} y={y} width={w} height={56} className="cm-header-hit" />
          <text x={x + 18} y={y + 14} className="cm-tag">
            {`ROOM ${String(placed.index + 1).padStart(2, "0")} / ${String(group.nodes.length).padStart(2, "0")} DEV`}
          </text>
          <text x={x + 18} y={y + 33} className="cm-label">
            {truncate(group.label, 34)}
          </text>
          <text x={x + 18} y={y + 45} className="cm-sub">
            {truncate(group.sublabel, 48)}
          </text>
          {counts && <HeaderCounts counts={counts} x={x + w - 18} y={y + 19} />}
        </g>
        <path d={`M${x + 2} ${y + h - 12}H${x + 2}M${x + 2} ${y + h - 12}V${y + h - 2}`} className="cm-room-tick" />
      </g>
    );
  }

  if (mode === "topology") {
    return (
      <g className={`cm-tree-zone${selected ? " is-selected" : ""}`} data-group={group.key}>
        <rect x={x} y={y} width={w} height={h} className={`cm-tree${selected ? " is-selected" : ""}`} />
        <g
          className={classes}
          role="button"
          tabIndex={0}
          aria-label={`Focus ${group.label}, ${group.nodes.length} devices`}
          onClick={() => onFocus(placed)}
          onKeyDown={handleKeyDown}
        >
          <rect x={x} y={y} width={w} height={58} className="cm-header-hit" />
          <text x={x + 18} y={y + 14} className="cm-tag">
            {group.tag} / {String(group.nodes.length).padStart(2, "0")} DEV
          </text>
          <text x={x + 18} y={y + 32} className="cm-label">
            {truncate(group.label, 34)}
          </text>
          <text x={x + 18} y={y + 44} className="cm-sub">
            {truncate(group.sublabel, 46)}
          </text>
        </g>
        <path d={`M${x + 18} ${y + 54}H${x + w - 18}`} className="cm-rule" />
      </g>
    );
  }

  if (mode === "command") {
    return (
      <g className={`cm-command-zone${selected ? " is-selected" : ""}`} data-group={group.key}>
        <rect x={x} y={y} width={w} height={h} className={`cm-card${selected ? " is-selected" : ""}`} />
        <g
          className={classes}
          role="button"
          tabIndex={0}
          aria-label={`Focus ${group.label}, ${group.nodes.length} devices`}
          onClick={() => onFocus(placed)}
          onKeyDown={handleKeyDown}
        >
          <rect x={x} y={y} width={w} height={68} className="cm-header-hit" />
          <text x={x + 18} y={y + 14} className="cm-tag">
            {group.tag} / {String(group.nodes.length).padStart(2, "0")} DEV
          </text>
          <text x={x + 18} y={y + 32} className="cm-label">
            {truncate(group.label, 32)}
          </text>
          <text x={x + 18} y={y + 44} className="cm-sub">
            {truncate(group.sublabel, 44)}
          </text>
          {counts && <HeaderCounts counts={counts} x={x + 18} y={y + 58} compact />}
        </g>
        <path d={`M${x + 18} ${y + 68}H${x + w - 18}`} className="cm-rule" />
      </g>
    );
  }

  return (
    <g className={`cm-zone-group${selected ? " is-selected" : ""}`} data-group={group.key}>
      <rect x={x} y={y} width={w} height={h} className={`cm-zone${selected ? " is-selected" : ""}`} />
      <g
        className={classes}
        role="button"
        tabIndex={0}
        aria-label={`Focus ${group.label}, ${group.nodes.length} devices`}
        onClick={() => onFocus(placed)}
        onKeyDown={handleKeyDown}
      >
        <rect x={x} y={y} width={w} height={54} className="cm-header-hit" />
        <text x={x + 13} y={y + 14} className="cm-tag">
          {group.tag} / {String(group.nodes.length).padStart(2, "0")} DEV
        </text>
        <text x={x + 13} y={y + 32} className="cm-label">
          {truncate(group.label, 34)}
        </text>
        <text x={x + 13} y={y + 44} className="cm-sub">
          {truncate(group.sublabel, 48)}
        </text>
      </g>
      <path d={`M${x + 12} ${y + 49}H${x + w - 12}`} className="cm-rule" />
    </g>
  );
});

function HeaderCounts({
  counts,
  x,
  y,
  compact = false,
}: {
  counts: Record<DeviceStatus, number>;
  x: number;
  y: number;
  compact?: boolean;
}) {
  return (
    <g transform={`translate(${x} ${y})`} className={compact ? "cm-header-counts is-compact" : "cm-header-counts"}>
      {STATUS_ORDER.map((status, index) => {
        const offset = compact ? index * 34 : index * 46;
        return (
          <g key={status} transform={compact ? `translate(${offset} 0)` : `translate(${-offset} 0)`}>
            <MiniStatusMark status={status} x={0} y={0} />
            <text x={compact ? 6 : 6} y={3.5} className="cm-header-count">
              {counts[status]}
            </text>
          </g>
        );
      })}
    </g>
  );
}

function MiniStatusMark({ status, x, y }: { status: DeviceStatus; x: number; y: number }) {
  if (status === "warning") {
    return (
      <path
        d={`M${x} ${y - 2.6}L${x + 2.6} ${y}L${x} ${y + 2.6}L${x - 2.6} ${y}Z`}
        className="cm-mini-mark cm-mini-mark--warning"
      />
    );
  }
  if (status === "critical") {
    return <circle cx={x} cy={y} r="2.4" className="cm-mini-mark cm-mini-mark--critical" />;
  }
  if (status === "online") {
    return <circle cx={x} cy={y} r="2.2" className="cm-mini-mark cm-mini-mark--online" />;
  }
  return <circle cx={x} cy={y} r="2.2" className="cm-mini-mark cm-mini-mark--offline" />;
}

const GroupMarker = memo(function GroupMarker({ placed, mode }: { placed: PlacedGroup; mode: MapMode }) {
  const { marker, group } = placed;
  const centerX = marker.x + marker.w / 2;
  const isPort = mode === "campus";
  const label =
    isPort
      ? { x: marker.x + marker.w + 5, y: marker.y + 10, anchor: "start" as const, text: "ROOM GROUP" }
      : mode === "orbit"
        ? { x: centerX, y: marker.y - 7, anchor: "middle" as const, text: "GROUP" }
        : mode === "signal"
          ? { x: marker.x + marker.w + 6, y: marker.y + 13, anchor: "start" as const, text: "GROUP" }
          : { x: marker.x - 6, y: marker.y + 13, anchor: "end" as const, text: "GROUP" };
  return (
    <g className={`cm-marker${isPort ? " cm-marker--port" : ""}`}>
      <rect
        x={marker.x}
        y={marker.y}
        width={marker.w}
        height={marker.h}
        rx={isPort ? 1 : 2}
        className="cm-hub"
      />
      {isPort ? (
        <>
          <rect x={marker.x + 3} y={marker.y + 4} width={2} height={6} rx="0.5" className="cm-hub-port" />
          <rect x={marker.x + 6.5} y={marker.y + 4} width={2} height={6} rx="0.5" className="cm-hub-port" />
        </>
      ) : (
        <>
          <rect x={marker.x + 5} y={marker.y + 6} width={4} height={6} rx="0.7" className="cm-hub-port" />
          <rect x={marker.x + 11} y={marker.y + 6} width={4} height={6} rx="0.7" className="cm-hub-port" />
          <rect x={marker.x + 17} y={marker.y + 6} width={4} height={6} rx="0.7" className="cm-hub-port" />
        </>
      )}
      <text x={label.x} y={label.y} textAnchor={label.anchor} className="cm-hub-label">
        {label.text}
      </text>
      <title>
        {isPort
          ? `Saved room group anchor for ${group.label}`
          : `Saved group anchor for ${group.label}`}
      </title>
    </g>
  );
});

const DeviceNode = memo(function DeviceNode({
  placed,
  laptopId,
  selected,
  compact = false,
  onSelect,
}: {
  placed: PlacedNode;
  laptopId: string;
  selected: boolean;
  compact?: boolean;
  onSelect: (node: ConstellationNode) => void;
}) {
  const { node } = placed;
  const status = statusOf(node);
  const hostname = truncate(displayName(node), placed.maxChars);
  const secondary = truncate(secondaryLabel(node), placed.maxChars);
  const ariaLabel = `${displayName(node)}. ${statusLabel(status)}. ${node.department}, ${node.location}. ${
    node.node_kind === "discovered_candidate" ? "Unmatched discovery candidate" : "Registered asset"
  }. Open device details.`;

  return (
    <g
      className={`cm-node${selected ? " is-selected" : ""}${
        node.node_kind === "discovered_candidate" ? " is-candidate" : ""
      }${compact ? " cm-node--compact" : ""}`}
      transform={`translate(${placed.x.toFixed(2)} ${placed.y.toFixed(2)})`}
      role="button"
      tabIndex={0}
      aria-label={ariaLabel}
      onClick={(event) => {
        event.stopPropagation();
        onSelect(node);
      }}
      onKeyDown={(event) => {
        if (event.key === "Enter" || event.key === " ") {
          event.preventDefault();
          event.stopPropagation();
          onSelect(node);
        }
      }}
    >
      <title>{`${displayName(node)} · ${statusLabel(status)} · ${node.department} / ${node.location}`}</title>
      <rect x="-7" y="-7" width={ICON_W + 14} height={ICON_H + 37} className="cm-node-hover" />
      <rect x="-7" y="-7" width={ICON_W + 14} height={ICON_H + 37} className="cm-node-focus" />
      {selected && (
        <rect x="-6" y="-6" width={ICON_W + 12} height={ICON_H + 35} className="cm-node-selected" />
      )}
      <use href={`#${laptopId}`} width={ICON_W} height={ICON_H} className="cm-laptop" />
      <StatusMark status={status} x={ICON_W - 2} y={ICON_H - 2} />
      <text x={ICON_W / 2} y={ICON_H + 13} textAnchor="middle" className="cm-host">
        {hostname}
      </text>
      <text x={ICON_W / 2} y={ICON_H + 22} textAnchor="middle" className="cm-code">
        {secondary}
      </text>
    </g>
  );
});

function StatusMark({ status, x, y }: { status: DeviceStatus; x: number; y: number }) {
  return (
    <g className={`cm-status cm-status--${status}`} transform={`translate(${x} ${y})`}>
      <circle r="4.8" className="cm-mark-halo" />
      {status === "online" && <circle r="2.4" className="cm-mark" />}
      {status === "offline" && <circle r="2.3" className="cm-mark cm-mark--hollow" />}
      {status === "warning" && (
        <path d="M0 -3.2L3.2 0L0 3.2L-3.2 0Z" className="cm-mark" />
      )}
      {status === "critical" && (
        <>
          <circle r="2.6" className="cm-mark" />
          <circle r="4.2" className="cm-mark cm-mark--ring" />
        </>
      )}
    </g>
  );
}
