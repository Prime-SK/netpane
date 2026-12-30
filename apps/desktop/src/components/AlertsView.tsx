import { useMemo, useState } from "react";
import { AlertTriangle, CheckCheck, Search, ShieldAlert, Trash2 } from "lucide-react";
import { AlertRecord } from "../api/netpaneApi";

interface AlertsViewProps {
  alerts: AlertRecord[];
  onMarkAllRead: () => void;
  onClearAlerts: () => void;
}

type AlertFilter = "important" | "logs" | "all";

function formatDayGroup(iso: string): string {
  const date = new Date(iso);
  if (Number.isNaN(date.getTime())) return "Recent";
  const now = new Date();
  const startToday = new Date(now.getFullYear(), now.getMonth(), now.getDate()).getTime();
  const startRow = new Date(date.getFullYear(), date.getMonth(), date.getDate()).getTime();
  const diffDays = Math.round((startToday - startRow) / 86_400_000);
  if (diffDays === 0) return "Today";
  if (diffDays === 1) return "Yesterday";
  return date.toLocaleDateString([], { day: "numeric", month: "long" });
}

function formatTimeShort(iso: string): string {
  const date = new Date(iso);
  if (Number.isNaN(date.getTime())) return "";
  return date.toLocaleTimeString([], { hour: "numeric", minute: "2-digit" });
}

function kindLabel(kind: string): string {
  switch (kind) {
    case "first_network_access":
      return "First network activity";
    case "app_binary_changed":
      return "Binary integrity monitor";
    case "hosts_file_changed":
      return "Hosts file monitor";
    case "dns_config_changed":
      return "DNS settings monitor";
    case "proxy_config_changed":
      return "Proxy settings monitor";
    case "bandwidth_quota_warning":
      return "Bandwidth quota";
    case "unknown_lan_device":
      return "New LAN device";
    case "arp_spoofing_detected":
      return "ARP spoofing guard";
    case "evil_twin_wifi":
      return "Evil Twin Wi-Fi guard";
    case "suspicious_host":
      return "Threat list guard";
    default:
      return "Security monitor";
  }
}

export function AlertsView({ alerts, onMarkAllRead, onClearAlerts }: AlertsViewProps) {
  const [filter, setFilter] = useState<AlertFilter>("all");
  const [search, setSearch] = useState("");

  const filtered = useMemo(() => {
    const q = search.trim().toLowerCase();
    return alerts.filter((a) => {
      if (filter === "important" && a.severity === "info" && a.kind !== "first_network_access") {
        return false;
      }
      if (filter === "logs" && a.severity !== "info") {
        return false;
      }
      if (!q) return true;
      return (
        a.title.toLowerCase().includes(q) ||
        a.detail.toLowerCase().includes(q) ||
        kindLabel(a.kind).toLowerCase().includes(q)
      );
    });
  }, [alerts, filter, search]);

  const grouped = useMemo(() => {
    const map = new Map<string, AlertRecord[]>();
    for (const item of filtered) {
      const group = formatDayGroup(item.created_at);
      const list = map.get(group) ?? [];
      list.push(item);
      map.set(group, list);
    }
    return Array.from(map.entries());
  }, [filtered]);

  return (
    <div className="alerts-page">
      <div className="subbar">
        <div className="pill-group">
          <button
            type="button"
            className={`pill-btn ${filter === "important" ? "active" : ""}`}
            onClick={() => setFilter("important")}
          >
            Important
          </button>
          <button
            type="button"
            className={`pill-btn ${filter === "logs" ? "active" : ""}`}
            onClick={() => setFilter("logs")}
          >
            Logs
          </button>
          <button
            type="button"
            className={`pill-btn ${filter === "all" ? "active" : ""}`}
            onClick={() => setFilter("all")}
          >
            All ({alerts.length})
          </button>
        </div>

        <div style={{ display: "flex", alignItems: "center", gap: 8 }}>
          <div className="search-box compact">
            <Search size={12} color="var(--text-muted)" />
            <input
              type="text"
              placeholder="Filter alerts..."
              value={search}
              onChange={(e) => setSearch(e.target.value)}
            />
          </div>
          <button type="button" className="scale-badge" onClick={onMarkAllRead}>
            <span style={{ display: "inline-flex", alignItems: "center", gap: 5 }}>
              <CheckCheck size={12} />
              Mark read
            </span>
          </button>
          <button type="button" className="scale-badge" onClick={onClearAlerts}>
            <span style={{ display: "inline-flex", alignItems: "center", gap: 5 }}>
              <Trash2 size={12} />
              Clear
            </span>
          </button>
        </div>
      </div>

      <div className="alerts-scroll subtle-scroll">
        {grouped.length === 0 && (
          <div style={{ textAlign: "center", padding: 48, color: "var(--text-muted)" }}>
            No security or network alerts recorded yet.
          </div>
        )}

        {grouped.map(([day, items]) => (
          <section key={day} className="alert-day-group">
            <h3 className="alert-day-heading">{day}</h3>
            <div className="alert-card">
              {items.map((item) => (
                <div key={item.id} className={`alert-row ${item.is_read ? "read" : ""}`}>
                  <div className="alert-row-left">
                    {item.kind === "first_network_access" ? (
                      <span className="alert-circle-badge new">NEW</span>
                    ) : item.severity === "critical" ? (
                      <span className="alert-circle-badge crit">
                        <ShieldAlert size={14} />
                      </span>
                    ) : (
                      <span className="alert-circle-badge warn">
                        <AlertTriangle size={14} />
                      </span>
                    )}
                    <div className="alert-copy">
                      <div className="alert-title">{item.title}</div>
                      <div className="alert-detail">{item.detail}</div>
                    </div>
                  </div>
                  <div className="alert-meta tabular">
                    <div>{kindLabel(item.kind)}</div>
                    <div>{formatTimeShort(item.created_at)}</div>
                  </div>
                </div>
              ))}
            </div>
          </section>
        ))}
      </div>
    </div>
  );
}
