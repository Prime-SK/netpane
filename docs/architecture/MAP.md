# Netpane Architecture Map (`MAP.md`)

Living index of every crate, application, and milestone in the Netpane workspace. Keep this updated as modules progress from `Scaffolded` -> `In Progress` -> `Verified`.

## Workspace Crates

| Module | Path | Responsibility | Status |
| :--- | :--- | :--- | :--- |
| `netpane-core-model` | `crates/core-model` | Domain structs (`TrafficTick`, `GraphSnapshot`, `UsageSummary`, `NetworkRecord`, `LanDevice`, `FirewallSnapshot`, `PendingConnection`, `VirusTotalReport`, `UsageQuota`, `CaptureMode`, `IpcRequest`/`IpcResponse`), LAN vs WAN helpers, friendly protocol labels | Verified (Phase 3 / v1.0) |
| `netpane-storage` | `crates/storage` | SQLite WAL store, v1→v2 schema migrations, real-time `1s` / `1m` / `1h` rollups with per-network tagging & group filtering, LAN device persistence, firewall profiles/rules/grandfathering, bandwidth quotas, alert log, VACUUM, CSV/JSON export | Verified (Phase 3 / v1.0) |
| `netpane-platform-traits` | `crates/platform-traits` | OS-agnostic async traits (`TrafficCollector`, `FirewallEngine`, `LanScanner`, `ProcessInspector`) so desktop & future OS backends stay decoupled | Verified (Phase 3 / v1.0) |
| `netpane-platform-windows` | `crates/platform-windows` | Private ETW (`Microsoft-Windows-Kernel-Network` + `DNS-Client` Event 3008), unprivileged IP Helper fallback, active network detection (`INetworkListManager` + `GetAdaptersAddresses`), LAN ARP scanner (`GetIpNetTable` + `SendARP`), process metadata/icon/Authenticode (`WinVerifyTrust`), native dynamic-session WFP firewall (`Click-to-Block`, `Ask-to-Connect`, `Profiles`, `Lockdown`), hosts/DNS/proxy watcher, WinHTTP opt-in VirusTotal lookup, CPU/RAM sampler, native Windows Service (`NetpaneService`) | Verified (Phase 3 / v1.0) |
| `netpane-detector` | `crates/detector` | Local alert engine: `FirstAccessDetector`, `BinaryChangeDetector`, `SystemIntegrityDetector` (hosts/DNS/proxy), `BandwidthQuotaDetector`, `LanSecurityDetector` (unknown device, ARP spoofing, Evil Twin Wi-Fi) | Verified (Phase 3 / v1.0) |
| `netpane-lan-scanner` | `crates/lan-scanner` | Local network device helpers, built-in offline IEEE OUI vendor lookup + randomized MAC detection, automatic device-kind classification | Verified (Phase 3 / v1.0) |
| `netpane-geoip` | `crates/geoip` | 100% offline IPv4 CIDR + hostname region GeoIP resolver (with optional external CSV support) + local threat-list matcher (`threat-list.txt`) | Verified (Phase 3 / v1.0) |
| `netpane-daemon` | `crates/daemon` | Reusable `NetpaneEngine` (1s aggregator, 5s network watcher, 15s integrity/quota watcher, 45s LAN watcher, WFP reconciliation, Ask-to-Connect prompt queue, SQLite WAL writer), DACL-protected Named Pipe IPC server, and `--service` / `--install-service` / `--uninstall-service` CLI | Verified (Phase 3 / v1.0) |
| `netpane-desktop` | `apps/desktop` | Tauri v2 reference desktop app (retained intact as visual reference until GPUI Stage 7 cutover) | Verified (Phase 3 / v1.0 Reference) |
| `netpane-desktop-gpui` | `apps/desktop-gpui` | 100% pure-Rust native Windows desktop app built on GPUI (`gpui-pre 0.3.14`, DirectX 11 + DirectWrite + Taffy Flexbox): native `WindowControlArea` frameless header, GPU-shadowed `deferred` popovers, 60 FPS continuous Graph & Time Machine Scrubber, Floating Mini Viewer, and zero-window Windows System Tray | In Progress (Stages 1–2 Verified) |

## Milestones

- **Phase 0:** Foundation, branding/icons, workspace structure, docs, CI, Tauri v2 shell — **Done**
- **Phase 1:** Windows ETW/DNS + IP Helper live monitoring, SQLite rollups, Named Pipe IPC, interactive 60 FPS Graph & Usage tabs — **Done**
- **Phase 2:** Native WFP Firewall (Click-to-Block, Profiles, Lockdown), Authenticode + integrity/quota Alerts, quiet toasts, Floating Mini Viewer, System Tray controls, Usage Calendar (`Day`/`Week`/`Month`/`Custom`), Per-Network Tracking & Grouping — **Done**
- **Phase 3:** Things LAN Scanner + offline OUI vendors + ARP/Evil Twin guards, Ask-to-Connect mode & prompts, offline GeoIP country flags + local threat guard + manual BYOK VirusTotal, unified Settings modal, optional CPU/RAM strip, native Windows Service (`NetpaneService`) & installer hooks — **Done (Windows Desktop v1.0 Complete)**
- **Native Rust UI Rewrite (GPUI):** Stage-by-stage replacement of WebView2 with native GPUI (`DirectX 11 + DirectWrite`) targeting ~25–35 MB RAM and 0% idle GPU (Stages 1–2 Shell, Popovers, Graph, Scrubber, Mini Viewer & Tray complete; Stages 3–7 next) — **In Progress**
- **Phase 4:** Android companion app sharing core Rust crates via UniFFI *(after GPUI desktop cutover)* — **Planned**
