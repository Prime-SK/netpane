# Third-Party Notices

Netpane is built using 100% open-source Rust crates and embedded offline reference datasets. Every direct and transitive dependency is tracked in `Cargo.lock`.

## Key Upstream Ecosystems

- **Rust & Cargo Ecosystem** — MIT / Apache-2.0 licensed crates including `tokio`, `serde`, `rusqlite` (bundled SQLite — Public Domain), `thiserror`, `tracing`, `chrono`, `rfd`, `arboard`, `tray-icon`, `resvg`, and Microsoft's `windows` crate.
- **GPUI (`gpui-pre 0.3.14`)** — Apache-2.0 licensed GPU-accelerated Rust UI framework originally developed by Zed Industries (DirectX 11 + DirectWrite + Taffy Flexbox).
- **Lucide Icons** — ISC licensed minimalist SVG icon paths embedded into `apps/desktop/src/assets.rs`.
- **Offline Reference Data:**
  - **IEEE OUI Registry** — Offline MAC address vendor prefixes (public registry).
  - **Offline CIDR / Hostname GeoIP Table** — Local country lookup table inside `crates/geoip`.

## Independent Project Notice

Netpane is an independent, clean-room open-source project written from scratch in Rust and is not affiliated with, endorsed by, or derived from any proprietary network monitor or firewall product.
