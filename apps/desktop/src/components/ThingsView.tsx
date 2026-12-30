import { useMemo, useState } from "react";
import {
  Cable,
  Check,
  ChevronDown,
  ChevronUp,
  Cpu,
  Info,
  Laptop,
  Monitor,
  Pencil,
  Printer,
  RefreshCw,
  Router,
  Search,
  Smartphone,
  Tv,
  Wifi,
  X,
} from "lucide-react";
import { ActiveNetworkInfo, LanDeviceRecord } from "../api/netpaneApi";

interface ThingsViewProps {
  devices: LanDeviceRecord[];
  currentNetworkName: string | null;
  activeNetwork: ActiveNetworkInfo | null;
  scanning: boolean;
  lastScannedAt: number | null;
  onScanNow: () => void;
  onUpdateDevice: (
    macAddr: string,
    customName: string | null,
    deviceKind: string | null,
  ) => Promise<void>;
}

const DEVICE_KIND_OPTIONS: { value: string; label: string }[] = [
  { value: "router", label: "Router / Gateway" },
  { value: "computer", label: "PC / Laptop" },
  { value: "phone", label: "Phone / Tablet" },
  { value: "tv", label: "TV / Media" },
  { value: "printer", label: "Printer" },
  { value: "iot", label: "Smart Home / IoT" },
  { value: "device", label: "Other Device" },
];

function renderDeviceIcon(kind: string | null) {
  switch (kind) {
    case "router":
      return <Router size={16} color="#60a5fa" />;
    case "phone":
      return <Smartphone size={16} color="#a78bfa" />;
    case "computer":
      return <Laptop size={16} color="#4ade80" />;
    case "tv":
      return <Tv size={16} color="#facc15" />;
    case "printer":
      return <Printer size={16} color="#fb923c" />;
    case "iot":
      return <Cpu size={16} color="#38bdf8" />;
    default:
      return <Monitor size={16} color="var(--text-secondary)" />;
  }
}

function formatLastSeen(iso: string, isOnline: boolean): string {
  if (isOnline) return "Online now";
  const ts = Date.parse(iso);
  if (Number.isNaN(ts)) return "Offline";
  const diffSecs = Math.max(0, Math.floor((Date.now() - ts) / 1000));
  if (diffSecs < 60) return "Just now";
  if (diffSecs < 3600) return `${Math.floor(diffSecs / 60)}m ago`;
  if (diffSecs < 86_400) return `${Math.floor(diffSecs / 3600)}h ago`;
  return new Date(ts).toLocaleDateString([], { month: "short", day: "numeric" });
}

function formatScannedAgo(ts: number | null): string {
  if (!ts) return "Auto-scans every 45s";
  const diff = Math.max(0, Math.floor((Date.now() - ts) / 1000));
  if (diff < 15) return "Scanned just now";
  if (diff < 60) return `Scanned ${diff}s ago`;
  return `Scanned ${Math.floor(diff / 60)}m ago`;
}

function friendlyDeviceTitle(
  dev: LanDeviceRecord,
  gatewayIp: string | null | undefined,
  networkName: string | null,
): string {
  if (dev.custom_name && dev.custom_name.trim()) return dev.custom_name;
  if (dev.hostname && dev.hostname.trim()) return dev.hostname;
  if (dev.device_kind === "router" || (gatewayIp && dev.ip_addr === gatewayIp)) {
    return networkName ? `${networkName} (Gateway)` : "Gateway / Router";
  }
  if (dev.vendor && !dev.vendor.toLowerCase().includes("randomized")) {
    return dev.vendor;
  }
  return `Device ${dev.ip_addr}`;
}

