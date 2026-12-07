import type { ConstellationGroup, ConstellationNode } from "@/lib/types";

export type MapMode =
  | "hybrid"
  | "blueprint"
  | "signal"
  | "orbit"
  | "campus"
  | "topology"
  | "command";

export type GroupBy = "segment" | "department" | "location";
export type DeviceStatus = "online" | "offline" | "warning" | "critical";
export type MapTheme = "dark" | "paper";

export const ICON_W = 46;
export const ICON_H = 32;
const CELL_W = 112;
const ROW_H = 74;

export type MapNode = ConstellationNode & {
  department: string;
  location: string;
};

export type MapGroup = {
  key: string;
  tag: string;
  label: string;
  sublabel: string;
  nodes: MapNode[];
};

export type Rect = { x: number; y: number; w: number; h: number };

export type PlacedNode = {
  node: MapNode;
  groupIndex: number;
  groupKey: string;
  x: number;
  y: number;
  cx: number;
  cy: number;
  maxChars: number;
};

export type PlacedGroup = {
  group: MapGroup;
  index: number;
  x: number;
  y: number;
  w: number;
  h: number;
  header: Rect;
  focus: Rect;
  marker: Rect;
  columns: number;
  rows: number;
  gridTop: number;
  cellW: number;
  rings?: number[];
  center?: { x: number; y: number };
};

export type PlacedEdge = {
  id: string;
  groupKey: string;
  nodeId: string;
  d: string;
};

export type MapLayout = {
  mode: MapMode;
  groupBy: GroupBy;
  theme: MapTheme;
  width: number;
  height: number;
  groups: PlacedGroup[];
  nodes: PlacedNode[];
  edges: PlacedEdge[];
};

export const STATUS_META: Record<DeviceStatus, { label: string }> = {
  online: { label: "Online" },
  offline: { label: "Offline / unmonitored" },
  warning: { label: "Needs attention" },
  critical: { label: "Critical" },
};

const TAGS: Record<GroupBy, string> = {
  segment: "GROUP",
  department: "DEPARTMENT",
  location: "LOCATION",
};

export function statusOf(node: ConstellationNode): DeviceStatus {
  if (node.discovery_state === "missing" || node.condition === "damaged") return "critical";
  if (
    node.discovery_state === "stale" ||
    node.discovery_state === "new" ||
    node.lifecycle === "in_repair" ||
    node.condition === "poor" ||
    node.condition === "fair"
  ) {
    return "warning";
  }
  if (node.discovery_state === "online") return "online";
  return "offline";
}

export function statusLabel(status: DeviceStatus) {
  return STATUS_META[status].label;
}

export function displayName(node: ConstellationNode) {
  const hostname = node.hostname?.trim();
  return hostname || node.asset_code || node.name;
}

export function secondaryLabel(node: ConstellationNode) {
  if (node.node_kind === "discovered_candidate") return "UNMATCHED";
  const name = displayName(node);
  if (node.asset_code && node.asset_code !== name) return node.asset_code;
  return "REGISTERED";
}

export function truncate(value: string, maxChars: number) {
  if (value.length <= maxChars) return value;
  return value.slice(0, Math.max(3, maxChars - 1)) + "…";
}

export function buildMapGroups(groups: ConstellationGroup[], groupBy: GroupBy): MapGroup[] {
  const records = new Map<
    string,
    {
      key: string;
      label: string;
      sortKey: string;
      departments: Set<string>;
      locations: Set<string>;
      nodes: MapNode[];
    }
  >();

  for (const group of groups) {
    for (const node of group.nodes) {
      const key =
        groupBy === "segment"
          ? `${group.department}::${group.location}`
          : groupBy === "department"
            ? group.department
            : group.location;
      const existing = records.get(key);
      const record =
        existing ??
        {
          key,
          label:
            groupBy === "segment"
              ? group.location
              : groupBy === "department"
                ? group.department
                : group.location,
          sortKey:
            groupBy === "segment"
              ? `${group.department}::${group.location}`
              : groupBy === "department"
                ? group.department
                : group.location,
          departments: new Set<string>(),
          locations: new Set<string>(),
          nodes: [],
        };
      record.departments.add(group.department);
      record.locations.add(group.location);
      record.nodes.push({ ...node, department: group.department, location: group.location });
      records.set(key, record);
    }
  }

  return Array.from(records.values())
    .sort((left, right) => left.sortKey.localeCompare(right.sortKey))
    .map((record, index) => {
      const departments = Array.from(record.departments).sort((a, b) => a.localeCompare(b));
      const locations = Array.from(record.locations).sort((a, b) => a.localeCompare(b));
      const sublabel =
        groupBy === "segment"
          ? departments.join(" · ")
          : groupBy === "department"
            ? `${locations.length} ${locations.length === 1 ? "location" : "locations"}`
            : departments.join(" · ");
      return {
        key: record.key,
        tag: `${TAGS[groupBy]} ${String(index + 1).padStart(2, "0")}`,
        label: record.label,
        sublabel,
        nodes: record.nodes.sort((left, right) => displayName(left).localeCompare(displayName(right))),
      };
    });
}

