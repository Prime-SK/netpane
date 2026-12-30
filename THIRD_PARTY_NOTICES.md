# Third-Party Notices

Netpane is built using open-source Rust crates, frontend packages, and offline reference datasets. Every direct and transitive dependency is tracked in `Cargo.lock` and `apps/desktop/package-lock.json`.

## Key Upstream Ecosystems

- **Rust & Cargo Ecosystem** — MIT / Apache-2.0 licensed crates including `tokio`, `serde`, `rusqlite` (bundled SQLite — Public Domain), `thiserror`, `tracing`, `chrono`, and Microsoft's `windows` crate.
- **Tauri v2** — MIT / Apache-2.0 licensed desktop framework.
- **React / Vite / Tailwind CSS / Lucide Icons** — MIT / ISC licensed frontend tooling.
- **Optional Future Datasets (Phase 3):**
  - **DB-IP Lite / GeoLite2** — Offline IP-to-country lookup (will include exact attribution notice when bundled).
  - **IEEE OUI Registry** — Offline MAC address vendor lookup (public registry).
  - **WinDivert (Optional Backend, Phase 3)** — Dual-licensed `LGPL-3.0 / GPL-2.0`. If enabled, users retain the right to replace the dynamic library per LGPL-3.0 / GPL-3.0 terms.

## Independent Project Notice

Netpane is an independent open-source project and is not affiliated with, endorsed by, or derived from any proprietary network monitor or firewall product.
