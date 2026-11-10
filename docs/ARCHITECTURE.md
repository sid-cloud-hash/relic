# RE.LIC Architecture

Status: documentation for version 0.2.0 (Phase 1–4 work, 2026-11-10).
Audience: engineers maintaining or extending the desktop application.

## 1. Purpose and scope

RE.LIC is a local-first product-archaeology desktop application for Windows. A
user selects one folder; the app reads it read-only and produces an
evidence-linked artifact containing findings, capabilities, opportunities, an
opportunity graph, and resurrection plans. Artifacts persist in a local SQLite
database.

This document describes the architecture as built. It does not propose new
features. Known limitations and their priority are recorded in
[ENGINEERING-AUDIT.md](ENGINEERING-AUDIT.md).

## 2. Binding constraints

These constraints are architectural, not implementation preferences:

- Tauri 2 + React + TypeScript; Windows is the first target and no
  platform-specific domain logic exists in the renderer or the domain layer.
- The app reads only a user-selected local directory and the app-local SQLite
  database.
- No repository code, package script, Git hook, or network request is executed
  during a scan.
- All scans, evidence, artifacts, and settings stay local. There are no GitHub,
  Supabase, Hugging Face, or remote-AI calls.
- No vulnerability feed or advisory service is queried, and no package is
  reported as vulnerable on the basis of age or version alone.
- Analysis is deterministic and offline. No AI model, key, or prompt is used;
  enabling AI later requires the same evidence and consent rules as any other
  capability.
- No raw secret value is persisted. Evidence, errors, and logs may contain only
  a secret category, a redacted marker, and a source location.
- Every conclusion is typed `ObservedFact`, `InferredInsight`, `Hypothesis`, or
  `Recommendation`. Measured values are observations; framework, layering,
  dead-code, and risk judgments are inferences and name what they were inferred
  from.
- Evidence must point at a path that the scan actually measured. A finding may
  not invent a file location or line number; when evidence is missing the
  finding is dropped rather than shipped unsupported.
- Every capability, finding, and opportunity links to one or more evidence IDs.
- The UI uses custom CSS and a custom SVG graph. No dashboard kit, graph editor,
  or UI framework is used.

## 3. System context

```
+----------------------------- Windows desktop ------------------------------+
|                                                                            |
|  React renderer (WebView2)              Rust backend (Tauri 2)             |
|  +------------------------+   IPC      +-------------------------------+   |
|  | App state machine      | ---------> | 10 commands (validate + DTO)  |   |
|  | Feature views          |            | ArchaeologyService            |   |
|  | Custom SVG graph       | <--------- | discovery -> detectors ->     |   |
|  | DTO types              | DTO/error/ | facts -> intelligence ->      |   |
|  |                        |  progress  | rules -> immutable Artifact   |   |
|  +------------------------+            | SqliteStore (rusqlite)        |   |
|                                        +---------------+---------------+   |
|                                                        |                   |
|                             +--------------------------+                   |
|                             |                                              |
|                  %APPDATA%\com.relic.app\relic.sqlite                      |
|                  User-selected folder (read-only, bounded)                 |
+----------------------------------------------------------------------------+
```

There is no server process, background daemon, or outbound socket. The only
network-capable dependency is the WebView runtime itself; the application
configures a restrictive CSP.

## 4. Module map