export function layoutConstellation(
  groups: ConstellationGroup[],
  mode: MapMode,
  requestedGroupBy: GroupBy,
): MapLayout {
  const groupBy = mode === "campus" ? "location" : requestedGroupBy;
  const mapGroups = buildMapGroups(groups, groupBy);
  const theme: MapTheme =
    mode === "blueprint" || mode === "hybrid" || mode === "campus" ? "paper" : "dark";

  let layout: Omit<MapLayout, "mode" | "groupBy" | "theme">;
  switch (mode) {
    case "signal":
      layout = railLayout(mapGroups);
      break;
    case "orbit":
      layout = orbitLayout(mapGroups);
      break;
    case "campus":
      layout = campusLayout(mapGroups);
      break;
    case "topology":
      layout = topologyLayout(mapGroups);
      break;
    case "command":
      layout = commandLayout(mapGroups);
      break;
    case "blueprint":
    case "hybrid":
    default:
      layout = zoneLayout(mapGroups);
      break;
  }

  return { ...layout, mode, groupBy, theme };
}

function maxCharsFor(cellWidth: number) {
  if (cellWidth < 88) return 13;
  if (cellWidth < 102) return 15;
  return 20;
}

function placeNode(
  node: MapNode,
  groupIndex: number,
  groupKey: string,
  cx: number,
  iconTop: number,
  maxChars: number,
): PlacedNode {
  return {
    node,
    groupIndex,
    groupKey,
    x: cx - ICON_W / 2,
    y: iconTop,
    cx,
    cy: iconTop + ICON_H / 2,
    maxChars,
  };
}

function format(value: number) {
  return Number(value.toFixed(2));
}

function orthEdge(
  id: string,
  groupKey: string,
  node: PlacedNode,
  marker: Rect,
): PlacedEdge {
  const startX = marker.x + marker.w / 2;
  const startY = marker.y + marker.h;
  const busY = Math.max(startY + 4, node.y - 10);
  return {
    id,
    groupKey,
    nodeId: node.node.id,
    d: `M${format(startX)} ${format(startY)}V${format(busY)}H${format(node.cx)}V${format(node.y)}`,
  };
}

function boundaryPoint(
  fromX: number,
  fromY: number,
  halfW: number,
  halfH: number,
  towardX: number,
  towardY: number,
) {
  const dx = towardX - fromX;
  const dy = towardY - fromY;
  const tx = Math.abs(dx) < 0.0001 ? Number.POSITIVE_INFINITY : halfW / Math.abs(dx);
  const ty = Math.abs(dy) < 0.0001 ? Number.POSITIVE_INFINITY : halfH / Math.abs(dy);
  const t = Math.min(tx, ty);
  return { x: fromX + dx * t, y: fromY + dy * t };
}

function straightEdge(
  id: string,
  groupKey: string,
  node: PlacedNode,
  marker: Rect,
): PlacedEdge {
  const markerX = marker.x + marker.w / 2;
  const markerY = marker.y + marker.h / 2;
  const start = boundaryPoint(markerX, markerY, marker.w / 2, marker.h / 2, node.cx, node.cy);
  const end = boundaryPoint(node.cx, node.cy, ICON_W / 2, ICON_H / 2, markerX, markerY);
  return {
    id,
    groupKey,
    nodeId: node.node.id,
    d: `M${format(start.x)} ${format(start.y)}L${format(end.x)} ${format(end.y)}`,
  };
}

function emptyLayout(): Omit<MapLayout, "mode" | "groupBy" | "theme"> {
  return { width: 820, height: 460, groups: [], nodes: [], edges: [] };
}

