# RE.LIC

<img src="src-tauri/icons/app-icon.svg" alt="RE.LIC icon" width="96" align="right" />

**Local-first product archaeology for Windows.** Point RE.LIC at a project
folder; it reads the folder **read-only** — never running code, package
scripts, Git hooks, or network requests — and produces an evidence-linked
report, an opportunity graph, and resurrection plans for the product hidden
inside old code.

Everything stays on your device: no account, no cloud, no remote AI.

## Status

Version 0.2.0, a local MVP for Windows 10/11 x64. The installer is unsigned, so
Windows SmartScreen warns on first launch, and there is no auto-update.
Automated end-to-end UI tests have not been run; see
[Known limitations](#known-limitations). Phase 1 added configurable relative
exclusions, path-free scan progress, broader file classification, and an
indexed, versioned vault schema. Phase 2 adds software intelligence: measured
architecture and dependency inventories, technical-debt and testing-maturity
signals, severity-ranked findings with recommendations, and an evidence-linked
report that separates confirmed observations from inferences. Phase 3 hardens
the product: the renderer never receives an absolute path (only a bounded
opaque source token), navigation and new windows are denied outside the bundled
origin, the Content Security Policy restricts script and network access to the
app itself, credential markers cover provider tokens and literal assignments
without ever storing a value, and saved artifacts can be deleted from the vault
after inline confirmation. See [docs/SECURITY.md](docs/SECURITY.md) for the
threat model and the limits of these controls. Phase 4 refines the journeys:
a single accessible shell with a skip link and stable section navigation,
truthful scan states, keyboard-reachable vault actions, a report with an
in-page outline, filters, evidence disclosure, and a local Markdown export
saved through the native dialog, plus a Settings panel for default exclusions
and reduced motion.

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
- **Evidence-first conclusions.** Every statement is typed as `ObservedFact`,
  `InferredInsight`, `Hypothesis`, or `Recommendation`, and every capability,
  finding, and opportunity links to evidence IDs you can inspect.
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
- **Prioritized report.** Severity-ranked findings grouped into architecture,
  dependencies, maintainability, testing, security concerns, and dormancy, with
  explicit sections for what the scan cannot verify.
- **Artifact vault.** Scans are stored in a local SQLite database; the vault
  lists summaries and loads full artifacts only when opened. Schema upgrades
  are additive and versioned, so an existing vault opens without losing rows.
- **Opportunity graph.** A hand-built SVG across repository, capability,
  problem, audience, product, monetization, and resurrection layers.
- **Resurrection plans.** Assets, gaps, scope, roadmap, validation,
  assumptions, uncertainty, and evidence IDs for bringing a product back.
- **Markdown export.** An opened report can be saved as a Markdown file through
  the native save dialog. Rust renders it from the stored artifact; the renderer
  supplies only the artifact ID and receives only the saved file name. Cancelling
  the dialog writes nothing.
- **Local settings.** Default exclusions are pre-filled on the consent screen,
  and reduced motion is honored by the whole interface. Both live in the
  existing `preference` table on this device; there is no account or sync.
- **Demo specimen.** Static, in-memory sample data, always labeled
  `DEMO SPECIMEN`; it never reads a folder and is never saved as user data.

## Safety guarantees

- Read-only, bounded scans; nothing in the analyzed repository is executed.
- No raw secrets anywhere in evidence, errors, or logs — a category, a redacted
  marker, and a source location only.
- No absolute source paths in evidence, errors, or the UI.
- No GitHub, Supabase, Hugging Face, or any remote endpoint at runtime.
- A Markdown report contains only the redacted artifact already stored in the
  vault: relative paths, fixed observations, and the redacted credential marker.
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

The packaged installer is a generated binary and is not stored in this
repository. Build it once with the steps below; the result is a single
`RELIC-0.2.0-windows-x64-setup.exe`.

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

The WebdriverIO E2E skeleton is in `tests/e2e/`; it needs `tauri-driver`, a
release build, and `msedgedriver`, and has not been executed here.

CI runs the renderer checks on Linux and the Rust checks on Windows, and builds
the NSIS installer for tags and manual dispatches; see
[.github/workflows/ci.yml](.github/workflows/ci.yml). The internal Windows
candidate PR also checks packaging, verifies the installed executable against
the build, and checks that a window opens. Candidate checks do not upload
binaries and do not replace the installed Scan → Vault → Markdown walkthrough.
The workflow does not publish releases or sign binaries.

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
- [release/RELEASE-NOTES-0.2.0.md](release/RELEASE-NOTES-0.2.0.md) — what
  changed in 0.2.0 and the verification status of this release.
- [docs/RELEASE-POLICY.md](docs/RELEASE-POLICY.md) — unsigned-preview terms,
  v1.0.0 release gates, signing, SBOM, and update policy.
- [docs/superpowers/specs](docs/superpowers/specs/2026-09-22-relic-phase-0-design.md)
  and [plans](docs/superpowers/plans/2026-09-22-relic-local-mvp.md) — the
  binding design and delivery plan.

## Known limitations

- Unsigned installer and executable; no auto-update and no installer signing.
- Automated E2E has not been run. A manual install → launch → demo smoke test
  passed on Windows 11 for the 0.1.0 build; no 0.2.0 installer has been built
  or installed in this environment.
- The app is Windows-first; no other platform bundles are configured.
- The bundle identifier is `com.relic.app`. Tauri warns that the `.app` suffix
  is not recommended for macOS, but changing it would move the local database
  and orphan existing artifacts. It is retained while the app is Windows-only.
- Artifacts can be deleted from the vault (inline confirmation, database rows
  only). Deletion removes the record, not the inspected folder, and does not
  secure-erase database pages; remove the local database file to clear history
  completely.
- Security controls are application-level, not a certification or a
  penetration test. Detection patterns are heuristic and incomplete; the
  unsigned installer remains the primary supply-chain risk.
- Markdown is the only export format. The exported file is a snapshot of the
  stored artifact; it does not re-read the folder and does not include graph
  data or file contents.
- Settings are device-wide, not per artifact: default exclusions pre-fill the
  next consent screen, and reduced motion applies to the whole app. A corrupt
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

RE.LIC is proprietary. See [LICENSE](LICENSE) for the current terms. No open
source license is granted by this repository.