| Layer | Path | Responsibility |
| --- | --- | --- |
| Entry | `src-tauri/src/main.rs`, `lib.rs` | Builds the Tauri app, opens the database, registers commands |
| State | `src-tauri/src/app_state.rs` | Owns the service, scan gate, and cancellation generations |
| Commands | `src-tauri/src/commands/mod.rs` | Ten IPC commands; request validation, orchestration, DTO mapping |
| Preferences | `src-tauri/src/services/preferences.rs` | Tolerant read and strict validation of device-local preference rows; defaults on corruption |
| Export | `src-tauri/src/export/markdown.rs` | Pure Markdown rendering from a stored artifact; bounded, path-free suggested file name |
| Service | `src-tauri/src/services/archaeology.rs` | Pipeline orchestration, source validation, evidence assembly, persistence commit |
| Discovery | `src-tauri/src/discovery/mod.rs` | Bounded, non-following filesystem walk; validated relative exclusions; binary sniffing; cancellation checks; path-free progress snapshots |
| Detectors | `src-tauri/src/detectors/mod.rs` | File classification plus seven deterministic file detectors and Git reflog activity; redaction and fingerprints |
| Facts | `src-tauri/src/detectors/facts.rs` | One bounded read per file yields line counts, imports, window hashes, decision points, API declarations, generated/test flags, and manifest text |
| Intelligence | `src-tauri/src/intelligence/` | Deterministic architecture, dependency, debt, testing, risk, and profile analysis over measured facts; emits evidence plus findings |
| Domain model | `src-tauri/src/domain/model.rs` | Immutable artifact types with non-empty-evidence constructors; `Dependency`, `ProjectProfile`, `Severity` |
| Domain rules | `src-tauri/src/domain/rules.rs` | Pure capability/finding/dormancy/opportunity/graph/resurrection derivation |
| Persistence | `src-tauri/src/persistence/sqlite.rs` | Sequential schema migrations, WAL, transactional save/load, batched link loading, privacy and link validation |
| Errors | `src-tauri/src/error.rs` | `AppError { code, message }` with fixed, path-free messages |
| Renderer | `src/` | React views, Tauri facade, event listener, DTO types, custom CSS/SVG |
| Schema | `src-tauri/migrations/0001_initial.sql`, `0002_indexes.sql`, `0003_intelligence.sql` | 21 tables, 17 indexes, cascading foreign keys |

Module sizes are intentionally visible: `rules.rs` and `detectors/mod.rs` are
the largest units and are pure functions with unit tests, not stateful
services.

## 5. End-to-end data flow

1. **Selection.** The renderer calls `selectSourceDirectory()`. The Rust command
   opens the native folder picker through `tauri-plugin-dialog`, registers the
   chosen path in a bounded in-process registry, and returns an opaque UUID
   token or `null`. The absolute path never crosses IPC. The renderer shows the
   consent screen before any scan.
2. **Scan request.** The renderer calls `scanSource(sourceToken, exclusions)`.
   `scan_source` rejects malformed tokens, resolves the token to the registered
   path, validates the exclusion list, allocates a monotonic scan generation,
   waits for the scan gate on a blocking worker, and invokes the service. Tokens
   stay resolvable so a failed scan can be retried; the registry holds at most
   eight entries and evicts the oldest. While the scan runs, path-free
   `scan-progress` events carry discovery and analysis counts to the renderer.
3. **Source validation.** `validate_source` rejects a missing or non-directory
   root, a root without a usable folder name, a name longer than 255 characters,
   and a name containing control characters. Only the folder name is retained.
   Exclusions are relative, normalized, limited to 32 entries and 128
   characters each, and rejected if absolute or containing dot segments.
4. **Discovery.** `discover_with_cancel` walks the tree without following
   symlinks or reparse points. It applies built-in skips (`.git`,
   `node_modules`, `target`, `dist`, `build`, `.next`) plus user exclusions
   matched against relative path segments, records relative forward-slash paths
   plus size, and reads at most 8 KiB per file for binary sniffing. The walk
   enforces file, byte, depth, entry, and elapsed-time limits.
5. **Detection.** Each discovered file is classified as code, documentation,
   manifest, test, data, asset, binary, or other before any text read. Text
   detectors share one bounded 64 KiB read per file; binaries and assets are
   never read as text, and generated bundles and lockfiles are not scanned for
   markers or secrets. Language detection covers common extensions and
   interpreter directives. Secret evidence stores a category and the exact
   redacted marker, never the value. Git reflog activity is read separately
   (bounded to 1 MiB) for dormancy evidence. Evidence is capped at 5,000 per
   scan and 64 per file.
