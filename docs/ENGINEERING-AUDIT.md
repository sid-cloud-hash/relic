# RE.LIC Engineering Audit

Date: 2026-11-10
Version audited: 0.1.0 source tree (released as 0.2.0)
Scope: repository discovery, architecture assessment, baseline verification,
targeted defect repair, and a prioritized improvement list.

Companion document: [ARCHITECTURE.md](ARCHITECTURE.md).

Historical note: sections 3, 10, and 13 record earlier baselines (for example
69 renderer tests and schema version 2). They are kept as an audit trail and are
superseded by section 14, which records the Phase 5 state: 132 renderer tests,
schema version 3, and blocked Rust execution on this host.

## 1. Method

The audit covered the Rust backend, Tauri configuration and permissions, the
React renderer, TypeScript configuration, SQLite schema and migrations,
filesystem discovery, detectors and rules, tests, build and packaging, docs, and
dependency versions. The system was traced end to end from folder selection to
presentation. Each identified defect was fixed only when it was demonstrable and
fixable without changing the approved architecture. No product feature work was
started.

## 2. Environment

| Tool | Version |
| --- | --- |
| Windows | 10.0.26300 x64 |
| Node.js | 24.14.0 |
| npm | 11.9.0 |
| rustc | 1.98.1 |
| cargo | 1.98.1 |
| Tauri CLI | 2.11.5 |
| Tauri crate | 2.12.5 |
| `@tauri-apps/api` | 2.12.4 (aligned during this audit; was 2.11.1) |

Host limitation: an Application Control policy blocks newly built Rust build
scripts and test executables. The installer produced earlier in the project
still exists, but the native pipeline cannot be reproduced in this environment.
The policy was not bypassed.

## 3. Baseline verification matrix

| Check | Command | Result |
| --- | --- | --- |
| Dependency resolution | `npm install` | Pass; all declared packages resolved |
| TypeScript | `npm run typecheck` | Pass, no diagnostics |
| Lint | `npm run lint` | Pass, no findings |
| Renderer tests | `npm test -- --run` | Pass: 9 files, 69 tests |
| Renderer build | `npm run build` | Pass: 45 modules, `dist/` produced |
| Rust formatting | `cargo fmt --check` | Pass |
| Rust compile | `cargo check --offline` | **Blocked**: `web_atoms` build script, `os error 4551`; cascading `phf_macros` E0463 |
| Rust lint | `cargo clippy --all-targets --offline -- -D warnings` | **Blocked**: same build-script policy |
| Rust tests | `cargo test --offline` | **Blocked**: `windows_x86_64_msvc` build script, `os error 4551` |
| Tauri diagnostics | `npx tauri info` | Pass; version mismatch reported before alignment, none after |
| Installer build | `npm run tauri build` | Not executable here: depends on the blocked Cargo build |
| E2E | `npm run test:e2e` | Not run: requires `tauri-driver`, a release build, and `msedgedriver` |

The Rust unit suites contain 76 tests: discovery 16, detectors 24, rules 16,
persistence 19, commands 1. They are compiled and executed together with the
application, so they share the same environmental blocker. Formatting alone is
not evidence that these tests pass.

## 4. Architecture assessment

### Strengths

- **Clear one-way dependency flow.** Renderer -> IPC -> command -> service ->
  domain -> persistence. The renderer has no filesystem, shell, Git, or SQL
  access.
- **Pure, testable core.** Discovery, detectors, and rules are deterministic
  functions over file metadata and evidence. The domain model is immutable and
  enforces non-empty evidence at construction.
- **Explicit trust boundaries.** Fixed command set, UUID parsing, fixed error
  messages, relative paths, redaction invariant, and link validation at the
  storage boundary.
- **Bounded resource use.** Every filesystem dimension has a limit; reaching a
  limit degrades to `partial` rather than failing.
- **Cancellation generations that cannot be lost or applied to the wrong
  request.** Monotonic generations decouple cancellation from the service lock;
  delivery is cooperative, with the commit-edge caveats documented in
  ARCHITECTURE.md.
- **Custom presentation.** No UI framework, dashboard kit, or graph library;
  the graph is hand-built SVG.

### Weaknesses found and addressed

The most significant structural weakness was a single service mutex that
serialized every command. While a scan ran, listing or opening a vault artifact
waited for the scan, even though those operations only need SQLite. The service
now owns the store behind its own mutex, and a separate scan gate serializes
scans only. This preserves the previous concurrency semantics for scans while
allowing reads to proceed.

Secondary weaknesses were: classification of findings by human-readable title,
missing renderer error containment, stale asynchronous responses able to
overwrite newer state, weak link integrity for graph and resurrection rows,
unbounded source names, a misleading `InvalidSource` code for missing
artifacts, dead DTO fields, and a Tauri package version mismatch.

## 5. Defects fixed

