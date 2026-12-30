<div align="center">
  <img src="apps/desktop/src-tauri/icons/128x128@2x.png" alt="Netpane Logo" width="112" height="112" />
  <h1>Netpane</h1>
  <p><strong>Fast, free, open-source visual network monitor and personal firewall — written in Rust.</strong></p>

  <p>
    <a href="LICENSE"><img src="https://img.shields.io/badge/license-GPL--3.0--or--later-blue.svg" alt="License: GPL-3.0-or-later" /></a>
    <img src="https://img.shields.io/badge/platform-Windows%2010%2F11-0078D6.svg" alt="Platform: Windows 10/11" />
    <img src="https://img.shields.io/badge/built%20with-Rust%20%2B%20Tauri%20v2-orange.svg" alt="Built with Rust and Tauri v2" />
    <img src="https://img.shields.io/badge/status-Phase%200%20Foundation-yellow.svg" alt="Status: Phase 0" />
  </p>
</div>

---

## Why Netpane?

Most network monitors force an awkward trade-off: either raw command-line tables that are hard to read, or polished visual apps that lock basic history, firewall modes, and exports behind expensive subscriptions.

**Netpane** gives you a calm, visual, real-time window into everything happening on your network — backed by a lightweight Rust background service, with **unlimited local history**, **zero telemetry**, and **no paywalls**.

## Planned Desktop Features (Windows First)

- **Live Traffic Graph & Time Machine:** Smooth 60 FPS incoming/outgoing area chart with click-and-drag time selection, breakdowns by **Apps**, **Traffic**, **Publishers**, and **Hosts**, plus unlimited scrollable history powered by automatic SQLite rollups (`1s` / `1m` / `1h`).
- **Usage Analytics:** Donut totals, **LAN vs. WAN** split comparison, ranked Apps / Hosts / Traffic Type tables with dual-color download/upload bars, ISP data caps, and CSV/JSON exports.
- **Personal Firewall:** Native **Windows Filtering Platform (WFP)** engine with one-click Block/Allow toggles, Firewall Profiles (Home / Public / Work), Lockdown Mode, and Ask-to-Connect prompts.
- **Security Alerts:** 100% local detectors for first-time app connections, binary/signature changes, DNS/hosts/proxy modifications, ARP spoofing, and Evil Twin Wi-Fi.
- **Things (LAN Scanner):** Discover devices on your Wi-Fi/Ethernet subnet with offline IEEE OUI vendor detection, custom labels, and new-device alerts.
- **Daily Comfort:** Floating translucent **Mini Graph**, **Incognito Mode**, crisp Light & Dark themes, and ultra-low system-tray memory usage.

> **Roadmap Note:** We are building the **Windows Desktop app to 100% completion first**. A companion Android app sharing the core Rust crates is planned right after desktop v1.0.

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

# 3. Launch Desktop UI in development mode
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