function railLayout(groups: MapGroup[]): Omit<MapLayout, "mode" | "groupBy" | "theme"> {
  if (groups.length === 0) return emptyLayout();
  const pad = 24;
  const gap = 16;
  const headerH = 54;
  const gridInset = 114;
  const gridLeft = 190;
  const maxNodes = Math.max(...groups.map((group) => group.nodes.length));
  const maxColumns = Math.min(7, Math.max(3, Math.ceil(Math.sqrt(maxNodes * 1.4))));
  const width = Math.max(860, gridLeft + maxColumns * CELL_W + 44);
  const specs = groups.map((group) => {
    const columns = Math.min(maxColumns, Math.max(2, Math.ceil(Math.sqrt(group.nodes.length * 1.4))));
    const rows = Math.max(1, Math.ceil(group.nodes.length / columns));
    return { group, columns, rows, height: gridInset + rows * ROW_H + 8 };
  });
  const totalHeight = specs.reduce((sum, spec) => sum + spec.height + gap, 0) - gap;
  const columnCount = Math.min(3, Math.max(1, Math.round(Math.sqrt(totalHeight / 430))));
  const cursors = Array.from({ length: columnCount }, () => pad);
  const placedGroups: PlacedGroup[] = [];
  const nodes: PlacedNode[] = [];
  const edges: PlacedEdge[] = [];

  specs.forEach((spec, index) => {
    let column = 0;
    for (let candidate = 1; candidate < columnCount; candidate += 1) {
      if (cursors[candidate] < cursors[column]) column = candidate;
    }
    const x = pad + column * (width + gap);
    const y = cursors[column];
    const marker = { x: x + 32, y: y + 66, w: 26, h: 18 };
    const gridTop = y + gridInset;
    const placed: PlacedGroup = {
      group: spec.group,
      index,
      x,
      y,
      w: width,
      h: spec.height,
      header: { x, y, w: width, h: headerH },
      focus: { x, y, w: width, h: spec.height },
      marker,
      columns: spec.columns,
      rows: spec.rows,
      gridTop,
      cellW: CELL_W,
    };
    placedGroups.push(placed);

    spec.group.nodes.forEach((node, nodeIndex) => {
      const nodeColumn = nodeIndex % spec.columns;
      const row = Math.floor(nodeIndex / spec.columns);
      const offset = ((maxColumns - spec.columns) * CELL_W) / 2;
      const cx = x + gridLeft + offset + nodeColumn * CELL_W + CELL_W / 2;
      const iconTop = gridTop + row * ROW_H;
      const placedNode = placeNode(node, index, spec.group.key, cx, iconTop, maxCharsFor(CELL_W));
      nodes.push(placedNode);
      edges.push(orthEdge(`${spec.group.key}:${node.id}`, spec.group.key, placedNode, marker));
    });

    cursors[column] += spec.height + gap;
  });

  return {
    width: pad * 2 + columnCount * width + (columnCount - 1) * gap,
    height: Math.max(...cursors) - gap + pad,
    groups: placedGroups,
    nodes,
    edges,
  };
}

