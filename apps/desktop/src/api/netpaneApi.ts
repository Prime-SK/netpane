export type CaptureMode = "elevated_etw" | "standard_fallback" | "idle";
export type NetworkScope = "all" | "wan" | "lan";
export type TrafficDirection = "both" | "incoming" | "outgoing";
export type ExportFormat = "csv" | "json";
export type TimeResolution = "second" | "minute" | "hour";
export type FirewallMode = "click_to_block" | "ask_to_connect" | "lockdown";
export type FirewallAction = "allow" | "block";
export type AskDecision = "allow" | "block" | "allow_once";
export type SignatureStatus = "verified" | "unsigned" | "invalid" | "unknown";
export type QuotaPeriod = "daily" | "weekly" | "monthly";
export type NetworkAdapterKind = "wifi" | "ethernet" | "cellular" | "other";

export interface ActiveNetworkInfo {
  network_name: string;
  adapter_name: string;
  adapter_description: string;
  adapter_kind: NetworkAdapterKind;
  mac_addr: string | null;
  ipv4_addr: string | null;
  prefix_len: number | null;
  ipv6_addr: string | null;
  gateway_ip: string | null;
  dns_servers: string[];
  link_speed_mbps: number | null;
}

export interface DaemonStatus {
  version: string;
  uptime_secs: number;
  collector_active: boolean;
  capture_mode: CaptureMode;
  firewall_enabled: boolean;
  wfp_enforced: boolean;
  firewall_mode: FirewallMode;
  incognito_enabled: boolean;
  alerts_snoozed: boolean;
  threat_guard_enabled: boolean;
  connected_via_pipe: boolean;
  running_as_service: boolean;
  current_network_name: string | null;
  active_network: ActiveNetworkInfo | null;
  db_path: string;
  db_size_bytes: number;
  cpu_percent: number;
  ram_percent: number;
  ram_used_mb: number;
  ram_total_mb: number;
}

export interface NetworkRecord {
  id: number;
  network_key: string;
  display_name: string;
  group_name: string | null;
  effective_name: string;
  adapter_kind: NetworkAdapterKind;
  gateway_mac: string | null;
  is_current: boolean;
  total_bytes: number;
}

