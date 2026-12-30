import { Fragment, useEffect, useRef, useState } from "react";
import {
  AppWindow,
  ChevronDown,
  ChevronRight,
  Flame,
  Lock,
  Plus,
  Search,
  Shield,
  ShieldAlert,
  ShieldCheck,
  ShieldQuestion,
  Sparkles,
} from "lucide-react";
import {
  FirewallAction,
  FirewallAppRow,
  FirewallMode,
  FirewallSnapshot,
  VirusTotalReport,
} from "../api/netpaneApi";
import { formatBytes, GraphSample } from "../data/previewData";
import {
  computeTimelineBounds,
  drawSmoothTrafficWave,
  prefersReducedMotion,
} from "../utils/timelineMath";

interface FirewallViewProps {
  snapshot: FirewallSnapshot;
  liveSamples: GraphSample[];
  bucketSecs: number;
  windowSpanSecs: number;
  baseStartTs: number;
  baseEndTs: number;
  paused: boolean;
  pausedAtSecs: number | null;
  vtApiKey: string;
  onToggleEnabled: (enabled: boolean) => void;
  onModeChange: (mode: FirewallMode) => void;
  onSwitchProfile: (profileId: number) => void;
  onCreateProfile: (name: string, mode: FirewallMode) => void;
  onToggleAppRule: (appId: number, action: FirewallAction) => void;
  onCheckVirusTotal: (appId: number) => Promise<VirusTotalReport | null>;
  onOpenSettings: () => void;
}

