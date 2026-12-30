# Netpane Architecture Map (`MAP.md`)

Living index of every crate, application, and milestone in the Netpane workspace. Keep this updated as modules progress from `Scaffolded` -> `In Progress` -> `Verified`.

## Workspace Crates

| Module | Path | Responsibility | Status |
| :--- | :--- | :--- | :--- |
| `netpane-core-model` | `crates/core-model` | Domain structs (`TrafficTick`, `GraphSnapshot`, `UsageSummary`, `NetworkRecord`, `FirewallSnapshot`, `FirewallAppRow`, `UsageQuota`, `CaptureMode`, `IpcRequest`/`IpcResponse`), LAN vs WAN helpers, friendly protocol labels | Verified (Phase 2) |
| `netpane-storage` | `crates/storage` | SQLite WAL store, v1→v2 schema migrations, real-time `1s` / `1m` / `1h` rollups with per-network tagging & group filtering, firewall profiles/rules, bandwidth quotas, alert log, CSV/JSON export | Verified (Phase 2) |
| `netpane-platform-traits` | `crates/platform-traits` | OS-agnostic async traits (`TrafficCollector`, `FirewallEngine`, `LanScanner`, `ProcessInspector`) so desktop & future OS backends stay decoupled | Verified (Phase 2) |
| `netpane-platform-windows` | `crates/platform-windows` | Private ETW (`Microsoft-Windows-Kernel-Network` + `DNS-Client` Event 3008), unprivileged IP Helper fallback, active network detection (`INetworkListManager` + `GetAdaptersAddresses`), process metadata/icon/Authenticode (`WinVerifyTrust`), native dynamic-session WFP firewall (`Click-to-Block`, `Profiles`, `Lockdown`), hosts/DNS/proxy watcher | Verified (Phase 2) |
| `netpane-detector` | `crates/detector` | Local alert engine: `FirstAccessDetector`, `BinaryChangeDetector`, `SystemIntegrityDetector` (hosts/DNS/proxy), `BandwidthQuotaDetector` | Verified (Phase 2) |
| `netpane-lan-scanner` | `crates/lan-scanner` | Local network device discovery (ARP, mDNS, SSDP) + offline IEEE OUI vendor lookup | Scaffolded (Phase 3) |
| `netpane-geoip` | `crates/geoip` | Offline IP-to-country & ASN resolver + optional local threat blocklist matcher | Scaffolded (Phase 3) |
| `netpane-daemon` | `crates/daemon` | Reusable `NetpaneEngine` (1s aggregator, 15s security/quota watcher, WFP reconciliation, SQLite WAL writer) + DACL-protected Windows Named Pipe IPC server | Verified (Phase 2) |
| `netpane-desktop` | `apps/desktop` | Tauri v2 multi-window desktop app (Main window + always-on-top Floating Mini Viewer, System Tray controls, 60 FPS gliding Graph, Scrubber & Firewall wave, Usage Calendar `Day`/`Week`/`Month`/`Custom` + Per-Network Filter & Grouping, WFP Firewall + Profiles, grouped Alerts + quiet toasts) | Verified (Phase 2) |

## Milestones

- **Phase 0:** Foundation, branding/icons, workspace structure, docs, CI, Tauri v2 shell — **Done**
- **Phase 1:** Windows ETW/DNS + IP Helper live monitoring, SQLite rollups, Named Pipe IPC, interactive 60 FPS Graph & Usage tabs — **Done**
- **Phase 2:** Native WFP Firewall (Click-to-Block, Profiles, Lockdown), Authenticode + integrity/quota Alerts, quiet toasts, Floating Mini Viewer, System Tray controls, Usage Calendar (`Day`/`Week`/`Month`/`Custom`), Per-Network Tracking & Grouping — **Done**
- **Phase 3:** Ask-to-Connect + Things LAN scanner + ARP/Evil Twin alerts + Offline GeoIP + Installers — **Next**
- **Phase 4:** Android companion app sharing core Rust crates via UniFFI *(starts only after Desktop is 100% complete)* — **Planned**
