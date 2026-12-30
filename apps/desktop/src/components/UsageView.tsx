import { useState } from "react";
import { AppWindow, BellPlus, Download, Globe, Home } from "lucide-react";
import {
  AppUsageRow,
  ExportFormat,
  HostUsageRow,
  NetworkScope,
  ProtocolUsageRow,
  QuotaStatus,
  TrafficDirection,
} from "../api/netpaneApi";
import { formatBytes } from "../data/previewData";

interface UsageViewProps {
  totalIn: number;
  totalOut: number;
  lanIn: number;
  lanOut: number;
  wanIn: number;
  wanOut: number;
  apps: AppUsageRow[];
  hosts: HostUsageRow[];
  protocols: ProtocolUsageRow[];
  scope: NetworkScope;
  direction: TrafficDirection;
  quotaStatus: QuotaStatus | null;
  onScopeChange: (s: NetworkScope) => void;
  onDirectionChange: (d: TrafficDirection) => void;
  onExport: (format: ExportFormat) => void;
  onOpenQuota: () => void;
}

const DEFAULT_ROWS = 18;

export function UsageView({
  totalIn,
  totalOut,
  lanIn,
  lanOut,
  wanIn,
  wanOut,
  apps,
  hosts,
  protocols,
  scope,
  direction,
  quotaStatus,
  onScopeChange,
  onDirectionChange,
  onExport,
  onOpenQuota,
}: UsageViewProps) {
  const [expandApps, setExpandApps] = useState(false);
  const [expandHosts, setExpandHosts] = useState(false);
  const [expandProtos, setExpandProtos] = useState(false);

  const grandTotal = Math.max(1, totalIn + totalOut);
  const inDeg = (totalIn / grandTotal) * 360;

  const lanTotal = lanIn + lanOut;
  const wanTotal = wanIn + wanOut;
  const maxBar = Math.max(1, lanIn, lanOut, wanIn, wanOut);

  const maxApp = Math.max(1, ...apps.map((a) => a.bytes_in + a.bytes_out));
  const maxHost = Math.max(1, ...hosts.map((h) => h.bytes_in + h.bytes_out));
  const maxProto = Math.max(1, ...protocols.map((p) => p.bytes_in + p.bytes_out));

  const visibleApps = expandApps ? apps : apps.slice(0, DEFAULT_ROWS);
  const visibleHosts = expandHosts ? hosts : hosts.slice(0, DEFAULT_ROWS);
  const visibleProtos = expandProtos ? protocols : protocols.slice(0, DEFAULT_ROWS);

  const barHeight = (val: number) =>
    val === 0 ? 4 : Math.max(6, Math.round((val / maxBar) * 116));

  const renderDualBar = (bIn: number, bOut: number, max: number) => {
    const inPct = (bIn / max) * 100;
    const outPct = (bOut / max) * 100;
    return (
      <div className="usage-bar-track">
        <div style={{ width: `${inPct}%`, background: "var(--wave-in)" }} />
        <div style={{ width: `${outPct}%`, background: "var(--wave-out)" }} />
      </div>
    );
  };

  return (
    <div className="usage-layout">
      <div className="usage-summary-col">
        <div style={{ width: "100%" }}>
          <div style={{ display: "flex", gap: 5, marginBottom: 14 }}>
            <select
              aria-label="Network scope"
              className="scale-badge"
              style={{ flex: 1, minWidth: 0 }}
              value={scope}
              onChange={(e) => onScopeChange(e.target.value as NetworkScope)}
            >
              <option value="all">All</option>
              <option value="wan">WAN</option>
              <option value="lan">LAN</option>
            </select>
            <select
              aria-label="Traffic direction"
              className="scale-badge"
              style={{ flex: 1, minWidth: 0 }}
              value={direction}
              onChange={(e) => onDirectionChange(e.target.value as TrafficDirection)}
            >
              <option value="both">↓↑</option>
              <option value="incoming">↓ In</option>
              <option value="outgoing">↑ Out</option>
            </select>
            <button
              type="button"
              className="scale-badge"
              title={
                quotaStatus?.quota
                  ? `Data Cap: ${quotaStatus.percent_used}% used`
                  : "Set Bandwidth Data Cap & Alert"
              }
              style={
                quotaStatus?.quota?.enabled
                  ? { borderColor: "var(--accent-blue)", color: "#93c5fd" }
                  : undefined
              }
              onClick={onOpenQuota}
            >
              <BellPlus size={13} />
            </button>
          </div>

          <div style={{ textAlign: "center" }}>
            <div
              style={{
                width: 128,
                height: 128,
                borderRadius: "50%",
                background: `conic-gradient(var(--wave-in) 0deg ${inDeg}deg, var(--wave-out) ${inDeg}deg 360deg)`,
                display: "flex",
                alignItems: "center",
                justifyContent: "center",
                margin: "4px auto 14px",
              }}
            >
              <div
                style={{
                  width: 110,
                  height: 110,
                  borderRadius: "50%",
                  background: "var(--bg-panel)",
                  display: "flex",
                  flexDirection: "column",
                  alignItems: "center",
                  justifyContent: "center",
                }}
              >
                <span style={{ fontSize: 11, color: "var(--text-muted)" }}>Total</span>
                <strong className="tabular" style={{ fontSize: 15 }}>
                  {formatBytes(totalIn + totalOut)}
                </strong>
              </div>
            </div>

            <div
              className="tabular"
              style={{ display: "flex", justifyContent: "space-around", gap: 12, fontSize: 12.5 }}
            >
              <div>
                <div style={{ color: "var(--wave-in)", fontSize: 11 }}>↓ Incoming</div>
                <strong>{formatBytes(totalIn)}</strong>
              </div>
              <div>
                <div style={{ color: "var(--wave-out)", fontSize: 11 }}>↑ Outgoing</div>
                <strong>{formatBytes(totalOut)}</strong>
              </div>
            </div>
          </div>
        </div>

        {/* LAN vs WAN vertical comparison bars */}
        <div style={{ width: "100%", paddingTop: 10 }}>
          <div
            style={{
              height: 152,
              display: "flex",
              alignItems: "flex-end",
              justifyContent: "space-around",
              marginBottom: 10,
            }}
          >
            <div style={{ display: "flex", flexDirection: "column", alignItems: "center", gap: 5 }}>
              <div style={{ display: "flex", gap: 4, alignItems: "flex-end", height: 118 }}>
                <div
                  style={{
                    width: 7,
                    height: barHeight(lanIn),
                    borderRadius: 4,
                    background: "var(--wave-in)",
                  }}
                />
                <div
                  style={{
                    width: 7,
                    height: barHeight(lanOut),
                    borderRadius: 4,
                    background: "var(--wave-out)",
                  }}
                />
              </div>
              <span style={{ fontSize: 11, color: "var(--text-muted)" }}>LAN</span>
              <span className="tabular" style={{ fontSize: 11.5 }}>
                {formatBytes(lanTotal)}
              </span>
            </div>

            <div style={{ display: "flex", flexDirection: "column", alignItems: "center", gap: 5 }}>
              <div style={{ display: "flex", gap: 4, alignItems: "flex-end", height: 118 }}>
                <div
                  style={{
                    width: 7,
                    height: barHeight(wanIn),
                    borderRadius: 4,
                    background: "var(--wave-in)",
                  }}
                />
                <div
                  style={{
                    width: 7,
                    height: barHeight(wanOut),
                    borderRadius: 4,
                    background: "var(--wave-out)",
                  }}
                />
              </div>
              <span style={{ fontSize: 11, color: "var(--text-muted)" }}>WAN</span>
              <span className="tabular" style={{ fontSize: 11.5 }}>
                {formatBytes(wanTotal)}
              </span>
            </div>
          </div>

          <div style={{ display: "flex", gap: 6 }}>
            <button
              type="button"
              className="scale-badge"
              style={{
                flex: 1,
                display: "inline-flex",
                alignItems: "center",
                justifyContent: "center",
                gap: 4,
              }}
              onClick={() => onExport("csv")}
            >
              <Download size={11} />
              CSV
            </button>
            <button
              type="button"
              className="scale-badge"
              style={{
                flex: 1,
                display: "inline-flex",
                alignItems: "center",
                justifyContent: "center",
                gap: 4,
              }}
              onClick={() => onExport("json")}
            >
              <Download size={11} />
              JSON
            </button>
          </div>
        </div>
      </div>

      {/* Column 1: Apps */}
      <div className="usage-rank-col subtle-scroll">
        <div className="col-title">Apps</div>
        {visibleApps.length === 0 && (
          <div style={{ color: "var(--text-muted)", fontSize: 12 }}>
            Waiting for active app traffic...
          </div>
        )}
        {visibleApps.map((app) => (
          <div key={app.app_id} className="usage-row" title={app.exe_path}>
            <div className="usage-row-top">
              <span className="row-with-icon">
                {app.icon_data_url ? (
                  <img src={app.icon_data_url} alt="" className="app-ico" />
                ) : (
                  <AppWindow size={14} className="app-ico-fallback" />
                )}
                <span className="usage-row-label">{app.display_name}</span>
              </span>
              <span className="tabular" style={{ color: "var(--text-secondary)", flexShrink: 0 }}>
                {formatBytes(app.bytes_in + app.bytes_out)}
              </span>
            </div>
            {renderDualBar(app.bytes_in, app.bytes_out, maxApp)}
          </div>
        ))}
        {apps.length > DEFAULT_ROWS && (
          <button
            type="button"
            className="more-rows-btn"
            onClick={() => setExpandApps((v) => !v)}
          >
            {expandApps ? "Show less" : `+${apps.length - DEFAULT_ROWS} more`}
          </button>
        )}
      </div>

      {/* Column 2: Hosts */}
      <div className="usage-rank-col subtle-scroll">
        <div className="col-title">Hosts</div>
        {visibleHosts.length === 0 && (
          <div style={{ color: "var(--text-muted)", fontSize: 12 }}>
            No remote hosts recorded in this window yet.
          </div>
        )}
        {visibleHosts.map((host) => (
          <div key={`${host.host_id}-${host.label}`} className="usage-row" title={host.ip_addr}>
            <div className="usage-row-top">
              <span className="row-with-icon">
                {host.is_lan ? (
                  <Home size={13} className="app-ico-fallback" />
                ) : (
                  <Globe size={13} className="app-ico-fallback" />
                )}
                <span className="usage-row-label">{host.label}</span>
              </span>
              <span className="row-right-meta tabular">
                <span>{formatBytes(host.bytes_in + host.bytes_out)}</span>
                {host.primary_app_icon && (
                  <img
                    src={host.primary_app_icon}
                    alt=""
                    className="app-ico"
                    title={host.primary_app_name ?? undefined}
                  />
                )}
              </span>
            </div>
            {renderDualBar(host.bytes_in, host.bytes_out, maxHost)}
          </div>
        ))}
        {hosts.length > DEFAULT_ROWS && (
          <button
            type="button"
            className="more-rows-btn"
            onClick={() => setExpandHosts((v) => !v)}
          >
            {expandHosts ? "Show less" : `+${hosts.length - DEFAULT_ROWS} more`}
          </button>
        )}
      </div>

      {/* Column 3: Traffic Type */}
      <div className="usage-rank-col subtle-scroll">
        <div className="col-title">Traffic Type</div>
        {visibleProtos.length === 0 && (
          <div style={{ color: "var(--text-muted)", fontSize: 12 }}>
            No protocol breakdown yet.
          </div>
        )}
        {visibleProtos.map((proto) => (
          <div key={proto.protocol} className="usage-row">
            <div className="usage-row-top">
              <span className="usage-row-label">{proto.label}</span>
              <span className="tabular" style={{ color: "var(--text-secondary)", flexShrink: 0 }}>
                {formatBytes(proto.bytes_in + proto.bytes_out)}
              </span>
            </div>
            {renderDualBar(proto.bytes_in, proto.bytes_out, maxProto)}
          </div>
        ))}
        {protocols.length > DEFAULT_ROWS && (
          <button
            type="button"
            className="more-rows-btn"
            onClick={() => setExpandProtos((v) => !v)}
          >
            {expandProtos ? "Show less" : `+${protocols.length - DEFAULT_ROWS} more`}
          </button>
        )}
      </div>
    </div>
  );
}
