import { useCallback, useEffect, useMemo, useState } from "react";
import {
  Activity,
  AppWindow,
  Bell,
  ChevronDown,
  EyeOff,
  Flame,
  LayoutGrid,
  Minus,
  Moon,
  Network,
  PieChart,
  Square,
  Sun,
  Trash2,
  X,
} from "lucide-react";
import {
  AppUsageRow,
  clearHistoryApi,
  DaemonStatus,
  ExportFormat,
  exportUsageApi,
  fetchAlerts,
  fetchDaemonStatus,
  fetchGraphSnapshot,
  fetchUsageSummary,
  GraphSnapshot,
  isTauriRuntime,
  markAlertsReadApi,
  NetworkScope,
  setIncognitoApi,
  TrafficDirection,
  UsageSummary,
} from "./api/netpaneApi";
import {
  AlertItem,
  AppEntry,
  createInitialSeries,
  formatBytes,
  GraphSample,
  PREVIEW_ALERTS,
  PREVIEW_APPS,
  PREVIEW_HOSTS,
  PREVIEW_LAN_DEVICES,
  PREVIEW_PROTOCOLS,
} from "./data/previewData";
import { TrafficCanvas } from "./components/TrafficCanvas";
import { TimeScrubber } from "./components/TimeScrubber";
import { UsageView } from "./components/UsageView";
import { AlertsView, FirewallView, ThingsView } from "./components/StubTabs";

type MainTab = "graph" | "usage" | "things" | "firewall" | "alerts";
type SubFilter = "all" | "apps" | "traffic" | "publishers";
type TimeWindow = "all_time" | "month" | "week" | "24h" | "3h" | "5m";

const WINDOW_SECONDS: Record<TimeWindow, number> = {
  "5m": 5 * 60,
  "3h": 3 * 3600,
  "24h": 24 * 3600,
  week: 7 * 86_400,
  month: 30 * 86_400,
  all_time: 365 * 86_400,
};

/** Fixed epoch-aligned bucket widths so waveforms keep exact peak shape as they glide smoothly left. */
const BUCKET_SECONDS: Record<TimeWindow, number> = {
  "5m": 2,
  "3h": 60,
  "24h": 480,
  week: 3600,
  month: 14_400,
  all_time: 86_400,
};

async function invokeWindowAction(action: "minimize" | "maximize" | "close" | "drag") {
  try {
    const { getCurrentWindow } = await import("@tauri-apps/api/window");
    const win = getCurrentWindow();
    if (action === "minimize") await win.minimize();
    if (action === "maximize") await win.toggleMaximize();
    if (action === "close") await win.close();
    if (action === "drag") await win.startDragging();
  } catch {
    // Running inside standard browser preview (npm run dev)
  }
}

/**
 * Aligns sparse SQLite points onto fixed epoch-aligned buckets (with a small buffer on both
 * edges) so 60 FPS continuous leftward scrolling never reshapes or jumps existing peaks.
 */
function buildEpochAlignedSeries(
  points: { ts: number; bytes_in: number; bytes_out: number }[],
  startTs: number,
  endTs: number,
  stepSecs: number,
): GraphSample[] {
  const firstBucket = Math.floor(startTs / stepSecs) * stepSecs - stepSecs;
  const lastBucket = Math.floor(endTs / stepSecs) * stepSecs + stepSecs;
  const count = Math.max(2, Math.min(400, Math.floor((lastBucket - firstBucket) / stepSecs) + 1));

  const out: GraphSample[] = Array.from({ length: count }, (_, i) => ({
    ts: firstBucket + i * stepSecs,
    bytesIn: 0,
    bytesOut: 0,
  }));

  for (const pt of points) {
    const bTs = Math.floor(pt.ts / stepSecs) * stepSecs;
    const idx = Math.floor((bTs - firstBucket) / stepSecs);
    if (idx >= 0 && idx < count) {
      out[idx].bytesIn += pt.bytes_in;
      out[idx].bytesOut += pt.bytes_out;
    }
  }

  // Convert bucket totals to per-second rates when stepSecs > 1 so Y-axis scale stays accurate
  if (stepSecs > 1) {
    for (const s of out) {
      s.bytesIn = Math.round(s.bytesIn / stepSecs);
      s.bytesOut = Math.round(s.bytesOut / stepSecs);
    }
  }
  return out;
}

