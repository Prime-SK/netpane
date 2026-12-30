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
