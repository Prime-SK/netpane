import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import {
  Activity,
  AppWindow,
  Bell,
  BellOff,
  ChevronDown,
  EyeOff,
  Flame,
  LayoutGrid,
  LogOut,
  Minimize2,
  Minus,
  Moon,
  Network,
  PictureInPicture2,
  PieChart,
  Settings,
  Square,
  Sun,
  Trash2,
  X,
} from "lucide-react";
import {
  AlertRecord,
  AppUsageRow,
  AskDecision,
  checkVirusTotalApi,
  clearAlertsApi,
  clearHistoryApi,
  createFirewallProfileApi,
  DaemonStatus,
  ExportFormat,
  exportUsageApi,
  fetchAlerts,
  fetchDaemonStatus,
  fetchFirewallState,
  fetchGraphSnapshot,
  fetchLanDevices,
  fetchNetworks,
  fetchPendingPrompts,
  fetchQuotaStatus,
  fetchUsageSummary,
  FirewallAction,
  FirewallMode,
  FirewallSnapshot,
  GraphSnapshot,
  hideMainWindowApi,
  isTauriRuntime,
  LanDeviceRecord,
  markAlertsReadApi,
  NetworkRecord,
  NetworkScope,
  PendingConnectionPrompt,
  quitAppApi,
  QuotaStatus,
  resolvePendingPromptApi,
  saveQuotaApi,
  scanLanNowApi,
  setAlertsSnoozedApi,
  setAppFirewallRuleApi,
  setFirewallEnabledApi,
  setFirewallModeApi,
  setIncognitoApi,
  setMinimizeToTrayApi,
  setNetworkGroupApi,
  setThreatGuardEnabledApi,
  switchFirewallProfileApi,
  toggleMiniGraphApi,
  TrafficDirection,
  updateLanDeviceApi,
  UsageQuota,
  UsageSummary,
  vacuumDatabaseApi,
} from "./api/netpaneApi";
import {
  createInitialSeries,
  formatBytes,
  GraphSample,
  PREVIEW_APPS,
  PREVIEW_HOSTS,
  PREVIEW_LAN_DEVICES,
  PREVIEW_PROTOCOLS,
} from "./data/previewData";
import { TrafficCanvas } from "./components/TrafficCanvas";
import { TimeScrubber } from "./components/TimeScrubber";
import { UsageView } from "./components/UsageView";
import { FirewallView } from "./components/FirewallView";
import { AlertsView } from "./components/AlertsView";
import { AlertToastStack } from "./components/AlertToastStack";
import { AskPromptStack } from "./components/AskPromptStack";
import { ConfirmDialog } from "./components/ConfirmDialog";
import { QuotaModal } from "./components/QuotaModal";
import { SettingsModal } from "./components/SettingsModal";
import { NetworkPicker } from "./components/NetworkPicker";
import {
  createDefaultUsageSelection,
  resolveUsageTimeRange,
  UsageCalendarBar,
  UsageDateSelection,
} from "./components/UsageCalendarBar";
import { ThingsView } from "./components/ThingsView";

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
    // Browser preview
  }
}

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

const FALLBACK_FIREWALL: FirewallSnapshot = {
  enabled: true,
  wfp_enforced: false,
  active_profile_id: 1,
  mode: "click_to_block",
  profiles: [
    { id: 1, name: "Home", mode: "click_to_block", is_active: true },
    { id: 2, name: "Public Wi-Fi", mode: "click_to_block", is_active: false },
    { id: 3, name: "Work", mode: "click_to_block", is_active: false },
  ],
  apps: PREVIEW_APPS.map((a) => ({
    app_id: a.id,
    exe_path: a.name,
    display_name: a.name,
    publisher: a.publisher,
    signature_status: a.verified ? "verified" : "unsigned",
    icon_data_url: null,
    is_blocked: a.blocked,
    is_active: true,
    bytes_in: a.bytesIn,
    bytes_out: a.bytesOut,
    recent_hosts: ["api.github.com", "storage.googleapis.com"],
  })),
};