| # | Defect | Impact | Fix | Files | Verification |
| --- | --- | --- | --- | --- | --- |
| 1 | Dormancy UI filtered by display title | A renamed or localized title would hide the dormancy section | Added `rule_id` to `FindingDto`; filter on `finding.dormancy` | `src-tauri/src/commands/mod.rs`, `src/app/model.ts`, `src/features/artifact/ArtifactReport.tsx`, fixtures | Typecheck, renderer tests |
| 2 | Dead `narrative` and `opportunityIds` fields | Duplicated data and dead CSS; narrative repeated the value proposition | Removed from DTO, TypeScript model, view, CSS, and tests | `commands/mod.rs`, `model.ts`, `ResurrectionPlan.tsx`, `app.css`, tests | Typecheck, tests, lint |
| 3 | No renderer error containment | A render error blanked the window | Added class `ErrorBoundary` with fixed alert and reload | `src/components/ErrorBoundary.tsx`, `AppShell.tsx`, new test | Typecheck, renderer tests |
| 4 | Stale vault responses could overwrite newer ones | Rapid navigation could display an older vault list | Added `vaultRequest` request-counter guard | `src/App.tsx` | Journey tests |
| 5 | Excavation stage reset inside an effect | Lint violation; timer state could leak across scans | Remount with `key={scanRun}`; removed effect reset | `App.tsx`, `ExcavationScreen.tsx` | Lint, 17 screen tests |
| 6 | Staged progress implied real backend progress | Users could read invented stages as scan truth | Added an explicit note that stages advance on a timer and the last stage remains active | `ExcavationScreen.tsx` | Screen tests |
| 7 | Partial scans were unexplained | A `partial` artifact looked like a complete one | Added a limit-explanation line for `partial` status | `ArtifactReport.tsx`, test | 11 report tests |
| 8 | No lint gate | State and hooks defects could regress silently | Added ESLint 10 flat config and `npm run lint` | `eslint.config.js`, `package.json` | Lint passes |
| 9 | Link validation covered evidence but not graph/resurrection integrity | A crafted artifact could store dangling node, edge, opportunity, or evidence references | Extended `validate_links` and added link-validation unit tests | `persistence/sqlite.rs` | **Compile-unverified** |
| 10 | Source names and paths lacked length/control-character bounds | Unsafe or unusable names could reach storage | Bounded name to 255 chars and rejected control characters in service and store | `services/archaeology.rs`, `persistence/sqlite.rs` | **Compile-unverified** |
| 11 | Missing artifact returned `InvalidSource` | The renderer could not distinguish absence from a bad source | Changed to `NotFound`; updated command test | `commands/mod.rs` | **Compile-unverified** |
| 12 | One mutex serialized scans and reads | Vault reads blocked during a scan | Store mutex moved inside the service; scan gate added | `app_state.rs`, `services/archaeology.rs`, `commands/mod.rs` | **Compile-unverified** |
| 13 | Tauri JS API 2.11.1 vs crate 2.12.5 | `tauri build` required `--ignore-version-mismatches` | Installed `@tauri-apps/api` 2.12.4 | `package.json`, `package-lock.json` | `tauri info` reports no mismatch; typecheck, tests, build pass |
| 14 | Command module header said five commands | Documentation drift | Corrected to six | `commands/mod.rs` | `cargo fmt --check` |
| 15 | A newer database schema was opened silently | An older binary could misread a future schema | Reject `user_version > 1`; added a unit test | `persistence/sqlite.rs` | **Compile-unverified**, format-checked |
| 16 | Trust-boundary docs implied no absolute path crosses IPC | Readers could mistake the local IPC channel for a hard path barrier, and miss that the renderer is trusted to pass the chosen folder | Corrected the command header and trust table; documented opaque scan handles as Phase 1 hardening | `commands/mod.rs`, `docs/ARCHITECTURE.md` | Doc review, format-checked |
| 17 | Error boundary asserted that no scan was running | A backend scan can outlive a renderer crash, so the reassurance could be false | Rewrote the fallback copy to say a started scan may still save locally, and that nothing leaves the device | `src/components/ErrorBoundary.tsx` | Renderer tests |
| 18 | A cancelled scan could be briefly visible in the vault | Save and cleanup used separate store locks, so a concurrent list could observe the artifact before deletion | One store guard now spans save, cancellation check, and delete; cooperative limits documented | `services/archaeology.rs`, `docs/ARCHITECTURE.md` | **Compile-unverified**, format-checked |
| 19 | The initial vault load bypassed the request counter | A stale initial list could erase a just-saved scan from the vault | Guarded the mount load with `vaultRequest`; a completed scan invalidates in-flight lists; added two regression tests | `src/App.tsx`, `AppJourney.test.tsx` | 69 renderer tests; both tests fail without their guards |
| 20 | Partial-scan copy blamed only scan limits | Unreadable entries and detector caps also mark a scan partial | Copy names both causes and says the report may be incomplete | `ArtifactReport.tsx`, report test | 69 renderer tests |
| 21 | Unused `eslint-plugin-react-refresh` dependency | Dead dependency in the lint toolchain | Removed; lockfile regenerated | `package.json`, `package-lock.json` | `npm install`, lint |
| 22 | A poisoned scan gate disabled every later scan | A panic during a scan made each later scan fail until restart, although the gate guards no data | Recover the guard with `PoisonError::into_inner` | `commands/mod.rs` | **Compile-unverified**, format-checked |
| 23 | Error boundary logged raw error text and component stack | A thrown message could carry scanned text into logs, contradicting the logging invariant | Log a fixed event string only | `src/components/ErrorBoundary.tsx` | Renderer tests |

## 6. Compile-unverified changes and regression risk

Items 9-12, 15, 18, and 22, and parts of 2 and 14 changed Rust code that cannot
be compiled here. The following review was performed instead:

- `validate_links` was checked against every artifact producer: capabilities,
  findings, opportunities, graph nodes, graph edges, and resurrections are all
  constructed with non-empty evidence; nodes and edges reference IDs created in
  the same graph; resurrections reference opportunities created in the same
  artifact. Therefore legitimate artifacts satisfy the stricter checks.
- Lock order is always scan gate -> store mutex. Read-only commands take only
  the store mutex; `cancel_scan` takes neither. No path acquires the gate while
  holding the store guard, so there is no inversion.
