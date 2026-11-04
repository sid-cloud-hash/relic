# RE.LIC

<img src="src-tauri/icons/app-icon.svg" alt="RE.LIC icon" width="96" align="right" />

**Local-first product archaeology for Windows.** Point RE.LIC at a project
folder; it reads the folder **read-only** — never running code, package
scripts, Git hooks, or network requests — and produces an evidence-linked
report, an opportunity graph, and resurrection plans for the product hidden
inside old code.

Everything stays on your device: no account, no cloud, no remote AI.

## Status

Version 0.1.0, a local MVP for Windows 10/11 x64. The installer is unsigned, so
Windows SmartScreen warns on first launch, and there is no auto-update.
Automated end-to-end UI tests have not been run; see
[Known limitations](#known-limitations).

## What it does

- **Bounded read-only scan.** Up to 5,000 files, 1 MiB per file, 64 MiB total,
  depth 32, 50,000 entries, and 30 seconds. Limit hits mark the artifact
  `partial` rather than failing. Symlinks and out-of-tree `.git` pointers are
  skipped. `Cancel scan` stops the walk and saves nothing.
- **Evidence-first conclusions.** Every statement is typed as `ObservedFact`,
  `InferredInsight`, `Hypothesis`, or `Recommendation`, and every capability,
  finding, and opportunity links to evidence IDs you can inspect.
- **Artifact vault.** Scans are stored in a local SQLite database; the vault
  lists summaries and loads full artifacts only when opened.
- **Opportunity graph.** A hand-built SVG across repository, capability,
  problem, audience, product, monetization, and resurrection layers.
- **Resurrection plans.** Assets, gaps, scope, roadmap, validation,
  assumptions, uncertainty, and evidence IDs for bringing a product back.
- **Demo specimen.** Static, in-memory sample data, always labeled
  `DEMO SPECIMEN`; it never reads a folder and is never saved as user data.

## Safety guarantees

- Read-only, bounded scans; nothing in the analyzed repository is executed.
- No raw secrets anywhere in evidence, errors, or logs — a category, a redacted
  marker, and a source location only.
- No absolute source paths in evidence, errors, or the UI.
- No GitHub, Supabase, Hugging Face, or any remote endpoint at runtime.
- Demo content is never presented as scan output.

## Install

Requirements: Windows 10/11 x64 and the Microsoft Edge WebView2 Runtime (present
on Windows 11 and current Windows 10). No Rust or Node.js is needed to run the
app.

The packaged installer is a generated binary and is not stored in this
repository. Build it once with the steps below; the result is a single
`RELIC-0.1.0-windows-x64-setup.exe`.

1. Run the installer.
2. If SmartScreen warns, choose **More info → Run anyway** (the build is
   unsigned).
3. The installer adds **RE.LIC** to the Desktop and Start Menu and installs to
   `%LOCALAPPDATA%\RE.LIC` without administrator rights.

Saved artifacts live in `%APPDATA%\com.relic.app\relic.sqlite`. Uninstalling
removes the program but not the database.

## Build from source

Prerequisites: Node.js 24+, npm, Rust stable (MSVC toolchain), and Visual Studio
Build Tools with the Desktop development with C++ workload.

```bash
npm install
npm run icons          # first clone only: generate the binary icon set
npm run tauri dev      # desktop app
npm run build          # renderer bundle
npm run tauri build    # NSIS installer + standalone exe
```

The installer is written to `src-tauri/target/release/bundle/nsis/`, or under
`%CARGO_TARGET_DIR%\release\bundle\nsis\` when that variable is set. The app
icon source is `src-tauri/icons/app-icon.svg`; `npm run icons` regenerates the
PNG, ICO, and ICNS files the bundle step needs.

If the Tauri CLI reports a version mismatch, align `@tauri-apps/api` with the
Rust `tauri` crate. As a local workaround only,
`npm run tauri build -- --ignore-version-mismatches` still produces a build.

## Test

```bash
npm test           # Vitest + Testing Library
npm run typecheck  # strict TypeScript, no emit
npm run build      # production renderer bundle
cd src-tauri
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo test
```

The WebdriverIO E2E skeleton is in `tests/e2e/`; it needs `tauri-driver`, a
release build, and `msedgedriver`, and has not been executed here.

## Project layout

```
src/                  React renderer
  app/                DTOs, Tauri facade, accessible shell
  components/         Claim badge, demo badge, evidence disclosure
  features/           Home, excavation, report, graph, resurrection
src-tauri/            Rust backend
  src/persistence/    SQLite store and migrations
  src/discovery/      Bounded read-only walk
  src/detectors/      Evidence detectors
  src/domain/         Rules, graph, resurrection
  src/services/       Scan orchestration
tests/frontend/       Vitest + Testing Library
tests/e2e/            WebdriverIO skeleton
docs/superpowers/     Design specification and implementation plan
release/              Installer and recipient documentation
```

Data flow is one-directional: UI → `tauriApi` → Rust command → SQLite → DTO →
UI. The renderer never touches the filesystem, database, shell, Git, or network
directly.

## Documentation

- [USAGE.md](USAGE.md) — capabilities, scan behavior, build and troubleshooting.
- [release/QUICKSTART.md](release/QUICKSTART.md) — recipient guide for the
  packaged app.
- [docs/superpowers/specs](docs/superpowers/specs/2026-09-22-relic-phase-0-design.md)
  and [plans](docs/superpowers/plans/2026-09-22-relic-local-mvp.md) — the
  binding design and delivery plan.

## Known limitations

- Unsigned installer and executable; no auto-update and no installer signing.
- Automated E2E has not been run. A manual install → launch → demo smoke test
  passed on Windows 11.
- The app is Windows-first; no other platform bundles are configured.
- The MVP has no delete action for saved artifacts; remove the local database
  file to clear the vault.
- Scans are bounded by design; very large repositories are reported as
  `partial`, not analyzed exhaustively.

## License

No license has been chosen for this project yet. All rights are reserved by the
author until a license is added.