export function ThingsView({
  devices,
  currentNetworkName,
  activeNetwork,
  scanning,
  lastScannedAt,
  onScanNow,
  onUpdateDevice,
}: ThingsViewProps) {
  const [search, setSearch] = useState("");
  const [statusFilter, setStatusFilter] = useState<"all" | "online" | "offline">("all");
  const [detailsOpen, setDetailsOpen] = useState(true);
  const [editingMac, setEditingMac] = useState<string | null>(null);
  const [draftName, setDraftName] = useState("");
  const [draftKind, setDraftKind] = useState("device");
  const [saving, setSaving] = useState(false);

  const onlineCount = useMemo(() => devices.filter((d) => d.is_online).length, [devices]);
  const offlineCount = devices.length - onlineCount;
  const gatewayIp = activeNetwork?.gateway_ip ?? null;
  const displayNetworkName = activeNetwork?.network_name ?? currentNetworkName ?? "Local Network";

  const filtered = useMemo(() => {
    const q = search.trim().toLowerCase();
    return devices.filter((dev) => {
      if (statusFilter === "online" && !dev.is_online) return false;
      if (statusFilter === "offline" && dev.is_online) return false;
      if (!q) return true;
      const title = friendlyDeviceTitle(dev, gatewayIp, displayNetworkName).toLowerCase();
      return (
        title.includes(q) ||
        (dev.custom_name?.toLowerCase().includes(q) ?? false) ||
        (dev.hostname?.toLowerCase().includes(q) ?? false) ||
        (dev.vendor?.toLowerCase().includes(q) ?? false) ||
        dev.ip_addr.toLowerCase().includes(q) ||
        dev.mac_addr.toLowerCase().includes(q)
      );
    });
  }, [devices, search, statusFilter, gatewayIp, displayNetworkName]);

  const startEdit = (dev: LanDeviceRecord) => {
    setEditingMac(dev.mac_addr);
    setDraftName(dev.custom_name ?? dev.hostname ?? "");
    setDraftKind(dev.device_kind ?? "device");
  };

  const commitEdit = async (macAddr: string) => {
    setSaving(true);
    try {
      await onUpdateDevice(macAddr, draftName.trim() || null, draftKind);
      setEditingMac(null);
    } finally {
      setSaving(false);
    }
  };

  const ipDisplay = activeNetwork?.ipv4_addr
    ? activeNetwork.prefix_len
      ? `${activeNetwork.ipv4_addr} / ${activeNetwork.prefix_len}`
      : activeNetwork.ipv4_addr
    : "—";

  const adapterTypeText = (() => {
    const kind = activeNetwork?.adapter_kind;
    const base =
      kind === "wifi"
        ? "Wi-Fi"
        : kind === "ethernet"
          ? "Ethernet"
          : kind === "cellular"
            ? "Cellular"
            : activeNetwork?.adapter_name || "Network";
    return activeNetwork?.link_speed_mbps
      ? `${base} • ${activeNetwork.link_speed_mbps} Mbps`
      : base;
  })();

  return (
    <div className="things-page">
      {/* Top toolbar matching GlassWire's clean Things bar */}
      <div className="fw-toolbar">
        <div style={{ display: "flex", alignItems: "center", gap: 8 }}>
          <div className="pill-group">
            <button
              type="button"
              className={`pill-btn ${statusFilter === "online" ? "active" : ""}`}
              onClick={() => setStatusFilter("online")}
            >
              Active ({onlineCount})
            </button>
            <button
              type="button"
              className={`pill-btn ${statusFilter === "all" ? "active" : ""}`}
              onClick={() => setStatusFilter("all")}
            >
              All ({devices.length})
            </button>
            {offlineCount > 0 && (
              <button
                type="button"
                className={`pill-btn ${statusFilter === "offline" ? "active" : ""}`}
                onClick={() => setStatusFilter("offline")}
              >
                Offline ({offlineCount})
              </button>
            )}
          </div>
          <div className="search-box compact">
            <Search size={12} color="var(--text-muted)" />
            <input
              type="text"
              placeholder="Search devices..."
              value={search}
              onChange={(e) => setSearch(e.target.value)}
            />
          </div>
        </div>

        <div style={{ display: "flex", alignItems: "center", gap: 10 }}>
          <span className="things-scan-meta">{formatScannedAgo(lastScannedAt)}</span>
          <button
            type="button"
            className="things-scan-btn"
            disabled={scanning}
            onClick={onScanNow}
            title="Actively sweep your local subnet via ARP"
          >
            <RefreshCw size={13} className={scanning ? "spin-icon" : ""} />
            <span>{scanning ? "Scanning..." : "Scan Now"}</span>
          </button>
        </div>
      </div>

      {/* Collapsible Connected Network Information Card (100% Free & Unblurred!) */}
      <div className="net-info-card">
        <button
          type="button"
          className="net-info-head"
          onClick={() => setDetailsOpen((o) => !o)}
          aria-expanded={detailsOpen}
        >
          <span className="net-info-title">
            {activeNetwork?.adapter_kind === "ethernet" ? (
              <Cable size={16} color="#60a5fa" />
            ) : (
              <Wifi size={16} color="#60a5fa" />
            )}
            <span>{displayNetworkName}</span>
            <span className="things-stat-pill online">● Connected</span>
          </span>
          <span className="net-info-toggle">
            <span>{detailsOpen ? "Hide details" : "Show details"}</span>
            {detailsOpen ? <ChevronUp size={15} /> : <ChevronDown size={15} />}
          </span>
        </button>

        {detailsOpen && (
          <div className="net-info-grid">
            <div className="net-info-col">
              <div className="net-info-row">
                <span className="net-info-key">Description:</span>
                <span className="net-info-val">
                  {activeNetwork?.adapter_description || "Detecting network adapter..."}
                </span>
              </div>
              <div className="net-info-row">
                <span className="net-info-key">MAC:</span>
                <span className="net-info-val tabular things-mac">
                  {activeNetwork?.mac_addr || "—"}
                </span>
              </div>
              <div className="net-info-row">
                <span className="net-info-key">DNS Servers:</span>
                <span className="net-info-val tabular">
                  {activeNetwork && activeNetwork.dns_servers.length > 0
                    ? activeNetwork.dns_servers.join(", ")
                    : "—"}
                </span>
              </div>
            </div>

            <div className="net-info-col">
              <div className="net-info-row">
                <span className="net-info-key">IP Addresses:</span>
                <span className="net-info-val tabular">
                  {ipDisplay}
                  {activeNetwork?.ipv6_addr ? ` • ${activeNetwork.ipv6_addr}` : ""}
                </span>
              </div>
              <div className="net-info-row">
                <span className="net-info-key">Gateway:</span>
                <span className="net-info-val tabular">
                  {activeNetwork?.gateway_ip || "—"}
                </span>
              </div>
              <div className="net-info-row">
                <span className="net-info-key">Connection:</span>
                <span className="net-info-val tabular">{adapterTypeText}</span>
              </div>
            </div>
          </div>
        )}
      </div>

      {/* Connected Devices Table */}
      <div className="fw-table-scroll subtle-scroll">
        <table className="fw-table">
          <thead>
            <tr>
              <th>Device</th>
              <th style={{ width: 135 }}>IP Address</th>
              <th style={{ width: 165 }}>MAC Address</th>
              <th style={{ width: 220 }}>Vendor / Details</th>
              <th style={{ width: 115 }}>Status</th>
              <th style={{ width: 52 }} />
            </tr>
          </thead>
          <tbody>
            {filtered.map((dev) => {
              const isEditing = editingMac === dev.mac_addr;
              const primaryLabel = friendlyDeviceTitle(dev, gatewayIp, displayNetworkName);
              const subLabel =
                dev.custom_name && dev.hostname && dev.custom_name !== dev.hostname
                  ? dev.hostname
                  : null;
              const isRandomized = dev.vendor?.toLowerCase().includes("randomized") ?? false;

              return (
                <tr key={dev.mac_addr} className="fw-row">
                  <td>
                    {isEditing ? (
                      <div className="things-edit-row">
                        <select
                          aria-label="Device category"
                          value={draftKind}
                          onChange={(e) => setDraftKind(e.target.value)}
                        >
                          {DEVICE_KIND_OPTIONS.map((opt) => (
                            <option key={opt.value} value={opt.value}>
                              {opt.label}
                            </option>
                          ))}
                        </select>
                        <input
                          type="text"
                          placeholder="Friendly name (e.g. My Phone)"
                          value={draftName}
                          autoFocus
                          onChange={(e) => setDraftName(e.target.value)}
                          onKeyDown={(e) => {
                            if (e.key === "Enter") void commitEdit(dev.mac_addr);
                            if (e.key === "Escape") setEditingMac(null);
                          }}
                        />
                        <button
                          type="button"
                          className="net-save-btn"
                          disabled={saving}
                          title="Save label"
                          onClick={() => void commitEdit(dev.mac_addr)}
                        >
                          <Check size={13} />
                        </button>
                        <button
                          type="button"
                          className="net-reset-btn"
                          title="Cancel (Esc)"
                          onClick={() => setEditingMac(null)}
                        >
                          <X size={13} />
                        </button>
                      </div>
                    ) : (
                      <div className="things-dev-cell">
                        <span className="things-dev-ico">
                          {renderDeviceIcon(dev.device_kind)}
                        </span>
                        <div className="things-dev-names">
                          <span className="things-dev-primary">{primaryLabel}</span>
                          {subLabel && <span className="things-dev-sub">{subLabel}</span>}
                        </div>
                      </div>
                    )}
                  </td>
                  <td className="tabular">{dev.ip_addr}</td>
                  <td className="tabular things-mac">{dev.mac_addr}</td>
                  <td style={{ color: "var(--text-secondary)" }}>
                    <span className="things-vendor-cell">
                      <span>{dev.vendor ?? "Unknown"}</span>
                      {isRandomized && (
                        <span
                          className="things-info-ico"
                          title="Modern phones generate a random privacy MAC address on Wi-Fi and hotspots, so the phone brand cannot be read from the MAC. Click the pencil icon to label it."
                        >
                          <Info size={12} />
                        </span>
                      )}
                    </span>
                  </td>
                  <td>
                    <span className={`things-status ${dev.is_online ? "online" : "offline"}`}>
                      <span className="things-dot" />
                      {formatLastSeen(dev.last_seen_at, dev.is_online)}
                    </span>
                  </td>
                  <td style={{ textAlign: "right" }}>
                    {!isEditing && (
                      <button
                        type="button"
                        className="things-edit-btn"
                        title="Rename device or change icon"
                        onClick={() => startEdit(dev)}
                      >
                        <Pencil size={13} />
                      </button>
                    )}
                  </td>
                </tr>
              );
            })}

            {filtered.length === 0 && (
              <tr>
                <td
                  colSpan={6}
                  style={{ textAlign: "center", padding: 32, color: "var(--text-muted)" }}
                >
                  {devices.length === 0
                    ? "No devices discovered yet. Click Scan Now to sweep your local network."
                    : "No matching devices found."}
                </td>
              </tr>
            )}
          </tbody>
        </table>
      </div>
    </div>
  );
}