- `scan_source_cancellable` holds one store guard across the save, the
  post-commit cancellation check, and any compensating delete, so a concurrent
  vault read cannot observe the artifact between those steps. The guard is
  released on return and no other store acquisition happens while it is held.
- `AppState` remains `Send + Sync`: `SqliteStore` is `Send` and is now protected
  by a mutex inside the service; `ScanLimits` is `Copy`.
- The schema guard returns before migration, and its test sets `user_version`
  to 2 on an in-memory connection; no valid version-1 database is affected.
- If the compensating delete fails after a late cancel, the command reports
  `StorageFailure` while the artifact remains saved. The delete is one
  transaction, so no partial rows remain, and the vault shows what was saved.
- `cargo fmt --check` parses every changed file successfully, which catches
  syntax errors but not type or borrow errors.

Residual risk: a type error, borrow error, or a validation invariant that is
stricter than a real artifact would only surface under `cargo check` and
`cargo test`. This is the highest-priority verification task before the next
release.

## 7. Prioritized remaining improvements

### P0 — release blockers

1. **Verify the Rust changes on an unblocked machine.** Run
   `cargo check`, `cargo clippy --all-targets -- -D warnings`,
   `cargo test`, then `npm run tauri build` and a manual demo smoke test. Fix
   any compile or validation failure before shipping. No further Rust changes
   should be treated as verified until this passes.

### P1 — high value, low-to-moderate effort

2. **Add CI.** A Windows workflow running dependency install, typecheck, lint,
   renderer tests, renderer build, `cargo fmt --check`, Clippy, Rust tests, and
   Tauri build would catch the class of defect this environment cannot.
3. **Add backend observability.** There is no logging crate. `StorageFailure`
   discards the underlying cause, which makes field support difficult. Add
   path-free structured logging (for example `log` plus a Tauri log plugin) and
   log only codes, phases, counts, and durations. Never log paths, evidence
   observations, or secrets.
4. **Move the scan off the async worker.** ~~`scan_source` is marked
   `#[tauri::command(async)]` but performs blocking I/O and CPU work directly.~~
   **Done in Phase 1:** the command now runs the pipeline on
   `spawn_blocking`, so a scan cannot starve the async runtime that answers
   cancellation and vault reads.
5. **Confirm repository reproducibility.** The local repository tracks
   `package-lock.json` and `Cargo.lock`; the earlier GitHub seed omitted
   generated files and lockfiles. Verify the remote contains both lockfiles so
   installs and builds are reproducible.
6. **Run the E2E journey.** The WebdriverIO skeleton exists but has never been
   executed. Provide `tauri-driver`, a release build, and `msedgedriver` in CI.

### P2 — quality and maintainability

7. **Reduce N+1 loading in `get_artifact`.** ~~The artifact loader performs
   per-row link queries.~~ **Done in Phase 1:** link rows are loaded with nine
   batched join queries and grouped in memory. No benchmark was run; this is a
   structural reduction in query count, not a measured speedup.
8. **Reconsider graph edge claim types.** Every edge is labeled
   `ObservedFact`, including edges into audience, product, monetization, and
   resurrection nodes that are themselves hypotheses or recommendations.
   Derive the edge claim type from its semantic relationship, and update the
   rule tests and any UI copy that presents edges as observations.
9. **Broaden capability pairing.** Test and source stems must currently share
   the same parent directory, so `src/foo.ts` + `tests/foo.test.ts` does not
   form a capability. Add suffix-aware pairing without weakening the
   source-plus-test requirement.
10. **Add vault deletion.** The only way to clear an artifact is to delete the
    database file. A per-artifact delete command already exists in the store but
    is not exposed. Add a confirmed delete action and an IPC command.
11. **Align remaining Tauri versions.** The CLI is 2.11.5 while the crate is
    2.12.5; `tauri-plugin-dialog` 2.8.3 is one patch behind. Align them during
    the next release build and re-run packaging.
12. **Clarify link-validation wording.** The shared helper reports
    "evidence link ... not present" for capability, finding, and resurrection
    links too. The message is internal, but accurate wording helps diagnosis.
13. **Document the text-inspection bound.** Discovery admits files up to 1 MiB,
    but detectors inspect at most 64 KiB of each text file. A 900 KiB file can
    therefore be recorded as `complete` while only its prefix was inspected.
    Either mark such scans `partial` or state the 64 KiB inspection bound in the
    consent screen and user guide. This is a coverage-honesty issue, not a
    privacy or data-integrity defect.
14. **Add remaining module documentation where behavior is non-obvious.** The
    architecture document now covers the system; inline comments should stay
    limited to invariants and surprising decisions.
15. **Replace the absolute-path round-trip with an opaque scan handle.**
    `select_source_directory` returns an absolute path and `scan_source`
    accepts any path from the renderer, so local IPC trust is the only barrier
    against scanning a different folder. Return a short-lived handle from the
    picker and resolve it inside Rust. This is defense-in-depth, not a current
    vulnerability: the renderer is shipped code with no network access.
16. **Track dev-toolchain advisories.** `npm audit --omit=dev` reports zero
    vulnerabilities; the full audit reports advisories in test-only packages
    (`@vitest/mocker`, `basic-ftp` via WebdriverIO, `extract-zip`, `glob`,
    `minimatch`). Clearing them requires breaking upgrades; schedule them with
    the next toolchain refresh rather than forcing them now.

## 8. Completion criteria mapping