function zoneLayout(groups: MapGroup[]): Omit<MapLayout, "mode" | "groupBy" | "theme"> {
  if (groups.length === 0) return emptyLayout();
  const pad = 24;
  const gap = 20;
  const zoneW = 360;
  const columns = Math.min(3, groups.length);
  const width = pad * 2 + columns * zoneW + (columns - 1) * gap;
  const specs = groups.map((group) => {
    const deviceColumns = Math.min(4, Math.max(3, Math.ceil(Math.sqrt(group.nodes.length))));
    const rows = Math.max(1, Math.ceil(group.nodes.length / deviceColumns));
    return {
      group,
      deviceColumns,
      rows,
      height: 72 + rows * ROW_H + 8,
      cellW: (zoneW - 36) / deviceColumns,
    };
  });
  const placedGroups: PlacedGroup[] = [];
  const nodes: PlacedNode[] = [];
  const edges: PlacedEdge[] = [];
  const cursors = Array.from({ length: columns }, () => pad);

  specs.forEach((spec, index) => {
    let column = 0;
    for (let candidate = 1; candidate < columns; candidate += 1) {
      if (cursors[candidate] < cursors[column]) column = candidate;
    }
    const x = pad + column * (zoneW + gap);
    const y = cursors[column];
    const marker = { x: x + zoneW - 26, y: y + 14, w: 24, h: 17 };
    const gridTop = y + 72;
    const placed: PlacedGroup = {
      group: spec.group,
      index,
      x,
      y,
      w: zoneW,
      h: spec.height,
      header: { x, y, w: zoneW, h: 54 },
      focus: { x, y, w: zoneW, h: spec.height },
      marker,
      columns: spec.deviceColumns,
      rows: spec.rows,
      gridTop,
      cellW: spec.cellW,
    };
    placedGroups.push(placed);

    spec.group.nodes.forEach((node, nodeIndex) => {
      const deviceColumn = nodeIndex % spec.deviceColumns;
      const deviceRow = Math.floor(nodeIndex / spec.deviceColumns);
      const cx = x + 18 + spec.cellW / 2 + deviceColumn * spec.cellW;
      const iconTop = gridTop + deviceRow * ROW_H;
      const placedNode = placeNode(
        node,
        index,
        spec.group.key,
        cx,
        iconTop,
        maxCharsFor(spec.cellW),
      );
      nodes.push(placedNode);
      edges.push(orthEdge(`${spec.group.key}:${node.id}`, spec.group.key, placedNode, marker));
    });

    cursors[column] += spec.height + gap;
  });

  return {
    width,
    height: Math.max(...cursors) - gap + pad,
    groups: placedGroups,
    nodes,
    edges,
  };
}

function campusLayout(groups: MapGroup[]): Omit<MapLayout, "mode" | "groupBy" | "theme"> {
  if (groups.length === 0) return emptyLayout();
  const pad = 24;
  const gap = 22;
  const roomW = 400;
  const columnCount = Math.min(3, groups.length);
  const width = pad * 2 + columnCount * roomW + (columnCount - 1) * gap;
  const specs = groups.map((group) => {
    const deviceColumns = 3;
    const rows = Math.max(1, Math.ceil(group.nodes.length / deviceColumns));
    return {
      group,
      deviceColumns,
      rows,
      height: 92 + rows * ROW_H + 10,
      cellW: (roomW - 34) / deviceColumns,
    };
  });
  const placedGroups: PlacedGroup[] = [];
  const nodes: PlacedNode[] = [];
  const edges: PlacedEdge[] = [];
  const cursors = Array.from({ length: columnCount }, () => pad);

  specs.forEach((spec, index) => {
    let column = 0;
    for (let candidate = 1; candidate < columnCount; candidate += 1) {
      if (cursors[candidate] < cursors[column]) column = candidate;
    }
    const x = pad + column * (roomW + gap);
    const y = cursors[column];
    const marker = { x: x + 20, y: y + 60, w: 11, h: 15 };
    const gridTop = y + 92;
    const placed: PlacedGroup = {
      group: spec.group,
      index,
      x,
      y,
      w: roomW,
      h: spec.height,
      header: { x, y, w: roomW, h: 56 },
      focus: { x, y, w: roomW, h: spec.height },
      marker,
      columns: spec.deviceColumns,
      rows: spec.rows,
      gridTop,
      cellW: spec.cellW,
    };
    placedGroups.push(placed);

    spec.group.nodes.forEach((node, nodeIndex) => {
      const deviceColumn = nodeIndex % spec.deviceColumns;
      const deviceRow = Math.floor(nodeIndex / spec.deviceColumns);
      const cx = x + 17 + spec.cellW / 2 + deviceColumn * spec.cellW;
      const iconTop = gridTop + deviceRow * ROW_H;
      const placedNode = placeNode(
        node,
        index,
        spec.group.key,
        cx,
        iconTop,
        maxCharsFor(spec.cellW),
      );
      nodes.push(placedNode);
      edges.push(orthEdge(`${spec.group.key}:${node.id}`, spec.group.key, placedNode, marker));
    });

    cursors[column] += spec.height + gap;
  });

  return {
    width,
    height: Math.max(...cursors) - gap + pad,
    groups: placedGroups,
    nodes,
    edges,
  };
}

function ringConfig(count: number) {
  const rings: { count: number; radius: number }[] = [];
  let remaining = count;
  let capacity = 6;
  let radius = 78;
  while (remaining > 0) {
    const take = Math.min(remaining, capacity);
    rings.push({ count: take, radius });
    remaining -= take;
    capacity += 4;
    radius += 54;
  }
  return rings;
}