const FALLBACK_NETWORKS: NetworkRecord[] = [
  {
    id: 1,
    network_key: "wifi:HomeWiFi_5G",
    display_name: "HomeWiFi_5G",
    group_name: "Home Network",
    effective_name: "Home Network",
    adapter_kind: "wifi",
    gateway_mac: null,
    is_current: true,
    total_bytes: 1_840_000_000,
  },
  {
    id: 2,
    network_key: "ethernet:Network 2",
    display_name: "Network 2",
    group_name: "Home Network",
    effective_name: "Home Network",
    adapter_kind: "ethernet",
    gateway_mac: null,
    is_current: false,
    total_bytes: 920_000_000,
  },
  {
    id: 3,
    network_key: "wifi:Mobile Hotspot",
    display_name: "Mobile Hotspot",
    group_name: null,
    effective_name: "Mobile Hotspot",
    adapter_kind: "wifi",
    gateway_mac: null,
    is_current: false,
    total_bytes: 145_000_000,
  },
];

const FALLBACK_ALERTS: AlertRecord[] = [
  {
    id: 1,
    created_at: new Date().toISOString(),
    severity: "info",
    kind: "first_network_access",
    title: "Brave Browser initiated its first network connection to api.github.com",
    detail: "Executable: C:\\Program Files\\BraveSoftware\\Brave-Browser\\Application\\brave.exe",
    app_id: 1,
    host_id: null,
    is_read: false,
  },
];