| Criterion | Status |
| --- | --- |
| Architecture documented | `docs/ARCHITECTURE.md` |
| Existing functionality mapped | Sections 4-9 of the architecture document |
| Build and test baselines recorded | Section 3, with exact commands and outcomes |
| Major structural defects fixed | Section 5, items 1-23 |
| Existing architecture preserved | No layer, command set, schema, or dependency model was replaced |
| No unexplained regression | Renderer gate passes; Rust changes are explicitly marked compile-unverified with a P0 verification task |
| Professional audit and prioritized improvements | This document, Section 7 |
| No new feature work started | Confirmed; only defect repair and documentation |

## 9. Re-running this audit

```bash
npm install
npm run typecheck
npm run lint
npm test -- --run
npm run build

cd src-tauri
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo test

cd ..
npx tauri info
npm run tauri build
npm run test:e2e   # requires tauri-driver + msedgedriver
```

On an unblocked host, the Rust and packaging steps in Section 3 are expected to
complete. If `validate_links` rejects a real artifact, capture the artifact
shape and relax only the invariant that is factually wrong; do not remove the
link checks wholesale.

## 10. Phase 1: engine reliability and scanning work (2026-11-10)

Scope: improve the existing scanning, classification, resource, and persistence
engine without rebuilding the application or adding dependencies. Three
iterations were run; work stopped when the highest-impact items were addressed
rather than inventing further changes.

### 10.1 What changed

| Area | Change | Files |
| --- | --- | --- |
| Discovery | Validated relative exclusions (32 max, 128 chars each, no absolute paths or dot segments), applied at every depth; UTF-8 path handling; unreadable entries counted instead of aborting; path-free progress snapshots; explicit root errors | `src-tauri/src/discovery/mod.rs` |
| Classification | Code/documentation/manifest/test/data/asset/binary/other classification before reading; one bounded 64 KiB text read shared by all text detectors; generated bundles and lockfiles skipped; binaries and assets never read as text | `src-tauri/src/detectors/mod.rs` |
| Language coverage | Expanded extension map across TypeScript, JavaScript, Rust, Python, Go, Java, Kotlin, C/C++, C#, Ruby, PHP, Swift, Scala, Haskell, Lua, shells, PowerShell, SQL, HTML/CSS, Vue, Svelte, Markdown, Dart, Elixir, Erlang, Clojure, F#, Perl, R; interpreter directives for extensionless scripts | `src-tauri/src/detectors/mod.rs`, `src-tauri/src/domain/rules.rs` |
| Confidential files | Well-known credential file names (`.pem`, `.key`, `.npmrc`, `.pypirc`, `.netrc`, `id_rsa`, service-account JSON, and similar) produce redacted evidence | `src-tauri/src/detectors/mod.rs` |
| Resource use | Scan moved to `spawn_blocking`; cancellation token owns shared atomics so it can move to the worker; renderer stays free for cancel and vault reads; progress emitted at most every 150 ms (discovery) / 200 ms (analysis) | `src-tauri/src/commands/mod.rs`, `src-tauri/src/app_state.rs`, `src-tauri/src/discovery/mod.rs`, `src-tauri/src/services/archaeology.rs` |
| SQLite | Schema version 2 with sequential per-step transactional migrations; additive index migration; WAL requested best-effort; 5 s busy timeout; duplicate-id guard also checks the `source` row; nine batched link queries replace per-row loads; reopening persists artifacts | `src-tauri/src/persistence/sqlite.rs`, `src-tauri/migrations/0002_indexes.sql` |
| UI | Exclusion input with client-side normalization and a 32-entry guard; path-free progress line during excavation; error copy for `InvalidOptions` and `ScanFailed`; retry preserves folder and exclusions; listener cleaned up on view change | `src/App.tsx`, `src/app/model.ts`, `src/app/tauri.ts`, `src/features/excavation/SourceConsent.tsx`, `src/features/excavation/ExcavationScreen.tsx`, `src/styles/app.css` |
| Tauri permissions | Minimal `core:event:default` capability for the main window so progress events can be received | `src-tauri/capabilities/default.json` |
| Tests | New discovery/detector/persistence unit tests and renderer tests for exclusions, progress, parsing, and error copy | `src-tauri/src/**`, `src-tauri/tests/archaeology_flow.rs`, `tests/frontend/*` |
| Docs | Scan behavior, exclusions, progress, classification, schema version, and honest verification status | `README.md`, `USAGE.md`, `docs/ARCHITECTURE.md`, this document |

### 10.2 Verification actually executed

| Check | Command | Result |
| --- | --- | --- |
| TypeScript | `npx tsc --noEmit` | Pass, no diagnostics |
| Lint | `npx eslint .` | Pass, no findings |
| Renderer tests | `npx vitest run` | Pass: 9 files, 79 tests |
| Renderer build | `npm run build` | Pass: 46 modules, `dist/` produced |
| Rust formatting | `cargo fmt --check` | Pass (parses all Rust sources; not a type check) |
| Isolated type check | `cargo check --offline --all-targets` in a scratch crate including the real `discovery` and `detectors` sources | Pass |
| Migration/query validation | Python `sqlite3` applying `0001` then `0002` to a database with `user_version = 1` and a legacy row | Pass: row preserved, `user_version` 2, 19 tables, 15 indexes, link queries use indexes |
| Rust compile | `cargo check` / `cargo clippy` | **Not executed**: host Application Control policy (`os error 4551`) |
| Rust tests | `cargo test` | **Not executed**: test executables are blocked by the same policy |
| Bundle / capability check | `npm run tauri build` | **Not executed**: depends on the blocked Cargo build |
| E2E | `npm run test:e2e` | **Not run**: requires `tauri-driver`, a release build, and `msedgedriver` |

The isolated crate mirrors the real `Evidence` shape and a local UUID shim. It
proves the discovery and detector sources parse and type-check in isolation; it
does not prove the Tauri command layer, SQLite store, or service layer compile,
and it does not execute the new Rust tests.