export interface LanDeviceRecord {
  mac_addr: string;
  ip_addr: string;
  hostname: string | null;
  vendor: string | null;
  custom_name: string | null;
  device_kind: string | null;
  first_seen_at: string;
  last_seen_at: string;
  is_online: boolean;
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

export interface FirewallProfile {
  id: number;
  name: string;
  mode: FirewallMode;
  is_active: boolean;
}

export interface FirewallAppRow {
  app_id: number;
  exe_path: string;
  display_name: string;
  publisher: string | null;
  signature_status: SignatureStatus;
  icon_data_url: string | null;
  is_blocked: boolean;
  is_active: boolean;
  bytes_in: number;
  bytes_out: number;
  recent_hosts: string[];
}

export interface FirewallSnapshot {
  enabled: boolean;
  wfp_enforced: boolean;
  active_profile_id: number;
  mode: FirewallMode;
  profiles: FirewallProfile[];
  apps: FirewallAppRow[];
}

export interface PendingConnectionPrompt {
  prompt_id: string;
  app_id: number;
  exe_path: string;
  display_name: string;
  publisher: string | null;
  signature_status: SignatureStatus;
  icon_data_url: string | null;
  remote_host: string;
  remote_port: number;
  created_at: string;
}

export interface VirusTotalReport {
  sha256: string;
  found: boolean;
  malicious: number;
  suspicious: number;
  harmless: number;
  undetected: number;
  permalink: string;
  message: string | null;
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

export interface UsageQuota {
  id: number;
  name: string;
  limit_bytes: number;
  period: QuotaPeriod;
  reset_day: number;
  warn_percent: number;
  enabled: boolean;
}

export interface QuotaStatus {
  quota: UsageQuota | null;
  used_bytes: number;
  percent_used: number;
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
  networkFilter?: string | null;
}): Promise<GraphSnapshot | null> {
  if (!isTauriRuntime()) return null;
  return tauriInvoke<GraphSnapshot>("query_graph", {
    startTs: params.startTs,
    endTs: params.endTs,
    appId: params.appId ?? null,
    protocol: params.protocol ?? null,
    publisher: params.publisher ?? null,
    networkFilter: params.networkFilter ?? null,
  });
}

export async function fetchUsageSummary(params: {
  startTs: number;
  endTs: number;
  scope: NetworkScope;
  direction: TrafficDirection;
  networkFilter?: string | null;
}): Promise<UsageSummary | null> {
  if (!isTauriRuntime()) return null;
  return tauriInvoke<UsageSummary>("query_usage", {
    startTs: params.startTs,
    endTs: params.endTs,
    scope: params.scope,
    direction: params.direction,
    networkFilter: params.networkFilter ?? null,
  });
}

export async function fetchNetworks(): Promise<NetworkRecord[] | null> {
  if (!isTauriRuntime()) return null;
  return tauriInvoke<NetworkRecord[]>("list_networks");
}

export async function setNetworkGroupApi(
  networkId: number,
  groupName: string | null,
): Promise<void> {
  if (!isTauriRuntime()) return;
  const trimmed = groupName?.trim() ?? "";
  await tauriInvoke<void>("set_network_group", {
    networkId,
    groupName: trimmed.length > 0 ? trimmed : null,
  });
}

export async function fetchFirewallState(): Promise<FirewallSnapshot | null> {
  if (!isTauriRuntime()) return null;
  return tauriInvoke<FirewallSnapshot>("list_firewall_state");
}

export async function setFirewallEnabledApi(enabled: boolean): Promise<void> {
  if (!isTauriRuntime()) return;
  await tauriInvoke<void>("set_firewall_enabled", { enabled });
}

export async function setFirewallModeApi(mode: FirewallMode): Promise<void> {
  if (!isTauriRuntime()) return;
  await tauriInvoke<void>("set_firewall_mode", { mode });
}

export async function switchFirewallProfileApi(profileId: number): Promise<void> {
  if (!isTauriRuntime()) return;
  await tauriInvoke<void>("switch_firewall_profile", { profileId });
}

export async function createFirewallProfileApi(name: string, mode: FirewallMode): Promise<void> {
  if (!isTauriRuntime()) return;
  await tauriInvoke<void>("create_firewall_profile", { name, mode });
}

export async function setAppFirewallRuleApi(
  profileId: number,
  appId: number,
  action: FirewallAction,
): Promise<void> {
  if (!isTauriRuntime()) return;
  await tauriInvoke<void>("set_app_firewall_rule", { profileId, appId, action });
}

export async function fetchPendingPrompts(): Promise<PendingConnectionPrompt[] | null> {
  if (!isTauriRuntime()) return null;
  return tauriInvoke<PendingConnectionPrompt[]>("list_pending_prompts");
}

export async function resolvePendingPromptApi(
  promptId: string,
  decision: AskDecision,
): Promise<void> {
  if (!isTauriRuntime()) return;
  await tauriInvoke<void>("resolve_pending_prompt", { promptId, decision });
}

export async function fetchAlerts(limit = 200): Promise<AlertRecord[] | null> {
  if (!isTauriRuntime()) return null;
  return tauriInvoke<AlertRecord[]>("list_alerts", { limit, unreadOnly: false });
}

export async function markAlertsReadApi(ids: number[]): Promise<void> {
  if (!isTauriRuntime()) return;
  await tauriInvoke<void>("mark_alerts_read", { ids });
}

export async function clearAlertsApi(): Promise<void> {
  if (!isTauriRuntime()) return;
  await tauriInvoke<void>("clear_alerts");
}

export async function setAlertsSnoozedApi(snoozed: boolean): Promise<void> {
  if (!isTauriRuntime()) return;
  await tauriInvoke<void>("set_alerts_snoozed", { snoozed });
}

export async function fetchQuotaStatus(): Promise<QuotaStatus | null> {
  if (!isTauriRuntime()) return null;
  return tauriInvoke<QuotaStatus>("get_quota_status");
}

export async function saveQuotaApi(quota: UsageQuota): Promise<void> {
  if (!isTauriRuntime()) return;
  await tauriInvoke<void>("save_quota", { quota });
}

export async function setIncognitoApi(enabled: boolean): Promise<void> {
  if (!isTauriRuntime()) return;
  await tauriInvoke<void>("set_incognito", { enabled });
}

export async function setThreatGuardEnabledApi(enabled: boolean): Promise<void> {
  if (!isTauriRuntime()) return;
  await tauriInvoke<void>("set_threat_guard_enabled", { enabled });
}

export async function checkVirusTotalApi(
  appId: number,
  apiKey: string,
): Promise<VirusTotalReport | null> {
  if (!isTauriRuntime()) return null;
  return tauriInvoke<VirusTotalReport>("check_virustotal", { appId, apiKey });
}

export async function exportUsageApi(
  startTs: number,
  endTs: number,
  format: ExportFormat,
  networkFilter?: string | null,
): Promise<string | null> {
  if (!isTauriRuntime()) return null;
  return tauriInvoke<string>("export_usage", {
    startTs,
    endTs,
    format,
    networkFilter: networkFilter ?? null,
  });
}

export async function clearHistoryApi(): Promise<void> {
  if (!isTauriRuntime()) return;
  await tauriInvoke<void>("clear_history");
}

export async function vacuumDatabaseApi(): Promise<void> {
  if (!isTauriRuntime()) return;
  await tauriInvoke<void>("vacuum_database");
}

export async function fetchLanDevices(): Promise<LanDeviceRecord[] | null> {
  if (!isTauriRuntime()) return null;
  return tauriInvoke<LanDeviceRecord[]>("list_lan_devices");
}

export async function scanLanNowApi(): Promise<LanDeviceRecord[] | null> {
  if (!isTauriRuntime()) return null;
  return tauriInvoke<LanDeviceRecord[]>("scan_lan_now");
}

export async function updateLanDeviceApi(
  macAddr: string,
  customName: string | null,
  deviceKind: string | null,
): Promise<void> {
  if (!isTauriRuntime()) return;
  const trimmed = customName?.trim() ?? "";
  await tauriInvoke<void>("update_lan_device", {
    macAddr,
    customName: trimmed.length > 0 ? trimmed : null,
    deviceKind,
  });
}

export async function toggleMiniGraphApi(): Promise<boolean> {
  if (!isTauriRuntime()) return false;
  return tauriInvoke<boolean>("toggle_mini_graph");
}

export async function hideMainWindowApi(): Promise<void> {
  if (!isTauriRuntime()) return;
  await tauriInvoke<void>("hide_main_window");
}

export async function setMinimizeToTrayApi(enabled: boolean): Promise<void> {
  if (!isTauriRuntime()) return;
  await tauriInvoke<void>("set_minimize_to_tray", { enabled });
}

export async function quitAppApi(): Promise<void> {
  if (!isTauriRuntime()) return;
  await tauriInvoke<void>("quit_app");
}
