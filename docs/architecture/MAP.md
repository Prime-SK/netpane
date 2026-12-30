# Netpane Architecture Map (`MAP.md`)

Living index of every crate, application, and milestone in the Netpane workspace. Keep this updated as modules progress from `Scaffolded` -> `In Progress` -> `Verified`.

## Workspace Crates

| Module | Path | Responsibility | Status |
| :--- | :--- | :--- | :--- |
| `netpane-core-model` | `crates/core-model` | Domain structs (`TrafficTick`, `GraphSnapshot`, `UsageSummary`, `NetworkRecord`, `LanDevice`, `FirewallSnapshot`, `PendingConnection`, `VirusTotalReport`, `UsageQuota`, `CaptureMode`, `IpcRequest`/`IpcResponse`), LAN vs WAN helpers, friendly protocol labels | Verified (v1.0) |
| `netpane-storage` | `crates/storage` | SQLite WAL store, v1→v2 schema migrations, real-time `1s` / `1m` / `1h` rollups with per-network tagging & group filtering, LAN device persistence, firewall profiles/rules/grandfathering, bandwidth quotas, alert log, VACUUM, CSV/JSON export | Verified (v1.0) |
| `netpane-platform-traits` | `crates/platform-traits` | OS-agnostic async traits (`TrafficCollector`, `FirewallEngine`, `LanScanner`, `ProcessInspector`) so desktop & future OS backends stay decoupled | Verified (v1.0) |
| `netpane-platform-windows` | `crates/platform-windows` | Private ETW (`Microsoft-Windows-Kernel-Network` + `DNS-Client` Event 3008), unprivileged IP Helper fallback, active network detection (`INetworkListManager` + `GetAdaptersAddresses`), LAN ARP scanner (`GetIpNetTable` + `SendARP`), process metadata/icon/Authenticode (`WinVerifyTrust`), native dynamic-session WFP firewall (`Click-to-Block`, `Ask-to-Connect`, `Profiles`, `Lockdown`), hosts/DNS/proxy watcher, WinHTTP opt-in VirusTotal lookup, CPU/RAM sampler, native Windows Service (`NetpaneService`) | Verified (v1.0) |
| `netpane-detector` | `crates/detector` | Local alert engine: `FirstAccessDetector`, `BinaryChangeDetector`, `SystemIntegrityDetector` (hosts/DNS/proxy), `BandwidthQuotaDetector`, `LanSecurityDetector` (unknown device, ARP spoofing, Evil Twin Wi-Fi) | Verified (v1.0) |
| `netpane-lan-scanner` | `crates/lan-scanner` | Local network device helpers, built-in offline IEEE OUI vendor lookup + randomized MAC detection, automatic device-kind classification | Verified (v1.0) |
| `netpane-geoip` | `crates/geoip` | 100% offline IPv4 CIDR + hostname region GeoIP resolver (with optional external CSV support) + local threat-list matcher (`threat-list.txt`) | Verified (v1.0) |
| `netpane-daemon` | `crates/daemon` | Reusable `NetpaneEngine` (1s aggregator, 5s network watcher, 15s integrity/quota watcher, 45s LAN watcher, WFP reconciliation, Ask-to-Connect prompt queue, SQLite WAL writer), DACL-protected Named Pipe IPC server, and `--service` / `--install-service` / `--uninstall-service` CLI | Verified (v1.0) |
| `netpane-desktop` | `apps/desktop` | 100% pure-Rust native Windows desktop app powered by GPUI (`gpui-pre 0.3.14`, DirectX 11 + DirectWrite + Taffy Flexbox, `netpane.exe`): native `WindowControlArea` frameless header, GPU-shadowed `deferred` popovers, 60 FPS continuous Graph + Time Machine Scrubber, Usage tab (GPU Donut ring, `Day`/`Week`/`Month`/`Custom` Calendar, Per-Network Filter & Grouping, Data Cap modal, native `rfd` CSV/JSON export), Things tab (Connected Network Details card + LAN table + inline device editor), Firewall tab (60 FPS hero wave, 3-way mode switch, Profiles, manual BYOK VirusTotal, floating Ask-to-Connect prompt cards), grouped Alerts timeline + live security toasts, fixed `588x500` Settings modal + local preferences, Confirmation dialogs, Floating Mini Viewer, and zero-window Windows System Tray | Verified (v1.0 Pure-Rust GPUI) |

## Milestones

- **Phase 0:** Foundation, branding/icons, workspace structure, docs, CI — **Done**
- **Phase 1:** Windows ETW/DNS + IP Helper live monitoring, SQLite rollups, Named Pipe IPC, interactive 60 FPS Graph & Usage views — **Done**
- **Phase 2:** Native WFP Firewall (Click-to-Block, Profiles, Lockdown), Authenticode + integrity/quota Alerts, quiet toasts, Floating Mini Viewer, System Tray controls, Usage Calendar (`Day`/`Week`/`Month`/`Custom`), Per-Network Tracking & Grouping — **Done**
- **Phase 3:** Things LAN Scanner + offline OUI vendors + ARP/Evil Twin guards, Ask-to-Connect mode & prompts, offline GeoIP country flags + local threat guard + manual BYOK VirusTotal, unified Settings modal, optional CPU/RAM strip, native Windows Service (`NetpaneService`) & installer — **Done**
- **Pure-Rust GPUI Rewrite (Stages 1–7):** Full replacement of Tauri v2 / WebView2 with native GPUI (`DirectX 11 + DirectWrite`), achieving full v1.0 feature parity with zero Node.js/WebView2 dependencies, pure-Rust NSIS installer, and pure-Rust CI/Release pipelines — **Done (Windows Desktop v1.0 Pure-Rust Complete)**
- **Phase 4:** Android companion app sharing core Rust crates via UniFFI *(ready to begin next)* — **Planned**