function orbitLayout(groups: MapGroup[]): Omit<MapLayout, "mode" | "groupBy" | "theme"> {
  if (groups.length === 0) return emptyLayout();
  const pad = 24;
  const gap = 18;
  const columns = Math.min(3, groups.length);
  const specs = groups.map((group) => {
    const rings = ringConfig(group.nodes.length);
    const outer = rings.length > 0 ? rings[rings.length - 1].radius : 64;
    return {
      group,
      rings,
      outer,
      width: Math.max(320, outer * 2 + 92),
      height: Math.max(320, outer * 2 + 146),
    };
  });
  const cellW = Math.max(...specs.map((spec) => spec.width));
  const cellH = Math.max(...specs.map((spec) => spec.height));
  const width = pad * 2 + columns * cellW + (columns - 1) * gap;
  const placedGroups: PlacedGroup[] = [];
  const nodes: PlacedNode[] = [];
  const edges: PlacedEdge[] = [];

  specs.forEach((spec, index) => {
    const column = index % columns;
    const row = Math.floor(index / columns);
    const x = pad + column * (cellW + gap);
    const y = pad + row * (cellH + gap);
    const center = { x: x + cellW / 2, y: y + 58 + (cellH - 58) / 2 };
    const marker = { x: center.x - 14, y: center.y - 11, w: 28, h: 22 };
    const placed: PlacedGroup = {
      group: spec.group,
      index,
      x,
      y,
      w: cellW,
      h: cellH,
      header: { x, y, w: cellW, h: 58 },
      focus: { x, y, w: cellW, h: cellH },
      marker,
      columns: 0,
      rows: 0,
      gridTop: y,
      cellW,
      rings: spec.rings.map((ring) => ring.radius),
      center,
    };
    placedGroups.push(placed);

    spec.group.nodes.forEach((node, nodeIndex) => {
      let placedOnRing = false;
      let running = 0;
      for (let ringIndex = 0; ringIndex < spec.rings.length; ringIndex += 1) {
        const ring = spec.rings[ringIndex];
        if (nodeIndex < running + ring.count) {
          const localIndex = nodeIndex - running;
          const angle =
            -Math.PI / 2 +
            (localIndex / ring.count) * Math.PI * 2 +
            (ringIndex % 2 ? Math.PI / Math.max(ring.count, 1) : 0);
          const cx = center.x + Math.cos(angle) * ring.radius;
          const cy = center.y + Math.sin(angle) * ring.radius;
          const placedNode = placeNode(
            node,
            index,
            spec.group.key,
            cx,
            cy - ICON_H / 2,
            14,
          );
          nodes.push(placedNode);
          edges.push(straightEdge(`${spec.group.key}:${node.id}`, spec.group.key, placedNode, marker));
          placedOnRing = true;
          break;
        }
        running += ring.count;
      }
      if (!placedOnRing) {
        const placedNode = placeNode(
          node,
          index,
          spec.group.key,
          center.x + spec.outer,
          center.y - ICON_H / 2,
          14,
        );
        nodes.push(placedNode);
        edges.push(straightEdge(`${spec.group.key}:${node.id}`, spec.group.key, placedNode, marker));
      }
    });
  });

  const rows = Math.ceil(specs.length / columns);
  return {
    width,
    height: pad * 2 + rows * cellH + (rows - 1) * gap,
    groups: placedGroups,
    nodes,
    edges,
  };
}