6. **Facts and intelligence.** After detection, each file contributes one
   `FileFacts` record measured from the same bounded read: physical and
   logical lines, imports, normalized window hashes for duplication, decision
   points, API declarations, generated/test flags, and manifest text. The
   `intelligence` modules consume those facts and emit evidence plus findings.
   `profile` counts languages, code/test/doc files, entry points, and the
   measured test ratio. Generated files are excluded from every intelligence
   measurement, including manifests and lockfiles. Evidence that points at a
   path excluded by the user is removed before assembly, and findings that
   depend on it are dropped.
7. **Artifact assembly.** `assemble_artifact` assigns stable IDs and combines
   evidence into capabilities, findings, opportunities, a graph, and
   resurrection plans. Findings are sorted by severity then confidence. A scan
   is `empty`, `complete`, or `partial`; reaching a limit marks it `partial`
   rather than failing. Cancellation is checked between files, before rules,
   before the commit, and after the commit.
8. **Persistence.** `SqliteStore::save_artifact` validates privacy and link
   integrity, then writes the source, scan, evidence, findings, capabilities,
   opportunities, graph, resurrections, dependency rows, the project profile,
   and all link rows in one transaction. A
   cancel observed after commit deletes the just-written artifact while the same
   store guard is still held, so a concurrent vault read cannot observe it in
   between.
9. **DTO boundary.** The immutable artifact is converted to serializable DTOs.
   DTOs expose IDs, relative paths, labels, claim types, confidence, severity,
   recommendations, dependency provenance, and the project profile. They never
   expose absolute paths, file contents, or secrets.
10. **Presentation.** React renders the report, the custom SVG graph, and the
    resurrection plan. The vault initially lists summaries and calls
    `getArtifact(id)` only when an entry is opened.
11. **Export.** `export_artifact_markdown(id)` parses the UUID, loads the stored
    artifact, and renders Markdown in Rust. The command opens the native save
    dialog through the dialog plugin, applies the user's chosen path, writes the
    file, and returns only `file_name`. Cancelling returns `null` and writes
    nothing. The renderer supplies no destination and no report content.
12. **Preferences.** `get_preferences` reads the `default_exclusions` and
    `reduce_motion` keys and returns defaults for missing or corrupt rows.
    `save_preferences` validates the DTO (at most 32 exclusions, 128 characters
    each, relative paths only, no control characters, at most 8 KiB serialized),
    then writes both keys
    in one transaction. The renderer applies reduced motion to the document root
    and pre-fills the next consent screen with the stored exclusions.

## 6. Intelligence pipeline

Intelligence runs after evidence detection and before rule derivation. It is a
set of pure functions over `&[FileFacts]`; none touches the filesystem, network,
database, or clock, so the same facts always produce the same output.

| Module | Produces | Claim type |
| --- | --- | --- |
| `intelligence/profile.rs` | Languages, code/test/doc/config/manifest counts, entry points, measured test ratio, generated/truncated counts | `ObservedFact` |
| `intelligence/architecture.rs` | Module groups, entry-point list, build/configuration files, API handler declarations, frontend/backend/storage indicators, layer separation | Mixed: counts and paths are observations; framework, layering, and storage are inferences |
| `intelligence/dependencies.rs` | Direct declarations with ecosystem, scope, manifest path, and line; lockfile-resolved versions; redundant declarations; derived lockfile packages | Mixed: declarations and resolutions are observations; unused/redundant is inferred |
| `intelligence/debt.rs` | Large files, duplicated normalized 12-line blocks, branch density, possibly unused modules, documentation gaps | Observations for measurements; inferred for unused-module and documentation judgments |
| `intelligence/testing.rs` | Missing tests, low test ratio, declared test tooling | Inferred; wording states tests were not executed |
| `intelligence/risk.rs` | Risk-pattern matches at line granularity | `ObservedFact` for the match; never a vulnerability verdict |

Rules of the pipeline:

- **Measured versus inferred.** A value that came from parsing or counting is an
  observation and may be stated directly. A judgment built from names,
  heuristics, or dependency labels is an inference and its description names
  the evidence behind it.
