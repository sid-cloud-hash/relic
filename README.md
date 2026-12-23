# RE.LIC

<img src="src-tauri/icons/app-icon.svg" alt="RE.LIC icon" width="96" align="right" />

**A local, read-only code health check for Windows.** Point RE.LIC at a project
folder, including an app you put together quickly with AI coding tools, and it
reports what is there: architecture, dependencies, technical debt, testing
gaps, risky code patterns and leaked-credential markers. Every finding links to
the file and line it came from. RE.LIC never runs the code it reads and never
sends it anywhere: no account, no cloud, no remote AI.

## Download

**Windows 10/11 x64:** download `RELIC-0.3.0-windows-x64-setup.exe` from the
[0.3.0 preview release](https://github.com/sid-cloud-hash/relic/releases/tag/v0.3.0) and
run it. It installs for your user only and needs no administrator rights.

- The installer is unsigned. If Windows or your organization blocks it,
  stop. A matching checksum is not a trusted publisher signature.
- Each release lists SHA-256 checksums in `SHA256SUMS.txt`; see
  [release/QUICKSTART.md](release/QUICKSTART.md#verify-the-download) to check
  your download.
- Prefer not to install? The release also has a portable ZIP.

## Why RE.LIC

AI tools make it easy to ship a working app in a weekend and hard to know what
is inside it. Cloud scanners ask you to upload your code. RE.LIC answers the
first question without the second:

- **Nothing leaves your PC.** Scans are offline and deterministic; there is no
  network client in the app.
- **Nothing in your project runs.** No package scripts, Git hooks or builds;
  the folder is only read, within fixed limits.
- **Evidence, not opinions.** Each statement is labeled as an observed fact,
  an inference, a hypothesis or a recommendation, and links to its evidence.
- **Secrets stay secret.** A credential is stored only as a category, a
  redacted marker and a location, never its value.

## Status

Version 0.3.0 is the first public preview for Windows 10/11 x64. It is
unsigned, has no auto-update, and the full UI journey is still checked by hand;
see [Known limitations](#known-limitations). What changed in each version is in
[release/RELEASE-NOTES-0.3.0.md](release/RELEASE-NOTES-0.3.0.md) and
[release/RELEASE-NOTES-0.2.0.md](release/RELEASE-NOTES-0.2.0.md). The threat
model and the limits of its controls are in [docs/SECURITY.md](docs/SECURITY.md).

## What it does

- **Bounded read-only scan.** Up to 5,000 files, 1 MiB per file, 64 MiB total,
  depth 32, 50,000 entries, and 30 seconds. Limit hits mark the artifact
  `partial` rather than failing. Optional exclusions skip folders or files by
  path relative to the selected folder; they apply to that scan only. Text
  inspection stops at 64 KiB per file. Symlinks and out-of-tree `.git` pointers
  are skipped. `Cancel scan` stops the walk and saves nothing, and path-free
  progress reports discovery and analysis counts while the scan runs.
- **Format-aware evidence.** Source, documentation, manifest, test, data,
  asset, and binary files are classified before reading; text detectors only
  read small, bounded text files, and generated bundles, lockfiles, binaries,
  and assets are never mined for markers or secrets. Language detection covers
  common stacks plus interpreter directives for extensionless scripts.
- **Evidence-first conclusions.** Every statement is labeled **Found in
  code**, **Inferred**, **Educated guess** or **Suggestion**, and every
  feature, finding and product idea links to evidence you can inspect.
  Confidence is shown as High, Medium or Low.
- **Software intelligence.** Measured module groups, entry points, languages,
  build files, and API handler declarations; direct dependency declarations
  with scope, manifest path, and line, plus lockfile-resolved versions when a
  lockfile was scanned. Frameworks and storage engines are inferred from
  dependency names and labeled as inferences.
- **Debt and testing signals.** Large files, normalized duplicate blocks,
  branch-density heuristics, possibly unused modules, documentation gaps,
  missing tests, test/file ratios, and risk-pattern matches. Each finding
  states what was measured, where, why it may matter, its severity, its
  confidence, and a next step.
- **Health report, worst first.** A summary with a 0–100 health score (Good,
  Needs work or At risk), the top issues and a fix-it plan, then sections in
  the order you should act on them: Security concerns, Testing, Dependencies,
  Maintainability & technical debt, Architecture & technology, Other notes and
  All recommendations. Background sections (What the app does, Recent
  activity, Measurements, Identity, Scan coverage) start collapsed, and
  "What this report can’t check" is always listed.
- **Possible leaked credentials up front.** Files with credential markers are
  listed at the top of Security concerns by location with the `[REDACTED]`
  marker only, and they cap the health score below Good until they are gone.
  A partial scan shows a banner saying a limit was reached.
- **Saved reports.** Scans are stored in a local SQLite database; the Saved
  reports list shows summaries and loads a full report only when opened.
  Schema upgrades are additive and versioned, so existing reports are kept.
- **Product ideas (experimental).** A collapsed section with idea cards, an
  Idea map linking the project, its features and product ideas, and a plan
  for each idea with its evidence trail.
- **Markdown export.** An opened report can be saved as a Markdown file through
  the native save dialog. Rust renders it from the stored artifact; the renderer
  supplies only the artifact ID and receives only the saved file name. Cancelling
  the dialog writes nothing.
- **Rescan and compare.** **Rescan** sits on every saved report and in the
  report header; drop a folder on the window to scan it too. The report then
  shows findings added and resolved, dependencies added and removed, and
  changed project metrics. In a new session RE.LIC asks you to choose the
  folder again, because it never stores folder paths.
- **Fix-it plan.** Health signals, an evidence-linked list of steps and a
  Fix-it SPEC prompt to paste into your AI coding tool.
- **Local settings.** Default skip entries are pre-filled on the New scan
  screen,
  light, dark or system theme applies everywhere, and reduced motion is honored
  by the whole interface. Both live in the
  existing `preference` table on this device; there is no account or sync.
- **Sample report.** **View a sample report** opens static, in-memory data,
  always labeled `SAMPLE DATA`; it never reads a folder and is never saved.

## Safety guarantees

- Read-only, bounded scans; nothing in the analyzed repository is executed.
- No raw secrets anywhere in evidence, errors, or logs — a category, a redacted
  marker, and a source location only.
- No absolute source paths in evidence, errors, or the UI.
- No GitHub, Supabase, Hugging Face, or any remote endpoint at runtime.
- A Markdown report contains only the redacted report already saved on this
  PC: relative paths, fixed observations, and the redacted credential marker.
  No file body, absolute path, or secret value is added; the renderer cannot
  choose the destination or supply report content.
- No vulnerability database is queried and no package is called vulnerable.
  Security findings are code-pattern matches you review yourself.
- No AI model is called. Analysis is deterministic and offline; there is no
  account, key, or prompt that could carry source code off the device.
- Demo content is never presented as scan output.

## Install

Requirements: Windows 10/11 x64 and the Microsoft Edge WebView2 Runtime (present
on Windows 11 and current Windows 10). No Rust or Node.js is needed to run the
app.

Download the installer from the
[0.3.0 preview release](https://github.com/sid-cloud-hash/relic/releases/tag/v0.3.0), or
build it yourself with the steps below; either way the result is a single
`RELIC-0.3.0-windows-x64-setup.exe`.

1. Run the installer.
2. If Windows blocks the unsigned build, stop rather than overriding the
   protection. Use only a test machine where policy permits unsigned apps.
3. The installer adds **RE.LIC** to the Desktop and Start Menu and installs to
   `%LOCALAPPDATA%\RE.LIC` without administrator rights.

Saved artifacts live in `%APPDATA%\com.relic.app\relic.sqlite`. Uninstalling
removes the program but not the database.

## Build from source

Prerequisites: Node.js 24+, npm, Rust stable (MSVC toolchain), and Visual Studio
Build Tools with the Desktop development with C++ workload.

```bash
npm ci
npm run icons          # once per clone: generate the binary icon set
npm run tauri dev      # desktop app
npm run build          # renderer bundle
npm run tauri build    # NSIS installer + standalone exe
```

The installer is written to `src-tauri/target/release/bundle/nsis/`, or under
`%CARGO_TARGET_DIR%\release\bundle\nsis\` when that variable is set. The app
icon source is `src-tauri/icons/app-icon.svg`; `npm run icons` regenerates the
PNG, ICO, and ICNS files the bundle step needs.

`@tauri-apps/api` and the Rust `tauri` crate are kept on the same minor release
(currently 2.12). If you update one, update the other. As a local workaround
only, `npm run tauri build -- --ignore-version-mismatches` still produces a
build.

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

The WebdriverIO E2E smoke is in `tests/e2e/`. On a disposable, non-elevated
Windows test account, build the release binary, install `tauri-driver` and a
matching `msedgedriver` on PATH (see the [Tauri manual WebDriver setup](https://v2.tauri.app/develop/tests/webdriver/manual-setup/)),
then run `npm run test:e2e` from the repository root. The harness starts and
stops its own driver on local ports 4444 and 4445 and waits for readiness.
A real native session has not yet been verified. It does not test the native
folder picker, Vault restart, or Markdown save dialog.

CI runs the renderer checks on Linux, the Rust checks on Windows, and
`npm audit` plus `cargo audit`; see
[.github/workflows/ci.yml](.github/workflows/ci.yml). Pull requests from this
repository also build the NSIS installer, install it silently, verify the
installed executable against the build and check that a window opens, without
uploading the binaries. Tags (`v*`) and manual runs build the installer, the
portable ZIP, `SHA256SUMS.txt` and CycloneDX SBOMs and upload them as a
workflow artifact; for tags it also records build provenance and attaches
those files to the GitHub release for that tag (creating a draft release if
none exists). The workflow never publishes a release by itself and does not
sign binaries.

## Project layout

```
src/                  React renderer
  app/                DTOs, Tauri facade, accessible shell
  components/         Claim badge, demo badge, evidence disclosure
  features/           Home, excavation, report, settings, graph, resurrection
src-tauri/            Rust backend
  src/persistence/    SQLite store and migration runner
  migrations/         Versioned, additive schema migrations
  src/discovery/      Bounded read-only walk and exclusions
  src/detectors/      File classification, facts, and evidence detectors
  src/intelligence/   Architecture, dependencies, debt, testing, risk, profile
  src/domain/         Rules, graph, resurrection
  src/export/         Markdown report renderer
  src/services/       Scan orchestration, preferences (blocking worker)
tests/frontend/       Vitest + Testing Library
tests/e2e/            WebdriverIO skeleton
docs/superpowers/     Design specification and implementation plan
release/              Recipient documentation
```

Data flow is one-directional: UI → `tauriApi` → Rust command → SQLite → DTO →
UI. The renderer never touches the filesystem, database, shell, Git, or network
directly. The one file the app writes outside the vault is a Markdown report the
user explicitly saves; Rust renders the content from the stored artifact and
returns only the saved file name.

## Documentation

- [USAGE.md](USAGE.md) — capabilities, scan behavior, build and troubleshooting.
- [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md) — module map, data flow, trust
  boundaries, scan lifecycle, persistence model, and verification topology.
- [docs/ENGINEERING-AUDIT.md](docs/ENGINEERING-AUDIT.md) — baseline results,
  fixed defects, compile-unverified changes, and prioritized improvements.
- [docs/AI-POLICY.md](docs/AI-POLICY.md) — why the app has no AI today and the
  rules any future AI feature must follow.
- [release/QUICKSTART.md](release/QUICKSTART.md) — recipient guide for the
  packaged app.
- [release/RELEASE-NOTES-0.3.0.md](release/RELEASE-NOTES-0.3.0.md) — what
  changed in 0.3.0 and how it was verified;
  [0.2.0](release/RELEASE-NOTES-0.2.0.md) for the earlier work.
- [docs/RELEASE-POLICY.md](docs/RELEASE-POLICY.md) — unsigned-preview terms,
  v1.0.0 release gates, signing, SBOM, and update policy.
- [docs/superpowers/specs](docs/superpowers/specs/2026-09-22-relic-phase-0-design.md)
  and [plans](docs/superpowers/plans/2026-09-22-relic-local-mvp.md) — the
  binding design and delivery plan.

## Known limitations

- Unsigned installer and executable; no auto-update and no installer signing.
- Automated E2E has not been run: GitHub's hosted Windows runners are elevated,
  and WebView2 then refuses the driver session. Pull requests do build the
  installer, install it silently and check that a window opens; the full
  Scan → Saved reports → Markdown journey is checked by hand.
- The app is Windows-first; no other platform bundles are configured.
- The bundle identifier is `com.relic.app`. Tauri warns that the `.app` suffix
  is not recommended for macOS, but changing it would move the local database
  and orphan existing artifacts. It is retained while the app is Windows-only.
- Saved reports can be deleted from the list (inline confirmation, database
  rows only). Deletion removes the record, not the inspected folder, and does not
  secure-erase database pages; remove the local database file to clear history
  completely.
- Security controls are application-level, not a certification or a
  penetration test. Detection patterns are heuristic and incomplete; the
  unsigned installer remains the primary supply-chain risk.
- Markdown is the only export format. The exported file is a snapshot of the
  saved report; it does not re-read the folder and does not include the Idea
  map or file contents.
- Settings are device-wide, not per report: default skip entries pre-fill the
  next New scan screen, and reduced motion applies to the whole app. A corrupt
  preference row falls back to defaults rather than reporting an error.
- Scans are bounded by design; very large repositories are reported as
  `partial`, not analyzed exhaustively.
- Intelligence is heuristic: duplication, branch density, and possibly-unused
  checks are indicators for review, not defects. Generated files are excluded
  from measurements, but naming conventions can still mislead the generated
  and test classifiers.
- Dependency freshness needs a configured, trusted external source, which this
  offline build does not include; only measurably redundant declarations are
  reported.
- Tests and coverage are not executed or measured; the report says so instead
  of inferring a pass or a percentage.

## License

RE.LIC is open source under the [MIT License](LICENSE). You may use, modify
and redistribute it, including commercially, as long as the copyright and
licence notice stay with it.