function topologyLayout(groups: MapGroup[]): Omit<MapLayout, "mode" | "groupBy" | "theme"> {
  if (groups.length === 0) return emptyLayout();
  const pad = 24;
  const gap = 18;
  const sectionW = 500;
  const columns = Math.min(3, groups.length);
  const width = pad * 2 + columns * sectionW + (columns - 1) * gap;
  const deviceColumns = 4;
  const centers = [82, 204, 296, 418];
  const specs = groups.map((group) => {
    const rows = Math.max(1, Math.ceil(group.nodes.length / deviceColumns));
    return {
      group,
      rows,
      height: 112 + rows * ROW_H + 10,
    };
  });
  const rowHeights: number[] = [];
  const rowOffsets: number[] = [];
  let offset = pad;
  for (let start = 0; start < specs.length; start += columns) {
    const rowHeight = Math.max(
      ...specs.slice(start, start + columns).map((spec) => spec.height),
    );
    rowHeights.push(rowHeight);
    rowOffsets.push(offset);
    offset += rowHeight + gap;
  }
  const placedGroups: PlacedGroup[] = [];
  const nodes: PlacedNode[] = [];
  const edges: PlacedEdge[] = [];

  specs.forEach((spec, index) => {
    const column = index % columns;
    const row = Math.floor(index / columns);
    const x = pad + column * (sectionW + gap);
    const sectionY = rowOffsets[row];
    const trunkX = x + sectionW / 2;
    const marker = { x: trunkX - 12, y: sectionY + 64, w: 24, h: 18 };
    const gridTop = sectionY + 112;
    const placed: PlacedGroup = {
      group: spec.group,
      index,
      x,
      y: sectionY,
      w: sectionW,
      h: spec.height,
      header: { x, y: sectionY, w: sectionW, h: 58 },
      focus: { x, y: sectionY, w: sectionW, h: spec.height },
      marker,
      columns: deviceColumns,
      rows: spec.rows,
      gridTop,
      cellW: 112,
    };
    placedGroups.push(placed);

    spec.group.nodes.forEach((node, nodeIndex) => {
      const deviceColumn = nodeIndex % deviceColumns;
      const deviceRow = Math.floor(nodeIndex / deviceColumns);
      const cx = x + centers[deviceColumn];
      const iconTop = gridTop + deviceRow * ROW_H;
      const placedNode = placeNode(node, index, spec.group.key, cx, iconTop, 16);
      nodes.push(placedNode);
      edges.push(orthEdge(`${spec.group.key}:${node.id}`, spec.group.key, placedNode, marker));
    });
  });

  const totalRows = Math.ceil(specs.length / columns);
  return {
    width,
    height: rowOffsets[totalRows - 1] + rowHeights[totalRows - 1] + pad,
    groups: placedGroups,
    nodes,
    edges,
  };
}

function commandLayout(groups: MapGroup[]): Omit<MapLayout, "mode" | "groupBy" | "theme"> {
  if (groups.length === 0) return emptyLayout();
  const pad = 24;
  const gap = 18;
  const cardW = 360;
  const columns = Math.min(3, groups.length);
  const width = pad * 2 + columns * cardW + (columns - 1) * gap;
  const specs = groups.map((group) => {
    const deviceColumns = 3;
    const rows = Math.max(1, Math.ceil(group.nodes.length / deviceColumns));
    return {
      group,
      deviceColumns,
      rows,
      height: 86 + rows * ROW_H + 10,
      cellW: (cardW - 36) / deviceColumns,
    };
  });
  const placedGroups: PlacedGroup[] = [];
  const nodes: PlacedNode[] = [];
  const edges: PlacedEdge[] = [];
  const cursors = Array.from({ length: columns }, () => pad);

  specs.forEach((spec, index) => {
    let column = 0;
    for (let candidate = 1; candidate < columns; candidate += 1) {
      if (cursors[candidate] < cursors[column]) column = candidate;
    }
    const x = pad + column * (cardW + gap);
    const y = cursors[column];
    const marker = { x: x + cardW - 26, y: y + 16, w: 24, h: 17 };
    const gridTop = y + 86;
    const placed: PlacedGroup = {
      group: spec.group,
      index,
      x,
      y,
      w: cardW,
      h: spec.height,
      header: { x, y, w: cardW, h: 68 },
      focus: { x, y, w: cardW, h: spec.height },
      marker,
      columns: spec.deviceColumns,
      rows: spec.rows,
      gridTop,
      cellW: spec.cellW,
    };
    placedGroups.push(placed);

    spec.group.nodes.forEach((node, nodeIndex) => {
      const deviceColumn = nodeIndex % spec.deviceColumns;
      const deviceRow = Math.floor(nodeIndex / spec.deviceColumns);
      const cx = x + 18 + spec.cellW / 2 + deviceColumn * spec.cellW;
      const iconTop = gridTop + deviceRow * ROW_H;
      const placedNode = placeNode(
        node,
        index,
        spec.group.key,
        cx,
        iconTop,
        maxCharsFor(spec.cellW),
      );
      nodes.push(placedNode);
      edges.push(orthEdge(`${spec.group.key}:${node.id}`, spec.group.key, placedNode, marker));
    });

    cursors[column] += spec.height + gap;
  });

  return {
    width,
    height: Math.max(...cursors) - gap + pad,
    groups: placedGroups,
    nodes,
    edges,
  };
}
