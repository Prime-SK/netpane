---
name: netpane-dev
description: Engineering standards, Rust/Windows safety guardrails, Tauri v2 IPC patterns, and clean-room rules for developing Netpane.
---

# Netpane Development Skill

Follow these guardrails on every change to the Netpane workspace:

## 1. Rust Safety & Daemon Reliability
- Never use `.unwrap()`, `.expect()`, or `panic!()` inside `crates/daemon`, `crates/storage`, `crates/detector`, `crates/platform-windows`, or `apps/desktop/src-tauri`. Propagate typed errors via `thiserror` / `anyhow`.
- Keep `unsafe` strictly confined to `crates/platform-windows`. Every `unsafe` block MUST have a `// SAFETY:` comment explaining pointer lifetimes, buffer bounds, and Win32 handle cleanup.
- Keep `crates/core-model`, `crates/storage`, `crates/detector`, `crates/geoip`, and `crates/platform-traits` 100% OS-agnostic so future Linux/macOS/Android targets compile cleanly.

## 2. Tauri v2 & Desktop UI Discipline
- Never block the Tauri main thread inside `#[tauri::command]`; use `async fn` and offload I/O or DB queries cleanly.
- Scope permissions strictly in `apps/desktop/src-tauri/capabilities/default.json` (never use wildcard permissions) and enforce a strict CSP in `tauri.conf.json`.
- Render high-frequency graphs on HTML5 `<canvas>` with `requestAnimationFrame` throttling rather than re-rendering thousands of SVG DOM nodes every second.
- Preserve Netpane's calm, high-contrast dark/light visual clarity: consistent spacing, tabular numerals (`font-variant-numeric: tabular-nums`) for byte rates so numbers never jitter horizontally.

## 3. Verification, Documentation & Autonomous Git Workflow
- After adding or modifying crates, update `docs/architecture/MAP.md` and `CHANGELOG.md`.
- Record major technical trade-offs in `docs/adr/DECISIONS.md`.
- Add deterministic JSON/trace fixtures in `fixtures/` whenever implementing new rollup, protocol classification, or security detector logic.
- Manage Git autonomously on every feature or fix: work on a descriptive branch (`feat/...`, `fix/...`), make clean atomic Conventional Commits once clippy/tests/build pass, merge cleanly back into `main` with `--no-ff`, and delete merged local branches.