- **Evidence or nothing.** Each emitted finding carries the evidence IDs it
  rests on. Assembly drops findings whose evidence disappeared (for example,
  because the path was excluded), so no finding can cite a file the scan did
  not measure.
- **No invented locations.** Line numbers come from the parsed manifest text or
  a matched line; when a detector cannot locate a line it omits it.
- **Generated files are noise.** Every measurement skips files classified as
  generated, including generated manifests and lockfiles. Duplication is only
  computed over non-generated code.
- **Bounded output.** Module, API, lockfile, duplication, and finding counts are
  capped so a pathological repository cannot flood the report; the cap is
  visible in the wording when truncation occurs.
- **No advice feed.** Outdated or vulnerable dependencies are not reported. The
  report says dependency freshness requires an external source that this build
  does not query.

Severity is a four-value axis (`Info`, `Low`, `Medium`, `High`) stored with each
finding and serialized lowercase on the wire. The renderer sorts within each
report section by severity rank, then confidence, and shows the severity badge
and recommended next step on every finding. Sections are partitioned by rule ID
so a finding appears exactly once.

## 7. Trust boundaries and privacy invariants

| Boundary | Enforcement |
| --- | --- |
| Renderer -> Rust | Fixed command set; strings parsed as UUIDs; no shell, filesystem, or SQL from the renderer. The folder picker returns only an opaque source token; the absolute path stays in the Rust registry, is never persisted or echoed back, and tokens are bounded to eight entries with FIFO eviction. Export accepts only an artifact ID; preferences accept a validated DTO. |
| Stored artifact -> export | Markdown is rendered from the redacted artifact already in the vault; no file is re-read and no destination path comes from the renderer |
| Filesystem -> evidence | Read-only, non-following walk; bounded reads; repository code is never executed |
| Facts -> intelligence | Pure functions over measured facts; generated files skipped; findings without surviving evidence are dropped; no advisory lookup or model call |
| Evidence -> storage | `validate_privacy`: plain source name, forward-slash relative paths, redacted credential marker |
| Artifact -> storage | `validate_links`: non-empty evidence for every capability, finding, opportunity, node, edge, and resurrection; endpoints and referenced IDs must exist |
| Rust -> renderer | `AppError` codes and fixed messages; internal SQL, OS text, and paths are discarded |
| Renderer -> network | No remote endpoints in application code; CSP restricts `connect-src` to the same origin and IPC |

Invariant: `source.id == scan.id == artifact.id`. The source row stores the
folder name, never the absolute path. Evidence paths are relative and use
forward slashes. Credential evidence must carry `redacted = true` and the exact
observation `Potential credential detected [REDACTED]`; matched secret text is
never stored, logged, or returned.

Tauri shell controls (Tauri 2.12): the capability set grants only
`core:event:default`; the dialog plugin is called from Rust, not the renderer;
the main window is built in `setup` with an `on_navigation` allowlist
(`tauri://` and `http(s)://tauri.localhost`, plus localhost in dev) and
`on_new_window` denies every request. The CSP allows scripts only from the
bundle, restricts `connect-src` to the same origin and IPC, blocks objects, frames, forms, and base
URL changes, and permits inline styles only because the UI sets CSS variables.
Custom commands are not capability-gated in Tauri 2; their safety comes from
the fixed handler list, UUID parsing, and the token registry.

## 8. Scan lifecycle, limits, and cancellation

Limits (`ScanLimits::default`):

| Dimension | Limit |
| --- | --- |
| Files | 5,000 |
| Bytes per file | 1 MiB |
| Total bytes | 64 MiB |
| Directory depth | 32 |
| Visited entries | 50,000 |
| Elapsed time | 30 s |
| Evidence per scan | 5,000 |
| Evidence per file | 64 |

Cancellation uses two atomics in `AppState`: a monotonically increasing
`scan_sequence` and a `cancelled_through` watermark. A request allocates a
generation *before* waiting for the scan gate; `cancel_scan` raises the
watermark to the newest generation. This ensures:

