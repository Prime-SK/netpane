import { Fragment, useEffect, useRef, useState } from "react";
import {
  AppWindow,
  ChevronDown,
  ChevronRight,
  Flame,
  Lock,
  Plus,
  Search,
  ShieldAlert,
  ShieldCheck,
} from "lucide-react";
import {
  FirewallAction,
  FirewallAppRow,
  FirewallMode,
  FirewallSnapshot,
} from "../api/netpaneApi";
import { formatBytes, GraphSample } from "../data/previewData";
import { drawSmoothTrafficWave } from "../utils/timelineMath";

interface FirewallViewProps {
  snapshot: FirewallSnapshot;
  liveSamples: GraphSample[];
  onToggleEnabled: (enabled: boolean) => void;
  onModeChange: (mode: FirewallMode) => void;
  onSwitchProfile: (profileId: number) => void;
  onCreateProfile: (name: string, mode: FirewallMode) => void;
  onToggleAppRule: (appId: number, action: FirewallAction) => void;
}

export function FirewallView({
  snapshot,
  liveSamples,
  onToggleEnabled,
  onModeChange,
  onSwitchProfile,
  onCreateProfile,
  onToggleAppRule,
}: FirewallViewProps) {
  const [profileMenuOpen, setProfileMenuOpen] = useState(false);
  const [newProfileName, setNewProfileName] = useState("");
  const [search, setSearch] = useState("");
  const [filterKind, setFilterKind] = useState<"all" | "blocked" | "active">("all");
  const [expandedAppId, setExpandedAppId] = useState<number | null>(null);
  const [showInactive, setShowInactive] = useState(true);
  const stripCanvasRef = useRef<HTMLCanvasElement | null>(null);

  const activeProfile =
    snapshot.profiles.find((p) => p.id === snapshot.active_profile_id) ?? snapshot.profiles[0];

  // Subtle background traffic wave inside the Firewall top banner
  useEffect(() => {
    const canvas = stripCanvasRef.current;
    if (!canvas) return;
    const ctx = canvas.getContext("2d");
    if (!ctx) return;
    const dpr = window.devicePixelRatio || 1;
    const rect = canvas.getBoundingClientRect();
    if (rect.width === 0 || rect.height === 0) return;

    canvas.width = Math.round(rect.width * dpr);
    canvas.height = Math.round(rect.height * dpr);
    ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
    ctx.clearRect(0, 0, rect.width, rect.height);

    if (liveSamples.length < 2) return;
    const minTs = liveSamples[0].ts;
    const maxTs = liveSamples[liveSamples.length - 1].ts;
    const span = Math.max(1, maxTs - minTs);
    const xForTs = (ts: number) => ((ts - minTs) / span) * rect.width;
    const peak = Math.max(
      16_384,
      ...liveSamples.map((s) => Math.max(s.bytesIn, s.bytesOut) * 1.2),
    );

    drawSmoothTrafficWave(
      ctx,
      liveSamples,
      (s) => s.bytesIn,
      xForTs,
      rect.width,
      8,
      rect.height,
      peak,
      "rgba(240, 196, 25, 0.55)",
      "rgba(180, 130, 16, 0.14)",
      "rgba(250, 204, 21, 0.65)",
      1.1,
    );
    drawSmoothTrafficWave(
      ctx,
      liveSamples,
      (s) => s.bytesOut,
      xForTs,
      rect.width,
      8,
      rect.height,
      peak,
      "rgba(225, 38, 92, 0.52)",
      "rgba(185, 35, 72, 0.14)",
      "rgba(244, 63, 94, 0.6)",
      1.1,
    );
  }, [liveSamples]);

  const q = search.trim().toLowerCase();
  const filteredApps = snapshot.apps.filter((app) => {
    if (filterKind === "blocked" && !app.is_blocked) return false;
    if (filterKind === "active" && !app.is_active) return false;
    if (!q) return true;
    return (
      app.display_name.toLowerCase().includes(q) ||
      (app.publisher?.toLowerCase().includes(q) ?? false) ||
      app.recent_hosts.some((h) => h.toLowerCase().includes(q))
    );
  });

  const activeApps = filteredApps.filter((a) => a.is_active);
  const inactiveApps = filteredApps.filter((a) => !a.is_active);

  const handleCreate = () => {
    const trimmed = newProfileName.trim();
    if (!trimmed) return;
    onCreateProfile(trimmed, "click_to_block");
    setNewProfileName("");
    setProfileMenuOpen(false);
  };

  const renderRow = (app: FirewallAppRow) => {
    const isExpanded = expandedAppId === app.app_id;
    const primaryHost = app.recent_hosts[0];
    const extraHosts = Math.max(0, app.recent_hosts.length - 1);

    return (
      <Fragment key={app.app_id}>
        <tr className={`fw-row ${app.is_blocked ? "is-blocked" : ""}`}>
          <td style={{ width: 42, paddingRight: 0 }}>
            <button
              type="button"
              className={`flame-btn ${app.is_blocked ? "blocked" : ""}`}
              title={
                app.is_blocked
                  ? `Unblock ${app.display_name}`
                  : `Block ${app.display_name} via Windows WFP`
              }
              onClick={() => onToggleAppRule(app.app_id, app.is_blocked ? "allow" : "block")}
            >
              <Flame size={15} />
            </button>
          </td>
          <td>
            <button
              type="button"
              className="fw-app-trigger"
              onClick={() => setExpandedAppId(isExpanded ? null : app.app_id)}
              title={app.exe_path}
            >
              <span style={{ color: "var(--text-muted)", width: 14, display: "inline-flex" }}>
                {app.recent_hosts.length > 0 &&
                  (isExpanded ? <ChevronDown size={13} /> : <ChevronRight size={13} />)}
              </span>
              {app.icon_data_url ? (
                <img src={app.icon_data_url} alt="" className="app-ico" />
              ) : (
                <AppWindow size={14} className="app-ico-fallback" />
              )}
              <span className="fw-app-name">{app.display_name}</span>
              {app.signature_status === "verified" && (
                <span title={`Verified publisher: ${app.publisher ?? "Signed"}`}>
                  <ShieldCheck size={13} color="#4ade80" />
                </span>
              )}
              {app.signature_status === "invalid" && (
                <span title="Invalid digital signature">
                  <ShieldAlert size={13} color="#f87171" />
                </span>
              )}
            </button>
          </td>
          <td className="fw-host-cell">
            {primaryHost ? (
              <div className="fw-host-line">
                <span className="fw-host-text">{primaryHost}</span>
                {extraHosts > 0 && (
                  <button
                    type="button"
                    className="host-more-pill"
                    onClick={() => setExpandedAppId(isExpanded ? null : app.app_id)}
                  >
                    +{extraHosts} more
                  </button>
                )}
              </div>
            ) : (
              <span style={{ color: "var(--text-muted)" }}>—</span>
            )}
          </td>
          <td className="num-col" style={{ width: 88, color: "var(--text-secondary)" }}>
            {formatBytes(app.bytes_in)}
          </td>
          <td className="num-col" style={{ width: 88, color: "var(--text-secondary)" }}>
            {formatBytes(app.bytes_out)}
          </td>
        </tr>

        {isExpanded && app.recent_hosts.length > 0 && (
          <tr className="fw-expand-row">
            <td />
            <td colSpan={4}>
              <div className="fw-expand-box">
                <div style={{ fontSize: 11, color: "var(--text-muted)", marginBottom: 6 }}>
                  {app.exe_path} {app.publisher ? `• ${app.publisher}` : ""}
                </div>
                <div className="fw-host-chips">
                  {app.recent_hosts.map((host) => (
                    <span key={host} className="fw-host-chip">
                      {host}
                    </span>
                  ))}
                </div>
              </div>
            </td>
          </tr>
        )}
      </Fragment>
    );
  };

  return (
    <div className="fw-page">
      {/* Centered Firewall Profiles sub-bar */}
      <div className="fw-profile-bar">
        <div style={{ position: "relative" }}>
          <button
            type="button"
            className="fw-profile-trigger"
            onClick={() => setProfileMenuOpen((o) => !o)}
          >
            <span>Firewall Profiles: {activeProfile?.name ?? "Home"}</span>
            <ChevronDown size={14} />
          </button>

          {profileMenuOpen && (
            <div className="fw-profile-menu">
              {snapshot.profiles.map((prof) => (
                <button
                  key={prof.id}
                  type="button"
                  className={prof.id === snapshot.active_profile_id ? "active" : ""}
                  onClick={() => {
                    onSwitchProfile(prof.id);
                    setProfileMenuOpen(false);
                  }}
                >
                  <span>{prof.name}</span>
                  <span style={{ fontSize: 11, color: "var(--text-muted)" }}>
                    {prof.mode === "lockdown" ? "Lockdown" : "Click to Block"}
                  </span>
                </button>
              ))}
              <div className="fw-new-profile">
                <input
                  type="text"
                  placeholder="New profile (e.g. Gaming)..."
                  value={newProfileName}
                  onChange={(e) => setNewProfileName(e.target.value)}
                  onKeyDown={(e) => {
                    if (e.key === "Enter") handleCreate();
                  }}
                />
                <button type="button" onClick={handleCreate} title="Create profile">
                  <Plus size={14} />
                </button>
              </div>
            </div>
          )}
        </div>
      </div>

      {/* Live mini-wave Firewall control strip */}
      <div className="fw-hero-strip">
        <canvas ref={stripCanvasRef} className="fw-hero-canvas" />
        <div className="fw-hero-content">
          <div style={{ display: "flex", alignItems: "center", gap: 12 }}>
            <span style={{ fontWeight: 600, fontSize: 14 }}>Firewall</span>
            <button
              type="button"
              className={`onoff-pill ${snapshot.enabled ? "on" : "off"}`}
              onClick={() => onToggleEnabled(!snapshot.enabled)}
            >
              {snapshot.enabled ? "ON" : "OFF"}
            </button>
            <div className="pill-group" style={{ marginLeft: 8 }}>
              <button
                type="button"
                className={`pill-btn ${snapshot.mode === "click_to_block" ? "active" : ""}`}
                onClick={() => onModeChange("click_to_block")}
              >
                Click to Block
              </button>
              <button
                type="button"
                className={`pill-btn ${snapshot.mode === "lockdown" ? "active" : ""}`}
                style={
                  snapshot.mode === "lockdown"
                    ? { background: "rgba(239, 68, 68, 0.24)", color: "#fca5a5" }
                    : undefined
                }
                onClick={() => onModeChange("lockdown")}
              >
                <span style={{ display: "inline-flex", alignItems: "center", gap: 5 }}>
                  <Lock size={11} />
                  Lockdown Mode
                </span>
              </button>
            </div>
          </div>

          <div className="fw-status-note">
            {snapshot.wfp_enforced ? (
              <span style={{ color: "#4ade80" }}>
                ● Native Windows WFP Active (100% Free)
              </span>
            ) : (
              <span style={{ color: "#fbbf24" }}>
                ● Rules saved — run <code>netpane-daemon</code> as Admin to enforce live Windows blocks
              </span>
            )}
          </div>
        </div>
      </div>

      {/* Search & filter row */}
      <div className="fw-toolbar">
        <div className="search-box">
          <Search size={13} color="var(--text-muted)" />
          <input
            type="text"
            placeholder="Search apps, publishers, or hosts..."
            value={search}
            onChange={(e) => setSearch(e.target.value)}
          />
        </div>
        <div className="pill-group">
          <button
            type="button"
            className={`pill-btn ${filterKind === "all" ? "active" : ""}`}
            onClick={() => setFilterKind("all")}
          >
            All ({snapshot.apps.length})
          </button>
          <button
            type="button"
            className={`pill-btn ${filterKind === "active" ? "active" : ""}`}
            onClick={() => setFilterKind("active")}
          >
            Active ({snapshot.apps.filter((a) => a.is_active).length})
          </button>
          <button
            type="button"
            className={`pill-btn ${filterKind === "blocked" ? "active" : ""}`}
            onClick={() => setFilterKind("blocked")}
          >
            Blocked ({snapshot.apps.filter((a) => a.is_blocked).length})
          </button>
        </div>
      </div>

      {/* Apps Table */}
      <div className="fw-table-scroll subtle-scroll">
        <table className="fw-table">
          <thead>
            <tr>
              <th style={{ width: 42 }} />
              <th>Apps</th>
              <th>Hosts</th>
              <th className="num-col" style={{ width: 88 }}>
                ↓
              </th>
              <th className="num-col" style={{ width: 88 }}>
                ↑
              </th>
            </tr>
          </thead>
          <tbody>
            {activeApps.length > 0 && (
              <tr className="fw-section-row">
                <td colSpan={5}>Active Apps ({activeApps.length})</td>
              </tr>
            )}
            {activeApps.map(renderRow)}

            {inactiveApps.length > 0 && (
              <tr
                className="fw-section-row clickable"
                onClick={() => setShowInactive((v) => !v)}
              >
                <td colSpan={5}>
                  {showInactive ? "▾" : "▸"} Inactive Apps ({inactiveApps.length})
                </td>
              </tr>
            )}
            {showInactive && inactiveApps.map(renderRow)}

            {filteredApps.length === 0 && (
              <tr>
                <td colSpan={5} style={{ textAlign: "center", padding: 28, color: "var(--text-muted)" }}>
                  No matching applications yet.
                </td>
              </tr>
            )}
          </tbody>
        </table>
      </div>
    </div>
  );
}
