import { LanDeviceItem } from "../data/previewData";

export function ThingsView({ devices }: { devices: LanDeviceItem[] }) {
  return (
    <div className="page-wrap subtle-scroll">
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
