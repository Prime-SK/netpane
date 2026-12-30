# Contributing to Netpane

Thank you for helping make Netpane a fast, transparent, open-source network monitor and firewall!

## Core Engineering Principles

1. **Clean-Room Only:** All code, icons, and assets contributed to Netpane must be original or properly licensed under GPL-3.0-compatible terms. Never copy proprietary binaries, icons, or decompiled code.
2. **Zero Telemetry:** Never add analytics, crash uploads, or hidden outbound network calls. Any optional online lookup (such as Bring-Your-Own-Key VirusTotal) must be explicitly opt-in.
3. **Daemon Safety First:** The background daemon runs with elevated OS privileges. Avoid `.unwrap()`, `.expect()`, and `panic!()` in production code paths. Keep `unsafe` strictly isolated inside `crates/platform-windows` with clear `// SAFETY:` comments.
4. **Deterministic Tests:** Prefer deterministic fixture tests in `fixtures/` so core storage, rollup, firewall, and alert logic can be verified without needing live network traffic.

## Local Development Workflow

1. Fork the repository and create a short feature branch (`feat/...`, `fix/...`, `docs/...`).
2. Format, lint, and test before pushing:
   ```powershell
   cargo fmt --all --check
   cargo clippy --workspace --all-targets -- -D warnings
   cargo test --workspace
   ```
3. For desktop UI changes, also verify the native GPUI release build:
   ```powershell
   cargo build --release -p netpane-desktop
   ```
4. Update `docs/architecture/MAP.md` if you add a new crate or complete a milestone, and add an entry to `docs/adr/DECISIONS.md` for major architectural changes.
5. Open a pull request using the PR template.

## Licensing

By contributing to Netpane, you agree that your contributions will be licensed under **GPL-3.0-or-later**, matching [LICENSE](LICENSE).