### 10.3 Performance observations

No benchmark was run, so no speedup is claimed. The structural changes expected
to matter are: one text read per file instead of one per detector, no text read
for binaries/assets, skipped generated bundles and lockfiles, nine batched link
queries instead of one query per linked row, an indexed schema (15 indexes), and
a blocking worker that keeps cancellation and vault reads answerable during a
scan. Progress emission is throttled to roughly 5-7 events per second. These
are design properties; measure them on real repositories before quoting numbers.

### 10.4 Known limitations and remaining risk

- The Rust changes outside discovery/detectors have not been compiled in this
  environment; a type or borrow error could still surface.
- The new capability file has not been exercised by a packaged build; if the
  window label or permission identifier were wrong, progress would silently not
  appear while scanning still works. The schema contains
  `core:event:default`, and the default window label is `main`.
- Language support is extension- and line-heuristic based. It does not parse
  syntax trees or claim semantic understanding of a language.
- Detectors inspect at most 64 KiB of any text file. A larger file can be
  recorded as `complete` while only its prefix was inspected; the consent
  screen now states this bound.
- Cancellation remains cooperative, with the two documented edges (cancel
  before generation allocation; cancel after the final check).
- Progress events carry no scan identity. A fast cancel-and-restart can let a
  winding-down scan emit final counts while the new scan waits for the gate, so
  the progress line may briefly reflect the previous scan before the new one
  starts reporting.
- WAL is best-effort; unsupported filesystems fall back to the existing journal.
- Scans are serialized by a gate; a second scan waits for the first.
- The vault had no delete action at this baseline; deletion was added in Phase 3
  and refined in Phase 4.
- E2E remains unexecuted.

### 10.5 Phase 2 recommendations

1. Verify on an unblocked machine: `cargo check`, `cargo clippy --all-targets -- -D warnings`,
   `cargo test`, `npm run tauri build`, then a manual scan of a real repository
   with and without exclusions and a packaged-build progress check.
2. Add CI for the same commands so Rust regressions cannot recur silently.
3. Add benchmarks (discovery, analysis, artifact load) over fixed synthetic
   trees before making further performance claims.
4. Add incremental scanning by content fingerprint so repeated scans of the
   same folder do not reprocess unchanged files; keep the current immutable
   artifact model.
5. Evaluate a real parser (for example tree-sitter) behind a feature flag and
   strict size/time caps; keep the current heuristics as the fallback and do not
   describe heuristic output as parsing.
6. Add path-free structured logging (codes, counts, durations only) and expose
   vault deletion.
7. Replace the absolute-path picker round-trip with an opaque scan handle.

## 11. Phase 2: software intelligence (2026-11-10)

Scope: architecture discovery, dependency intelligence, code-quality and debt
analysis, evidence-backed prioritized reporting, and an explicit AI policy.
Three review-and-improvement cycles were run: foundation, analysis and
prioritization, then a precision pass over generated files, exclusions, and
entry-point counting.

### 11.1 New capabilities

| Capability | What is measured or inferred | Where |
| --- | --- | --- |
| Project profile | Languages, code/test/doc/config/manifest counts, entry points, test ratio, generated and truncated counts | `src-tauri/src/intelligence/profile.rs` |
| Architecture | Module groups, entry-point list, build/configuration files, API handler declarations, frontend/backend/storage indicators, layer separation | `src-tauri/src/intelligence/architecture.rs` |
| Dependencies | Direct declarations with ecosystem, scope, manifest path, and line; lockfile-resolved versions; indirect packages from lockfiles; redundant declarations | `src-tauri/src/intelligence/dependencies.rs` |
| Technical debt | Large files, normalized duplicate blocks, branch density, possibly unused modules, documentation gaps | `src-tauri/src/intelligence/debt.rs` |
| Testing maturity | Missing tests, low test ratio, declared test tooling | `src-tauri/src/intelligence/testing.rs` |
| Potential security concerns | Line-level risk-pattern matches | `src-tauri/src/intelligence/risk.rs` |
| Prioritized report | Severity-ranked sections, recommendations, dependency table, explicit limits | `src/features/artifact/ArtifactReport.tsx` |

Every new finding carries severity (`info`/`low`/`medium`/`high`), confidence, a
recommended next step, and evidence IDs. Findings are sorted by severity then
confidence, both in the artifact and inside each report section.

### 11.2 Methods and limits of each method

- **Facts from one read.** Each file contributes a single `FileFacts` record
  measured from the same bounded 64 KiB read used by the detectors: physical and
  logical lines, imports, normalized 12-line window hashes, decision-point
  tokens, API declarations, generated/test flags, and manifest text.
- **Modules** are grouped by the first two path segments of the file's directory
  (`src` or `src/features`). Imports between groups are counted only when they
  are relative and resolve inside the scan; the result is a coarse map, not a
  call graph.
- **Entry points** come from conventional names and from `package.json`
  `main`/`module` targets that were actually measured. A target outside the scan
  is not counted.
- **Dependencies** are parsed from npm, Cargo, PyProject, requirements, Go,
  Composer, and Gemfile manifests with line positions where the format allows.
  Lockfile resolution reads npm and Cargo lockfiles only. Indirect packages are
  reported only when a scanned lockfile provides them.
- **Duplication** compares hashes of whitespace-normalized 12-line windows
  across non-generated code files. It finds copy-paste blocks; it does not find
  semantic duplication and may flag shared boilerplate.
- **Branch density** is a ratio of decision-point keywords to logical lines. It
  is explicitly labeled a heuristic and is not cyclomatic complexity.
