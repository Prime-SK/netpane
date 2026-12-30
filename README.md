<div align="center">
  <img src="assets/icons/128x128@2x.png" alt="Netpane Logo" width="112" height="112" />
  <h1>Netpane</h1>
  <p><strong>Fast, free, 100% pure-Rust visual network monitor and personal firewall for Windows.</strong></p>

  <p>
    <a href="LICENSE"><img src="https://img.shields.io/badge/license-GPL--3.0--or--later-blue.svg" alt="License: GPL-3.0-or-later" /></a>
    <img src="https://img.shields.io/badge/platform-Windows%2010%2F11-0078D6.svg" alt="Platform: Windows 10/11" />
    <img src="https://img.shields.io/badge/built%20with-100%25%20Rust%20%2B%20GPUI-orange.svg" alt="Built with 100% Rust and GPUI" />
    <img src="https://img.shields.io/badge/status-Desktop%20v1.0%20Ready-22c55e.svg" alt="Status: Desktop v1.0 Ready" />
  </p>
</div>

---

## Why Netpane?

Most network monitors force an awkward trade-off: either raw command-line tables that are hard to read, or polished visual apps that lock basic history, firewall modes, and exports behind expensive subscriptions — or bundle a heavy browser runtime that burns hundreds of megabytes of RAM.

**Netpane** gives you a calm, native DirectX 11 + DirectWrite window into everything happening on your network — written **100% in Rust** (zero Electron, zero WebView2, zero Node.js), backed by a lightweight Rust background service, with **unlimited local history**, **zero telemetry**, and **no paywalls**.

## Desktop Features (Windows v1.0 — 100% Free & Open Source)

- **Native Pure-Rust GPU UI (GPUI):** Powered by GPUI (DirectX 11 + Windows DirectWrite ClearType + Taffy Flexbox) with native Windows dragging, double-click maximize, Fitts's Law corner close, Windows 11 Snap Layouts, GPU-shadowed popovers, Light & Dark themes, and ultra-low memory/GPU usage.
- **Live 60 FPS Traffic Graph & Time Machine:** Smooth gliding incoming/outgoing area chart with synchronized sub-pixel time gridlines, click-and-drag slice inspection, optional **CPU / RAM hardware activity strip**, breakdowns by **Apps**, **Traffic**, **Publishers**, and **Hosts**, plus unlimited local history via automatic SQLite rollups (`1s` / `1m` / `1h`).
- **Usage Analytics, Calendar & Per-Network Filtering:** Full `Day` / `Week` / `Month` / `Custom` calendar picker, automatic Windows Wi-Fi / Ethernet / Cellular network detection, inline **Network Grouping & Renaming** (combine Home Wi-Fi and Home Ethernet into one view while ignoring Mobile Hotspot or Campus Wi-Fi), offline GeoIP country flags, GPU donut totals, **LAN vs. WAN** comparison, ISP data caps, and unlimited native CSV/JSON exports.
- **Things (Live LAN Scanner):** Collapsible **Connected Network Details** card (adapter, MAC, IP/prefix, gateway, DNS, link speed) plus native Windows ARP + bounded parallel `SendARP` subnet sweeps, offline IEEE OUI vendor lookup (with randomized MAC detection), inline device renaming/icons, and **New Device**, **ARP Spoofing**, and **Evil Twin Wi-Fi** alerts.
- **Native Windows WFP Personal Firewall:** User-mode **Windows Filtering Platform (WFP)** engine with live 60 FPS header wave, 3-way segmented mode switch (**Click to Block** | **Ask to Connect** | **Lockdown**), live bottom-right Allow / Once / Block prompt cards with automatic grandfathering for existing apps, custom **Firewall Profiles**, and opt-in manual **VirusTotal SHA-256** hash checks.
- **Local Security Alerts:** 100% local detectors for first-time app connections, binary SHA-256 changes, Authenticode signature checks (`WinVerifyTrust`), `hosts`/DNS/proxy changes, offline threat-list hits, and bandwidth data cap warnings with quiet bottom-right popups.
- **Daily Comfort & Native Service:** Always-on-top **Floating Mini Viewer**, zero-window **System Tray** mode, fixed-size **Settings** modal (with live DB size & `Compact DB`), persistent local preferences, confirmation dialogs, and native **Windows Background Service** mode (`netpane-daemon.exe --install-service`).

