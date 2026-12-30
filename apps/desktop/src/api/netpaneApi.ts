export type CaptureMode = "elevated_etw" | "standard_fallback" | "idle";
export type NetworkScope = "all" | "wan" | "lan";
export type TrafficDirection = "both" | "incoming" | "outgoing";
export type ExportFormat = "csv" | "json";
export type TimeResolution = "second" | "minute" | "hour";

export interface DaemonStatus {
  version: string;
  uptime_secs: number;
  collector_active: boolean;
  capture_mode: CaptureMode;
  firewall_mode: "click_to_block" | "ask_to_connect" | "lockdown";
  incognito_enabled: boolean;
  connected_via_pipe: boolean;
  db_path: string;
}

export interface TrafficPoint {
  ts: number;
  bytes_in: number;
  bytes_out: number;
}

export interface AppUsageRow {
  app_id: number;
  exe_path: string;
  display_name: string;
  publisher: string | null;
  country_code: string | null;
  icon_data_url: string | null;
  bytes_in: number;
  bytes_out: number;
}

export interface HostUsageRow {
  host_id: number;
  label: string;
  ip_addr: string;
  is_lan: boolean;
  country_code: string | null;
  primary_app_name: string | null;
  primary_app_icon: string | null;
  bytes_in: number;
  bytes_out: number;
}

export interface ProtocolUsageRow {
  protocol: string;
  label: string;
  short_label: string;
  bytes_in: number;
  bytes_out: number;
}

export interface PublisherUsageRow {
  publisher: string;
  app_count: number;
  bytes_in: number;
  bytes_out: number;
}

export interface GraphSnapshot {
  range: { start_ts: number; end_ts: number };
  resolution: TimeResolution;
  total_in: number;
  total_out: number;
  points: TrafficPoint[];
  apps: AppUsageRow[];
  hosts: HostUsageRow[];
  protocols: ProtocolUsageRow[];
  publishers: PublisherUsageRow[];
}

export interface UsageSummary {
  range: { start_ts: number; end_ts: number };
  total_in: number;
  total_out: number;
  lan_in: number;
  lan_out: number;
  wan_in: number;
  wan_out: number;
  apps: AppUsageRow[];
  hosts: HostUsageRow[];
  protocols: ProtocolUsageRow[];
  publishers: PublisherUsageRow[];
}

export interface AlertRecord {
  id: number;
  created_at: string;
  severity: "info" | "warning" | "critical";
  kind: string;
  title: string;
  detail: string;
  app_id: number | null;
  host_id: number | null;
  is_read: boolean;
}

export function isTauriRuntime(): boolean {
  return typeof window !== "undefined" && "__TAURI_INTERNALS__" in window;
}

async function tauriInvoke<T>(cmd: string, args?: Record<string, unknown>): Promise<T> {
  const { invoke } = await import("@tauri-apps/api/core");
  return invoke<T>(cmd, args);
}

export async function fetchDaemonStatus(): Promise<DaemonStatus | null> {
  if (!isTauriRuntime()) return null;
  return tauriInvoke<DaemonStatus>("get_daemon_status");
}

export async function fetchGraphSnapshot(params: {
  startTs: number;
  endTs: number;
  appId?: number | null;
  protocol?: string | null;
  publisher?: string | null;
}): Promise<GraphSnapshot | null> {
  if (!isTauriRuntime()) return null;
  return tauriInvoke<GraphSnapshot>("query_graph", {
    startTs: params.startTs,
    endTs: params.endTs,
    appId: params.appId ?? null,
    protocol: params.protocol ?? null,
    publisher: params.publisher ?? null,
  });
}

export async function fetchUsageSummary(params: {
  startTs: number;
  endTs: number;
  scope: NetworkScope;
  direction: TrafficDirection;
}): Promise<UsageSummary | null> {
  if (!isTauriRuntime()) return null;
  return tauriInvoke<UsageSummary>("query_usage", {
    startTs: params.startTs,
    endTs: params.endTs,
    scope: params.scope,
    direction: params.direction,
  });
}

export async function fetchAlerts(limit = 100): Promise<AlertRecord[] | null> {
  if (!isTauriRuntime()) return null;
  return tauriInvoke<AlertRecord[]>("list_alerts", { limit, unreadOnly: false });
}

export async function markAlertsReadApi(ids: number[]): Promise<void> {
  if (!isTauriRuntime()) return;
  await tauriInvoke<void>("mark_alerts_read", { ids });
}

export async function setIncognitoApi(enabled: boolean): Promise<void> {
  if (!isTauriRuntime()) return;
  await tauriInvoke<void>("set_incognito", { enabled });
}

export async function exportUsageApi(
  startTs: number,
  endTs: number,
  format: ExportFormat,
): Promise<string | null> {
  if (!isTauriRuntime()) return null;
  return tauriInvoke<string>("export_usage", { startTs, endTs, format });
}

export async function clearHistoryApi(): Promise<void> {
  if (!isTauriRuntime()) return;
  await tauriInvoke<void>("clear_history");
}