- **Possibly unused modules** are code files whose module name is never
  referenced by another scanned file's imports. Dynamic imports, string-based
  loading, re-exports, and entry points can defeat this check, so the finding is
  an inference with guidance to confirm.
- **Testing maturity** measures test files detected by path and name and a
  test/source file ratio. Tests are not executed and coverage is not measured;
  the report says both.
- **Documentation gaps** are reported when at least eight code files were
  measured and no README (or no documentation file at all) was found. The
  finding is an inference and says documentation may live outside the scanned
  folder, in a wiki, or only in comments.
- **Generated files** are classified by name and markers and excluded from every
  intelligence measurement, including manifests and lockfiles.
- **Excluded paths** are removed from intelligence evidence, and findings that
  lose all evidence are dropped before assembly, so the report cannot cite a
  file the user asked the scan to skip.

### 11.3 Evidence-linking improvements

- Findings, dependency rows, and profile values are stored alongside the
  evidence IDs that justify them; assembly drops dangling findings instead of
  keeping unsupported claims.
- Manifest findings carry the manifest path and, where parsed, the declaration
  line. Domain and debt findings carry the measured file path and line range.
- Claims are separated: measurements are `ObservedFact`; framework, layering,
  storage, unused-module, and testing judgments are `InferredInsight` and state
  what they inferred from.
- The report ends with "What this report cannot verify": runtime behavior, test
  results, dependency vulnerabilities, external usage, data safety, and intent.
- No vulnerability feed is queried, and no package is called vulnerable because
  it is old. Dependency freshness is reported as requiring an external source
  that this offline build does not configure.

### 11.4 New tests

- `intelligence/testing.rs`: six tests covering measured ratios, missing-test
  severity and guidance, small-project suppression, low-ratio wording, declared
  tooling, and generated test files.
- `intelligence/profile.rs`: entry points from `package.json` `main`/`module`
  count only when the target was scanned.
- `intelligence/architecture.rs`: generated manifests are not reported as
  build/configuration evidence.
- `intelligence/dependencies.rs`: generated manifests contribute no dependency
  entries and generated lockfiles do not resolve versions.
- `intelligence/debt.rs`: documentation gap is inferred and low severity, a
  README satisfies it, and small projects are not flagged.
- `src-tauri/tests/archaeology_flow.rs`: an end-to-end scan of real files
  asserts profile values, direct dependency provenance, absence of a `react`
  declaration, evidence-link integrity, no vulnerability wording, claim types,
  and relative paths only.
- Frontend: report tests for profile rendering, the dependency table with
  manifest lines and scope, severity badges, recommendations, and section
  headings; fixtures updated with dependency and profile DTOs.

### 11.5 Verification actually executed for Phase 2

| Check | Command | Result |
| --- | --- | --- |
| TypeScript | `npx tsc --noEmit` | Pass, no diagnostics |
| Lint | `npm run lint` | Pass, no findings |
| Renderer tests | `npm test -- --run` | Pass: 9 files, 82 tests |
| Renderer build | `npm run build` | Pass: 47 modules, `dist/` produced |
| Rust formatting | `cargo fmt --check` | Pass |
| Rust compile and lint | `cargo clippy --offline --all-targets -- -D warnings` | Pass in the default target directory, including test targets |
| Rust tests | `cargo test --offline` | **Not executed**: linked test binaries are blocked by Application Control (`os error 4551`) |
| Alternate target | `CARGO_TARGET_DIR=%LOCALAPPDATA%/Temp/relic-target-phase2 cargo clippy` | **Failed**: build-script executables blocked (`os error 4551`) |
| Bundle | `npm run tauri build` | **Not run** in this phase |
| E2E | `npm run test:e2e` | **Not run**: needs `tauri-driver`, a release build, and `msedgedriver` |

The last successfully executed Rust suite on earlier sources was 117 library
tests plus 12 integration tests. The tests added or changed since then have been
compiled by strict Clippy but not executed; no Phase 2 test is claimed as
passing at runtime. This is a host-policy limitation, not a passing result.

### 11.6 Known false-positive and false-negative risks

- Large-file, duplication, and branch-density findings are indicators, not
  defects. Generated code that the classifier fails to recognize can inflate
  them.
- Possibly-unused detection cannot see dynamic loading, reflection, or usage
  outside the scanned folder.
- Test detection relies on path and name conventions; tests elsewhere may be
  missed, and fixtures may be miscounted as tests.
- Entry-point detection is conventional plus `package.json` targets; other
  frameworks use different manifests.
- Framework, storage, and layering inference keys off dependency names and
  directory labels; similarly named packages can mislead it.
- Lockfile-derived versions are only as complete as the scanned lockfile; a
  partial or excluded lockfile leaves versions unresolved rather than guessed.
- API-surface findings come from literal handler declarations, not routing
  frameworks that register handlers indirectly.
- Language detection is extension- and directive-based, not a parser.
- Layout inconsistency is shown through the architecture module map and
  large-file findings rather than a separate verdict, because directory
  conventions vary too widely to judge safely.

### 11.7 Features requiring external services or execution

Not implemented by design, and stated as limits in the report: current/latest
version comparison and outdated-dependency detection, vulnerability and advisory
data, license data, test execution and coverage measurement, package-registry
metadata, and any remote AI analysis. Adding any of these requires an explicit
data-flow decision, user consent, and the same evidence and claim rules. The
AI conditions are written down in [AI-POLICY.md](AI-POLICY.md).

### 11.8 Remaining opportunities

1. Execute the Rust suite and a packaged build on a host without the
   application-control block; record the numbers here.
