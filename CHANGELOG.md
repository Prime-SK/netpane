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
