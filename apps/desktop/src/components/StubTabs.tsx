import { Flame, ShieldCheck } from "lucide-react";
import {
  AlertItem,
  AppEntry,
  formatBytes,
  LanDeviceItem,
} from "../data/previewData";

export function FirewallView({
  apps,
  mode,
  onModeChange,
  onToggleBlock,
}: {
  apps: AppEntry[];
  mode: "click_to_block" | "ask_to_connect" | "lockdown";
  onModeChange: (m: "click_to_block" | "ask_to_connect" | "lockdown") => void;
  onToggleBlock: (id: number) => void;
}) {
  return (
    <div className="page-wrap">
      <div
        style={{
          display: "flex",
          justifyContent: "space-between",
          alignItems: "center",
          marginBottom: 14,
        }}
      >
        <div>
          <h2 style={{ fontSize: 15, marginBottom: 4 }}>Firewall Protection (WFP Engine — Phase 2)</h2>
          <p style={{ color: "var(--text-secondary)", fontSize: 12 }}>
            One-click app blocking, profiles, Ask to Connect, and Lockdown Mode — zero paywalls.
          </p>
        </div>
        <div className="pill-group">
          <button
            type="button"
            className={`pill-btn ${mode === "click_to_block" ? "active" : ""}`}
            onClick={() => onModeChange("click_to_block")}
          >
            Click to Block
          </button>
          <button
            type="button"
            className={`pill-btn ${mode === "ask_to_connect" ? "active" : ""}`}
            onClick={() => onModeChange("ask_to_connect")}
          >
            Ask to Connect
          </button>
          <button
            type="button"
            className={`pill-btn ${mode === "lockdown" ? "active" : ""}`}
            onClick={() => onModeChange("lockdown")}
          >
            Lockdown
          </button>
        </div>
      </div>

      <table className="card-table">
        <thead>
          <tr>
            <th>Application</th>
            <th>Publisher</th>
            <th>Traffic</th>
            <th>Status</th>
          </tr>
        </thead>
        <tbody>
          {apps.map((app) => (
            <tr key={app.id}>
              <td>{app.name}</td>
              <td style={{ color: "var(--text-secondary)" }}>
                {app.publisher} {app.verified ? "✓" : ""}
              </td>
              <td className="tabular">{formatBytes(app.bytesIn + app.bytesOut)}</td>
              <td>
                <button
                  type="button"
                  className={`fw-toggle ${app.blocked ? "blocked" : "allowed"}`}
                  onClick={() => onToggleBlock(app.id)}
                >
                  {app.blocked ? <Flame size={13} /> : <ShieldCheck size={13} />}
                  {app.blocked ? "Blocked" : "Allowed"}
                </button>
              </td>
            </tr>
          ))}
        </tbody>
      </table>
    </div>
  );
}

export function ThingsView({ devices }: { devices: LanDeviceItem[] }) {
  return (
    <div className="page-wrap">
      <h2 style={{ fontSize: 15, marginBottom: 4 }}>Things — Local Network Devices (Phase 3)</h2>
      <p style={{ color: "var(--text-secondary)", fontSize: 12, marginBottom: 14 }}>
        Discovers devices on your Wi-Fi / LAN using ARP, mDNS, and SSDP with offline vendor lookup.
      </p>
      <table className="card-table">
        <thead>
          <tr>
            <th>Device</th>
            <th>IP Address</th>
            <th>MAC Address</th>
            <th>Vendor</th>
            <th>State</th>
          </tr>
        </thead>
        <tbody>
          {devices.map((dev) => (
            <tr key={dev.mac}>
              <td>{dev.name}</td>
              <td className="tabular">{dev.ip}</td>
              <td className="tabular" style={{ color: "var(--text-secondary)" }}>
                {dev.mac}
              </td>
              <td>{dev.vendor}</td>
              <td style={{ color: dev.online ? "var(--success)" : "var(--text-muted)" }}>
                {dev.online ? "Online" : "Offline"}
              </td>
            </tr>
          ))}
        </tbody>
      </table>
    </div>
  );
}

export function AlertsView({
  alerts,
  onMarkAllRead,
}: {
  alerts: AlertItem[];
  onMarkAllRead: () => void;
}) {
  return (
    <div className="page-wrap">
      <div
        style={{
          display: "flex",
          justifyContent: "space-between",
          alignItems: "center",
          marginBottom: 14,
        }}
      >
        <div>
          <h2 style={{ fontSize: 15, marginBottom: 4 }}>Security & Network Alerts</h2>
          <p style={{ color: "var(--text-secondary)", fontSize: 12 }}>
            Unlimited local alert history — new apps, binary changes, DNS changes, and LAN events.
          </p>
        </div>
        <button type="button" className="pill-btn active" onClick={onMarkAllRead}>
          Mark all read
        </button>
      </div>

      <table className="card-table">
        <thead>
          <tr>
            <th>Time</th>
            <th>Severity</th>
            <th>Event</th>
            <th>Details</th>
          </tr>
        </thead>
        <tbody>
          {alerts.map((a) => (
            <tr key={a.id} style={{ opacity: a.read ? 0.65 : 1 }}>
              <td className="tabular" style={{ color: "var(--text-secondary)", whiteSpace: "nowrap" }}>
                {a.time}
              </td>
              <td style={{ textTransform: "uppercase", fontSize: 11, fontWeight: 700 }}>
                {a.severity}
              </td>
              <td>{a.title}</td>
              <td style={{ color: "var(--text-secondary)" }}>{a.detail}</td>
            </tr>
          ))}
        </tbody>
      </table>
    </div>
  );
}