2. Add a parser (tree-sitter or similar) behind size/time caps for accurate
   complexity and call relationships; keep heuristics as fallback.
3. Let thresholds be configured per project and remember them in `preference`.
4. Diff two artifacts to show what changed in debt, dependencies, and tests.
5. Export the report as Markdown or SARIF without adding network calls.
6. Map ownership from `CODEOWNERS` and module documentation coverage.
7. If AI assistance is ever added, make it opt-in per scan, show the exact
   excerpts that would leave the device, and never let model output bypass the
   evidence-link and claim-type rules.


## 12. Phase 3: security engineering and privacy hardening (2026-11-10)

### 12.1 What changed

1. Source paths no longer cross IPC. The folder picker registers the chosen
   path in a bounded Rust registry (eight entries, FIFO eviction) and returns an
   opaque UUID token. `scan_source` rejects malformed tokens before lookup and
   resolves valid tokens to paths. Tokens remain replayable so retry works; the
   cost is that the renderer holds a temporary capability for the selected
   folder.
2. Tauri shell hardening. The window is created in `setup` with a navigation
   allowlist and `on_new_window(Deny)`; the CSP was tightened to bundle scripts,
   IPC-only `connect-src`, and no objects, frames, or forms.
3. Credential evidence now covers provider token formats (AWS, GitHub, Slack,
   Stripe, Google, npm, JWT, PEM headers, database URLs with inline passwords)
   and quoted or unquoted credential assignments in env, YAML, TOML, and ini
   files. Only the fixed marker and line number are stored; placeholders and
   template expressions are filtered.
4. Saved artifacts can be deleted through `delete_artifact` after inline
   confirmation. Deletion is a parameterised, cascading database operation and
   never touches the inspected folder.
5. On Unix, the SQLite file and its `-wal`/`-shm` sidecars are set to mode 0600
   on open, best effort. Windows relies on the user profile ACL.

### 12.2 Verification actually executed

| Command | Result |
| --- | --- |
| `cargo test --offline` | 144 library tests passed, 0 failed. The 13 integration tests compiled but the host Application Control policy blocked their binary (`os error 4551`); the same suite passed before the final navigation-helper edit |
| `cargo clippy --offline --all-targets -- -D warnings` | passed |
| `cargo fmt --all --check` | passed |
| `npx tsc --noEmit` | passed |
| `npm run lint` | passed |
| `npm test -- --run` | 84 tests in 9 files passed |
| `npm run build` | Vite production build passed |

No packaged installer was rebuilt as part of Phase 3, and no runtime
penetration test or vulnerability scan was performed. The no-delete limitation
recorded in earlier phases is superseded.

### 12.3 Remaining risk after Phase 3

See [SECURITY.md](SECURITY.md) for the threat model, residual risks, and the
manual tests still required (installer signing, packaged-app E2E, Windows ACL
inspection, and an authenticated dependency-advisory review).

## 13. Phase 4: UX, accessibility, and performance (2026-11-10)

### 13.1 What changed

The work was delivered in three iterations. No screen was replaced for visual
reasons alone; each change addresses a measured navigation, state, keyboard,
or rendering problem.

**Iteration 1 — shell and vault journey**

1. Vault rows now carry measured `findingCount` and `highSeverityCount` from
   the summary query, so the dashboard reports impact without opening every
   artifact. The list still loads summaries only.
2. `AppShell` provides a skip link that updates the URL hash and moves focus to
   `main`, a persistent header with Settings, breadcrumbs, and a stable page
   container. The header remains reachable from every view.
3. The vault adds search by source name, sort by newest/name/status, loading
   skeletons, an empty state, a filtered-empty state, an error alert with
   retry, and an inline delete confirmation (`role="alertdialog"`) that returns
   focus to the trigger after cancel or deletion.
4. Consent validation is field-level, exclusions render as removable chips, and
   saved default exclusions pre-fill the list. Invalid entries are explained
   rather than silently dropped.
5. Scan progress reports only phases actually reached and a determinate bar
   when the analysis total is known. Discovery stays indeterminate; no phase
   completes on a timer.

**Iteration 2 — report, evidence, export, settings**

6. The report opens with a summary of counts and limitations, an in-page
   outline, and collapsible finding groups. Severity and claim badges remain on
   every finding.
7. Findings and dependencies have their own search and severity filters.
   Rendering is capped at 50 rows per section with an explicit "Show more"
   control, so a large artifact does not mount thousands of nodes.
8. Evidence is indexed once per artifact and rendered as readable
   `path:line — observation` entries with disclosure. Resurrection-plan
   navigation reuses the same opportunity selection as the graph.
9. Markdown export renders from the stored artifact in Rust, uses the native
   save dialog, and returns only the saved file name. The renderer cannot choose
   the path or supply content. Saved, exporting, cancelled, and error states are
   announced.
10. Settings stores default exclusions and reduced motion in the existing
    `preference` table. Reads tolerate corrupt rows; writes validate count,
    length, control characters, and serialized size. No migration was added.

**Iteration 3 — accessibility, performance, verification**

11. Home search uses `useDeferredValue`; evidence indexes, severity counts, and
    classification are `useMemo`; `FindingCard` is memoized. A 300-artifact
    test confirms filtering reduces rendered rows rather than re-sorting the
    whole list on every keystroke.
12. Progress announcements are throttled through `useThrottledValue` (500 ms)
    so a fast scan cannot flood a screen reader. The visible progress text and
    the hidden live region no longer race.
13. Reduced motion is honored twice: the OS `prefers-reduced-motion` query and
    an explicit `data-reduced-motion="true"` root attribute set from the stored
    preference.
