<div align="center">
  <img src="apps/desktop/src-tauri/icons/128x128@2x.png" alt="Netpane Logo" width="112" height="112" />
  <h1>Netpane</h1>
  <p><strong>Fast, free, open-source visual network monitor and personal firewall — written in Rust.</strong></p>

  <p>
    <a href="LICENSE"><img src="https://img.shields.io/badge/license-GPL--3.0--or--later-blue.svg" alt="License: GPL-3.0-or-later" /></a>
    <img src="https://img.shields.io/badge/platform-Windows%2010%2F11-0078D6.svg" alt="Platform: Windows 10/11" />
    <img src="https://img.shields.io/badge/built%20with-Rust%20%2B%20Tauri%20v2-orange.svg" alt="Built with Rust and Tauri v2" />
    <img src="https://img.shields.io/badge/status-Active%20Development%20(Phase%202)-22c55e.svg" alt="Status: Active Development (Phase 2)" />
  </p>
</div>

---

## Why Netpane?

Most network monitors force an awkward trade-off: either raw command-line tables that are hard to read, or polished visual apps that lock basic history, firewall modes, and exports behind expensive subscriptions.

**Netpane** gives you a calm, visual, real-time window into everything happening on your network — backed by a lightweight Rust background service, with **unlimited local history**, **zero telemetry**, and **no paywalls**.

## Desktop Features (Windows First)

### Working Today (Phases 1 & 2)
- **Live 60 FPS Traffic Graph & Time Machine:** Smooth gliding incoming/outgoing area chart with synchronized vertical time gridlines, click-and-drag slice inspection, breakdowns by **Apps**, **Traffic**, **Publishers**, and **Hosts**, plus unlimited local history via automatic SQLite rollups (`1s` / `1m` / `1h`).
- **Usage Analytics, Calendar & Per-Network Filtering:** Full `Day` / `Week` / `Month` / `Custom` calendar picker, automatic Windows Wi-Fi / Ethernet / Cellular network detection, custom **Network Grouping** (combine Home Wi-Fi and Home Ethernet into one view while ignoring Mobile Hotspot or Campus Wi-Fi), donut totals, **LAN vs. WAN** comparison, ISP data caps, and unlimited CSV/JSON exports.
- **Native Windows WFP Personal Firewall:** User-mode **Windows Filtering Platform (WFP)** engine with one-click Block/Allow flame toggles, custom **Firewall Profiles** (Home / Public / Work / Custom), and instant **Lockdown Mode** kill-switch.
- **Local Security Alerts:** 100% local detectors for first-time app connections, binary SHA-256 changes, Authenticode signature checks (`WinVerifyTrust`), `hosts`/DNS/proxy changes, and bandwidth data cap alerts, paired with grouped Alerts view and quiet toasts.
- **Daily Comfort:** Always-on-top **Floating Mini Viewer**, System Tray quick toggles (`Mini Viewer`, `Lockdown`, `Incognito`, `Close to Tray`), and Light & Dark themes.

### Coming Next (Phase 3)
- **Things (LAN Scanner):** Discover devices on your local network with offline IEEE OUI vendor lookup, custom labels, and new-device alerts.
- **Ask-to-Connect Mode & Network Guards:** Live Allow/Block prompts for new apps, ARP spoofing & Evil Twin Wi-Fi detection, offline GeoIP country flags, and signed Windows installers (`.msi` / `.exe`).

> **Roadmap Note:** We are building the **Windows Desktop app to 100% completion first**. A companion Android app sharing the core Rust crates via UniFFI is planned right after desktop v1.0.

## Architecture Overview

Netpane splits privileged network inspection from the user interface so it runs safely 24/7 with minimal RAM:

```mermaid
flowchart LR
    OS["Windows OS\n(ETW Network/DNS + IP Helper + WFP)"] --> Daemon["netpane-daemon\nPrivileged Rust Service"]
    Daemon <--> DB[("SQLite WAL\n1s / 1m / 1h Rollups")]
    Daemon <--> Pipe["ACL-Locked Named Pipe IPC"]
    Pipe <--> UI["Netpane Desktop UI\nTauri v2 + Mini Graph + Tray"]
```

Read more in [docs/architecture/MAP.md](docs/architecture/MAP.md) and [docs/adr/DECISIONS.md](docs/adr/DECISIONS.md).

## Workspace Structure

```text
netpane/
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
│   └── desktop/            # Tauri v2 desktop application (React + TypeScript + Canvas)
├── docs/                   # Architecture maps, IPC spec, DB schema, ADRs
└── fixtures/               # Deterministic replay fixtures for automated testing
```

## Development Prerequisites (Windows)

1. **Rust toolchain** (`x86_64-pc-windows-msvc` via [rustup.rs](https://rustup.rs/))
2. **Visual Studio C++ Build Tools** (Desktop development with C++ workload + Windows 10/11 SDK)
3. **Node.js 22+** and **npm**
4. **WebView2 Runtime** (pre-installed on Windows 10/11)

### Quick Start

```powershell
# 1. Install frontend dependencies
cd apps\desktop
npm install

# 2. Run Rust workspace tests & lints
cd ..\..
cargo test --workspace
cargo clippy --workspace --all-targets

# 3. (Optional, recommended) Start the elevated daemon in an Administrator PowerShell
#    for full per-app ETW capture + live Windows WFP firewall blocking:
cargo run -p netpane-daemon

# 4. Launch the Desktop UI in a standard PowerShell window:
cd apps\desktop
npm run tauri dev
```

## Privacy & Clean-Room Notice

- **Zero Telemetry:** Netpane never sends your network history, app list, or browsing domains to any cloud server. All databases (SQLite, GeoIP, OUI vendor lookup) run locally on your device.
- **Independent Project:** Netpane is an independent, clean-room open-source project written from scratch in Rust and TypeScript. It is not affiliated with, endorsed by, or derived from any proprietary firewall vendor.

## Contributing & Security

- Please read [CONTRIBUTING.md](CONTRIBUTING.md) and our [Code of Conduct](CODE_OF_CONDUCT.md) before opening a pull request.
- Found a security vulnerability? Please follow [SECURITY.md](SECURITY.md) for private disclosure.

## License

Netpane is licensed under the **GNU General Public License v3.0 or later** (`GPL-3.0-or-later`). See [LICENSE](LICENSE) and [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md) for details.
