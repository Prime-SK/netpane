---
name: netpane-dev
description: Engineering standards, Rust/Windows safety guardrails, GPUI native desktop patterns, and clean-room rules for developing Netpane.
---

# Netpane Development Skill

Follow these guardrails on every change to the Netpane workspace:

## 1. Rust Safety & Daemon Reliability
- Never use `.unwrap()`, `.expect()`, or `panic!()` inside `crates/daemon`, `crates/storage`, `crates/detector`, `crates/platform-windows`, or `apps/desktop`. Propagate typed errors via `thiserror` / `anyhow`.
- Keep `unsafe` strictly confined to `crates/platform-windows`. Every `unsafe` block MUST have a `// SAFETY:` comment explaining pointer lifetimes, buffer bounds, and Win32 handle cleanup.
- Keep `crates/core-model`, `crates/storage`, `crates/detector`, `crates/geoip`, and `crates/platform-traits` 100% OS-agnostic so future Linux/macOS/Android targets compile cleanly.

## 2. Pure-Rust GPUI Desktop Discipline
- Never block the GPUI foreground UI thread; run all Named Pipe IPC, SQLite queries, and file dialogs on `cx.background_executor()`.
- Keep `WindowControlArea::Drag` strictly on sibling empty stretches between interactive controls, and rely on Windows native `WM_NCHITTEST` for `Min`/`Max`/`Close` without duplicate `.on_click` handlers.
- Render floating popovers and modals via `deferred(...)` + `occlude()` + soft `BoxShadow` (`elev_menu`), and render high-frequency waves/charts on DirectX 11 `canvas(...)` with focus-aware frame pacing.
- Preserve Netpane's calm, high-contrast dark/light visual clarity: consistent 4px spacing grid, OpenType tabular numerals (`tnum`) via `UiFont` so numbers never jitter horizontally.

## 3. Verification, Documentation & Autonomous Git Workflow
- After adding or modifying crates, update `docs/architecture/MAP.md` and `CHANGELOG.md`.
- Record major technical trade-offs in `docs/adr/DECISIONS.md`.
- Add deterministic JSON/trace fixtures in `fixtures/` whenever implementing new rollup, protocol classification, or security detector logic.
- Manage Git autonomously on every feature or fix: work on a descriptive branch (`feat/...`, `fix/...`), make clean atomic Conventional Commits once clippy/tests/build pass, merge cleanly back into `main` with `--no-ff`, and delete merged local branches.