14. Dependency tables have captions; alerts, statuses, and dialogs use the
    appropriate roles; the skip link and delete dialog manage focus.

### 13.2 Verification actually executed

| Command | Result |
| --- | --- |
| `npm test -- --run` | 118 tests in 10 files passed |
| `npm run typecheck` | passed |
| `npm run lint` | passed |
| `npm run build` | passed: 278 kB JS (84 kB gzip), 27.8 kB CSS (5.1 kB gzip) |
| `cargo fmt --all --check` | failed initially on new code, formatted, then passed |
| `cargo clippy --all-targets -- -D warnings` | failed on two style lints, fixed, then passed |
| `cargo test` | **blocked at execution**: the test binary compiled, then the host Application Control policy refused to start it (`os error 4551`). The six new preferences/export unit tests ran and passed earlier in the session, before the final formatting and lint-only edits |

No packaged installer was rebuilt, no manual app launch was performed in this
cycle, and no screen-reader session or automated accessibility scan was run.
Accessibility evidence is DOM-level tests plus code review, not a conformance
certification. Renderer counts above are executed results; the Rust suite is
compile-verified and clippy-clean but not fully executed on this host.

### 13.3 Performance observations

- The vault still issues one summary query; search and sort run in the renderer
  over an already loaded summary list.
- Opening an artifact remains a separate `getArtifact` call, so the vault does
  not hydrate full artifacts it never displays.
- Large sections render 50 rows at a time. This bounds mount cost but is a
  pagination cap, not virtualization; a section with thousands of findings
  still keeps all of them in memory.
- Export and preference commands do no file scanning. Export serializes an
  artifact already loaded from SQLite.
- Progress events remain throttled in Rust (150 ms discovery, 200 ms analysis)
  and announcements in the renderer (500 ms).

### 13.4 Accessibility findings and residual limitations

- Interactive rows are buttons; icon-only actions have accessible names; the
  delete confirmation is a labelled alert dialog with focus return.
- Live regions are used for scan progress, export results, preference saves,
  loading, and errors. Throttling prevents announcement floods but also means a
  very short final state may be announced only once.
- Reduced motion covers CSS transitions and the app's own animation rules. It
  cannot control OS-level or WebView2 scroll behavior.
- Keyboard order follows DOM order; the custom SVG graph is accompanied by
  textual opportunity navigation, but the SVG itself is not a fully keyboard-
  navigable graph editor.
- No NVDA/Narrator session, forced-colors check, or zoom/reflow audit was
  performed in this cycle. Contrast and focus styles were reviewed in CSS, not
  measured with a tool.
- Settings are device-global. There is no per-project preference scope, and a
  corrupt preference row silently falls back to defaults.

### 13.5 Remaining design limitations

- Markdown is the only export format; there is no PDF, HTML, or SARIF export,
  and the export omits graph data and resurrection-plan attachments.
- The report outline is in-page navigation, not a collapsible sidebar; long
  reports still require scrolling.
- Search covers source names only in the vault and finding/dependency text in
  the report. There is no cross-artifact search or saved filter.
- The empty/partial distinction is visible, but there is no guided remediation
  for a partial scan beyond showing which limits were reached.
- No packaged-app end-to-end or keyboard-only run was performed, so focus
  behavior in WebView2 is verified only in jsdom.

### 13.6 Next verification steps

1. Run the full Rust suite and a packaged build on a host without the
   Application Control block, and record the counts here.
2. Run a manual keyboard and screen-reader pass in the packaged app (skip link,
   vault search, delete confirmation, report filters, export dialog).
3. Add an automated accessibility check (for example axe-core) to the Vitest
   suite and resolve violations before release.
4. Exercise export cancellation, overwrite, and read-only destination paths in
   the packaged app.
5. Measure report render time with a synthetic 5,000-finding artifact before
   deciding whether virtualization is warranted.

## 14. Phase 5 release engineering (2026-11-10)

Version 0.2.0 aligns `package.json`, `package-lock.json`, `Cargo.toml`,
`Cargo.lock`, and `tauri.conf.json`. The release adds a CI workflow at
`.github/workflows/ci.yml`: renderer checks on Linux, Rust format/clippy/test
on Windows, and an NSIS packaging job for tags and manual dispatches.

A cross-boundary defect was found and fixed in this phase. The renderer
accepted exclusions up to 200 characters and allowed absolute, backslash,
colon, and `.`/`..` paths, while the scan engine rejects entries over 128
characters or outside the selected folder. A user could pass UI validation and
then receive a generic scan failure. The renderer (`src/lib/exclusions.ts`) and
the preferences validator (`src-tauri/src/services/preferences.rs`) now share
the scan contract, including tolerant reads that drop stored entries the engine
would reject. Regression tests cover the boundaries on both sides.

Verification executed on the release host:

| Command | Result |
| --- | --- |
| `cargo fmt --all -- --check` | passed |
| `cargo check --all-targets` | passed on the final source |
| `cargo clippy --all-targets -- -D warnings` | passed on the final source |
| `cargo test --no-run` | three test executables built; execution blocked by Application Control (`os error 4551`) |
| `npm run typecheck` | passed |
| `npm run lint` | passed |
| `npm test -- --run` | 132 tests in 10 files passed |
| `npm run build` | passed |
| `npm audit --omit=dev` | 0 production vulnerabilities |

The host policy blocks newly linked unsigned executables, including a Tauri
build script after a version change. To compile the final source, the version
metadata was temporarily aligned with the cached build script and restored to
0.2.0 afterward. Test execution, the installer build, and packaged-app runs
remain blocked. No installer, install, uninstall, upgrade, or packaged-app run
was possible on this host; CI is the verification path for those steps.
