# Architecture Decision Records (`DECISIONS.md`)

Short log of major technical decisions and why they were chosen.

---

## ADR-001: Project Name — Netpane
- **Status:** Accepted
- **Context:** We needed a memorable, collision-free open-source name with zero trademark overlap.
- **Decision:** Name the project **Netpane** (`netpane`).
- **Consequences:** Clean branding across GitHub, crates.io, and Windows installers.

## ADR-002: License — GPL-3.0-or-later
- **Status:** Accepted
- **Context:** The project was born to keep full network monitoring and firewall capabilities free and open forever without paywalls.
- **Decision:** Use **GNU General Public License v3.0 or later** (`GPL-3.0-or-later`).
- **Consequences:** Guarantees derivative forks stay open-source and maintains full license compatibility if optional `WinDivert` (LGPL-3.0 / GPL-2.0) support is enabled in Phase 3.

## ADR-003: Split Privileged Daemon + Unprivileged Tauri v2 Desktop UI
- **Status:** Accepted
- **Context:** Always-on network capture and WFP firewall rules require elevated privileges, while the desktop UI needs 60 FPS graphs, light/dark themes, and low tray memory.
- **Decision:** Run a small Rust Windows Service (`netpane-daemon`) communicating over an ACL-locked Named Pipe with an unprivileged **Tauri v2** desktop UI (React + TypeScript + HTML5 Canvas).
- **Consequences:** Zero UAC prompts to open the UI, tiny binary size (~10–15 MB), and ultra-low background RAM when minimized to the system tray.

## ADR-004: Zero-Custom-Driver Windows Stack (ETW + Native WFP First)
- **Status:** Accepted
- **Context:** Shipping a custom `.sys` kernel driver requires an EV Code Signing Certificate and Microsoft WHQL attestation, creating a high barrier for open-source releases.
- **Decision:** Use built-in Windows **ETW (`Microsoft-Windows-Kernel-Network` + `Microsoft-Windows-DNS-Client`)** + **IP Helper API** for traffic attribution, and native user-mode **Windows Filtering Platform (WFP)** for firewall rules. Keep **WinDivert** as an optional pluggable trait backend in Phase 3 for true packet-pause Ask-to-Connect and TLS SNI inspection.
- **Consequences:** Works out of the box on Windows 10/11 with zero custom driver signing hurdles.

## ADR-005: Multi-Resolution SQLite WAL Rollups
- **Status:** Accepted
- **Context:** Unlimited network history in raw 1-second rows grows to gigabytes and stalls UI scrubbing.
- **Decision:** Store `1s` (24h), `1m` (30d), and `1h` (forever) rollups in SQLite WAL mode.
- **Consequences:** Unlimited history stays compact and responsive even after years of uptime.

## ADR-006: Complete Windows Desktop 100% Before Android Companion
- **Status:** Accepted
- **Context:** Splitting effort across Windows and Android too early slows down shipping a rock-solid daily driver.
- **Decision:** Build Windows Desktop to 100% completion (Phases 0–3) first while keeping `core-model`, `storage`, `detector`, and `geoip` strictly OS-agnostic so Android (Phase 4 via UniFFI + Kotlin Compose) reuses them directly.

## ADR-007: Pure-Rust Native Desktop UI with GPUI (`gpui-pre 0.3.14`)
- **Status:** Accepted (supersedes the WebView2 UI portion of ADR-003 incrementally across Stages 1–7)
- **Context:** Task Manager profiling showed `netpane-daemon.exe` uses only `13.7 MB` RAM (`0%` GPU), while Tauri v2's Chromium WebView2 runtime consumed `259–297 MB` RAM and `11–18%` GPU compared to GlassWire's `~87 MB` total (`0%` GPU). An initial `Iced 0.14` prototype lowered memory usage, but hit `iced_wgpu` solid-black shadow bugs over live canvases, non-CSS layout glitches, and softer `cosmic-text` rendering.
- **Decision:** Build the replacement native Windows desktop UI in `apps/desktop-gpui` using **GPUI (`gpui-pre 0.3.14`, Zed's DirectX 11 + Windows DirectWrite + Taffy Flexbox framework — proven in Arke at `~26.8 MB` RAM, `0%` CPU, `0%` GPU)**. Reuse all 8 existing Rust backend crates unchanged, keep `apps/desktop` intact as a visual reference until Stage 7 cutover, and prove Stages 1–2 (Shell, Popovers, 60 FPS Graph, Scrubber, Mini Viewer, and System Tray) before migrating the remaining tabs.
- **Consequences:** Native Windows ClearType typography, real `WindowControlArea` drag/maximize/Snap Layouts, GPU-shadowed `deferred(...)` popovers without clipping artifacts, full zero-window System Tray support, and browser-free memory/GPU footprint.
