# RE.LIC — Usage Guide

**RE.LIC** is a local, read-only code health check. Point it at a project
folder on your machine, including an app built quickly with AI coding tools; it
inspects the source **read-only** — never executing code, scripts, hooks, or
network calls — and produces an evidence-backed health report: security
concerns such as possible leaked credentials, testing gaps, dependencies,
technical debt and architecture, with a fix-it plan.

Everything — scans, evidence, saved reports, settings — stays on your device.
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

The RE.LIC window opens. Choose **Scan a folder**, read the **New scan**
screen, optionally list folders or files to skip, pick a local project
directory, and wait for the scan to finish. The health report follows.

With no project at hand, choose **View a sample report**. Sample data is
structured content — it never reads a folder and is labeled `SAMPLE DATA`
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

Last updated **2026-11-10**.

| Capability | Status |
| --- | --- |
| App shell, local-first visual system, test harness | Working |
| Claim/evidence/artifact model (`src/app/model.ts`) | Working |
| SQLite persistence, transactional saves, secret redaction | Working |
| Bounded file discovery + 8 evidence detectors | Working |
| Relative scan exclusions (up to 32) and path-free live progress | Working |
| File classification before text reading (code/docs/manifest/test/data/asset/binary) | Working |
| Indexed schema v3 with sequential migrations and WAL | Working |
| Architecture and technology-stack intelligence (modules, entry points, build files, API handlers) | Working |
| Dependency inventory with scopes, manifest lines, and lockfile-resolved versions | Working |
| Technical-debt signals (large files, duplication, branch density, possibly unused modules, documentation gaps) | Working |
| Testing-maturity signals and potential security-pattern findings | Working |
| Severity-ranked, evidence-linked report with recommendations and explicit limits | Working |
| Rules → findings, capabilities, opportunities, graph, resurrection | Working |
| Ten Tauri commands: select, scan, cancel, get, list, delete, demo, export Markdown, get/save preferences | Working |
| Saved reports with per-report finding counts, search, sort, Rescan, and delete confirmation | Working |
| Report outline, finding/dependency filters, evidence index, and capped rendering | Working |
| Markdown report export through the native save dialog | Working |
| Settings for default exclusions and reduced motion, stored locally | Working |
| Skip link, focus management, keyboard-operable controls, live announcements | Working |
| New scan screen, saved reports, scan progress, cancellation | Working |
| Health report with summary, fix-it plan, leaked-credential list, and evidence disclosure | Working |
| Custom SVG Idea map (Product ideas, experimental) | Working |
| Product idea plan with sample-data labeling | Working |
| Windows installer and standalone executable | Working (unsigned; no auto-update) |
| WebdriverIO E2E journey | Skeleton present; not yet run here |

### What the current UI actually is

A complete local MVP. The shell keeps a skip link, header, breadcrumbs, and
Settings reachable from every view. Home offers **Scan a folder**, **View a
sample report**, and **Saved reports** with per-report finding counts,
search, sorting, loading and empty states, **Rescan** on every row, and
deletion after inline confirmation; full reports are fetched only when an entry
is opened. The **New scan** screen states the local-only limits before any
read, notes that dependency and build folders (`node_modules`, `.git`, `dist`,
`build`, `.venv` and similar) are always skipped, offers chips for other
folders people often skip, validates entries field by field, and pre-fills
saved defaults. The scanning screen shows only the stages the backend reports:
discovery stays indeterminate, analysis becomes determinate once the file
total is known, and `Cancel scan` stops the walk between entries. A failed scan
explains what to do next; `Retry scan` appears only when retrying can help,
beside `Choose another folder`. Dropping a folder on the window starts a scan
with your skip list; a drop during a scan shows "A scan is already running."

The health report opens with a summary: a 0–100 health score (Good, Needs
work or At risk), health signals, the top issues with a link to each in the
report, and a fix-it plan with a Fix-it SPEC prompt to copy into an AI coding
tool. A partial scan shows a banner. Sections follow in the order to act on
them: Security concerns (possible leaked credentials listed first, by location
with the `[REDACTED]` marker only), Testing, Dependencies, Maintainability &
technical debt, Architecture & technology, Other notes, and All
recommendations. What the app does, Recent activity, Measurements, Identity
and Scan coverage start collapsed, followed by "What this report can’t check"
— for example, whether the code runs, whether tests pass, or whether a
dependency has known vulnerabilities. Findings carry an impact level, a label
(Found in code, Inferred, Educated guess or Suggestion), a High, Medium or Low
confidence, a recommendation, and a `Show evidence` disclosure with relative
path, line range and observation. Finding and dependency groups support text
search, impact filters, and 50-row paging. **Rescan** and `Export Markdown`
sit in the report header. **Product ideas (experimental)** is collapsed at
the end, with idea cards, a keyboard-operable Idea map and a plan per idea.