- a cancel aimed at a queued request is not lost when that request starts;
- a cancel aimed at an older request cannot stop a newer one;
- `cancel_scan` never blocks on the service or the store lock.

Cancellation is cooperative, so two edges remain. A cancel processed before the
command allocates its scan generation cannot stop that scan, and a cancel that
lands after the final post-commit check leaves the finished artifact in the
vault. The renderer treats those outcomes as normal: a late result is ignored
once the user has left the excavation view, and the vault lists whatever was
actually saved.

The scan gate serializes expensive scans. The command moves the scan onto a
`spawn_blocking` worker and takes the gate there, so the async IPC runtime stays
free to answer `cancel_scan`, vault reads, and demo loading while a scan is
running. Progress is emitted at most every 150 ms during discovery and every
200 ms during analysis; snapshots carry counts, bytes, and elapsed time, never
paths or file names. The SQLite connection has its own mutex inside the
service, so a running scan does not block read-only commands. Lock order is
always gate -> store; read-only commands take only the store lock, so there is
no inversion.

The renderer subscribes to `scan-progress` only while the excavating view is
mounted. The listener is removed on view change, cancellation, or retry, so
events from a superseded scan cannot update the UI.

## 9. Persistence model

`PRAGMA foreign_keys = ON` and a 5 s busy timeout are set on every connection;
WAL is requested on a best-effort basis so a filesystem that rejects it still
opens the vault. Schema version is stored in `PRAGMA user_version` (currently
3). Migrations run sequentially, each in its own transaction, from the stored
version to the latest: `0001_initial.sql`, `0002_indexes.sql`, then
`0003_intelligence.sql`. A database
whose version is higher than the binary understands is rejected rather than
opened, so an older binary cannot misread a future schema. Upgrading a version
1 or 2 vault preserves its rows; version 3 only adds tables and nullable
columns, so previously saved artifacts still load.

Tables are grouped as:

- source and scan metadata (`source`, `scan`);
- evidence (`evidence`);
- conclusions (`finding`, `capability`, `opportunity`, `resurrection`);
- intelligence (`dependency`, `project_profile`);
- graph projections (`graph_node`, `graph_edge`);
- link tables (`finding_evidence`, `capability_evidence`,
  `opportunity_capability`, `opportunity_evidence`, `resurrection_finding`,
  `resurrection_capability`, `resurrection_evidence`, `graph_node_evidence`,
  `graph_edge_evidence`);
- `preference` (device-local key/value rows; currently `default_exclusions` and
  `reduce_motion`). The table exists in `0001_initial.sql`, so settings need no
  migration. Missing or corrupt values are tolerated at read time and replaced
  with defaults; writes are validated before either key changes.

`finding` gains `severity` and `recommendation` columns; older rows load with
the default severity and an empty recommendation, and the renderer treats a
missing profile as "not measured" rather than inventing one.

All child rows reference the scan with `ON DELETE CASCADE`. Link rows are
position-ordered so evidence trails round-trip in their original order.
Seventeen indexes support vault ordering, scan-scoped lookups, and foreign-key
child lookups. Artifact loading batches link rows with joins instead of issuing one
query per finding, capability, opportunity, or graph node.

## 10. Frontend state machine

`App` owns one discriminated union:

```
settings <-> home -> consent -> excavating -> artifact -> resurrection
              ^         |            |           |             |
              +---------+------------+-----------+-------------+
```

- `home`: vault summaries, demo entry, search/sort controls, and notices.
- `consent`: explains what will be read; accepts an optional exclusion list
  pre-filled from saved preferences and confirms the selected folder.
- `excavating`: running, error (code only), or retryable failure states, with
  path-free discovery and analysis counts from `scan-progress` events.
- `artifact`: report with an in-page outline, severity filters, evidence
  disclosure, and Markdown export; the opportunity graph follows the report.
- `resurrection`: plan for one opportunity, with a quiet fallback if absent.
- `settings`: default exclusions and reduced motion, loaded from the
  `preference` table. The shell reaches it from any view; its breadcrumb
  returns to the vault.