function triggerDownload(filename: string, content: string, mime: string) {
  const blob = new Blob([content], { type: mime });
  const url = URL.createObjectURL(blob);
  const a = document.createElement("a");
  a.href = url;
  a.download = filename;
  a.click();
  URL.revokeObjectURL(url);
}

export function App() {
  const inTauri = isTauriRuntime();

  const [tab, setTab] = useState<MainTab>("graph");
  const [subFilter, setSubFilter] = useState<SubFilter>("apps");
  const [timeWindow, setTimeWindow] = useState<TimeWindow>("5m");
  const [scrubRange, setScrubRange] = useState<[number, number]>([0, 1]);
  const [theme, setTheme] = useState<"dark" | "light">("dark");
  const [menuOpen, setMenuOpen] = useState(false);
  const [incognito, setIncognito] = useState(false);
  const [paused, setPaused] = useState(false);

  const [selectedAppId, setSelectedAppId] = useState<number | null>(null);
  const [selectedProtocol, setSelectedProtocol] = useState<string | null>(null);
  const [selectedPublisher, setSelectedPublisher] = useState<string | null>(null);

  const [usageScope, setUsageScope] = useState<NetworkScope>("all");
  const [usageDirection, setUsageDirection] = useState<TrafficDirection>("both");

  const [daemonStatus, setDaemonStatus] = useState<DaemonStatus | null>(null);
  const [graphSnap, setGraphSnap] = useState<GraphSnapshot | null>(null);
  const [usageSnap, setUsageSnap] = useState<UsageSummary | null>(null);

  const [previewSamples, setPreviewSamples] = useState<GraphSample[]>(() =>
    createInitialSeries(110),
  );
  const [previewApps, setPreviewApps] = useState<AppEntry[]>(PREVIEW_APPS);
  const [alerts, setAlerts] = useState<AlertItem[]>(PREVIEW_ALERTS);
  const [fwMode, setFwMode] = useState<"click_to_block" | "ask_to_connect" | "lockdown">(
    "click_to_block",
  );

  useEffect(() => {
    document.documentElement.dataset.theme = theme;
  }, [theme]);

  const computeBaseRange = useCallback(() => {
    const endTs = Math.floor(Date.now() / 1000);
    const startTs = endTs - WINDOW_SECONDS[timeWindow];
    return { startTs, endTs };
  }, [timeWindow]);

  // Live backend polling loop (Tauri) OR browser preview tick
  useEffect(() => {
    if (!inTauri) {
      if (paused) return;
      const id = window.setInterval(() => {
        setPreviewSamples((prev) => {
          const nextTs = (prev[prev.length - 1]?.ts ?? Math.floor(Date.now() / 1000)) + 1;
          const phase = nextTs / 4;
          const spike = nextTs % 13 === 0 ? 24_000 : 0;
          return [
            ...prev.slice(1),
            {
              ts: nextTs,
              bytesIn: Math.round(Math.max(1500, (Math.sin(phase) * 0.5 + 0.5) * 34_000 + spike)),
              bytesOut: Math.round(Math.max(800, (Math.cos(phase * 0.9) * 0.45 + 0.45) * 14_000)),
            },
          ];
        });
      }, 1000);
      return () => window.clearInterval(id);
    }

    let cancelled = false;

    const refresh = async () => {
      const { startTs, endTs } = computeBaseRange();
      const span = endTs - startTs;
      const queryStart = Math.round(startTs + scrubRange[0] * span);
      const queryEnd = Math.round(startTs + scrubRange[1] * span);

      try {
        const [status, graph, usage, dbAlerts] = await Promise.all([
          fetchDaemonStatus(),
          fetchGraphSnapshot({
            startTs,
            endTs,
            appId: selectedAppId,
            protocol: selectedProtocol,
            publisher: selectedPublisher,
          }),
          fetchUsageSummary({
            startTs: queryStart,
            endTs: queryEnd,
            scope: usageScope,
            direction: usageDirection,
          }),
          fetchAlerts(100),
        ]);
        if (cancelled) return;
        if (status) {
          setDaemonStatus(status);
          setIncognito(status.incognito_enabled);
        }
        if (graph) setGraphSnap(graph);
        if (usage) setUsageSnap(usage);
        if (dbAlerts) {
          setAlerts(
            dbAlerts.map((a) => ({
              id: a.id,
              time: new Date(a.created_at).toLocaleTimeString([], {
                hour: "numeric",
                minute: "2-digit",
              }),
              severity: a.severity,
              title: a.title,
              detail: a.detail,
              read: a.is_read,
            })),
          );
        }
      } catch {
        // Keep last good snapshot on transient error
      }
    };

    void refresh();
    if (paused) return () => { cancelled = true; };

    const intervalId = window.setInterval(() => {
      void refresh();
    }, 1000);

    return () => {
      cancelled = true;
      window.clearInterval(intervalId);
    };
  }, [
    inTauri,
    paused,
    computeBaseRange,
    scrubRange,
    selectedAppId,
    selectedProtocol,
    selectedPublisher,
    usageScope,
    usageDirection,
  ]);

  const { startTs, endTs } = computeBaseRange();
  const bucketSecs = BUCKET_SECONDS[timeWindow];
  const windowSpanSecs = WINDOW_SECONDS[timeWindow];

  const overviewSamples = useMemo(() => {
    if (inTauri && graphSnap) {
      return buildEpochAlignedSeries(
        graphSnap.points,
        graphSnap.range.start_ts,
        graphSnap.range.end_ts,
        bucketSecs,
      );
    }
    return previewSamples;
  }, [inTauri, graphSnap, previewSamples, bucketSecs]);

  const viewStartTs = useMemo(() => {
    const baseStart = inTauri && graphSnap ? graphSnap.range.start_ts : startTs;
    const baseEnd = inTauri && graphSnap ? graphSnap.range.end_ts : endTs;
    return baseStart + scrubRange[0] * (baseEnd - baseStart);
  }, [inTauri, graphSnap, startTs, endTs, scrubRange]);

  const viewEndTs = useMemo(() => {
    const baseStart = inTauri && graphSnap ? graphSnap.range.start_ts : startTs;
    const baseEnd = inTauri && graphSnap ? graphSnap.range.end_ts : endTs;
    return baseStart + scrubRange[1] * (baseEnd - baseStart);
  }, [inTauri, graphSnap, startTs, endTs, scrubRange]);

  const activeApps: AppUsageRow[] = useMemo(() => {
    if (inTauri && graphSnap) return graphSnap.apps;
    return previewApps.map((a) => ({
      app_id: a.id,
      exe_path: a.name,
      display_name: a.name,
      publisher: a.publisher,
      country_code: a.country,
      icon_data_url: null,
      bytes_in: a.bytesIn,
      bytes_out: a.bytesOut,
    }));
  }, [inTauri, graphSnap, previewApps]);

  const activeHosts = useMemo(() => {
    if (inTauri && usageSnap) return usageSnap.hosts;
    return PREVIEW_HOSTS.map((h) => ({
      host_id: h.id,
      label: h.host,
      ip_addr: h.host,
      is_lan: h.country === "LAN",
      country_code: h.country === "LAN" ? null : h.country,
      primary_app_name: h.app,
      primary_app_icon: null,
      bytes_in: h.bytesIn,
      bytes_out: h.bytesOut,
    }));
  }, [inTauri, usageSnap]);

  const activeProtocols = useMemo(() => {
    if (inTauri && usageSnap) return usageSnap.protocols;
    return PREVIEW_PROTOCOLS.map((p) => ({
      protocol: p.id,
      label: p.label,
      short_label: p.id.toUpperCase(),
      bytes_in: p.bytesIn,
      bytes_out: p.bytesOut,
    }));
  }, [inTauri, usageSnap]);

  const activePublishers = useMemo(() => {
    if (inTauri && graphSnap) return graphSnap.publishers;
    return previewApps.map((a) => ({
      publisher: a.publisher,
      app_count: 1,
      bytes_in: a.bytesIn,
      bytes_out: a.bytesOut,
    }));
  }, [inTauri, graphSnap, previewApps]);

  const handleHeaderMouseDown = (e: React.MouseEvent<HTMLElement>) => {
    if (e.button !== 0) return;
    const target = e.target as HTMLElement;
    if (target.closest("button, .brand-menu, select, input, a")) return;
    void invokeWindowAction("drag");
  };

  const handleHeaderDoubleClick = (e: React.MouseEvent<HTMLElement>) => {
    const target = e.target as HTMLElement;
    if (target.closest("button, .brand-menu, select, input, a")) return;
    void invokeWindowAction("maximize");
  };

  const handleToggleIncognito = async () => {
    const next = !incognito;
    setIncognito(next);
    setMenuOpen(false);
    await setIncognitoApi(next);
  };

  const handleClearHistory = async () => {
    setMenuOpen(false);
    await clearHistoryApi();
    setGraphSnap(null);
    setUsageSnap(null);
  };

  const handleExport = async (format: ExportFormat) => {
    const data = await exportUsageApi(startTs, endTs, format);
    if (data !== null) {
      triggerDownload(
        `netpane-usage.${format}`,
        data,
        format === "csv" ? "text/csv;charset=utf-8" : "application/json",
      );
      return;
    }
    const fallback = JSON.stringify({ apps: activeApps, hosts: activeHosts }, null, 2);
    triggerDownload(`netpane-usage.${format}`, fallback, "application/json");
  };

  const unreadAlerts = alerts.filter((a) => !a.read).length;
  const isZoomed = scrubRange[0] > 0.005 || scrubRange[1] < 0.995;

  const selectedFilterLabel = (() => {
    if (selectedAppId !== null) {
      return activeApps.find((a) => a.app_id === selectedAppId)?.display_name ?? "Selected App";
    }
    if (selectedProtocol !== null) return selectedProtocol.toUpperCase();
    if (selectedPublisher !== null) return selectedPublisher;
    return `All apps (${activeApps.length})`;
  })();

  const statusPillLabel = (() => {
    if (incognito) return "Incognito";
    if (!inTauri) return "Browser Preview";
    if (daemonStatus?.capture_mode === "elevated_etw") return "Live ETW";
    if (daemonStatus?.capture_mode === "standard_fallback") return "Live Monitor";
    return "Connecting...";
  })();

  const statusPillColor = (() => {
    if (incognito) return "#facc15";
    if (daemonStatus?.capture_mode === "elevated_etw") return "#4ade80";
    if (daemonStatus?.capture_mode === "standard_fallback") return "#60a5fa";
    return undefined;
  })();

  return (
    <div className="app-shell">
      <header
        className="topbar"
        onMouseDown={handleHeaderMouseDown}
        onDoubleClick={handleHeaderDoubleClick}
      >
        <div className="topbar-left">
          <button
            type="button"
            className="brand-btn"
            onClick={() => setMenuOpen((o) => !o)}
          >
            <img src="/netpane-mark.svg" alt="Netpane" width={17} height={17} />
            <span>Netpane</span>
            <ChevronDown size={13} />
          </button>

          {menuOpen && (
            <div className="brand-menu">
              <button
                type="button"
                onClick={() => {
                  setTheme((t) => (t === "dark" ? "light" : "dark"));
                  setMenuOpen(false);
                }}
              >
                <span>Theme: {theme === "dark" ? "Dark Graphite" : "Light"}</span>
                {theme === "dark" ? <Sun size={14} /> : <Moon size={14} />}
              </button>
              <button type="button" onClick={() => void handleToggleIncognito()}>
                <span>{incognito ? "Disable Incognito" : "Incognito Mode"}</span>
                <EyeOff size={14} color={incognito ? "#facc15" : undefined} />
              </button>
              <button type="button" onClick={() => void handleClearHistory()}>
                <span>Clear History</span>
                <Trash2 size={14} />
              </button>
              <button type="button" onClick={() => setMenuOpen(false)}>
                <span style={{ color: "var(--text-muted)", fontSize: 11.5 }}>
                  Netpane v{daemonStatus?.version ?? "0.1.0"} • GPL-3.0
                </span>
              </button>
            </div>
          )}
        </div>

        <nav className="nav-tabs" aria-label="Primary navigation">
          <button
            type="button"
            className={`nav-tab ${tab === "graph" ? "active" : ""}`}
            onClick={() => setTab("graph")}
          >
            <Activity size={18} />
            <span>Graph</span>
          </button>
          <button
            type="button"
            className={`nav-tab ${tab === "usage" ? "active" : ""}`}
            onClick={() => setTab("usage")}
          >
            <PieChart size={18} />
            <span>Usage</span>
          </button>
          <button
            type="button"
            className={`nav-tab ${tab === "things" ? "active" : ""}`}
            onClick={() => setTab("things")}
          >
            <Network size={18} />
            <span>Things</span>
          </button>
          <button
            type="button"
            className={`nav-tab ${tab === "firewall" ? "active" : ""}`}
            onClick={() => setTab("firewall")}
          >
            <Flame size={18} />
            <span>Firewall</span>
          </button>
          <button
            type="button"
            className={`nav-tab ${tab === "alerts" ? "active" : ""}`}
            onClick={() => setTab("alerts")}
          >
            <Bell size={18} />
            <span>Alerts</span>
            {unreadAlerts > 0 && <span className="nav-badge">{unreadAlerts}</span>}
          </button>
        </nav>

        <div className="topbar-right">
          <div className="window-controls">
            <button
              type="button"
              className="win-btn"
              aria-label="Minimize"
              onClick={() => void invokeWindowAction("minimize")}
            >
              <Minus size={14} />
            </button>
            <button
              type="button"
              className="win-btn"
              aria-label="Maximize"
              onClick={() => void invokeWindowAction("maximize")}
            >
              <Square size={11} />
            </button>
            <button
              type="button"
              className="win-btn close"
              aria-label="Close"
              onClick={() => void invokeWindowAction("close")}
            >
              <X size={14} />
            </button>
          </div>

          <div className="status-row">
            <span
              className="preview-pill"
              style={{ color: statusPillColor }}
              title={
                daemonStatus
                  ? `DB: ${daemonStatus.db_path} • Mode: ${daemonStatus.capture_mode} • Pipe: ${daemonStatus.connected_via_pipe}`
                  : "Running in browser preview"
              }
            >
              <span className="status-dot" />
              {statusPillLabel}
            </span>
          </div>
        </div>
      </header>

      {(tab === "graph" || tab === "usage") && (
        <div className="subbar">
          <div className="pill-group">
            {(["all", "apps", "traffic", "publishers"] as SubFilter[]).map((key) => (
              <button
                key={key}
                type="button"
                className={`pill-btn ${subFilter === key ? "active" : ""}`}
                onClick={() => {
                  setSubFilter(key);
                  if (key === "all") {
                    setSelectedAppId(null);
                    setSelectedProtocol(null);
                    setSelectedPublisher(null);
                  }
                }}
              >
                {key.charAt(0).toUpperCase() + key.slice(1)}
              </button>
            ))}
          </div>

          <div className="pill-group">
            {(
              [
                ["all_time", "All Time"],
                ["month", "Month"],
                ["week", "Week"],
                ["24h", "24 Hours"],
                ["3h", "3 Hours"],
                ["5m", "5 Minutes"],
              ] as [TimeWindow, string][]
            ).map(([id, label]) => (
              <button
                key={id}
                type="button"
                className={`pill-btn ${timeWindow === id ? "active" : ""}`}
                onClick={() => {
                  setTimeWindow(id);
                  setScrubRange([0, 1]);
                }}
              >
                {label}
              </button>
            ))}
          </div>
        </div>
      )}

      <main className="main-content">
        {tab === "graph" && (
          <div className="graph-layout">
            {subFilter !== "all" && (
              <aside className="left-panel">
                <div className="panel-header">
                  <span>
                    {subFilter === "apps"
                      ? "App"
                      : subFilter === "traffic"
                        ? "Traffic"
                        : "Publisher"}
                  </span>
                  <span className="num-col">↓</span>
                  <span className="num-col">↑</span>
                </div>
                <div className="panel-rows subtle-scroll">
                  <button
                    type="button"
                    className={`panel-row ${
                      selectedAppId === null &&
                      selectedProtocol === null &&
                      selectedPublisher === null
                        ? "selected"
                        : ""
                    }`}
                    onClick={() => {
                      setSelectedAppId(null);
                      setSelectedProtocol(null);
                      setSelectedPublisher(null);
                    }}
                  >
                    <span className="row-with-icon">
                      <LayoutGrid size={14} style={{ flexShrink: 0 }} />
                      <span>All {subFilter}</span>
                    </span>
                    <span className="num-col">
                      {formatBytes(activeApps.reduce((s, a) => s + a.bytes_in, 0))}
                    </span>
                    <span className="num-col">
                      {formatBytes(activeApps.reduce((s, a) => s + a.bytes_out, 0))}
                    </span>
                  </button>

                  {subFilter === "apps" &&
                    activeApps.map((app) => (
                      <button
                        key={app.app_id}
                        type="button"
                        className={`panel-row ${selectedAppId === app.app_id ? "selected" : ""}`}
                        title={app.exe_path}
                        onClick={() => {
                          setSelectedAppId(app.app_id);
                          setSelectedProtocol(null);
                          setSelectedPublisher(null);
                        }}
                      >
                        <span className="row-with-icon" style={{ paddingRight: 6 }}>
                          {app.icon_data_url ? (
                            <img src={app.icon_data_url} alt="" className="app-ico" />
                          ) : (
                            <AppWindow size={14} className="app-ico-fallback" />
                          )}
                          <span style={{ overflow: "hidden", textOverflow: "ellipsis", whiteSpace: "nowrap" }}>
                            {app.display_name}
                          </span>
                        </span>
                        <span className="num-col">{formatBytes(app.bytes_in)}</span>
                        <span className="num-col">{formatBytes(app.bytes_out)}</span>
                      </button>
                    ))}

                  {subFilter === "traffic" &&
                    activeProtocols.map((proto) => (
                      <button
                        key={proto.protocol}
                        type="button"
                        className={`panel-row ${selectedProtocol === proto.protocol ? "selected" : ""}`}
                        onClick={() => {
                          setSelectedProtocol(proto.protocol);
                          setSelectedAppId(null);
                          setSelectedPublisher(null);
                        }}
                      >
                        <span style={{ overflow: "hidden", textOverflow: "ellipsis", whiteSpace: "nowrap", paddingRight: 6 }}>
                          {proto.short_label}
                        </span>
                        <span className="num-col">{formatBytes(proto.bytes_in)}</span>
                        <span className="num-col">{formatBytes(proto.bytes_out)}</span>
                      </button>
                    ))}

                  {subFilter === "publishers" &&
                    activePublishers.map((pub) => (
                      <button
                        key={pub.publisher}
                        type="button"
                        className={`panel-row ${selectedPublisher === pub.publisher ? "selected" : ""}`}
                        onClick={() => {
                          setSelectedPublisher(pub.publisher);
                          setSelectedAppId(null);
                          setSelectedProtocol(null);
                        }}
                      >
                        <span style={{ overflow: "hidden", textOverflow: "ellipsis", whiteSpace: "nowrap", paddingRight: 6 }}>
                          {pub.publisher}
                        </span>
                        <span className="num-col">{formatBytes(pub.bytes_in)}</span>
                        <span className="num-col">{formatBytes(pub.bytes_out)}</span>
                      </button>
                    ))}
                </div>
              </aside>
            )}

            <TrafficCanvas
              samples={overviewSamples}
              bucketSecs={bucketSecs}
              windowSpanSecs={windowSpanSecs}
              viewStartTs={viewStartTs}
              viewEndTs={viewEndTs}
              paused={paused}
              onTogglePause={() => setPaused((p) => !p)}
              selectedAppLabel={selectedFilterLabel}
              topHostLabel={
                activeHosts[0]
                  ? `${activeHosts[0].label}${activeHosts.length > 1 ? ` +${activeHosts.length - 1} more` : ""}`
                  : "Waiting for traffic..."
              }
              isZoomed={isZoomed}
              onResetZoom={() => setScrubRange([0, 1])}
            />
          </div>
        )}

        {tab === "usage" && (
          <UsageView
            totalIn={usageSnap ? usageSnap.total_in : activeApps.reduce((s, a) => s + a.bytes_in, 0)}
            totalOut={usageSnap ? usageSnap.total_out : activeApps.reduce((s, a) => s + a.bytes_out, 0)}
            lanIn={usageSnap ? usageSnap.lan_in : 210_000}
            lanOut={usageSnap ? usageSnap.lan_out : 120_000}
            wanIn={usageSnap ? usageSnap.wan_in : activeApps.reduce((s, a) => s + a.bytes_in, 0)}
            wanOut={usageSnap ? usageSnap.wan_out : activeApps.reduce((s, a) => s + a.bytes_out, 0)}
            apps={usageSnap ? usageSnap.apps : activeApps}
            hosts={activeHosts}
            protocols={activeProtocols}
            scope={usageScope}
            direction={usageDirection}
            onScopeChange={setUsageScope}
            onDirectionChange={setUsageDirection}
            onExport={(fmt) => void handleExport(fmt)}
          />
        )}

        {(tab === "graph" || tab === "usage") && (
          <TimeScrubber
            samples={overviewSamples}
            bucketSecs={bucketSecs}
            windowSpanSecs={windowSpanSecs}
            baseStartTs={inTauri && graphSnap ? graphSnap.range.start_ts : startTs}
            baseEndTs={inTauri && graphSnap ? graphSnap.range.end_ts : endTs}
            paused={paused}
            startFrac={scrubRange[0]}
            endFrac={scrubRange[1]}
            onWindowChange={(s, e) => setScrubRange([s, e])}
          />
        )}

        {tab === "firewall" && (
          <FirewallView
            apps={
              inTauri && activeApps.length > 0
                ? activeApps.map((a) => ({
                    id: a.app_id,
                    name: a.display_name,
                    publisher: a.publisher ?? "Unknown Publisher",
                    country: a.country_code ?? "—",
                    bytesIn: a.bytes_in,
                    bytesOut: a.bytes_out,
                    blocked: false,
                    verified: Boolean(a.publisher),
                  }))
                : previewApps
            }
            mode={fwMode}
            onModeChange={setFwMode}
            onToggleBlock={(id) =>
              setPreviewApps((prev) =>
                prev.map((a) => (a.id === id ? { ...a, blocked: !a.blocked } : a)),
              )
            }
          />
        )}

        {tab === "things" && <ThingsView devices={PREVIEW_LAN_DEVICES} />}

        {tab === "alerts" && (
          <AlertsView
            alerts={alerts}
            onMarkAllRead={() => {
              setAlerts((prev) => prev.map((a) => ({ ...a, read: true })));
              void markAlertsReadApi([]);
            }}
          />
        )}
      </main>
    </div>
  );
}
