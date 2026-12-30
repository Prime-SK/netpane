# Changelog

All notable changes to Netpane will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

### Added
- **Phase 0:** Repository foundation, Cargo workspace, original Netpane logo/icons, open-source governance docs (`LICENSE`, `README.md`, `CONTRIBUTING.md`, `CODE_OF_CONDUCT.md`, `SECURITY.md`), and GitHub Actions CI/Release workflows.
- **Phase 1:**
  - Dual-mode Windows live traffic collector: private named ETW session (`Microsoft-Windows-Kernel-Network` + `Microsoft-Windows-DNS-Client` Event 3008) when elevated, with seamless unprivileged IP Helper (`GetExtendedTcpTable` + `GetIfTable2`) fallback.
  - Windows process metadata resolver reading executable paths, native `FileDescription` display names, `CompanyName` publishers, and cached SHA-256 digests.
  - Real-time multi-resolution SQLite WAL storage (`traffic_1s` / `traffic_1m` / `traffic_1h` rollups), persistent alerts log, unlimited CSV/JSON export, and deterministic replay fixture tests.
  - Reusable `NetpaneEngine`, Windows Named Pipe IPC server/client (`\\.\pipe\netpane-daemon-v1`), and automatic embedded-engine fallback inside the Tauri v2 desktop app.
  - Live-wired Desktop **Graph** (smooth Canvas waves, click-and-drag range selection, Time Machine history scrubber, `All / Apps / Traffic / Publishers` filters) and **Usage** (donut ring, LAN vs. WAN split bars, scope/direction filters, CSV/JSON export) views.
- **Phase 2:**
  - Native user-mode Windows Filtering Platform (**WFP**) firewall engine (`NativeWfpController`) using dynamic BFE sessions, dedicated Netpane sublayer, per-app outbound/inbound blocking (`Click to Block`), custom **Firewall Profiles**, **Lockdown Mode** kill-switch, and built-in loopback/self-protection guards.
  - Offline Windows Authenticode digital signature checks (`WinVerifyTrust`) and 15-second system integrity watcher (`hosts` file SHA-256, active DNS servers, Windows Internet Proxy).
  - Local security detectors: binary SHA-256 modification, hosts/DNS/proxy tampering, and configurable ISP bandwidth data cap alerts (`QuotaModal`).
  - Redesigned **Firewall** tab (live wave hero banner, custom profile creator, one-click flame toggles, expandable hosts, verified badges) and grouped **Alerts** tab (`Important` / `Logs` / `All`, day-grouped cards, quiet bottom-right toasts, Snooze toggle).
  - Always-on-top translucent **Floating Mini Viewer** window (`?view=mini`) and upgraded System Tray menu (`Open`, `Mini Viewer`, `Lockdown`, `Incognito`, `Close to Tray`, `Quit`).
  - **Usage Calendar & Per-Network Filtering:** Full `Day` / `Week` / `Month` / `Custom` calendar picker in the Usage tab, automatic Windows Wi-Fi/Ethernet/Cellular network detection (`INetworkListManager` + `GetAdaptersAddresses`), SQLite v1→v2 per-network traffic tagging, and inline **Group / Rename** support so Home Wi-Fi and Home Ethernet combine under one network filter.
  - **Firewall UX Polish:** Recessed `Click to Block | Lockdown` segmented mode toggle with live plain-English mode explanation and synchronized 60 FPS Firewall header traffic wave.
- **Phase 3 (Windows Desktop v1.0 Complete):**
  - **Things Tab & LAN Security:** Native Windows ARP + bounded parallel `SendARP` subnet scanner, built-in offline IEEE OUI hardware vendor table + randomized MAC detection, inline custom device renaming & categorization, plus **Unknown LAN Device**, **ARP Spoofing**, and **Evil Twin Wi-Fi** security detectors.
  - **Ask-to-Connect Firewall Mode:** 3-way segmented mode switch (`Click to Block | Ask to Connect | Lockdown`), automatic grandfathering of existing apps on first enable, WFP default-block for unrecognized new executables with core Windows self-protection, and interactive bottom-right Allow / Allow Once / Block prompt cards.
  - **Offline GeoIP Country Flags & Threat Intel:** Built-in offline IPv4 CIDR + hostname region resolver with automatic startup backfill, crisp inline SVG country flags across Usage and Graph, 100% offline local threat-list guard (`threat-list.txt`), and strictly manual Bring-Your-Own-Key VirusTotal SHA-256 hash lookup over native WinHTTP.
  - **Settings, Hardware Strip & Windows Service Packaging:** Unified Settings modal (General, Security & Threat Intel, Service & Database with live DB size and `VACUUM`), optional Graph CPU/RAM hardware strip, native Windows Background Service support (`netpane-daemon --service` / `--install-service` / `--uninstall-service`), NSIS installer hooks, and `scripts/build-windows-installer.ps1`.
  - **HCI & Usability Polish:** Collapsible Connected Network Details card in Things (Adapter description, MAC, IP/prefix, Gateway, DNS servers, link speed), smarter gateway/device naming, confirmation dialogs for destructive actions (`Clear History`, `Clear Alerts`), native Maximize / Restore Down window icon synced to Windows state, reliable double-click titlebar maximize with 4px drag threshold, Escape/click-outside menu dismissal, and calm action feedback toasts.
  - **Universal 60 FPS Zoomed Graph & Settings UI Polish:** Unified continuous timeline projection (`computeViewportBounds`) and uninterrupted ref-driven `requestAnimationFrame` loops across Graph, Time Machine Scrubber, Firewall hero wave, and Mini Viewer (eliminating 1-FPS lag when zoomed/scrubbed and exact sub-second pause freeze); redesigned Settings modal with fixed height, internal scroll (zero layout shift across tabs), aligned 32×32 icon tiles, segmented tab bar, and non-overflowing Database Maintenance controls.
- **Native Rust UI Rewrite — GPUI Stages 1–2 (`apps/desktop-gpui`):**
  - Scaffolded 100% pure-Rust Windows desktop app on GPUI (`gpui-pre 0.3.14`, DirectX 11 + Windows DirectWrite + Taffy Flexbox) connected directly to the existing `netpane-daemon` Named Pipe IPC and embedded fallback engine.
  - Native 64px frameless Windows header using `WindowControlArea` (real drag, double-click maximize, Fitts's Law corner close, and Windows 11 Snap Layouts), bold centered navigation tabs with unread badge, and `● Live ETW` pill.
  - GPU-shadowed floating popovers (`deferred(...)` + `occlude()`) for the Brand Menu, Network Filter, and Graph Scale presets with click-outside and `Escape` dismissal.
  - DirectX 11 smooth 60 FPS continuous Graph & Time Machine Scrubber with sub-pixel DirectWrite timestamps, uncrowded `All Time`/`Month`/`Week` tick steps, zero-baseline noise suppression, click-and-drag emerald slice selector, focus-aware GPU throttling, BGRA-cached process icons, Floating Mini Viewer, and zero-window Windows System Tray support.
