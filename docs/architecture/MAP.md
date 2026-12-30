# Netpane Architecture Map (`MAP.md`)

Living index of every crate, application, and milestone in the Netpane workspace. Keep this updated as modules progress from `Scaffolded` -> `In Progress` -> `Verified`.

## Workspace Crates

| Module | Path | Responsibility | Status |
| :--- | :--- | :--- | :--- |
| `netpane-core-model` | `crates/core-model` | Domain structs (`TrafficTick`, `GraphSnapshot`, `UsageSummary`, `PublisherUsageRow`, `CaptureMode`, `IpcRequest`/`IpcResponse`), LAN vs WAN helpers, friendly protocol labels | Verified (Phase 1) |
| `netpane-storage` | `crates/storage` | SQLite WAL store, schema migrations, real-time `1s` / `1m` / `1h` rollups, unlimited history queries, alert log, CSV/JSON export | Verified (Phase 1) |
| `netpane-platform-traits` | `crates/platform-traits` | OS-agnostic async traits (`TrafficCollector`, `FirewallEngine`, `LanScanner`, `ProcessInspector`) so desktop & future OS backends stay decoupled | Verified (Phase 1) |
| `netpane-platform-windows` | `crates/platform-windows` | Private ETW (`Microsoft-Windows-Kernel-Network` + `DNS-Client` Event 3008), unprivileged IP Helper fallback (`GetExtendedTcpTable` + `GetIfTable2`), process FileVersionInfo/SHA-256 inspector, WFP scaffold | Verified (Phase 1) |
| `netpane-detector` | `crates/detector` | Local alert engine: first-time app access wired in Phase 1; binary/DNS/ARP/Evil Twin detectors in Phase 2–3 | In Progress (Phase 1) |
| `netpane-lan-scanner` | `crates/lan-scanner` | Local network device discovery (ARP, mDNS, SSDP) + offline IEEE OUI vendor lookup | Scaffolded (Phase 3) |
| `netpane-geoip` | `crates/geoip` | Offline IP-to-country & ASN resolver + optional local threat blocklist matcher | Scaffolded (Phase 3) |
| `netpane-daemon` | `crates/daemon` | Reusable `NetpaneEngine` (1s aggregator, SQLite WAL writer, maintenance) + Windows Named Pipe IPC server (`\\.\pipe\netpane-daemon-v1`) | Verified (Phase 1) |
| `netpane-desktop` | `apps/desktop` | Tauri v2 desktop app (live Named Pipe / embedded engine fallback, frameless dark/light UI, interactive Canvas Graph + Time Machine scrubber, Usage tab with LAN/WAN + CSV/JSON export) | Verified (Phase 1) |

## Milestones

- **Phase 0:** Foundation, branding/icons, workspace structure, docs, CI, Tauri v2 shell — **Done**
- **Phase 1:** Windows ETW/DNS + IP Helper live monitoring, SQLite rollups, Named Pipe IPC, interactive Graph & Usage tabs — **Done**
- **Phase 2:** Native WFP Firewall + Alerts tab + Floating Mini Graph + Incognito polish — **Next**
- **Phase 3:** Ask-to-Connect + Things LAN scanner + ARP/Evil Twin alerts + Offline GeoIP + Installers — **Planned**
- **Phase 4:** Android companion app sharing core Rust crates via UniFFI *(starts only after Desktop is 100% complete)* — **Planned**