export function FirewallView({
  snapshot,
  liveSamples,
  bucketSecs,
  windowSpanSecs,
  baseStartTs,
  baseEndTs,
  paused,
  pausedAtSecs,
  vtApiKey,
  onToggleEnabled,
  onModeChange,
  onSwitchProfile,
  onCreateProfile,
  onToggleAppRule,
  onCheckVirusTotal,
  onOpenSettings,
}: FirewallViewProps) {
  const [profileMenuOpen, setProfileMenuOpen] = useState(false);
  const [newProfileName, setNewProfileName] = useState("");
  const [search, setSearch] = useState("");
  const [filterKind, setFilterKind] = useState<"all" | "blocked" | "active">("all");
  const [expandedAppId, setExpandedAppId] = useState<number | null>(null);
  const [showInactive, setShowInactive] = useState(true);
  const [vtResults, setVtResults] = useState<Record<number, VirusTotalReport>>({});
  const [vtLoadingId, setVtLoadingId] = useState<number | null>(null);
  const profileMenuRef = useRef<HTMLDivElement | null>(null);
  const stripCanvasRef = useRef<HTMLCanvasElement | null>(null);

  useEffect(() => {
    if (!profileMenuOpen) return;
    const onPointerDown = (e: MouseEvent) => {
      if (profileMenuRef.current && !profileMenuRef.current.contains(e.target as Node)) {
        setProfileMenuOpen(false);
      }
    };
    const onKeyDown = (e: KeyboardEvent) => {
      if (e.key === "Escape") setProfileMenuOpen(false);
    };
    window.addEventListener("mousedown", onPointerDown);
    window.addEventListener("keydown", onKeyDown);
    return () => {
      window.removeEventListener("mousedown", onPointerDown);
      window.removeEventListener("keydown", onKeyDown);
    };
  }, [profileMenuOpen]);
  const samplesRef = useRef(liveSamples);
  samplesRef.current = liveSamples;
  const boundsRef = useRef({ baseStartTs, baseEndTs, windowSpanSecs, bucketSecs, pausedAtSecs });
  boundsRef.current = { baseStartTs, baseEndTs, windowSpanSecs, bucketSecs, pausedAtSecs };
  const smoothPeakRef = useRef(50_000);

  const activeProfile =
    snapshot.profiles.find((p) => p.id === snapshot.active_profile_id) ?? snapshot.profiles[0];

  const drawStripRef = useRef<(liveMode: boolean) => void>(() => {});
  drawStripRef.current = (liveMode: boolean) => {
    const canvas = stripCanvasRef.current;
    if (!canvas) return;
    const ctx = canvas.getContext("2d");
    if (!ctx) return;

    const dpr = window.devicePixelRatio || 1;
    const rect = canvas.getBoundingClientRect();
    if (rect.width === 0 || rect.height === 0) return;

    const targetW = Math.round(rect.width * dpr);
    const targetH = Math.round(rect.height * dpr);
    if (canvas.width !== targetW || canvas.height !== targetH) {
      canvas.width = targetW;
      canvas.height = targetH;
    }
    ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
    ctx.clearRect(0, 0, rect.width, rect.height);

    const pts = samplesRef.current;
    if (pts.length < 2) return;

    const {
      baseStartTs: staticStart,
      baseEndTs: staticEnd,
      windowSpanSecs: spanSecs,
      bucketSecs: stepSecs,
      pausedAtSecs: frozenAt,
    } = boundsRef.current;

    const { leftTs, rightTs } = computeTimelineBounds(
      staticStart,
      staticEnd,
      spanSecs,
      stepSecs,
      liveMode,
      frozenAt,
    );
    const visibleSpan = Math.max(1, rightTs - leftTs);
    const xForTs = (ts: number) => ((ts - leftTs) / visibleSpan) * rect.width;

    const desiredPeak = Math.max(
      16_384,
      ...pts.map((s) => Math.max(s.bytesIn, s.bytesOut) * 1.25),
    );
    if (liveMode) {
      smoothPeakRef.current += (desiredPeak - smoothPeakRef.current) * 0.12;
    } else {
      smoothPeakRef.current = desiredPeak;
    }
    const peak = Math.max(16_384, smoothPeakRef.current);

    drawSmoothTrafficWave(
      ctx,
      pts,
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
      pts,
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
  };

  // Single uninterrupted 60 FPS loop while live (never torn down on 1-second data polls)
  useEffect(() => {
    const isLive = !paused && !prefersReducedMotion();
    if (!isLive) {
      drawStripRef.current(false);
      return;
    }

    let rafId = 0;
    const loop = () => {
      if (!document.hidden) {
        drawStripRef.current(true);
      }
      rafId = window.requestAnimationFrame(loop);
    };
    rafId = window.requestAnimationFrame(loop);
    return () => window.cancelAnimationFrame(rafId);
  }, [paused]);

  useEffect(() => {
    if (paused || prefersReducedMotion()) {
      drawStripRef.current(false);
    }
  }, [paused, liveSamples, baseStartTs, baseEndTs, windowSpanSecs, bucketSecs, pausedAtSecs]);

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

  const handleVtLookup = async (appId: number) => {
    if (!vtApiKey.trim()) {
      onOpenSettings();
      return;
    }
    setVtLoadingId(appId);
    try {
      const rep = await onCheckVirusTotal(appId);
      if (rep) {
        setVtResults((prev) => ({ ...prev, [appId]: rep }));
      }
    } finally {
      setVtLoadingId(null);
    }
  };

  const renderRow = (app: FirewallAppRow) => {
    const isExpanded = expandedAppId === app.app_id;
    const primaryHost = app.recent_hosts[0];
    const extraHosts = Math.max(0, app.recent_hosts.length - 1);
    const vt = vtResults[app.app_id];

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

        {isExpanded && (
          <tr className="fw-expand-row">
            <td />
            <td colSpan={4}>
              <div className="fw-expand-box">
                <div className="fw-expand-top">
                  <div style={{ fontSize: 11, color: "var(--text-muted)" }}>
                    {app.exe_path} {app.publisher ? `• ${app.publisher}` : ""}
                  </div>
                  <div className="vt-row">
                    {vt ? (
                      <span
                        className={`vt-badge ${vt.malicious > 0 ? "danger" : vt.found ? "clean" : "neutral"}`}
                        title={vt.message ?? vt.sha256}
                      >
                        {vt.message
                          ? vt.message
                          : vt.found
                            ? `VirusTotal: ${vt.malicious} malicious / ${vt.malicious + vt.suspicious + vt.harmless + vt.undetected} engines`
                            : "VirusTotal: Hash not seen yet"}
                      </span>
                    ) : (
                      <button
                        type="button"
                        className="vt-btn"
                        disabled={vtLoadingId === app.app_id}
                        title="Manual SHA-256 hash check using your own VirusTotal API key (never uploads files)"
                        onClick={() => void handleVtLookup(app.app_id)}
                      >
                        <Sparkles size={11} />
                        {vtLoadingId === app.app_id
                          ? "Checking hash..."
                          : vtApiKey.trim()
                            ? "Check SHA-256 on VirusTotal"
                            : "Set VirusTotal API Key"}
                      </button>
                    )}
                  </div>
                </div>
                {app.recent_hosts.length > 0 && (
                  <div className="fw-host-chips">
                    {app.recent_hosts.map((host) => (
                      <span key={host} className="fw-host-chip">
                        {host}
                      </span>
                    ))}
                  </div>
                )}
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
        <div ref={profileMenuRef} style={{ position: "relative" }}>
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
                    {prof.mode === "lockdown"
                      ? "Lockdown"
                      : prof.mode === "ask_to_connect"
                        ? "Ask to Connect"
                        : "Click to Block"}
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

      {/* Live 60 FPS mini-wave Firewall control strip */}
      <div className={`fw-hero-strip ${snapshot.enabled && snapshot.mode === "lockdown" ? "is-lockdown" : ""}`}>
        <canvas ref={stripCanvasRef} className="fw-hero-canvas" />
        <div className="fw-hero-content">
          <div className="fw-hero-top">
            <div className="fw-power-group">
              <span style={{ fontWeight: 600, fontSize: 14 }}>Firewall</span>
              <button
                type="button"
                className={`onoff-pill ${snapshot.enabled ? "on" : "off"}`}
                onClick={() => onToggleEnabled(!snapshot.enabled)}
                title={snapshot.enabled ? "Turn Firewall off" : "Turn Firewall on"}
              >
                {snapshot.enabled ? "ON" : "OFF"}
              </button>
            </div>

            <div className="fw-mode-wrap">
              <span className="fw-mode-label">Mode</span>
              <div
                className={`fw-segmented ${!snapshot.enabled ? "is-disabled" : ""}`}
                role="radiogroup"
                aria-label="Firewall protection mode"
              >
                <button
                  type="button"
                  role="radio"
                  aria-checked={snapshot.mode === "click_to_block"}
                  className={`fw-seg-btn ${snapshot.mode === "click_to_block" ? "active-normal" : ""}`}
                  onClick={() => {
                    if (!snapshot.enabled) onToggleEnabled(true);
                    if (snapshot.mode !== "click_to_block") onModeChange("click_to_block");
                  }}
                >
                  <Shield size={12} />
                  <span>Click to Block</span>
                </button>
                <button
                  type="button"
                  role="radio"
                  aria-checked={snapshot.mode === "ask_to_connect"}
                  className={`fw-seg-btn ${snapshot.mode === "ask_to_connect" ? "active-ask" : ""}`}
                  onClick={() => {
                    if (!snapshot.enabled) onToggleEnabled(true);
                    if (snapshot.mode !== "ask_to_connect") onModeChange("ask_to_connect");
                  }}
                >
                  <ShieldQuestion size={12} />
                  <span>Ask to Connect</span>
                </button>
                <button
                  type="button"
                  role="radio"
                  aria-checked={snapshot.mode === "lockdown"}
                  className={`fw-seg-btn ${snapshot.mode === "lockdown" ? "active-lockdown" : ""}`}
                  onClick={() => {
                    if (!snapshot.enabled) onToggleEnabled(true);
                    if (snapshot.mode !== "lockdown") onModeChange("lockdown");
                  }}
                >
                  <Lock size={12} />
                  <span>Lockdown</span>
                </button>
              </div>
            </div>
          </div>

          <div className="fw-hero-bottom">
            <span className="fw-mode-explain">
              {!snapshot.enabled
                ? "Firewall is off — all apps can connect freely."
                : snapshot.mode === "lockdown"
                  ? "Lockdown active — ALL internet traffic is blocked immediately for every app."
                  : snapshot.mode === "ask_to_connect"
                    ? "Prompt mode — known apps keep working, while brand-new apps pause and ask you to Allow or Block."
                    : "Normal mode — apps connect freely until you click a flame icon below to block them."}
            </span>

            <span className="fw-status-note">
              {snapshot.wfp_enforced ? (
                <span style={{ color: "#4ade80" }}>
                  ● Native Windows WFP Active
                </span>
              ) : (
                <span style={{ color: "#fbbf24" }}>
                  ● Rules saved — run <code>netpane-daemon</code> as Admin for live blocks
                </span>
              )}
            </span>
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
