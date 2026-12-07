"use client";

import { FormEvent, useCallback, useEffect, useMemo, useRef, useState } from "react";
import { AssetDetailPanel } from "./components/asset-detail-panel";
import { ConstellationMap } from "./components/constellation-map";
import { DiscoveryDetailPanel } from "./components/discovery-detail-panel";
import { LoginScreen } from "./components/login-screen";
import { flushOfflineMutations } from "@/lib/offline-mutations";
import type { Asset, AssetCondition, ConstellationGroup, ConstellationNode, ConstellationSnapshot, Staff, AssetHistory, ScanRunSummary } from "@/lib/types";

type ViewMode = "constellation" | "list";

export default function HomePage() {
  const [staff, setStaff] = useState<Staff | null>(null);
  const [authLoading, setAuthLoading] = useState(true);
  const [snapshot, setSnapshot] = useState<ConstellationSnapshot | null>(null);
  const [loading, setLoading] = useState(false);
  const [error, setError] = useState("");
  const [view, setView] = useState<ViewMode>("constellation");
  const [search, setSearch] = useState("");
  const [department, setDepartment] = useState("all");
  const [location, setLocation] = useState("all");
  const [selectedAsset, setSelectedAsset] = useState<Asset | null>(null);
  const [selectedCandidate, setSelectedCandidate] = useState<ConstellationNode | null>(null);
  const [history, setHistory] = useState<AssetHistory[]>([]);
  const [showCreate, setShowCreate] = useState(false);
  const [creating, setCreating] = useState(false);
  const [createError, setCreateError] = useState("");
  const [activeScanRuns, setActiveScanRuns] = useState<ScanRunSummary[]>([]);
  const [unreadNotifications, setUnreadNotifications] = useState(0);
  const hadActiveScan = useRef(false);

  const loadWorkspace = useCallback(async () => {
    setLoading(true);
    setError("");
    try {
      const response = await fetch("/api/constellation", { cache: "no-store" });
      if (response.status === 401) {
        setStaff(null);
        return;
      }
      const result = await response.json();
      if (!response.ok) throw new Error(result.error ?? "Unable to load inventory.");
      setSnapshot(result as ConstellationSnapshot);
    } catch (caught) {
      setError(caught instanceof Error ? caught.message : "Unable to load inventory.");
    } finally {
      setLoading(false);
    }
  }, []);

  useEffect(() => {
    let active = true;
    fetch("/api/session/me", { cache: "no-store" })
      .then(async (response) => response.ok ? (await response.json()) as Staff : null)
      .then((result) => { if (active && result) setStaff(result); })
      .catch(() => undefined)
      .finally(() => { if (active) setAuthLoading(false); });
    return () => { active = false; };
  }, []);

  useEffect(() => {
    if (staff) void loadWorkspace();
  }, [staff, loadWorkspace]);

  useEffect(() => {
    if (!staff) return;
    let active = true;
    const refreshUnread = async () => {
      try {
        const response = await fetch("/api/notifications?limit=100", { cache: "no-store" });
        if (!response.ok) return;
        const notifications = await response.json() as { read_at: string | null }[];
        if (active) setUnreadNotifications(notifications.filter((item) => !item.read_at).length);
      } catch {
        // The inbox remains available even if its badge count cannot refresh.
      }
    };
    void refreshUnread();
    const interval = window.setInterval(() => void refreshUnread(), 30_000);
    return () => { active = false; window.clearInterval(interval); };
  }, [staff]);

  useEffect(() => {
    if (!staff) return;
    let active = true;
    const refreshScanStatus = async () => {
      try {
        const response = await fetch("/api/scans?limit=25", { cache: "no-store" });
        if (!response.ok) return;
        const result = await response.json() as ScanRunSummary[];
        const running = result.filter((run) => run.status === "running");
        const refreshConstellation = running.length > 0 || hadActiveScan.current;
        hadActiveScan.current = running.length > 0;
        if (active) setActiveScanRuns(running);
        if (active && refreshConstellation) {
          const snapshotResponse = await fetch("/api/constellation", { cache: "no-store" });
          if (snapshotResponse.ok) setSnapshot(await snapshotResponse.json() as ConstellationSnapshot);
        }
      } catch {
        // Inventory remains usable if scan telemetry is temporarily unavailable.
      }
    };
    void refreshScanStatus();
    const interval = window.setInterval(() => void refreshScanStatus(), 5000);
    return () => { active = false; window.clearInterval(interval); };
  }, [staff]);


  useEffect(() => {
    if (!staff || !snapshot) return;
    const agentId = new URLSearchParams(window.location.search).get("agentId");
    if (!agentId) return;
    for (const group of snapshot.groups) {
      const candidate = group.nodes.find((node) =>
        node.node_kind === "discovered_candidate" && node.source_agent_id === agentId
      );
      if (candidate) {
        setSelectedAsset(null);
        setHistory([]);
        setSelectedCandidate(candidate);
        window.history.replaceState(null, "", window.location.pathname);
        return;
      }
    }
    setError("This agent no longer has an unmatched discovery candidate.");
    window.history.replaceState(null, "", window.location.pathname);
  }, [staff, snapshot]);

  useEffect(() => {
    if (staff) void flushOfflineMutations().catch(() => undefined);
  }, [staff]);

  const allGroups = snapshot?.groups ?? [];
  const departments = useMemo(
    () => Array.from(new Set(allGroups.map((group) => group.department))).sort((a, b) => a.localeCompare(b)),
    [allGroups],
  );
  const locations = useMemo(
    () => Array.from(new Set(
      allGroups
        .filter((group) => department === "all" || group.department === department)
        .map((group) => group.location),
    )).sort((a, b) => a.localeCompare(b)),
    [allGroups, department],
  );

  const filteredGroups = useMemo<ConstellationGroup[]>(() => {
    const term = search.trim().toLowerCase();
    return allGroups
      .filter((group) => department === "all" || group.department === department)
      .filter((group) => location === "all" || group.location === location)
      .map((group) => ({
        ...group,
        nodes: group.nodes.filter((node) =>
          !term ||
          (node.asset_code ?? "").toLowerCase().includes(term) ||
          node.name.toLowerCase().includes(term) ||
          node.category.toLowerCase().includes(term),
        ),
      }))
      .filter((group) => group.nodes.length > 0);
  }, [allGroups, department, location, search]);

  const visibleNodes = filteredGroups.flatMap((group) =>
    group.nodes.map((node) => ({ ...node, department: group.department, location: group.location })),
  );
  const damagedCount = allGroups.reduce(
    (count, group) => count + group.nodes.filter((node) => node.condition === "damaged").length,
    0,
  );
  const repairCount = allGroups.reduce(
    (count, group) => count + group.nodes.filter((node) => node.lifecycle === "in_repair").length,
    0,
  );

  const fetchHistory = useCallback(async (assetId: string): Promise<AssetHistory[]> => {
    const response = await fetch("/api/inventory/assets/" + assetId + "/history", { cache: "no-store" });
    if (!response.ok) return [];
    return response.json();
  }, []);

  const openAsset = useCallback(async (assetId: string) => {
    setSelectedCandidate(null);
    try {
      const responses = await Promise.all([
        fetch("/api/inventory/assets/" + assetId, { cache: "no-store" }),
        fetchHistory(assetId),
      ]);
      if (!responses[0].ok) throw new Error("Unable to open this asset record.");
      setSelectedAsset((await responses[0].json()) as Asset);
      setHistory(responses[1]);
    } catch (caught) {
      setError(caught instanceof Error ? caught.message : "Unable to open asset.");
    }
  }, [fetchHistory]);

  useEffect(() => {
    if (!staff) return;
    const match = window.location.hash.match(/^#qr=([A-Za-z0-9_-]{32,128})$/);
    if (!match) return;

    const token = match[1];
    window.history.replaceState(null, "", window.location.pathname + window.location.search);
    fetch("/api/qr/resolve", {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify({ token }),
    })
      .then(async (response) => {
        const result = await response.json();
        if (!response.ok) throw new Error(result.error ?? "This QR label is invalid or revoked.");
        return result as Asset;
      })
      .then((asset) => void openAsset(asset.id))
      .catch((caught) => setError(caught instanceof Error ? caught.message : "Unable to resolve QR label."));
  }, [staff, openAsset]);

  useEffect(() => {
    if (!staff) return;
    const assetId = new URLSearchParams(window.location.search).get("assetId");
    if (assetId) {
      void openAsset(assetId);
      window.history.replaceState(null, "", "/");
    }
  }, [staff, openAsset]);

  function openNode(node: ConstellationNode) {
    if (node.node_kind === "registered_asset") {
      void openAsset(node.id);
    } else {
      setSelectedAsset(null);
      setHistory([]);
      setSelectedCandidate(node);
    }
  }

  async function refreshSelected() {
    await loadWorkspace();
    if (selectedAsset) await openAsset(selectedAsset.id);
  }

  async function signOut() {
    await fetch("/api/session/logout", { method: "POST" });
    setStaff(null);
    setSnapshot(null);
    setSelectedAsset(null);
    setHistory([]);
  }

  async function createAsset(event: FormEvent<HTMLFormElement>) {
    event.preventDefault();
    setCreating(true);
    setCreateError("");
    const formElement = event.currentTarget;
    const form = new FormData(formElement);
    const payload = {
      asset_code: String(form.get("asset_code") ?? ""),
      name: String(form.get("name") ?? ""),
      category: String(form.get("category") ?? "Laptop"),
      manufacturer: String(form.get("manufacturer") ?? "") || null,
      model: String(form.get("model") ?? "") || null,
      department: String(form.get("department") ?? ""),
      location: String(form.get("location") ?? ""),
      condition: String(form.get("condition") ?? "good") as AssetCondition,
      reason: String(form.get("reason") ?? ""),
    };

    try {
      const response = await fetch("/api/inventory/assets", {
        method: "POST",
        headers: { "Content-Type": "application/json" },
        body: JSON.stringify(payload),
      });
      const result = await response.json();
      if (!response.ok) throw new Error(result.error ?? "Asset registration failed.");
      setShowCreate(false);
      formElement.reset();
      await loadWorkspace();
      await openAsset(result.id);
    } catch (caught) {
      setCreateError(caught instanceof Error ? caught.message : "Asset registration failed.");
    } finally {
      setCreating(false);
    }
  }

  if (authLoading) {
    return <main className="boot-screen"><span className="brand-mark">SAI<span> / </span>01</span><p>Opening school inventory…</p></main>;
  }
  if (!staff) return <LoginScreen onSignedIn={setStaff} />;

  const canCreate = staff.role === "administrator" || staff.role === "inventory_manager";

  return (
    <div className="app-shell">
      <header className="topbar">
        <div className="brand-lockup">
          <span className="brand-mark">SAI<span> / </span>01</span>
          <span className="brand-divider" />
          <span className="brand-caption">SCHOOL ASSET INTELLIGENCE</span>
        </div>
        <div className="topbar-right">
          <span className="connection-state"><i /> LOCAL WORKSPACE</span>
          <div className="user-chip">
            <span className="avatar">{staff.display_name.slice(0, 1).toUpperCase()}</span>
            <span><strong>{staff.display_name}</strong><small>{staff.role.replaceAll("_", " ")}</small></span>
          </div>
          <button className="text-button" onClick={signOut}>Sign out</button>
        </div>
      </header>

      <div className="workspace-layout">
        <aside className="sidebar">
          <div className="sidebar-section">
            <span className="sidebar-label">WORKSPACE</span>
            <button className="nav-item active"><span className="nav-symbol">◈</span>Device Constellation</button>
            <button className="nav-item" onClick={() => setView("list")}><span className="nav-symbol">▤</span>Asset register</button>
            {staff.role === "administrator" && <a className="nav-item" href="/staff"><span className="nav-symbol">♙</span>Staff access</a>}
            <a className="nav-item" href="/audit"><span className="nav-symbol">▤</span>Audit findings</a>
            <a className="nav-item" href="/notifications"><span className="nav-symbol">♧</span>Notifications{unreadNotifications > 0 && <span className="nav-count">{unreadNotifications > 99 ? "99+" : unreadNotifications}</span>}</a>
            <a className="nav-item" href="/scans"><span className="nav-symbol">⌁</span>Scan activity</a>
            <a className="nav-item" href="/scan"><span className="nav-symbol">▦</span>QR field scanner</a>
            <a className="nav-item" href="/reports"><span className="nav-symbol">▧</span>Reports</a>
            {staff.role === "administrator" && <a className="nav-item" href="/agents"><span className="nav-symbol">⌘</span>Scanner agents</a>}
          </div>
          <div className="sidebar-bottom">
            <span className="sidebar-label">SYSTEM</span>
            <div className="system-indicator"><i /><span>API connection<br /><small>Authenticated session</small></span></div>
            <p>Local-first inventory<br />Workspace v0.1</p>
          </div>
        </aside>

        <main className="main-content">
          <div className="page-heading">
            <div>
              <p className="eyebrow">ASSET OPERATIONS <span>/</span> OVERVIEW</p>
              <h1>Device Constellation</h1>
              <p className="page-description">A location-aware view of registered school devices.</p>
            </div>
            {canCreate && <button className="primary-button add-button" onClick={() => setShowCreate(true)}>＋ Register asset</button>}
          </div>

          {activeScanRuns.length > 0 && (
            <section className="active-scan-banner" aria-live="polite">
              <div><strong>{activeScanRuns.length} scanner run{activeScanRuns.length === 1 ? "" : "s"} active</strong><span>New observations are arriving from the school network.</span></div>
              <div className="active-scan-agents">{activeScanRuns.slice(0, 3).map((run) => <span key={run.id}>{run.agent_name}: {run.accepted_count} accepted</span>)}{activeScanRuns.length > 3 && <span>+{activeScanRuns.length - 3} more</span>}</div>
              <a href="/scans">View scan activity →</a>
            </section>
          )}

          <section className="metric-row" aria-label="Inventory summary">
            <div className="metric"><span>REGISTERED DEVICES</span><strong>{snapshot?.registered_assets ?? "—"}</strong><small>Canonical asset records</small></div>
            <div className="metric"><span>NEW DISCOVERIES</span><strong>{snapshot?.discovered_candidates ?? 0}</strong><small>Unmatched scanner observations</small></div>
            <div className="metric"><span>MISSING DEVICES</span><strong>{snapshot?.missing_devices ?? 0}</strong><small>Not observed in 7 days</small></div>
            <div className="metric"><span>STALE DEVICES</span><strong>{snapshot?.stale_devices ?? 0}</strong><small>Not observed in 24 hours</small></div>
            <div className="metric"><span>CONDITION ALERTS</span><strong className={damagedCount ? "metric-alert" : ""}>{damagedCount}</strong><small>Human-reported damaged devices</small></div>
            <div className="metric"><span>IN REPAIR</span><strong>{repairCount}</strong><small>Assets in repair lifecycle</small></div>
          </section>

          <nav className="evidence-links" aria-label="Evidence and reporting shortcuts">
            <a href="/audit">
              <span>Audit evidence</span>
              <strong>{snapshot?.discovered_candidates ?? 0} new · {snapshot?.missing_devices ?? 0} missing · {snapshot?.stale_devices ?? 0} stale</strong>
              <small>Inspect source findings and review history</small>
            </a>
            <a href="/notifications">
              <span>Staff notifications</span>
              <strong>{unreadNotifications} unread</strong>
              <small>Open alerts and acknowledge findings</small>
            </a>
            <a href="/scans">
              <span>Network scan evidence</span>
              <strong>{activeScanRuns.length} active runs</strong>
              <small>Inspect scanner activity and observations</small>
            </a>
            <a href="/reports">
              <span>Management reports</span>
              <strong>Trends · exports · archives</strong>
              <small>Open inventory and operational reporting</small>
            </a>
          </nav>

          <section className="control-bar">
            <label className="search-box">
              <span>⌕</span>
              <input value={search} onChange={(event) => setSearch(event.target.value)} placeholder="Search asset code, name or category" />
            </label>
            <select aria-label="Filter by department" value={department} onChange={(event) => { setDepartment(event.target.value); setLocation("all"); }}>
              <option value="all">All departments</option>
              {departments.map((item) => <option key={item} value={item}>{item}</option>)}
            </select>
            <select aria-label="Filter by location" value={location} onChange={(event) => setLocation(event.target.value)}>
              <option value="all">All locations</option>
              {locations.map((item) => <option key={item} value={item}>{item}</option>)}
            </select>
            <div className="view-switch" role="group" aria-label="View mode">
              <button className={view === "constellation" ? "selected" : ""} onClick={() => setView("constellation")}>Map</button>
              <button className={view === "list" ? "selected" : ""} onClick={() => setView("list")}>List</button>
            </div>
          </section>

          {error && <div className="inline-error" role="alert">{error}<button onClick={() => void loadWorkspace()}>Retry</button></div>}

          <div className="content-grid">
            <section className="visual-section">
              <div className="section-heading">
                <div><span className="eyebrow">REGISTERED INVENTORY</span><h2>{view === "constellation" ? "Location map" : "Asset register"}</h2></div>
                <span className="count-label">{visibleNodes.length} shown</span>
              </div>
              {loading && <p className="muted-copy">Refreshing inventory…</p>}
              {!loading && view === "constellation" && (
                <>
                  <div className="map-legend">
                    <span><i className="legend-good" />Good</span>
                    <span><i className="legend-fair" />Fair / poor</span>
                    <span><i className="legend-damaged" />Damaged</span>
                    <span><i className="legend-repair" />In repair</span>
                    <span><i className="legend-retired" />Retired</span>
                    <span><i className="legend-discovered" />New discovery</span>
                    <span><i className="legend-missing" />Missing</span>
                    <span><i className="legend-stale" />Stale</span>
                    <span><i className="legend-online" />Online</span>
                  </div>
                  <ConstellationMap groups={filteredGroups} selectedId={selectedAsset?.id ?? selectedCandidate?.id ?? null} onSelect={openNode} />
                </>
              )}
              {!loading && view === "list" && (
                <div className="table-wrap">
                  <table>
                    <thead><tr><th>Asset</th><th>Department / location</th><th>Condition</th><th>Lifecycle</th><th>Network state</th></tr></thead>
                    <tbody>
                      {visibleNodes.map((node) => (
                        <tr
                          key={node.id}
                          className={selectedAsset?.id === node.id || selectedCandidate?.id === node.id ? "row-selected" : ""}
                          tabIndex={0}
                          onClick={() => openNode(node)}
                          onKeyDown={(event) => {
                            if (event.key === "Enter" || event.key === " ") {
                              event.preventDefault();
                              openNode(node);
                            }
                          }}
                        >
                          <td><strong>{node.asset_code ?? node.name}</strong><small>{node.node_kind === "discovered_candidate" ? "New discovery" : node.name}</small></td>
                          <td>{node.department}<small>{node.location}</small></td>
                          <td>{node.condition ? <span className={"status-pill status-" + node.condition}>{node.condition}</span> : <span className="candidate-pill">Unassessed</span>}</td>
                          <td>{node.lifecycle ? node.lifecycle.replace("_", " ") : "Discovered"}</td>
                          <td><span className={"network-state network-" + (node.discovery_state ?? "unmonitored")}>{(node.discovery_state ?? "unmonitored").replace("_", " ")}</span></td>
                        </tr>
                      ))}
                    </tbody>
                  </table>
                  {visibleNodes.length === 0 && <div className="empty-state">No assets match the current filters.</div>}
                </div>
              )}
              <p className="data-note">Registered assets, unmatched discoveries, and scanner freshness. Linked devices become missing after seven days without a new observation and stale after 24 hours.</p>
            </section>

            {selectedCandidate ? (
              <DiscoveryDetailPanel
                candidate={selectedCandidate}
                department={allGroups.find((group) => group.nodes.some((node) => node.id === selectedCandidate.id))?.department ?? "Unassigned"}
                location={allGroups.find((group) => group.nodes.some((node) => node.id === selectedCandidate.id))?.location ?? "Unassigned"}
                canLink={["administrator", "inventory_manager"].includes(staff.role)}
                onClose={() => setSelectedCandidate(null)}
                onLinked={(assetId) => { setSelectedCandidate(null); void loadWorkspace(); void openAsset(assetId); }}
              />
            ) : (
              <AssetDetailPanel
                asset={selectedAsset}
                history={history}
                staff={staff}
                onClose={() => { setSelectedAsset(null); setHistory([]); }}
                onUpdated={refreshSelected}
              />
            )}
          </div>
        </main>
      </div>

      {showCreate && (
        <div className="modal-backdrop" role="presentation" onMouseDown={(event) => { if (event.target === event.currentTarget) setShowCreate(false); }}>
          <section className="create-modal" role="dialog" aria-modal="true" aria-labelledby="create-title">
            <div className="detail-heading"><div><span className="eyebrow">INVENTORY MANAGEMENT</span><h2 id="create-title">Register an asset</h2></div><button className="icon-button" onClick={() => setShowCreate(false)} aria-label="Close">×</button></div>
            <form className="create-form" onSubmit={createAsset}>
              <div className="form-grid">
                <label>Asset code<input name="asset_code" required maxLength={64} placeholder="e.g. CS-LAB-001" /></label>
                <label>Asset name<input name="name" required maxLength={160} placeholder="Laptop 001" /></label>
                <label>Category<input name="category" required maxLength={80} defaultValue="Laptop" /></label>
                <label>Department<input name="department" required maxLength={120} placeholder="Computer Science" /></label>
                <label>Location<input name="location" required maxLength={120} placeholder="ICT Laboratory" /></label>
                <label>Manufacturer<input name="manufacturer" maxLength={120} /></label>
                <label>Model<input name="model" maxLength={120} /></label>
                <label>Condition<select name="condition" defaultValue="good"><option value="good">Good</option><option value="fair">Fair</option><option value="poor">Poor</option><option value="damaged">Damaged</option></select></label>
              </div>
              <label>Registration reason<textarea name="reason" required maxLength={500} rows={2} placeholder="Why is this asset being added to the register?" /></label>
              {createError && <p className="form-error" role="alert">{createError}</p>}
              <div className="modal-actions"><button type="button" className="secondary-button" onClick={() => setShowCreate(false)}>Cancel</button><button type="submit" className="primary-button" disabled={creating}>{creating ? "Saving…" : "Create asset"}</button></div>
            </form>
          </section>
        </div>
      )}
    </div>
  );
}