---

## How a scan works

1. **New scan.** You pick a local source folder. RE.LIC reads only that
   folder. It never runs your code, package scripts, Git hooks, or any network
   request. The optional skip list accepts up to 32 paths relative to the
   chosen folder (for example `node_modules` or `dist/generated`); absolute
   paths and dot segments are rejected, and the list applies to the current
   scan. Dependency and build folders are always skipped. The New scan screen
   pre-fills default skip entries saved in Settings.
2. **Scanning.** A bounded walk classifies files and detects evidence:
   manifests, language, entry points, tests, docs, markers, Git activity, and
   potential credentials. Classification runs before any text read: code,
   documentation, manifests, tests, and small data files may be read, while
   binaries, assets, generated bundles, and lockfiles are not mined for text
   evidence. Limits: 5,000 files, 1 MiB per file, 64 KiB of text inspected per
   file, 64 MiB total, depth 32, 50,000 directory entries, and 30 seconds.
   Evidence is capped at 64 items per file and 5,000 per scan. Hitting a limit, or failing to read an entry, marks
   the report `partial` instead of failing silently, and the report shows a
   partial-scan banner. Symlinks, junctions, and
   other reparse points are skipped; a `.git` pointer that resolves outside the
   selected folder is ignored. The work runs on a blocking worker, the renderer
   receives path-free discovery and analysis counts, and `Cancel scan` stops
   the walk between entries. A scan cancelled before it commits saves nothing;
   one whose cancel arrives after the final check may remain in Saved reports.
3. **Saved reports.** Each real scan becomes an immutable report in a local SQLite
   database. The schema is versioned (`user_version`); upgrades run as
   sequential, additive transactions, so existing reports are kept and
   gains new indexes without a rebuild. The schema cascades dependent rows when
   a source is removed. Saved reports can be deleted after an inline confirmation;
   this removes the saved scan from the database and never touches the scanned
   folder. A folder with no files is saved with status `empty`; the report
   states that no files were found.
4. **Health report.** Every conclusion is labeled **Found in code**,
   **Inferred**, **Educated guess** or **Suggestion**, and every feature,
   finding and product idea links to evidence you can inspect. Nothing is
   asserted without a source. Measured values (file sizes, line counts,
   test/file ratios, dependency declarations, entry points) are found in code;
   framework, layering, and dead-code judgments are inferred and say what they
   were inferred from. Findings are sorted by impact and then confidence; each
   carries a recommendation. Possible leaked credentials keep the health score
   below Good until they are gone.
5. **Rescan.** Choose **Rescan** on a saved report or in the report header.
   Within a session RE.LIC reuses the folder you chose; otherwise it asks you
   to choose the folder again, because it never stores folder paths. The new
   report compares itself with the previous scan.
6. **Product ideas (experimental).** A collapsed section with idea cards, an
   Idea map (a custom SVG, no graph library) and an evidence-linked plan for
   each idea.
7. **Sample report.** The sample report is static, in-memory data. It never
   routes through a scan, is never persisted as user data, and never implies
   your code was analyzed.

### Export and settings

- **Export Markdown.** Open a report and choose `Export Markdown`. The native
  save dialog suggests a bounded name such as `relic-my-project-2026-11-10.md`;
  you choose the folder and may rename it. Rust writes the file from the saved
  report, so the export contains the same redacted evidence as the report. It
  does not re-read the folder, include file bodies, or include the Idea map. A
  cancelled dialog writes nothing. The report announces `Report exported as
  <name>.` or a save error.
- **Settings.** Choose `Settings` in the header. Default skip entries are one
  entry per line (up to 32, 128 characters each); entries must be relative
  paths without backslashes, drive letters, `.`/`..` segments, or control
  characters, and invalid or duplicate entries are identified before saving.
  `Reduce motion` disables the app's transitions
  in addition to the operating-system preference. Both values are stored in the
  local SQLite `preference` table, apply to the whole device profile, and are
  never sent anywhere. Corrupt stored values fall back to defaults instead of
  blocking the app.

### Privacy limits

Credential evidence is stored **only** as
`Potential credential detected [REDACTED]` plus category and source location.
The raw value is never persisted, logged, or displayed. Absolute paths never
appear in evidence, errors, or the UI. Git activity is read only from the
selected folder's own metadata; links and `gitdir:` pointers that resolve
outside the selected folder are ignored.

Intelligence adds no outbound data flow. No vulnerability feed or advisory API
is consulted, so the app never calls a package vulnerable. No AI model is
invoked: the report is deterministic, and there is no account, key, or prompt
that could send source code anywhere.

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
  `...\release\bundle\nsis\RE.LIC_0.3.0_x64-setup.exe`.

