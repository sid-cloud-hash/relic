# RE.LIC — Usage Guide

**RE.LIC** is a local-first desktop app for *product archaeology*. Point it at a
project folder on your machine; it inspects the source **read-only** — never
executing code, scripts, hooks, or network calls — and produces an
evidence-backed report of what the product was, what it can do, and what could
be resurrected from it.

Everything — scans, evidence, artifacts, settings — stays on your device.
No account. No cloud. No remote AI.

---

## Quick start

### Prerequisites

- Node.js 24+ and npm.
- Rust (stable, MSVC toolchain) via [rustup](https://rustup.rs/).
- On Windows, Visual Studio Build Tools with the **Desktop development with C++**
  workload (for `link.exe`).
- `cargo` must be on `PATH` for the terminal you use.

### Run the desktop app

```bash
npm install
npm run tauri dev
```

The RE.LIC window opens. Choose **Excavate a folder**, read and confirm the
consent screen, pick a local project directory, and wait for the scan stages to
finish. The report, opportunity graph, and resurrection plan follow.

With no project at hand, choose **Open demo specimen**. Demo data is structured
sample content — it never reads a folder and is labeled `DEMO SPECIMEN`
everywhere it appears.

> `npm run dev` alone starts the browser preview, but Tauri commands are not
> available in a normal browser tab. The folder picker and demo only work in
> the desktop window.

### Verify the install

```bash
npm test           # Vitest + Testing Library (jsdom)
npm run typecheck  # strict TypeScript, no emit
npm run build      # production renderer bundle
```

---

## What works today

Last updated **2026-11-04**.

| Capability | Status |
| --- | --- |
| App shell, local-first visual system, test harness | Working |
| Claim/evidence/artifact model (`src/app/model.ts`) | Working |
| SQLite persistence, transactional saves, secret redaction | Working |
| Bounded file discovery + 8 evidence detectors | Working |
| Rules → findings, capabilities, opportunities, graph, resurrection | Working |
| Six Tauri commands: select, scan, cancel, get, list, demo | Working |
| Consent gate, artifact vault, excavation progress, cancellation | Working |
| Artifact report with evidence disclosure | Working |
| Custom SVG seven-layer opportunity graph | Working |
| Resurrection plan with demo labeling | Working |
| Windows installer and standalone executable | Working (unsigned; no auto-update) |
| WebdriverIO E2E journey | Skeleton present; not yet run here |

### What the current UI actually is

A complete local MVP. The home screen offers folder excavation, the built-in
demo specimen, and a vault of saved artifacts. The consent screen states the
local-only limits before any read. Excavation shows five stages on a timer; the
last stage stays active until the scan actually returns, and `Cancel scan`
aborts the running scan without saving an artifact. A failed scan offers
`Retry scan` and `Choose another folder` instead of trapping you on the same
path. The vault refreshes after a scan, so `Back to vault` shows what was just
saved, and it loads artifact summaries only — the full report is fetched when
you open an entry. An empty folder is reported as `empty`, not as a completed
scan with zero findings. The report shows identity, anatomy, capabilities,
dormancy, signals, and opportunities; every card carries a claim type and a
`Show evidence` disclosure with relative path, line range, observation,
confidence, redaction status, and rule ID. The graph is a hand-built SVG with
keyboard-operable node buttons; it grows vertically for crowded layers, and
selecting a product node opens its resurrection plan. The plan separates
assets, gaps, scope, roadmap, validation, assumptions, uncertainty, and
evidence IDs.

---

## How a scan works

1. **Consent gate.** You pick a local source folder. RE.LIC reads only that
   folder. It never runs your code, package scripts, Git hooks, or any network
   request.
2. **Excavation.** A bounded walk classifies files and detects evidence:
   manifests, language, entry points, tests, docs, markers, Git activity, and
   potential credentials. Limits: 5,000 files, 1 MiB per file, 64 MiB total,
   depth 32, 50,000 directory entries, and 30 seconds. Evidence is capped at
   64 items per file and 5,000 per scan. Hitting a limit marks the artifact
   `partial` instead of failing silently. Symlinks, junctions, and other
   reparse points are skipped; a `.git` pointer that resolves outside the
   selected folder is ignored. The work runs off the UI thread, and
   `Cancel scan` stops the walk between entries and persists nothing.
3. **Vault.** Each real scan becomes an immutable artifact in a local SQLite
   database. The schema cascades dependent rows when a source is removed, but
   the MVP UI exposes no delete action. A folder with no files is saved with
   status `empty`; the report states that no files were found.
4. **Report.** Every conclusion is a typed claim — `ObservedFact`,
   `InferredInsight`, `Hypothesis`, or `Recommendation` — and every capability,
   finding, and opportunity links to one or more **evidence IDs** you can
   inspect. Nothing is asserted without a source.
5. **Capability graph.** A custom SVG visualization (no graph library) across
   repository, capability, problem, audience, product, monetization, and
   resurrection layers.
6. **Resurrection.** Select a product node or an opportunity to follow an
   evidence-linked plan for bringing the product back.
7. **Demo mode.** The demo artifact is static, in-memory sample data. It never
   routes through a scan, is never persisted as user data, and never implies
   your code was analyzed.

### Privacy limits

Credential evidence is stored **only** as
`Potential credential detected [REDACTED]` plus category and source location.
The raw value is never persisted, logged, or displayed. Absolute paths never
appear in evidence, errors, or the UI. Git activity is read only from the
selected folder's own metadata; links and `gitdir:` pointers that resolve
outside the selected folder are ignored.

---

## Build Windows artifacts

```bash
npm run build
npm run tauri build
```

The renderer bundle is written to `dist/`. `bundle.active` is `true` with the
`nsis` target, so the build produces two artifacts:

- the standalone app at `src-tauri/target/release/relic.exe`, or under
  `%CARGO_TARGET_DIR%\release\relic.exe` when `CARGO_TARGET_DIR` is set;
- a per-user installer at
  `...\release\bundle\nsis\RE.LIC_0.1.0_x64-setup.exe`.

The installer needs no administrator rights. It installs to
`%LOCALAPPDATA%\RE.LIC` and creates Desktop and Start Menu **RE.LIC** shortcuts
plus an uninstall entry. It is unsigned and has no auto-update; Windows
SmartScreen warns on first launch. If WebView2 is missing, the installer
downloads Microsoft's bootstrapper silently — the app itself never goes online.

The app icon lives in `src-tauri/icons/app-icon.svg`; the repository stores only
the SVG, so a fresh clone runs `npm run icons` once to generate the PNG/ICO/ICNS
set the bundle step needs. The same command regenerates the set after an icon
change.

If the CLI rejects the build with a Tauri version mismatch, see
*Troubleshooting*. While the installed `@tauri-apps/api` lags the Rust crate,
this environment builds with
`npm run tauri build -- --ignore-version-mismatches`; align the versions before
public distribution rather than relying on that flag.

### Send the app

The primary deliverable is the single-file installer
`release/RELIC-0.1.0-windows-x64-setup.exe`. A recipient runs it once, then
clicks the **RE.LIC** icon on the Desktop or Start Menu.

`release/RELIC-0.1.0-windows-x64.zip` is the no-install alternative: the
standalone executable plus `QUICKSTART.md`, this guide, and `SHA256SUMS.txt`.
Recipients need Windows 10/11 x64 and WebView2; they do not need Rust or
Node.js. A manual install → launch → demo smoke test passed on Windows 11 on
2026-11-04. Regenerate the checksums after changing any packaged file.

Before an E2E run, build the release binary and install the E2E prerequisites:

- `npm install` to install the WebdriverIO dev dependencies.
- `cargo install tauri-driver --locked`.
- On Windows, put `msedgedriver` on `PATH`.

Then run `npm run test:e2e`. The config fails with an actionable message when
`tauri-driver` or the release binary is missing.

---

## Command reference

| Command | What it does |
| --- | --- |
| `npm run dev` | Vite browser preview at http://localhost:5173 (no Tauri commands) |
| `npm run tauri dev` | Desktop app: builds Rust, opens the RE.LIC window |
| `npm test` | Vitest suite (jsdom, Testing Library) |
| `npm run typecheck` | Strict TypeScript check, no emit |
| `npm run build` | Production renderer build to `dist/` |
| `npm run tauri build` | Production desktop binary |
| `npm run test:e2e` | WebdriverIO journey (requires tauri-driver and a release build) |

---

## Project layout

```
src/                  React renderer
  app/                DTOs, Tauri facade, accessible shell
  components/         Claim badge, demo badge, evidence disclosure
  features/           Home, excavation, artifact report, graph, resurrection
src-tauri/            Rust backend
  src/persistence/    SQLite store + migrations
  src/discovery/      Bounded read-only walk
  src/detectors/      Evidence detectors
  src/domain/         Rules, graph, resurrection
  src/services/       Scan orchestration
tests/frontend/       Vitest + Testing Library
tests/e2e/            WebdriverIO skeleton
docs/superpowers/     Binding spec + implementation plan
```

Data flow is one-directional: UI → `tauriApi` → Rust command → SQLite → DTO →
UI. The renderer never touches the filesystem, database, shell, Git, or
network directly.

---

## Safety guarantees

- Read-only, bounded scans — nothing in the analyzed repository is executed.
- No raw secrets anywhere in evidence, errors, or logs — redacted markers only.
- No absolute source paths in evidence, errors, or the UI.
- No GitHub, Supabase, Hugging Face, or any remote endpoint in the MVP.
- Every claim typed; every derivative claim linked to evidence IDs.
- Demo content is never presented as scan output.

---

## Troubleshooting

| Symptom | Fix |
| --- | --- |
| `cargo: command not found` | Add `%USERPROFILE%\.cargo\bin` to `PATH` or restart the terminal after rustup. |
| Build error mentioning `link.exe` | Install Visual Studio Build Tools with the **C++ workload** (MSVC), then retry. |
| `os error 4551` while building | Machine application-control policy is blocking build-script executables under the default target. Set `CARGO_TARGET_DIR` to a writable location outside the project (for example a temp directory) and rebuild. |
| Tauri CLI rejects the build with a version mismatch | The `@tauri-apps/api` minor must match the Rust `tauri` crate minor. Align them with an install; as a last resort only, `npm run tauri build -- --ignore-version-mismatches`. |
| `STATIC_VCRUNTIME is deprecated` warning during build | A harmless notice from the Tauri build script in the installed version; the release binary still completes. It is not a build failure. |
| Port 5173 already in use | Another Vite instance is running; use it or stop it. |
| `test:e2e` says tauri-driver is missing | Install it with `cargo install tauri-driver --locked`; on Windows also put `msedgedriver` on `PATH`. |

## Getting help or reporting issues

Report issues through the GitHub repository's Issues tab. The design
specification and the implementation plan under `docs/superpowers/` record what
was specified, built, and deliberately deferred.
