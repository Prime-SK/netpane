export interface GraphSample {
  ts: number;
  bytesIn: number;
  bytesOut: number;
}

export interface AppEntry {
  id: number;
  name: string;
  publisher: string;
  country: string;
  bytesIn: number;
  bytesOut: number;
  blocked: boolean;
  verified: boolean;
}

export interface HostEntry {
  id: number;
  host: string;
  country: string;
  app: string;
  bytesIn: number;
  bytesOut: number;
}

export interface ProtocolEntry {
  id: string;
  label: string;
  bytesIn: number;
  bytesOut: number;
}

export interface AlertItem {
  id: number;
  time: string;
  severity: "info" | "warning" | "critical";
  title: string;
  detail: string;
  read: boolean;
}

export interface LanDeviceItem {
  mac: string;
  ip: string;
  name: string;
  vendor: string;
  online: boolean;
}

export function formatBytes(bytes: number): string {
  if (bytes < 1024) return `${bytes.toFixed(0)} B`;
  const kb = bytes / 1024;
  if (kb < 1024) return `${kb.toFixed(1)} KB`;
  const mb = kb / 1024;
  if (mb < 1024) return `${mb.toFixed(1)} MB`;
  return `${(mb / 1024).toFixed(2)} GB`;
}

export function formatClock(unixSeconds: number): string {
  return new Date(unixSeconds * 1000).toLocaleTimeString([], {
    hour: "numeric",
    minute: "2-digit",
    second: "2-digit",
  });
}

export function createInitialSeries(count = 90): GraphSample[] {
  const now = Math.floor(Date.now() / 1000);
  const points: GraphSample[] = [];
  for (let i = 0; i < count; i++) {
    const t = i / 6;
    const waveIn =
      Math.max(0.05, Math.sin(t * 1.4) * 0.5 + 0.5) * 32000 +
      (i % 17 === 0 ? 22000 : 0) +
      ((i * 1973) % 7000);
    const waveOut =
      Math.max(0.04, Math.cos(t * 1.15) * 0.45 + 0.45) * 14500 +
      (i % 23 === 0 ? 9500 : 0) +
      ((i * 911) % 3200);
    points.push({
      ts: now - (count - i),
      bytesIn: Math.round(waveIn),
      bytesOut: Math.round(waveOut),
    });
  }
  return points;
}

export const PREVIEW_APPS: AppEntry[] = [
  {
    id: 1,
    name: "Brave Browser",
    publisher: "Brave Software, Inc.",
    country: "US",
    bytesIn: 148_400_000,
    bytesOut: 8_900_000,
    blocked: false,
    verified: true,
  },
  {
    id: 2,
    name: "Visual Studio Code",
    publisher: "Microsoft Corporation",
    country: "US",
    bytesIn: 62_100_000,
    bytesOut: 5_200_000,
    blocked: false,
    verified: true,
  },
  {
    id: 3,
    name: "Host Process for Windows Services",
    publisher: "Microsoft Windows",
    country: "US",
    bytesIn: 18_400_000,
    bytesOut: 2_300_000,
    blocked: false,
    verified: true,
  },
  {
    id: 4,
    name: "NVIDIA App",
    publisher: "NVIDIA Corporation",
    country: "US",
    bytesIn: 4_820_000,
    bytesOut: 910_000,
    blocked: false,
    verified: true,
  },
  {
    id: 5,
    name: "Microsoft Defender Core Service",
    publisher: "Microsoft Corporation",
    country: "US",
    bytesIn: 2_140_000,
    bytesOut: 340_000,
    blocked: false,
    verified: true,
  },
];

export const PREVIEW_HOSTS: HostEntry[] = [
  { id: 1, host: "storage.googleapis.com", country: "US", app: "Brave Browser", bytesIn: 121_000_000, bytesOut: 3_100_000 },
  { id: 2, host: "api.github.com", country: "US", app: "Visual Studio Code", bytesIn: 41_500_000, bytesOut: 4_200_000 },
  { id: 3, host: "challenges.cloudflare.com", country: "SG", app: "Brave Browser", bytesIn: 12_800_000, bytesOut: 1_450_000 },
  { id: 4, host: "release-assets.githubusercontent.com", country: "US", app: "Visual Studio Code", bytesIn: 9_600_000, bytesOut: 620_000 },
  { id: 5, host: "mdns.local", country: "LAN", app: "Host Process", bytesIn: 210_000, bytesOut: 120_000 },
];

export const PREVIEW_PROTOCOLS: ProtocolEntry[] = [
  { id: "https", label: "Hypertext Transfer Protocol over SSL/TLS (HTTPS)", bytesIn: 186_200_000, bytesOut: 14_100_000 },
  { id: "quic", label: "QUIC / HTTP3 Encrypted Transport", bytesIn: 42_600_000, bytesOut: 2_800_000 },
  { id: "dns", label: "Domain Name System (DNS)", bytesIn: 840_000, bytesOut: 410_000 },
  { id: "mdns", label: "Multicast DNS (mDNS)", bytesIn: 140_000, bytesOut: 85_000 },
  { id: "ssdp", label: "Simple Service Discovery Protocol (SSDP / UPnP)", bytesIn: 68_000, bytesOut: 34_000 },
  { id: "ntp", label: "Network Time Protocol (NTP)", bytesIn: 4_200, bytesOut: 4_200 },
];

export const PREVIEW_ALERTS: AlertItem[] = [
  {
    id: 1,
    time: "Just now",
    severity: "info",
    title: "Netpane Phase 0 Preview Active",
    detail: "Showing simulated replay stream. Phase 1 connects live Windows ETW & DNS capture.",
    read: false,
  },
  {
    id: 2,
    time: "2 min ago",
    severity: "warning",
    title: "First Network Access — sample_cli.exe",
    detail: "Connected to api.github.com:443 (HTTPS) for the first time.",
    read: false,
  },
  {
    id: 3,
    time: "14 min ago",
    severity: "info",
    title: "Local Network Device Seen",
    detail: "192.168.1.1 (Gateway Router) responded on LAN.",
    read: false,
  },
];

export const PREVIEW_LAN_DEVICES: LanDeviceItem[] = [
  { mac: "A4:83:E7:10:22:01", ip: "192.168.1.1", name: "Home Router (Gateway)", vendor: "ASUS / TP-Link", online: true },
  { mac: "3C:7C:3F:44:9B:12", ip: "192.168.1.24", name: "This PC (Windows)", vendor: "ASUSTek Computer", online: true },
  { mac: "DC:A6:32:88:11:FA", ip: "192.168.1.48", name: "Pixel / Android Phone", vendor: "Google / Mobile", online: true },
];