The installer needs no administrator rights. It installs to
`%LOCALAPPDATA%\RE.LIC` and creates Desktop and Start Menu **RE.LIC** shortcuts
plus an uninstall entry. It is unsigned and has no auto-update; Windows
SmartScreen warns on first launch. If WebView2 is missing, the installer
downloads Microsoft's bootstrapper silently — the app itself never goes online.

The app icon lives in `src-tauri/icons/app-icon.svg`; the repository stores only
the SVG, so a fresh clone runs `npm run icons` once to generate the PNG/ICO/ICNS
set the bundle step needs. The same command regenerates the set after an icon
change.

`@tauri-apps/api` and the Rust `tauri` crate are aligned on the 2.12 minor
release. If you update one, update the other before building. If the CLI still
reports a mismatch, see *Troubleshooting*; use
`npm run tauri build -- --ignore-version-mismatches` only as a local workaround,
never for a distributed build.

### Send the app

The primary deliverable is the single-file installer
`release/RELIC-0.3.0-windows-x64-setup.exe`. A recipient runs it once, then
clicks the **RE.LIC** icon on the Desktop or Start Menu.

`release/RELIC-0.3.0-windows-x64.zip` is the no-install alternative: the
standalone executable plus `QUICKSTART.md`, this guide, and `SHA256SUMS.txt`.
Recipients need Windows 10/11 x64 and WebView2; they do not need Rust or
Node.js. Tagged releases are built by the CI `package` job, which also writes
`SHA256SUMS.txt`; every pull request from this repository builds the installer,
installs it silently and checks that a window opens. A manual install → launch
→ demo smoke test last passed on Windows 11 on 2026-11-04 for the 0.1.0 build.
Regenerate the checksums after changing any packaged file.

Before an E2E run, build the release binary and install the E2E prerequisites:

- `npm install` to install the WebdriverIO dev dependencies.
- `cargo install tauri-driver --locked`.
- On Windows, put `msedgedriver` on `PATH`.

Then run `npm run test:e2e`. The config fails with an actionable message when
`tauri-driver` or the release binary is missing.

This suite has not been executed for 0.3.0, and GitHub-hosted Windows runners
are not a usable environment for it: WebView2 Runtime 150 and later ignore the
`--remote-debugging-port` argument for elevated processes, while hosted runners
run elevated, so `tauri-driver` cannot create a session. Use a non-elevated
interactive Windows host with a matching Edge WebDriver, or a self-hosted runner
that is not elevated, until Tauri provides a compatible driver path.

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
  features/           Home, excavation, artifact report, settings, graph, resurrection
src-tauri/            Rust backend
  migrations/         Versioned, additive schema migrations
  src/persistence/    SQLite store + migration runner
  src/discovery/      Bounded read-only walk + exclusions
  src/detectors/      File classification + facts + evidence detectors
  src/intelligence/   Architecture, dependencies, debt, testing, risk, profile
  src/domain/         Rules, graph, resurrection
  src/export/         Markdown report renderer
  src/services/       Scan orchestration + preferences (blocking worker)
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
- Markdown export writes only the redacted report already saved on this PC, and
  only after you choose a destination in the native save dialog.
- No vulnerability database and no vulnerability verdicts; security findings
  are pattern matches for you to review.
- No AI model, key, or prompt; analysis is deterministic and offline.
- Every claim typed; every derivative claim linked to evidence IDs.
- Demo content is never presented as scan output.

---

## Troubleshooting

| Symptom | Fix |
| --- | --- |
| `cargo: command not found` | Add `%USERPROFILE%\.cargo\bin` to `PATH` or restart the terminal after rustup. |
| Build error mentioning `link.exe` | Install Visual Studio Build Tools with the **C++ workload** (MSVC), then retry. |
| `os error 4551` while building | Machine application-control policy is blocking a freshly built executable, sometimes even a build script. Try a writable target directory outside the project (`CARGO_TARGET_DIR`); if build scripts are blocked there too, the host policy must allow the build. |
| `cargo test` says the test binary was blocked | Application-control policy refused to execute the freshly linked test executable. Compilation still succeeds; run the suite on a host whose policy allows it. |
| Tauri CLI rejects the build with a version mismatch | The `@tauri-apps/api` minor must match the Rust `tauri` crate minor. Align them with an install; as a last resort only, `npm run tauri build -- --ignore-version-mismatches`. |
| `STATIC_VCRUNTIME is deprecated` warning during build | A harmless notice from the Tauri build script in the installed version; the release binary still completes. It is not a build failure. |
| Port 5173 already in use | Another Vite instance is running; use it or stop it. |
| `test:e2e` says tauri-driver is missing | Install it with `cargo install tauri-driver --locked`; on Windows also put `msedgedriver` on `PATH`. |

## Getting help or reporting issues

Report issues through the GitHub repository's Issues tab. The design
specification and the implementation plan under `docs/superpowers/` record what
was specified, built, and deliberately deferred.