> **Roadmap Note:** The pure-Rust Windows Desktop app is 100% feature-complete for v1.0. Next on the roadmap: **Phase 4 — Android Companion App** sharing Netpane's core Rust crates via UniFFI (plus v1.1 encrypted mTLS Remote Monitoring).

## Architecture Overview

Netpane splits privileged network inspection from the native user interface so it runs safely 24/7 with minimal RAM:

```mermaid
flowchart LR
    OS["Windows OS\n(ETW Network/DNS + IP Helper + WFP)"] --> Daemon["netpane-daemon\nPrivileged Rust Service"]
    Daemon <--> DB[("SQLite WAL\n1s / 1m / 1h Rollups")]
    Daemon <--> Pipe["ACL-Locked Named Pipe IPC"]
    Pipe <--> UI["netpane.exe\nPure-Rust GPUI Desktop App\n(DirectX 11 + DirectWrite + Tray)"]
```

Read more in [docs/architecture/MAP.md](docs/architecture/MAP.md) and [docs/adr/DECISIONS.md](docs/adr/DECISIONS.md).

## Workspace Structure

```text
netpane/
├── assets/icons/           # Original Netpane brand icons (.ico, .png, .svg)
├── crates/
│   ├── core-model/         # Shared domain structs, alerts, firewall rules, IPC messages
│   ├── storage/            # SQLite WAL engine, migrations, multi-resolution rollups
│   ├── platform-traits/    # OS-agnostic collector, firewall, and LAN scanner traits
│   ├── platform-windows/   # Windows ETW, DNS ETW, IP Helper, WFP firewall, Authenticode
│   ├── detector/           # Local security & anomaly alert engine
│   ├── lan-scanner/        # Local network device discovery + OUI vendor lookup
│   ├── geoip/              # Offline GeoIP & threat feed matcher
│   └── daemon/             # Privileged Windows background service & IPC server
├── apps/
│   └── desktop/            # 100% pure-Rust GPUI native desktop app (`netpane.exe`)
├── installer/              # Pure-Rust NSIS Windows installer script (`netpane.nsi`)
├── scripts/                # Windows release build & packaging scripts
├── docs/                   # Architecture maps, IPC spec, DB schema, ADRs
└── fixtures/               # Deterministic replay fixtures for automated testing
```

## Development Prerequisites (Windows)

1. **Rust toolchain** (`1.88+`, `x86_64-pc-windows-msvc` via [rustup.rs](https://rustup.rs/))
2. **Visual Studio C++ Build Tools** (Desktop development with C++ workload + Windows 10/11 SDK)
3. *(Optional)* **NSIS** (`makensis`) if you want to compile the `.exe` setup wizard locally

### Quick Start

```powershell
# 1. Run all Rust workspace tests & lints
cargo test --workspace
cargo clippy --workspace --all-targets -- -D warnings

# 2. Build optimized release binaries (daemon + native GPUI desktop app)
cargo build --release -p netpane-daemon -p netpane-desktop

# 3. Start the elevated daemon (Administrator PowerShell)
#    for full per-app ETW capture + live Windows WFP firewall blocking:
.\target\release\netpane-daemon.exe

# 4. Launch the Desktop UI (regular PowerShell):
.\target\release\netpane.exe

# 5. Package portable ZIP + Windows NSIS Installer (.exe):
.\scripts\build-windows-installer.ps1
# Or install the background service directly (Administrator PowerShell):
.\target\release\netpane-daemon.exe --install-service
```

## Privacy & Clean-Room Notice

- **Zero Telemetry:** Netpane never sends your network history, app list, or browsing domains to any cloud server. All databases (SQLite, GeoIP, OUI vendor lookup) run locally on your device.
- **Independent Project:** Netpane is an independent, clean-room open-source project written from scratch in Rust. It is not affiliated with, endorsed by, or derived from any proprietary firewall vendor.

## Contributing & Security

- Please read [CONTRIBUTING.md](CONTRIBUTING.md) and our [Code of Conduct](CODE_OF_CONDUCT.md) before opening a pull request.
- Found a security vulnerability? Please follow [SECURITY.md](SECURITY.md) for private disclosure.

## License

Netpane is licensed under the **GNU General Public License v3.0 or later** (`GPL-3.0-or-later`). See [LICENSE](LICENSE) and [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md) for details.