Async responses are guarded with request counters (`openRequest`,
`scanRequest`, `vaultRequest`). A late response from a cancelled scan, a
superseded vault refresh, or an abandoned open cannot change the current view
or vault contents. The initial vault load participates in the same counter, and
a completed scan invalidates any list request still in flight before it
prepends the saved artifact. Each new scan remounts `ExcavationScreen` via
`key={scanRun}` so its stage timer restarts without an effect-driven state
reset, and a retry keeps the same folder and exclusion list. Export uses its own
`exportRequest` counter; leaving the report or opening Settings invalidates an
in-flight save so its result cannot update another view.

`AppShell` wraps the main content in an `ErrorBoundary`. A render failure shows
a fixed alert and a reload button; raw error details are not rendered.

## 11. Error model

Renderer-facing codes:

| Code | Meaning |
| --- | --- |
| `InvalidSource` | The selected root is invalid |
| `InaccessibleSource` | The root cannot be read |
| `UnsupportedSource` | The root is not a folder or its name cannot be stored |
| `InvalidOptions` | The exclusion list is empty, absolute, too long, too numerous, or malformed |
| `StorageFailure` | The database or service is unavailable |
| `ScanFailed` | The blocking scan worker stopped unexpectedly |
| `NotFound` | The requested artifact ID is absent or malformed |
| `ScanCancelled` | The user cancelled the scan |
| `ExportFailed` | The chosen destination could not be written |
| `InvalidPreferences` | Preferences failed count, length, character, or size validation |

Messages are fixed strings. Unknown renderer errors are treated as `Unknown`.
The UI never displays a path, SQL fragment, or OS error chain.

## 12. Build and release topology

- Renderer: Vite 7, React 19, strict TypeScript 5.9. Production output is
  `dist/` (about 247 kB JS, 16 kB CSS before gzip).
- Backend: Rust 2021, Tauri 2.12.5, `tauri-plugin-dialog` 2.8.3, rusqlite 0.32
  with bundled SQLite, walkdir, regex, chrono, uuid.
- IPC package: `@tauri-apps/api` 2.12.4, aligned with the Rust `tauri` crate.
  `@tauri-apps/cli` is 2.11.5.
- Bundle: NSIS per-user installer, no administrator rights, installs to
  `%LOCALAPPDATA%\RE.LIC`. Icons are generated from
  `src-tauri/icons/app-icon.svg`.
- CSP: `default-src 'self'; style-src 'self' 'unsafe-inline'; script-src
  'self'; connect-src 'self' ipc: http://ipc.localhost`.
- Runtime data: `%APPDATA%\com.relic.app\relic.sqlite`. Uninstall does not
  remove the database.

## 13. Verification topology

| Layer | Tool | Scope |
| --- | --- | --- |
| Types | `tsc --noEmit` | Renderer, tests, config |
| Lint | ESLint 10 flat config | Renderer, tests, config |
| Renderer behavior | Vitest + Testing Library (132 tests) | State machine, consent and exclusions, progress announcements, feature views, report sections, dependency table, severity and recommendations, export states, settings, graph, error boundary, large-vault filtering |
| Rust units | `cargo test` | Discovery, detectors, facts, intelligence, rules, persistence, commands — compiled but not executed in this environment |
| Format | `cargo fmt --check` | All Rust sources |
| Rust compile and lint | `cargo clippy --all-targets -- -D warnings` | Backend including tests; passes in the default target directory |
| Bundle | `tauri build` | Installer and executable |
| End-to-end | WebdriverIO skeleton | Install -> launch -> demo journey |

Application Control (`os error 4551`) in this environment blocks execution of
freshly linked test binaries, and sometimes build-script executables in an
alternate target directory. `cargo clippy` still compiles every target,
including tests, and `cargo fmt --check` passes. The audit records which
behaviors remain unverified at runtime and the command needed to verify them.
Renderer type-check, lint, Vitest, and build results are recorded there as
executed evidence.