export function App() {
  const inTauri = isTauriRuntime();

  const [tab, setTab] = useState<MainTab>("graph");
  const [subFilter, setSubFilter] = useState<SubFilter>("apps");
  const [timeWindow, setTimeWindow] = useState<TimeWindow>("5m");
  const [scrubRange, setScrubRange] = useState<[number, number]>([0, 1]);
  const [theme, setTheme] = useState<"dark" | "light">("dark");
  const [menuOpen, setMenuOpen] = useState(false);
  const [isMaximized, setIsMaximized] = useState(false);
  const [confirmAction, setConfirmAction] = useState<null | "clear_history" | "clear_alerts">(null);
  const [actionNotice, setActionNotice] = useState<string | null>(null);
  const [lastLanScanAt, setLastLanScanAt] = useState<number | null>(null);
  const brandMenuRef = useRef<HTMLDivElement | null>(null);
  const headerDragAnchorRef = useRef<{ x: number; y: number } | null>(null);
  const lastHeaderClickRef = useRef<{ ts: number; x: number; y: number }>({ ts: 0, x: 0, y: 0 });
  const noticeTimerRef = useRef<number | null>(null);
  const [incognito, setIncognito] = useState(false);
  const [alertsSnoozed, setAlertsSnoozed] = useState(false);
  const [minimizeToTray, setMinimizeToTray] = useState(false);
  const [threatGuardEnabled, setThreatGuardEnabled] = useState(true);
  const [showHardware, setShowHardware] = useState<boolean>(() => {
    try {
      return window.localStorage.getItem("netpane_show_hw") === "1";
    } catch {
      return false;
    }
  });
  const [quotaModalOpen, setQuotaModalOpen] = useState(false);
  const [settingsModalOpen, setSettingsModalOpen] = useState(false);
  const [paused, setPaused] = useState(false);
  const [vtApiKey, setVtApiKey] = useState<string>(() => {
    try {
      return window.localStorage.getItem("netpane_vt_api_key") ?? "";
    } catch {
      return "";
    }
  });

  const [selectedAppId, setSelectedAppId] = useState<number | null>(null);
  const [selectedProtocol, setSelectedProtocol] = useState<string | null>(null);
  const [selectedPublisher, setSelectedPublisher] = useState<string | null>(null);

  const [usageScope, setUsageScope] = useState<NetworkScope>("all");
  const [usageDirection, setUsageDirection] = useState<TrafficDirection>("both");
  const [usageSelection, setUsageSelection] = useState<UsageDateSelection>(() =>
    createDefaultUsageSelection(),
  );
  const [selectedNetwork, setSelectedNetwork] = useState<string | null>(null);
  const [networks, setNetworks] = useState<NetworkRecord[]>(inTauri ? [] : FALLBACK_NETWORKS);
  const [lanDevices, setLanDevices] = useState<LanDeviceRecord[]>(() =>
    inTauri
      ? []
      : PREVIEW_LAN_DEVICES.map((d) => ({
          mac_addr: d.mac,
          ip_addr: d.ip,
          hostname: d.name,
          vendor: d.vendor,
          custom_name: null,
          device_kind: d.ip.endsWith(".1") ? "router" : "device",
          first_seen_at: new Date().toISOString(),
          last_seen_at: new Date().toISOString(),
          is_online: d.online,
        })),
  );
  const [scanningLan, setScanningLan] = useState(false);

  const [daemonStatus, setDaemonStatus] = useState<DaemonStatus | null>(null);
  const [graphSnap, setGraphSnap] = useState<GraphSnapshot | null>(null);
  const [usageSnap, setUsageSnap] = useState<UsageSummary | null>(null);
  const [firewallSnap, setFirewallSnap] = useState<FirewallSnapshot>(FALLBACK_FIREWALL);
  const [quotaStatus, setQuotaStatus] = useState<QuotaStatus | null>(null);
  const [alerts, setAlerts] = useState<AlertRecord[]>(inTauri ? [] : FALLBACK_ALERTS);
  const [toasts, setToasts] = useState<AlertRecord[]>([]);
  const [pendingPrompts, setPendingPrompts] = useState<PendingConnectionPrompt[]>([]);
  const seenAlertIdsRef = useRef<Set<number>>(new Set());
  const alertsInitializedRef = useRef(false);

  const [previewSamples, setPreviewSamples] = useState<GraphSample[]>(() =>
    createInitialSeries(110),
  );

  useEffect(() => {
    document.documentElement.dataset.theme = theme;
  }, [theme]);

  // Keep Maximize / Restore Down button icon in sync with actual Windows window state
  useEffect(() => {
    if (!inTauri) return;
    let unlisten: (() => void) | undefined;
    let active = true;

    void (async () => {
      try {
        const { getCurrentWindow } = await import("@tauri-apps/api/window");
        const win = getCurrentWindow();
        const initial = await win.isMaximized();
        if (active) setIsMaximized(initial);
        unlisten = await win.onResized(async () => {
          try {
            const max = await win.isMaximized();
            if (active) setIsMaximized(max);
          } catch {
            // Ignore resize check errors
          }
        });
      } catch {
        // Browser preview
      }
    })();

    return () => {
      active = false;
      if (unlisten) unlisten();
    };
  }, [inTauri]);

  // Close the Netpane brand menu on outside click or Escape key
  useEffect(() => {
    if (!menuOpen) return;
    const onPointerDown = (e: MouseEvent) => {
      if (brandMenuRef.current && !brandMenuRef.current.contains(e.target as Node)) {
        setMenuOpen(false);
      }
    };
    const onKeyDown = (e: KeyboardEvent) => {
      if (e.key === "Escape") setMenuOpen(false);
    };
    window.addEventListener("mousedown", onPointerDown);
    window.addEventListener("keydown", onKeyDown);
    return () => {
      window.removeEventListener("mousedown", onPointerDown);
      window.removeEventListener("keydown", onKeyDown);
    };
  }, [menuOpen]);

  // 4px drag threshold so single-click-and-drag moves the window without ever swallowing double-clicks
  useEffect(() => {
    const onMouseMove = (e: MouseEvent) => {
      const anchor = headerDragAnchorRef.current;
      if (!anchor) return;
      if ((e.buttons & 1) === 0) {
        headerDragAnchorRef.current = null;
        return;
      }
      if (Math.hypot(e.clientX - anchor.x, e.clientY - anchor.y) >= 4) {
        headerDragAnchorRef.current = null;
        void invokeWindowAction("drag");
      }
    };
    const onMouseUp = () => {
      headerDragAnchorRef.current = null;
    };
    window.addEventListener("mousemove", onMouseMove);
    window.addEventListener("mouseup", onMouseUp);
    return () => {
      window.removeEventListener("mousemove", onMouseMove);
      window.removeEventListener("mouseup", onMouseUp);
    };
  }, []);

  const flashNotice = useCallback((text: string) => {
    setActionNotice(text);
    if (noticeTimerRef.current !== null) {
      window.clearTimeout(noticeTimerRef.current);
    }
    noticeTimerRef.current = window.setTimeout(() => {
      setActionNotice(null);
      noticeTimerRef.current = null;
    }, 2600);
  }, []);

  const computeBaseRange = useCallback(() => {
    const endTs = Math.floor(Date.now() / 1000);
    const startTs = endTs - WINDOW_SECONDS[timeWindow];
    return { startTs, endTs };
  }, [timeWindow]);

  const refreshBackend = useCallback(async () => {
    if (!inTauri) return;
    const { startTs, endTs } = computeBaseRange();
    const { startTs: usageStart, endTs: usageEnd } = resolveUsageTimeRange(usageSelection);

    try {
      const [status, graph, usage, fw, dbAlerts, qStatus, netList, lanList, prompts] =
        await Promise.all([
          fetchDaemonStatus(),
          fetchGraphSnapshot({
            startTs,
            endTs,
            appId: selectedAppId,
            protocol: selectedProtocol,
            publisher: selectedPublisher,
            networkFilter: selectedNetwork,
          }),
          fetchUsageSummary({
            startTs: usageStart,
            endTs: usageEnd,
            scope: usageScope,
            direction: usageDirection,
            networkFilter: selectedNetwork,
          }),
          fetchFirewallState(),
          fetchAlerts(200),
          fetchQuotaStatus(),
          fetchNetworks(),
          fetchLanDevices(),
          fetchPendingPrompts(),
        ]);

      if (status) {
        setDaemonStatus(status);
        setIncognito(status.incognito_enabled);
        setAlertsSnoozed(status.alerts_snoozed);
        setThreatGuardEnabled(status.threat_guard_enabled);
      }
      if (graph) setGraphSnap(graph);
      if (usage) setUsageSnap(usage);
      if (fw) setFirewallSnap(fw);
      if (qStatus) setQuotaStatus(qStatus);
      if (netList) setNetworks(netList);
      if (lanList) setLanDevices(lanList);
      if (prompts) setPendingPrompts(prompts);

      if (dbAlerts) {
        setAlerts(dbAlerts);
        if (!alertsInitializedRef.current) {
          for (const a of dbAlerts) seenAlertIdsRef.current.add(a.id);
          alertsInitializedRef.current = true;
        } else {
          const fresh = dbAlerts.filter((a) => !seenAlertIdsRef.current.has(a.id));
          for (const a of fresh) seenAlertIdsRef.current.add(a.id);
          if (fresh.length > 0 && !(status?.alerts_snoozed ?? alertsSnoozed)) {
            setToasts((prev) => [...fresh.slice(0, 2), ...prev].slice(0, 3));
            for (const f of fresh.slice(0, 2)) {
              window.setTimeout(() => {
                setToasts((prev) => prev.filter((t) => t.id !== f.id));
              }, 6000);
            }
          }
        }
      }
    } catch {
      // Retain last good snapshot on transient IPC timeout
    }
  }, [
    inTauri,
    computeBaseRange,
    usageSelection,
    selectedNetwork,
    selectedAppId,
    selectedProtocol,
    selectedPublisher,
    usageScope,
    usageDirection,
    alertsSnoozed,
  ]);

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

    void refreshBackend();
    if (paused) return;

    const id = window.setInterval(() => {
      void refreshBackend();
    }, 1000);
    return () => window.clearInterval(id);
  }, [inTauri, paused, refreshBackend]);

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
    return PREVIEW_APPS.map((a) => ({
      app_id: a.id,
      exe_path: a.name,
      display_name: a.name,
      publisher: a.publisher,
      country_code: a.country,
      icon_data_url: null,
      bytes_in: a.bytesIn,
      bytes_out: a.bytesOut,
    }));
  }, [inTauri, graphSnap]);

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
    return PREVIEW_APPS.map((a) => ({
      publisher: a.publisher,
      app_count: 1,
      bytes_in: a.bytesIn,
      bytes_out: a.bytesOut,
    }));
  }, [inTauri, graphSnap]);

  const handleHeaderMouseDown = (e: React.MouseEvent<HTMLElement>) => {
    if (e.button !== 0) return;
    const target = e.target as HTMLElement;
    if (target.closest("button, .brand-menu, select, input, a")) return;

    const now = Date.now();
    const prev = lastHeaderClickRef.current;
    const isDouble =
      e.detail >= 2 ||
      (now - prev.ts < 360 && Math.hypot(e.clientX - prev.x, e.clientY - prev.y) < 10);

    if (isDouble) {
      lastHeaderClickRef.current = { ts: 0, x: 0, y: 0 };
      headerDragAnchorRef.current = null;
      e.preventDefault();
      void invokeWindowAction("maximize");
      return;
    }

    lastHeaderClickRef.current = { ts: now, x: e.clientX, y: e.clientY };
    headerDragAnchorRef.current = { x: e.clientX, y: e.clientY };
  };

  const handleToggleIncognito = async () => {
    const next = !incognito;
    setIncognito(next);
    setMenuOpen(false);
    await setIncognitoApi(next);
  };

  const handleToggleSnooze = async () => {
    const next = !alertsSnoozed;
    setAlertsSnoozed(next);
    await setAlertsSnoozedApi(next);
  };

  const handleToggleTrayClose = async () => {
    const next = !minimizeToTray;
    setMinimizeToTray(next);
    await setMinimizeToTrayApi(next);
  };

  const handleToggleThreatGuard = async () => {
    const next = !threatGuardEnabled;
    setThreatGuardEnabled(next);
    await setThreatGuardEnabledApi(next);
  };

  const handleToggleHardware = () => {
    setShowHardware((prev) => {
      const next = !prev;
      try {
        window.localStorage.setItem("netpane_show_hw", next ? "1" : "0");
      } catch {
        // Ignore storage errors
      }
      return next;
    });
  };

  const handleSaveVtApiKey = (key: string) => {
    setVtApiKey(key);
    try {
      window.localStorage.setItem("netpane_vt_api_key", key);
    } catch {
      // Ignore storage errors
    }
  };

  const handleVacuumDb = async () => {
    await vacuumDatabaseApi();
    await refreshBackend();
    flashNotice("Database compacted");
  };

  const executeClearHistory = async () => {
    setConfirmAction(null);
    setMenuOpen(false);
    setSettingsModalOpen(false);
    await clearHistoryApi();
    setGraphSnap(null);
    setUsageSnap(null);
    flashNotice("Traffic history cleared");
  };

  const executeClearAlerts = async () => {
    setConfirmAction(null);
    setAlerts([]);
    await clearAlertsApi();
    flashNotice("Security alerts cleared");
  };

  const handleExport = async (format: ExportFormat) => {
    const { startTs: uStart, endTs: uEnd } = resolveUsageTimeRange(usageSelection);
    const data = await exportUsageApi(uStart, uEnd, format, selectedNetwork);
    const suffix = selectedNetwork
      ? `-${selectedNetwork.toLowerCase().replace(/[^a-z0-9]+/g, "-")}`
      : "";
    const filename = `netpane-usage${suffix}.${format}`;
    if (data !== null) {
      triggerDownload(
        filename,
        data,
        format === "csv" ? "text/csv;charset=utf-8" : "application/json",
      );
      flashNotice(`Exported ${filename}`);
      return;
    }
    const fallback = JSON.stringify({ apps: activeApps, hosts: activeHosts }, null, 2);
    triggerDownload(filename, fallback, "application/json");
    flashNotice(`Exported ${filename}`);
  };

  const handleSetNetworkGroup = async (networkId: number, groupName: string | null) => {
    if (!inTauri) {
      setNetworks((prev) =>
        prev.map((n) =>
          n.id === networkId
            ? {
                ...n,
                group_name: groupName,
                effective_name: groupName ?? n.display_name,
              }
            : n,
        ),
      );
      return;
    }
    await setNetworkGroupApi(networkId, groupName);
    await refreshBackend();
  };

  const handleFirewallToggleEnabled = async (enabled: boolean) => {
    setFirewallSnap((prev) => ({ ...prev, enabled }));
    await setFirewallEnabledApi(enabled);
    void refreshBackend();
  };

  const handleFirewallModeChange = async (mode: FirewallMode) => {
    setFirewallSnap((prev) => ({ ...prev, mode }));
    await setFirewallModeApi(mode);
    void refreshBackend();
  };

  const handleSwitchProfile = async (profileId: number) => {
    setFirewallSnap((prev) => ({ ...prev, active_profile_id: profileId }));
    await switchFirewallProfileApi(profileId);
    void refreshBackend();
  };

  const handleCreateProfile = async (name: string, mode: FirewallMode) => {
    await createFirewallProfileApi(name, mode);
    void refreshBackend();
  };

  const handleToggleAppRule = async (appId: number, action: FirewallAction) => {
    setFirewallSnap((prev) => ({
      ...prev,
      apps: prev.apps.map((a) =>
        a.app_id === appId ? { ...a, is_blocked: action === "block" } : a,
      ),
    }));
    await setAppFirewallRuleApi(firewallSnap.active_profile_id, appId, action);
    void refreshBackend();
  };

  const handleSaveQuota = async (quota: UsageQuota) => {
    await saveQuotaApi(quota);
    void refreshBackend();
  };

  const handleScanLanNow = async () => {
    setScanningLan(true);
    try {
      const fresh = await scanLanNowApi();
      if (fresh) setLanDevices(fresh);
      setLastLanScanAt(Date.now());
      flashNotice(`Network scan complete (${fresh ? fresh.filter((d) => d.is_online).length : lanDevices.length} active)`);
    } finally {
      setScanningLan(false);
    }
  };

  const handleUpdateLanDevice = async (
    macAddr: string,
    customName: string | null,
    deviceKind: string | null,
  ) => {
    setLanDevices((prev) =>
      prev.map((d) =>
        d.mac_addr === macAddr
          ? { ...d, custom_name: customName, device_kind: deviceKind ?? d.device_kind }
          : d,
      ),
    );
    await updateLanDeviceApi(macAddr, customName, deviceKind);
    void refreshBackend();
  };

  const handleResolvePrompt = async (promptId: string, decision: AskDecision) => {
    setPendingPrompts((prev) => prev.filter((p) => p.prompt_id !== promptId));
    await resolvePendingPromptApi(promptId, decision);
    void refreshBackend();
  };

  const unreadAlerts = alerts.filter((a) => !a.is_read).length;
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
    if (firewallSnap.enabled && firewallSnap.mode === "lockdown") return "Lockdown";
    if (firewallSnap.enabled && firewallSnap.mode === "ask_to_connect") return "Ask to Connect";
    if (incognito) return "Incognito";
    if (!inTauri) return "Browser Preview";
    if (daemonStatus?.capture_mode === "elevated_etw") return "Live ETW";
    if (daemonStatus?.capture_mode === "standard_fallback") return "Live Monitor";
    return "Connecting...";
  })();

  const statusPillColor = (() => {
    if (firewallSnap.enabled && firewallSnap.mode === "lockdown") return "#f87171";
    if (firewallSnap.enabled && firewallSnap.mode === "ask_to_connect") return "#fbbf24";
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
      >
        <div className="topbar-left" ref={brandMenuRef}>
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
                  setMenuOpen(false);
                  void hideMainWindowApi();
                }}
              >
                <span className="menu-left">
                  <Minimize2 size={14} />
                  Hide Netpane
                </span>
              </button>
              <button
                type="button"
                onClick={() => {
                  setMenuOpen(false);
                  void toggleMiniGraphApi();
                }}
              >
                <span className="menu-left">
                  <PictureInPicture2 size={14} color="#38bdf8" />
                  Show Mini Viewer
                </span>
                <span className="menu-tag free">FREE</span>
              </button>

              <div className="menu-divider" />

              <button
                type="button"
                onClick={() => {
                  setTheme((t) => (t === "dark" ? "light" : "dark"));
                  setMenuOpen(false);
                }}
              >
                <span className="menu-left">
                  {theme === "dark" ? <Sun size={14} /> : <Moon size={14} />}
                  Theme: {theme === "dark" ? "Dark" : "Light"}
                </span>
              </button>
              <button type="button" onClick={() => void handleToggleSnooze()}>
                <span className="menu-left">
                  <BellOff size={14} />
                  Snooze Alerts
                </span>
                <span className={`menu-tag ${alertsSnoozed ? "on" : ""}`}>
                  {alertsSnoozed ? "ON" : "OFF"}
                </span>
              </button>
              <button type="button" onClick={() => void handleToggleIncognito()}>
                <span className="menu-left">
                  <EyeOff size={14} />
                  Incognito
                </span>
                <span className={`menu-tag ${incognito ? "on" : ""}`}>
                  {incognito ? "ON" : "OFF"}
                </span>
              </button>
              <button type="button" onClick={() => void handleToggleTrayClose()}>
                <span className="menu-left">
                  <Minimize2 size={14} />
                  Close to Tray
                </span>
                <span className={`menu-tag ${minimizeToTray ? "on" : ""}`}>
                  {minimizeToTray ? "ON" : "OFF"}
                </span>
              </button>

              <div className="menu-divider" />

              <button
                type="button"
                onClick={() => {
                  setMenuOpen(false);
                  setSettingsModalOpen(true);
                }}
              >
                <span className="menu-left">
                  <Settings size={14} />
                  Settings
                </span>
              </button>
              <button
                type="button"
                onClick={() => {
                  setMenuOpen(false);
                  setConfirmAction("clear_history");
                }}
              >
                <span className="menu-left">
                  <Trash2 size={14} />
                  Clear History...
                </span>
              </button>
              <button
                type="button"
                onClick={() => {
                  setMenuOpen(false);
                  void quitAppApi();
                }}
              >
                <span className="menu-left" style={{ color: "#f87171" }}>
                  <LogOut size={14} />
                  Exit
                </span>
                <span style={{ color: "var(--text-muted)", fontSize: 10.5 }}>
                  v{daemonStatus?.version ?? "0.1.0"}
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
              title="Minimize"
              onClick={() => void invokeWindowAction("minimize")}
            >
              <Minus size={14} />
            </button>
            <button
              type="button"
              className="win-btn"
              aria-label={isMaximized ? "Restore Down" : "Maximize"}
              title={isMaximized ? "Restore Down" : "Maximize"}
              onClick={() => void invokeWindowAction("maximize")}
            >
              {isMaximized ? (
                <svg
                  width="11"
                  height="11"
                  viewBox="0 0 11 11"
                  fill="none"
                  stroke="currentColor"
                  strokeWidth="1.2"
                  aria-hidden="true"
                >
                  <path d="M3 3V1.5H9.5V8H8" />
                  <rect x="1.5" y="3" width="6.5" height="6.5" />
                </svg>
              ) : (
                <Square size={11} />
              )}
            </button>
            <button
              type="button"
              className="win-btn close"
              aria-label="Close"
              title={minimizeToTray ? "Hide to System Tray" : "Close"}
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
                  ? `DB: ${daemonStatus.db_path} • Mode: ${daemonStatus.capture_mode} • WFP: ${daemonStatus.wfp_enforced}`
                  : "Running in browser preview"
              }
            >
              <span className="status-dot" />
              {statusPillLabel}
            </span>
          </div>
        </div>
      </header>

      {tab === "graph" && (
        <div className="subbar">
          <div style={{ display: "flex", alignItems: "center", gap: 8 }}>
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
            <div className="subbar-sep" />
            <NetworkPicker
              networks={networks}
              selectedNetwork={selectedNetwork}
              currentNetworkName={daemonStatus?.current_network_name ?? null}
              onSelectNetwork={setSelectedNetwork}
              onSetNetworkGroup={handleSetNetworkGroup}
            />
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

      {tab === "usage" && (
        <UsageCalendarBar
          selection={usageSelection}
          onChange={setUsageSelection}
          networks={networks}
          selectedNetwork={selectedNetwork}
          currentNetworkName={daemonStatus?.current_network_name ?? null}
          onSelectNetwork={setSelectedNetwork}
          onSetNetworkGroup={handleSetNetworkGroup}
        />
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
                          <span
                            style={{
                              overflow: "hidden",
                              textOverflow: "ellipsis",
                              whiteSpace: "nowrap",
                            }}
                          >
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
                        <span
                          style={{
                            overflow: "hidden",
                            textOverflow: "ellipsis",
                            whiteSpace: "nowrap",
                            paddingRight: 6,
                          }}
                        >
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
                        <span
                          style={{
                            overflow: "hidden",
                            textOverflow: "ellipsis",
                            whiteSpace: "nowrap",
                            paddingRight: 6,
                          }}
                        >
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
              topHostCountry={activeHosts[0]?.country_code ?? null}
              topHostIsLan={activeHosts[0]?.is_lan ?? false}
              showHardware={showHardware}
              cpuPercent={daemonStatus?.cpu_percent ?? 0}
              ramPercent={daemonStatus?.ram_percent ?? 0}
              ramUsedMb={daemonStatus?.ram_used_mb ?? 0}
              ramTotalMb={daemonStatus?.ram_total_mb ?? 0}
              onToggleHardware={handleToggleHardware}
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
            quotaStatus={quotaStatus}
            onScopeChange={setUsageScope}
            onDirectionChange={setUsageDirection}
            onExport={(fmt) => void handleExport(fmt)}
            onOpenQuota={() => setQuotaModalOpen(true)}
          />
        )}

        {tab === "graph" && (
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
            snapshot={firewallSnap}
            liveSamples={overviewSamples}
            bucketSecs={bucketSecs}
            windowSpanSecs={windowSpanSecs}
            baseStartTs={inTauri && graphSnap ? graphSnap.range.start_ts : startTs}
            baseEndTs={inTauri && graphSnap ? graphSnap.range.end_ts : endTs}
            paused={paused}
            vtApiKey={vtApiKey}
            onToggleEnabled={(en) => void handleFirewallToggleEnabled(en)}
            onModeChange={(m) => void handleFirewallModeChange(m)}
            onSwitchProfile={(id) => void handleSwitchProfile(id)}
            onCreateProfile={(name, mode) => void handleCreateProfile(name, mode)}
            onToggleAppRule={(appId, action) => void handleToggleAppRule(appId, action)}
            onCheckVirusTotal={(appId) => checkVirusTotalApi(appId, vtApiKey)}
            onOpenSettings={() => setSettingsModalOpen(true)}
          />
        )}

        {tab === "things" && (
          <ThingsView
            devices={lanDevices}
            currentNetworkName={daemonStatus?.current_network_name ?? null}
            activeNetwork={daemonStatus?.active_network ?? null}
            scanning={scanningLan}
            lastScannedAt={lastLanScanAt}
            onScanNow={() => void handleScanLanNow()}
            onUpdateDevice={handleUpdateLanDevice}
          />
        )}

        {tab === "alerts" && (
          <AlertsView
            alerts={alerts}
            onMarkAllRead={() => {
              setAlerts((prev) => prev.map((a) => ({ ...a, is_read: true })));
              void markAlertsReadApi([]);
              flashNotice("All alerts marked as read");
            }}
            onClearAlerts={() => setConfirmAction("clear_alerts")}
          />
        )}
      </main>

      <AskPromptStack
        prompts={pendingPrompts}
        onResolve={(id, decision) => void handleResolvePrompt(id, decision)}
      />

      <AlertToastStack
        toasts={toasts}
        onDismiss={(id) => setToasts((prev) => prev.filter((t) => t.id !== id))}
        onOpenAlerts={() => {
          setTab("alerts");
          setToasts([]);
        }}
      />

      {quotaModalOpen && (
        <QuotaModal
          status={quotaStatus}
          onClose={() => setQuotaModalOpen(false)}
          onSave={(q) => void handleSaveQuota(q)}
        />
      )}

      {settingsModalOpen && (
        <SettingsModal
          daemonStatus={daemonStatus}
          theme={theme}
          minimizeToTray={minimizeToTray}
          showHardware={showHardware}
          incognito={incognito}
          alertsSnoozed={alertsSnoozed}
          threatGuardEnabled={threatGuardEnabled}
          vtApiKey={vtApiKey}
          onClose={() => setSettingsModalOpen(false)}
          onToggleTheme={() => setTheme((t) => (t === "dark" ? "light" : "dark"))}
          onToggleMinimizeToTray={() => void handleToggleTrayClose()}
          onToggleShowHardware={handleToggleHardware}
          onToggleIncognito={() => void handleToggleIncognito()}
          onToggleSnooze={() => void handleToggleSnooze()}
          onToggleThreatGuard={() => void handleToggleThreatGuard()}
          onSaveVtApiKey={handleSaveVtApiKey}
          onVacuumDb={handleVacuumDb}
          onClearHistory={async () => setConfirmAction("clear_history")}
        />
      )}

      {confirmAction === "clear_history" && (
        <ConfirmDialog
          title="Clear all traffic history?"
          description="This permanently deletes all recorded bandwidth graphs, usage totals, and per-network history. Your Firewall rules, custom network group names, and Settings will stay safe. This action cannot be undone."
          confirmLabel="Clear History"
          onConfirm={() => void executeClearHistory()}
          onCancel={() => setConfirmAction(null)}
        />
      )}

      {confirmAction === "clear_alerts" && (
        <ConfirmDialog
          title="Clear all security alerts?"
          description="This permanently removes all saved notifications from your Alerts log. This action cannot be undone."
          confirmLabel="Clear Alerts"
          onConfirm={() => void executeClearAlerts()}
          onCancel={() => setConfirmAction(null)}
        />
      )}

      {actionNotice && (
        <div className="action-notice" role="status" aria-live="polite">
          {actionNotice}
        </div>
      )}
    </div>
  );
}
