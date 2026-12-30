import { useMemo, useState } from "react";
import {
  Check,
  Cpu,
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
import { LanDeviceRecord } from "../api/netpaneApi";

interface ThingsViewProps {
  devices: LanDeviceRecord[];
  currentNetworkName: string | null;
  scanning: boolean;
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

export function ThingsView({
  devices,
  currentNetworkName,
  scanning,
  onScanNow,
  onUpdateDevice,
}: ThingsViewProps) {
  const [search, setSearch] = useState("");
  const [statusFilter, setStatusFilter] = useState<"all" | "online" | "offline">("all");
  const [editingMac, setEditingMac] = useState<string | null>(null);
  const [draftName, setDraftName] = useState("");
  const [draftKind, setDraftKind] = useState("device");
  const [saving, setSaving] = useState(false);

  const onlineCount = useMemo(() => devices.filter((d) => d.is_online).length, [devices]);
  const offlineCount = devices.length - onlineCount;

  const filtered = useMemo(() => {
    const q = search.trim().toLowerCase();
    return devices.filter((dev) => {
      if (statusFilter === "online" && !dev.is_online) return false;
      if (statusFilter === "offline" && dev.is_online) return false;
      if (!q) return true;
      return (
        (dev.custom_name?.toLowerCase().includes(q) ?? false) ||
        (dev.hostname?.toLowerCase().includes(q) ?? false) ||
        (dev.vendor?.toLowerCase().includes(q) ?? false) ||
        dev.ip_addr.toLowerCase().includes(q) ||
        dev.mac_addr.toLowerCase().includes(q)
      );
    });
  }, [devices, search, statusFilter]);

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

  return (
    <div className="things-page">
      <div className="things-hero">
        <div className="things-hero-left">
          <div className="things-title-row">
            <Wifi size={16} color="#60a5fa" />
            <span className="things-title">
              {currentNetworkName ?? "Local Network"}
            </span>
            <span className="things-stat-pill online">● {onlineCount} Online</span>
            <span className="things-stat-pill">{offlineCount} Offline</span>
          </div>
          <p className="things-subtitle">
            Devices discovered on your local subnet via ARP + offline IEEE OUI vendor lookup. Click
            any device to label it.
          </p>
        </div>

        <button
          type="button"
          className="things-scan-btn"
          disabled={scanning}
          onClick={onScanNow}
        >
          <RefreshCw size={13} className={scanning ? "spin-icon" : ""} />
          <span>{scanning ? "Scanning Subnet..." : "Scan Now"}</span>
        </button>
      </div>

      <div className="fw-toolbar">
        <div className="search-box">
          <Search size={13} color="var(--text-muted)" />
          <input
            type="text"
            placeholder="Search device name, IP, MAC, or vendor..."
            value={search}
            onChange={(e) => setSearch(e.target.value)}
          />
        </div>
        <div className="pill-group">
          <button
            type="button"
            className={`pill-btn ${statusFilter === "all" ? "active" : ""}`}
            onClick={() => setStatusFilter("all")}
          >
            All ({devices.length})
          </button>
          <button
            type="button"
            className={`pill-btn ${statusFilter === "online" ? "active" : ""}`}
            onClick={() => setStatusFilter("online")}
          >
            Online ({onlineCount})
          </button>
          <button
            type="button"
            className={`pill-btn ${statusFilter === "offline" ? "active" : ""}`}
            onClick={() => setStatusFilter("offline")}
          >
            Offline ({offlineCount})
          </button>
        </div>
      </div>

      <div className="fw-table-scroll subtle-scroll">
        <table className="fw-table">
          <thead>
            <tr>
              <th>Device</th>
              <th style={{ width: 140 }}>IP Address</th>
              <th style={{ width: 165 }}>MAC Address</th>
              <th style={{ width: 185 }}>Vendor</th>
              <th style={{ width: 120 }}>Status</th>
              <th style={{ width: 54 }} />
            </tr>
          </thead>
          <tbody>
            {filtered.map((dev) => {
              const isEditing = editingMac === dev.mac_addr;
              const primaryLabel =
                dev.custom_name || dev.hostname || dev.vendor || `Device ${dev.ip_addr}`;
              const subLabel =
                dev.custom_name && dev.hostname && dev.custom_name !== dev.hostname
                  ? dev.hostname
                  : null;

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
                          title="Cancel"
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
                    {dev.vendor ?? "Unknown"}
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
                        title="Rename or change icon"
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
