# RE.LIC Master Audit — Product, Repository, Security and Roadmap

**Audit date:** 2026-11-21
**Audited revision:** `c0871a1` on branch `verification/0.2.0-gap-closure`
**Product version:** 0.2.0
**Scope:** read-only inspection, testing and documentation. No application code, schema, workflow, dependency, licence or packaging change was made.

> **Method note.** Every statement below is either (a) traceable to a repository file, (b) the result of a command run during this audit, or (c) explicitly labelled as supplied research, hypothesis or unresolved question. No REA tool was invoked and no REA token was consumed. Rust test execution and desktop end-to-end execution were blocked by the host; they are reported as unavailable, never as passing.

---

## A. Executive summary

RE.LIC 0.2.0 is a Windows desktop application that reads one user-selected folder without modifying it and produces an evidence-linked repository report, a layered opportunity graph, and "resurrection plans" for repurposing tested modules. It is local-first in fact, not just in marketing: the Rust backend contains no HTTP client, no network call, no process execution, and no telemetry; the WebView is restricted to the bundled origin and the IPC surface is ten fixed commands.

The engineering quality of the core is materially above the usual MVP bar. Discovery is bounded and cancellation-aware; the source path never crosses the IPC boundary; SQLite writes are transactional with explicit foreign keys, integrity checks at the write boundary, and additive migrations; renderer state is a single discriminated union with stale-response guards; and there are 132 passing renderer tests.

The product is nevertheless **not commercially ready**, and the gap is not primarily code cleanliness:

1. **The headline intelligence is thin.** Opportunities are created only when a source file and a test file share a filename stem. Every resurrection plan for every repository then reuses the same MVP scope, roadmap, assumptions and uncertainty text, parameterised by one capability name (`src-tauri/src/domain/rules.rs:327-448`). It reads as analysis but behaves as a template.
2. **Verification is incomplete where it matters most.** On this host, `cargo test` compiles but cannot execute (`os error 4551`, Application Control), `tauri build` is blocked by the same policy at the Tauri CLI native binding, and E2E cannot start because `tauri-driver` is absent. No packaged 0.2.0 application was installed or exercised in this audit.
3. **Distribution is unfinished.** The repository has no licence, no signed build, no update mechanism, no MSIX package, and no MSIX feasibility report in the tree. The installer name in `release/QUICKSTART.md` does not match the path in `release/RELEASE-NOTES-0.2.0.md`.
4. **The security posture is good but not certified.** The design closes the obvious remote and path-injection risks. Residual risks remain: unsigned binaries, plaintext local vault protected only by the OS user ACL, heuristic secret detection, and no runtime security testing.

The correct next move is **not a rewrite**. It is a sequenced completion programme: make verification executable and trustworthy, deepen the evidence and opportunity engines, finish the UX and data-safety story, then do signing and Store distribution.

---

## B. Product identity and positioning

### B.1 What the product actually is

A single-purpose Windows tool for "product archaeology": point it at a local project, receive a report that explains what the project contains, what could still work, what is risky, and what product direction its tested parts might support. It creates a local vault of immutable artifacts and exports Markdown.

### B.2 Problem addressed

Abandoned or inherited codebases are usually evaluated by reading READMEs, running ad-hoc searches, and asking whoever remembers the project. That process is slow, undocumented and rarely separates observation from inference. RE.LIC's contribution is the **claim discipline**: every capability, finding, opportunity and plan is typed (`ObservedFact`, `InferredInsight`, `Hypothesis`, `Recommendation`) and must link to stored evidence; the store rejects unlinked claims (`src-tauri/src/persistence/sqlite.rs:640-699`).

### B.3 Audience

Primary hypothesis, not verified: maintainers, consultants and small engineering teams inheriting dormant repositories. Secondary hypothesis: technical due-diligence and internal portfolio reviews. No user research, interviews, usage data or market survey exists in the repository.

### B.4 Core journeys implemented

1. Vault home → open demo specimen or open a saved artifact.
2. Home → consent → folder picker → optional exclusions → scan → progress/cancel → artifact.
3. Artifact report → 14 sections → filter/search findings → expand evidence trails → open opportunity graph → open resurrection plan.
4. Artifact → export Markdown via native save dialog.
5. Settings → default exclusions and reduced motion → save locally.

### B.5 Value proposition, honestly stated

- **Real:** read-only local inspection, no account, no cloud, no telemetry, evidence trails, explicit uncertainty, fast setup, small footprint.
- **Promised but not yet delivered at commercial depth:** "product opportunity" intelligence. The current engine identifies tested module stems and emits a generic product direction; it does not analyse APIs, consumers, licensing, architecture boundaries or market fit.
- **Simulated by design, and labelled:** the demo specimen (`src-tauri/src/services/archaeology.rs:283-293, 463-552`). It is generated sample data and the UI/report mark it as demo.

### B.6 Distinguishing characteristics

Local-only architecture; evidence-first claim model; opaque source tokens; deterministic rules; reduced-motion support; no runtime AI. These are genuine differentiators against cloud code-intelligence platforms.

### B.7 Limitations a buyer would notice immediately

Windows-only; unsigned; no auto-update; no PDF/HTML report; no deep code navigation; no CI integration; 5,000-file / 64 MiB / 30-second scan bounds; seven dependency ecosystems; no Maven/Gradle dependency parsing; no cross-repository comparison; no notes, tags or sharing; English only.

---

## C. Technology stack and architecture

### C.1 Stack (verified)

| Layer | Technology |
|---|---|
| Shell | Tauri 2.12.5, Rust 2021 |
| Renderer | React 19, TypeScript 5.9, Vite 7.3.8 |
| Tests | Vitest 3.2.7 + Testing Library (renderer), Rust unit/integration tests, WebdriverIO 9 (skeleton only) |
| Data | SQLite via rusqlite 0.32 (bundled), schema v3, WAL best effort, `foreign_keys=ON`, 5 s busy timeout |
| Packaging | NSIS `currentUser`, identifier `com.relic.app`, icons generated by `npm run icons` |
| CI | GitHub Actions: Ubuntu renderer checks, Windows Rust checks, tag/dispatch NSIS package job |

Runtime data lives at `%APPDATA%\com.relic.app\relic.sqlite`. The app icon set is generated and untracked; CI regenerates it before compiling (` .github/workflows/ci.yml:42-45`).

### C.2 IPC and trust boundary

Ten commands are registered (`src-tauri/src/lib.rs:78-89`): folder selection, scan, cancel, artifact get/list/delete, demo load, Markdown export, preferences get/save. The folder path is held in a bounded token registry (8 entries, FIFO eviction) and the renderer receives a random UUID (`src-tauri/src/app_state.rs:13, 51-78`). Unknown or malformed tokens are rejected. Window navigation is allow-listed to the bundled origin and new windows are denied (`src-tauri/src/lib.rs:30-43, 72-75`). Capabilities grant only `core:event:default` (`src-tauri/capabilities/default.json`).

### C.3 Scan pipeline

`scan_source` resolves the token, validates options, allocates a monotonic cancellation generation, then runs discovery and analysis on `spawn_blocking` behind a scan gate (`src-tauri/src/commands/mod.rs:476-517`). Discovery is a deterministic `WalkDir` that refuses symlinks and reparse points, prunes a fixed dependency/build list, enforces depth/entry/file/time/byte limits, and records partial status when a bound is reached (`src-tauri/src/discovery/mod.rs:354-559`). Detectors read at most 64 KiB per file, cap evidence at 64 rows per file while preserving credential rows, and never retain matched secret text (`src-tauri/src/detectors/mod.rs:25-45, 145-199`).

### C.4 Intelligence layer

Facts are collected from the same bounded text read used by detectors. Analysis modules add architecture, debt, testing, risk, dependency and profile findings; evidence and findings are reconciled before storage so no dangling link reaches SQLite (`src-tauri/src/services/archaeology.rs:188-226`). The repository-level Git signal reads a bounded reflog tail only, and refuses a `.git` pointer that resolves outside the root (`src-tauri/src/detectors/mod.rs:643-743`).

### C.5 Persistence

One artifact is saved in one transaction. Migrations are embedded SQL, versioned through `PRAGMA user_version`, and applied one transaction per step (`src-tauri/src/persistence/sqlite.rs:92-168`). Schema v3 adds `finding.severity`, `finding.recommendation`, `dependency` and `project_profile` with defaults that keep pre-v3 rows readable (`src-tauri/migrations/0003_intelligence.sql`). Privacy and link invariants are re-checked immediately before writing.

### C.6 Renderer architecture

A single `AppView` union (`home | consent | settings | excavating | artifact | resurrection`) acts as the router, with monotonic request counters guarding async responses (`src/App.tsx:56-59`). There is no URL routing, deep linking, back/forward history, or state restoration after reload. The report has 14 sections defined in `src/features/artifact/reportModel.ts:3-17`. Large lists paginate at 50 rows; evidence lists are disclosures; the graph overlays HTML buttons over an SVG drawing for keyboard access.

### C.7 Architectural weaknesses

- **Oversized units.** `persistence/sqlite.rs` (1,923 lines), `detectors/mod.rs` (2,114), `domain/rules.rs` (1,277), `discovery/mod.rs` (1,240) and `intelligence/dependencies.rs` (1,074) each combine several responsibilities. This raises review cost and regression risk on every change.
- **Template intelligence.** The opportunity/resurrection layer is a rule chain over evidence rows, not a model of the product. It cannot answer "who would use this", "what is missing", or "which parts are coupled" beyond fixed prose.
- **No deep analysis.** No AST parsing, no call graph, no import resolution, no architecture boundary inference, no licensing detection, no vulnerability database.
- **No routing.** The UI cannot deep-link to a finding, restore a view, or support multi-window comparison.
- **Documentation is self-authored.** ARCHITECTURE, SECURITY and ENGINEERING-AUDIT are detailed and largely consistent with code, but they are not independent evidence.

---

## D. Complete functionality inventory

| Capability | Implementation | State |
|---|---|---|
| Native folder selection | `commands/mod.rs:427-444` | Implemented |
| Opaque source tokens | `app_state.rs:51-93` | Implemented |
| Exclusion validation and chips | `lib/exclusions.ts`, `SourceConsent.tsx`, `discovery/mod.rs:120-179` | Implemented |
| Bounded discovery | `discovery/mod.rs:354-559` | Implemented |
| Cooperative cancellation | `app_state.rs:83-93`, `commands/mod.rs:521-524`, service checks | Implemented; UI gives no "cancelled" acknowledgement |
| Language/manifest/docs/test/entrypoint/marker/secret detectors | `detectors/mod.rs` | Implemented, heuristic |
| Git dormancy signal | `detectors/mod.rs:643-669`, `domain/rules.rs` | Implemented |
| Architecture, debt, testing, risk, dependency, profile analysis | `intelligence/*` | Implemented, heuristic |
| Evidence-linked findings | `domain/rules.rs`, `intelligence/*` | Implemented |
| Capability recovery | `domain/rules.rs:29-82` | Implemented; narrow stem-matching rule |
| Opportunity generation | `domain/rules.rs:95-125` | Implemented; one generic hypothesis per tested module |
| Opportunity graph | `domain/rules.rs:127-325`, `OpportunityGraph.tsx` | Implemented as a fixed layered projection; no zoom/pan |
| Resurrection plans | `domain/rules.rs:327-448`, `ResurrectionPlan.tsx` | **Template-generated**; same roadmap for every plan |
| SQLite vault | `persistence/sqlite.rs`, `HomeScreen.tsx` | Implemented |
| Search/sort vault | `HomeScreen.tsx` | Implemented client-side |
| Artifact delete | `commands/mod.rs:559-563`, `HomeScreen.tsx` | Implemented with confirmation |
| Report sections and filters | `ArtifactReport.tsx`, `reportModel.ts` | Implemented |
| Evidence disclosure | `EvidenceList.tsx` | Implemented |
| Markdown export | `commands/mod.rs:581-614`, `export/markdown.rs` | Implemented; Markdown only |
| Preferences | `services/preferences.rs`, `SettingsScreen.tsx` | Implemented; two settings |
| Demo specimen | `services/archaeology.rs:283-293` | Implemented and labelled |
| Reduced motion | `app.css:1843`, `SettingsScreen.tsx` | Implemented |
| E2E desktop journey | `tests/e2e/relic-journey.e2e.ts` | Skeleton; cannot run on this host |
| MSIX / Store packaging | none | Not implemented |
| Auto-update | none | Not implemented |
| Licensing / activation | none | Not implemented |
| Telemetry / crash reporting | none (by design) | Not implemented |
| PDF / HTML / JSON export | none | Not implemented |
| i18n | none | Not implemented |

---

## E. Feature completion classification

1. **Fully implemented and verified** — renderer typecheck/lint, 132 renderer tests, production renderer build, runtime dependency audit, Markdown rendering unit tests (compiled, not executed here), token validation unit tests (compiled, not executed here).
2. **Implemented but insufficiently verified** — scan pipeline, detectors, persistence, migrations, export command, native dialogs, packaged startup, full desktop journey. Rust tests exist and compile but did not execute here; no packaged app was run.
3. **Partially implemented** — capability recovery, opportunity generation, resurrection plans, dependency coverage, large-repository handling (bounded and reported as partial), accessibility (DOM semantics present, no screen-reader or axe verification), design system (dark theme only, fixed typography, no bundled font).
4. **UI-only or simulated** — the demo specimen (intentional and labelled). No unlabelled fake AI or fake progress was found. Progress is determinate only when total file count is known.
5. **Broken or disconnected** — no broken command wiring found in source. Documentation drift: installer filename differs between Quickstart and Release Notes.
6. **Not implemented** — MSIX distribution, signing, auto-update, licensing, report formats beyond Markdown, deep links, vault backup/restore, crash reporting, AI assistance.

### E.1 The central product finding

The app's identity rests on "resurrection". In code, resurrection is a deterministic template:

- Opportunities exist only for capabilities built by `capability.tested-module`, which requires a source and test file with the same stem.
- The opportunity text is fixed: "The tested {name} module could anchor a scoped product direction."
- The plan's MVP scope, roadmap, validation experiment, assumptions and uncertainty are constant strings; only `{subject}` changes.
- `finding_ids` is always empty.

This is honest (it labels itself a hypothesis and states uncertainty), but it is not differentiated product intelligence. A buyer comparing two repositories would receive nearly identical plans. This must be fixed before charging for the "resurrection" promise.

---

## F. Design and UX assessment

### F.1 Strengths

- Clear hierarchy: home → consent → excavation → report → graph → plan, with breadcrumbs and breadcrumb-based return.
- A real dark visual identity with a restrained accent and consistent spacing/radius tokens (`src/styles/tokens.css`).
- Strong state coverage: loading skeletons, empty vault, filtered-empty, error alerts, retry, partial-scan notices, demo labels, export success/failure.
- Keyboard-aware graph nodes, skip link, focus management on view change, `aria-live` detail panel, throttled screen-reader progress.
- Reduced-motion support and a user preference for it.
- Inline delete confirmation uses `role="alertdialog"` and returns focus to the trigger.

### F.2 Weaknesses against commercial desktop apps

- **No persistence of place.** Reloading returns to home; there is no deep link or history. A desktop app that cannot reopen the report you were reading feels unfinished.
- **Cancellation is silent.** Cancel aborts the request and returns to consent with no acknowledgement (`src/App.tsx:183-192`); the `ScanCancelled` error exists but is never surfaced.
- **Typography is not self-contained.** `Inter` is requested but not bundled; offline machines fall back to Segoe UI, changing the intended identity.
- **One theme.** No light theme or system-theme following.
- **Graph has no zoom, pan, minimap, or large-graph strategy.** Layout width is fixed at 1400 px; it is a diagram, not an explorable model.
- **Report density.** Fourteen stacked expandable sections plus filters plus outline is a lot of chrome; the "top recommendations" summary helps, but there is no executive one-page mode.
- **Export is one format.** No PDF/HTML for stakeholders, no JSON for tooling.
- **Settings are minimal.** Two controls; no data location, backup, retention, scan limits, or diagnostics.
- **No onboarding.** A first-time user is offered "Open demo specimen" with little explanation of what will be read or why.
- **English only; no locale-aware dates/numbers.**
- **Accessibility is unverified.** DOM tests do not establish screen-reader behaviour, contrast ratios, or 200% zoom behaviour. No axe run exists.

No visual changes were made.

---

## G. Security and privacy assessment

### G.1 Confirmed controls

- No network client or remote endpoint in Rust; grep for `reqwest`, `hyper`, `ureq`, `TcpStream`, `std::net` found nothing in `src-tauri`.
- No process execution; grep for `Command::new`/`std::process::Command` found nothing.
- CSP denies frames, objects, forms and non-self scripts; `connect-src` limited to IPC.
- Window navigation allow-listed; new windows denied.
- Only `core:event:default` capability; no filesystem or shell capability exposed to the renderer.
- Folder path never crosses IPC; opaque UUID tokens; malformed tokens rejected.
- Evidence paths must be relative and forward-slash; credential observations must equal the fixed redacted marker (`sqlite.rs:605-638`).
- Fixed error codes/messages; underlying OS/SQL text never returned.
- Symlinks and reparse points skipped; Git pointers resolving outside the root ignored.
- Bounded reads (64 KiB detector text, 1 MiB Git tail, per-file/per-scan evidence caps).
- Delete removes only vault rows, never the inspected folder.

### G.2 Severity-ranked findings

| ID | Severity | Finding | Evidence |
|---|---|---|---|
| S-01 | HIGH | Unsigned binaries and installer; no update integrity path. Users cannot verify origin, and SmartScreen will warn. | `README.md:15-16, 224`; `release/RELEASE-NOTES-0.2.0.md:149, 159` |
| S-02 | MEDIUM | Vault is plaintext SQLite under `%APPDATA%`; protection is the Windows user ACL only. Evidence includes repository paths and observations. | `sqlite.rs:63-90` |
| S-03 | MEDIUM | Secret detection is regex/heuristic and bounded to 64 KiB per file; false negatives are certain, and the UI must not be read as a credential guarantee. | `detectors/mod.rs:25-45`; `docs/SECURITY.md` |
| S-04 | MEDIUM | Developer toolchain carries 33 advisories (2 critical, 14 high), including `tinypool`/`vitest` and `serialize-javascript`/`mocha`; runtime dependencies are clean. | `npm audit` output |
| S-05 | MEDIUM | No runtime security test, no packaged-app verification, no E2E; security properties are established by source inspection and unit tests only. | Baseline section |
| S-06 | MEDIUM | A compromised renderer can delete vault artifacts through the legitimate command; the source folder remains read-only. | `commands/mod.rs:559-563`; `docs/SECURITY.md` |
| S-07 | LOW | TOCTOU between discovery metadata and detector read; bounded consequences, not exploitable for write access. | `docs/SECURITY.md` |
| S-08 | LOW | Source tokens remain in process memory until eviction; no zeroisation. | `app_state.rs:13-35` |
| S-09 | LOW | Exclusions are validated in both UI and Rust, but the renderer's copy is not the enforcement point; enforcement is correctly in Rust. | `discovery/mod.rs:120-158` |
| S-10 | INFORMATIONAL | `unchecked_transaction` is used on a `&self` connection; currently safe under the service mutex, but fragile if concurrency changes. | `sqlite.rs:119, 195, 586` |

**No CRITICAL issue was confirmed from source inspection.** This is not a certification and does not replace an independent penetration test.

### G.3 Privacy

No account, telemetry, remote logging or crash upload. The inspected folder is read-only. The vault retains evidence after artifact deletion is not requested; uninstall behaviour is documented as preserving artifacts in Quickstart, which is a user expectation that must be made explicit in-product. No mechanism exists to encrypt, export-and-wipe, or configure retention.

---

## H. Performance and reliability assessment

- **Strengths:** bounded memory per file; single bounded read per file shared by detectors and facts; scans off the UI thread; vault reads not blocked by analysis; one transaction per artifact; WAL best effort; 5 s busy timeout; deterministic ordering; cancellation checked per file and around commit; artifact removed if cancellation lands after commit.
- **Scale limits:** 5,000 files, 64 MiB total, 30 s, depth 32, 50,000 entries. Larger repositories become `Partial`, not failures. There is no resumable scan, no incremental re-scan, and no monorepo-aware traversal.
- **Renderer scale:** vault search and filtering are client-side over summaries; report filtering is memoised; lists paginate at 50. The graph renders all nodes with no virtualisation.
- **Startup:** store migration and WAL pragma run synchronously in setup; acceptable at current schema size, but a large vault has no measured startup budget.
- **Failure handling:** errors map to fixed codes; the renderer has an error boundary; per-request counters prevent stale responses. There is no retry policy for storage failures beyond user action, and no automatic database backup or integrity-repair flow.
- **No performance benchmarks exist** for scan time, memory, large vaults, or graph rendering. Claims of performance are therefore unquantified.

---

## I. Baseline testing results

All commands below were executed on 2026-11-21 in the repository root unless noted. No code or dependency was changed to influence results.

| Check | Command | Result |
|---|---|---|
| TypeScript | `npm run typecheck` | **PASS**, no diagnostics |
| Lint | `npm run lint` | **PASS**, no diagnostics |
| Renderer tests | `npm test` | **PASS**, 10 files, 132/132 tests, 6.70 s |
| Renderer production build | `npm run build` | **PASS**, 58 modules; JS 278.46 kB (84.55 kB gzip), CSS 27.75 kB (5.13 kB gzip) |
| Runtime dependency audit | `npm audit --omit=dev` | **PASS**, 0 vulnerabilities |
| Full dependency audit | `npm audit` | **FAIL (dev only)**: 33 advisories — 17 moderate, 14 high, 2 critical; fixes require breaking upgrades, so `--force` was not run |
| Rust formatting | `cargo fmt --all -- --check` (in `src-tauri`) | **PASS**, no diff |
| Rust compile | `cargo check --all-targets` (in `src-tauri`) | **BLOCKED**: build script could not execute — Application Control policy, `os error 4551` |
| Clippy | `cargo clippy --all-targets -- -D warnings` | **PASS**, exit 0, 2.12 s (reused cached artifacts; not a clean rebuild) |
| Rust tests | `cargo test --all-targets` | **BLOCKED**: test binaries compiled, execution denied — `os error 4551` |
| Desktop E2E | `npm run test:e2e` | **UNAVAILABLE**: `tauri-driver` not installed/on PATH; release binary absent |
| Tauri release build | `npm run tauri build -- --no-bundle` | **BLOCKED**: Tauri CLI native binding denied by Application Control |
| Packaged app / installer | — | **NOT RUN**; no 0.2.0 installer exists in the repository |

**Interpretation.** Renderer correctness is well evidenced at the unit/integration level. Backend and end-to-end correctness are not verified by execution in this audit. The Rust suite compiling is not evidence that it passes; the renderer passing does not prove the desktop shell, IPC, SQLite file behaviour, or installer work.

Prior docs record earlier successful runs (including 132 tests, clippy, and migration verification on disposable copies) and the same Application Control limitation. Those records are repository claims, not observations made in this audit.

---

## J. Competitive assessment

### J.1 Categories and representative products (externally sourced, not benchmarked here)

- **Code quality / static analysis:** SonarQube, CodeQL, Semgrep, ESLint-class tools. Deep language-aware rules, CI gates, dashboards.
- **Dependency/security:** Snyk, Dependabot, OWASP Dependency-Check, Software Composition Analysis suites. Vulnerability databases and remediation workflows.
- **Codebase intelligence / search:** Sourcegraph, Greptile, code graph tools. Cross-repository search, navigation, AI Q&A.
- **Repository archaeology / analytics (emerging):** local commit-history mining frameworks and "codebase intelligence" comparisons.

External discussion consistently frames SonarQube around quality gates and Snyk around dependency security, with hosted CI integration as the normal delivery model. Pricing figures vary by source and are deliberately not reproduced as fact here.

### J.2 Where RE.LIC leads

- Genuine offline/read-only operation with no account or cloud dependency.
- Evidence-first claim typing with storage-enforced links; unusual discipline for this class of tool.
- Fast path from folder selection to a readable artifact with no configuration, build, or language server.
- "Revival" framing rather than defect counting; the report is a narrative, not a dashboard.
- Low operational cost: no hosted backend.

### J.3 Where RE.LIC lags

- Analysis depth: no AST, call graph, cross-file resolution, vulnerability data, or licence detection.
- Ecosystem breadth: dependency parsing for npm, Cargo, Python, Go, Composer and Bundler only; Maven/Gradle files are recognised as configuration but not parsed for dependencies.
- Integration: no CI, IDE, issue tracker, pull request, or team sharing.
- Product intelligence: template plans vs. model-assisted or data-informed analysis.
- Maturity: unsigned, no updates, no support workflow, no licence, no Store presence.
- Scale: hard scan caps without incremental or monorepo strategies.

### J.4 Differentiation to defend

"Private, evidence-linked revival assessment of a codebase you do not fully trust." Competing on depth with SonarQube/Snyk is not credible. Competing on privacy, narrative, and zero-setup inheritance review is.

### J.5 Hypotheses requiring validation (not research findings)

- Consultants would pay a one-time fee for a repeatable, client-safe, offline assessment artifact.
- A PDF/HTML stakeholder report is more valuable than deeper static analysis for the first buyer.
- Teams would pay for a "portfolio" mode (compare multiple dormant repositories) before they would pay for CI integration.
- Optional local-LLM assistance would increase willingness to pay, but only if off by default and fully local.

No market statistics, customer demand, or competitor pricing is asserted as verified.

---

## K. Commercial readiness assessment

| Area | State | Assessment |
|---|---|---|
| Core completeness | Report/graph/plan/vault/export exist | Demoable, not deep enough for the headline promise |
| Installation | NSIS currentUser configured; no 0.2.0 package present | Not ready |
| Onboarding | Demo specimen only | Thin |
| Documentation | Extensive, self-authored, some drift | Good base, needs user-facing polish |
| Reliability | Strong design, unverified packaged runtime | Not proven |
| Security | Strong local design, unsigned, untested at runtime | Not saleable yet |
| Performance | Bounded, unbenchmarked | Unknown |
| User data | Local plaintext vault, no backup/retention controls | Needs work |
| Distribution | Direct unsigned installer only | Not ready |
| Supportability | No diagnostics, logs, or crash capture | Not ready |
| Versioning | Semver 0.2.0; CI tag/version check | Adequate |
| Updates | None | Not ready |
| Monetisation | No licence or entitlement | Not ready |

**Verdict: pre-commercial.** Suitable for demos and design-partner evaluation, not for paid general availability.

### K.1 MSIX and Store implications

The prior MSIX feasibility audit was supplied as external research in the assignment. **No MSIX feasibility report is present in this repository** (a repository-wide search for `MSIX`, `winapp` and `Microsoft Store` returned no matches). Its supplied conclusion — conditional compatibility through Microsoft's separate `winapp` CLI packaging workflow rather than a native Tauri MSIX target, with risks around AppData virtualisation and uninstall retention, NSIS/MSIX coexistence, WebView2 availability, manifest identity, preview tooling, and CI — is consistent with the code inspected here (per-user AppData SQLite, NSIS target, no updater), but it could not be re-verified from repository evidence and no MSIX package was built or tested in this audit.

---

## L. MSIX audit integration and unresolved release decisions

- **Report status:** absent from the repository; do not fabricate or duplicate it. If it exists outside the repository, it should be added under `docs/` with its date and scope, or explicitly superseded by a new decision record.
- **Accepted for planning (not verified here):** Store distribution would require an MSIX produced by the external `winapp` workflow, full-trust packaging, a privacy policy, a four-part version with revision 0, and Store-managed signing.
- **Must be decided before packaging work:**
  1. Store-first or direct-download-first.
  2. Whether MSIX replaces NSIS or coexists with it (and how migrations between identities work).
  3. Whether the vault stays in virtualised AppData under MSIX, and what happens on uninstall/upgrade.
  4. WebView2 runtime strategy on clean Windows images.
  5. Who owns the Store identity, privacy policy, support contact and age/content declarations.
  6. Whether a preview CLI is acceptable for the first Store submission.
- **Roadmap placement:** MSIX belongs after signing/versioning and after the vault data-location decision, not before.

---

## M. Prioritized problem register

| ID | Priority | Problem | Impact | Evidence |
|---|---|---|---|---|
| P-01 | P0 | Resurrection plans are constant templates; opportunities require same-stem source/test only | Undermines the core value proposition and any paid positioning | `domain/rules.rs:95-125, 327-448` |
| P-02 | P0 | Rust tests and desktop E2E cannot be executed/verified; no packaged 0.2.0 run | Release confidence is unsupported | Baseline §I |
| P-03 | P0 | No licence; unsigned builds; no update path | Cannot legally or safely sell/distribute | `README.md:243-246`; baseline |
| P-04 | P1 | No MSIX report in repo and no Store package | Blocks the Store channel and leaves release decisions undocumented | Repository search |
| P-05 | P1 | Plaintext vault; no backup, restore, retention, or encryption option | Data-loss and confidentiality risk for inherited code | `sqlite.rs:63-90` |
| P-06 | P1 | Analysis depth is heuristic; no AST/import graph/cross-file reasoning | Report can miss what matters in real repositories | `detectors/*`, `intelligence/*` |
| P-07 | P1 | Hard 5,000-file / 64 MiB / 30 s caps with no resumable/incremental strategy | Many real repositories yield partial reports | `discovery/mod.rs:86-97` |
| P-08 | P1 | Accessibility and responsive behaviour unverified (no axe/screen-reader/zoom tests) | Commercial quality claim unsupported | `app.css`, frontend tests |
| P-09 | P1 | No routing/deep links/state restoration; cancellation gives no feedback | Feels unfinished; loses user context | `App.tsx:56-59, 183-192` |
| P-10 | P2 | Developer toolchain advisories (2 critical, 14 high); fixes are breaking | Supply-chain risk in development/CI | `npm audit` |
| P-11 | P2 | Oversized modules complicate review and change safety | Slower, riskier roadmap execution | Line counts §C.7 |
| P-12 | P2 | Dependency coverage lacks Maven/Gradle; lockfile resolution limited to npm/Cargo | Report gaps for Java/Kotlin/.NET estates | `facts.rs:51-78` |
| P-13 | P2 | Documentation drift (installer name) and self-referential audits | Erodes trust in release docs | `QUICKSTART.md:11` vs `RELEASE-NOTES-0.2.0.md:148` |
| P-14 | P2 | No diagnostics/support bundle or crash capture | Hard to support commercial users | commands and settings surface |
| P-15 | P2 | Report export is Markdown only | Limits stakeholder use | `export/markdown.rs` |
| P-16 | P2 | Single dark theme; unbundled font; no onboarding | Visual brand is not fully controlled | `tokens.css`, `index.html` |
| P-17 | P3 | Graph fixed at 1400 px, no zoom/pan/virtualisation | Limits large-repository exploration | `OpportunityGraph.tsx` |
| P-18 | P3 | No i18n/locale formatting | Limits international market | renderer |
| P-19 | P3 | No artifact tagging, notes, comparison, or sharing | Limits repeat/portfolio use | vault/report UX |
| P-20 | P3 | Store/uninstall retention behaviour undocumented in-product | Surprise data retention | release docs |

---

## N. Consolidated development roadmap

Ten milestones, ordered by risk and dependency. Each is scoped to be executable as one to two major prompts. This is a target, not a constraint; do not split milestones unless a dependency forces it.

### M1 — Verification that can be trusted

- **Objective:** make backend and desktop verification executable and recorded, independent of this host's policy.
- **Features/systems:** Rust tests, integration test, WebdriverIO harness, CI, release evidence.
- **Problems:** P-02.
- **Dependencies:** CI runners; a host/VM where Application Control permits execution.
- **Expected changes:** run unit/integration/E2E on Windows CI; publish logs and test counts; add a packaged smoke test on a clean VM; ensure the E2E driver and release binary are provisioned; record exact versions.
- **Regression risks:** flaky E2E, driver/binary mismatch, CI cost.
- **Required tests:** full Rust suite, full renderer suite, demo journey E2E, scan of a fixture repository, packaged launch.
- **Acceptance criteria:** a tag produces a green pipeline with linked logs; E2E scans a fixture and opens the plan; no test is skipped silently.
- **Deliverables:** workflow updates, test report, recorded evidence.
- **Verification evidence:** CI run URL/artifact, local VM screenshots or logs, test counts.

### M2 — Evidence and analysis depth v1

- **Objective:** make the report materially useful on real repositories.
- **Features/systems:** discovery, detectors, facts, intelligence, dependencies.
- **Problems:** P-06, P-07, P-12.
- **Dependencies:** M1 fixtures and measurement harness.
- **Expected changes:** language-aware import extraction and unresolved-import reporting; module/file relationship map; Maven/Gradle/.NET manifest parsing; monorepo/workspace detection; incremental scan option; explicit "lower bound" language wherever text was truncated.
- **Regression risks:** false positives, slower scans, fixture drift.
- **Required tests:** precision/recall corpus per detector; golden artifacts for 5+ ecosystems; large-repo budget test.
- **Acceptance criteria:** documented precision/recall thresholds met on the corpus; 10,000-file fixture completes or degrades with an explicit partial reason under a stated time/memory budget; dependency coverage documented.
- **Deliverables:** corpus, benchmark report, updated schema if required (additive migration only).
- **Verification evidence:** corpus results table, benchmark logs.

### M3 — Opportunity and resurrection engine v2

- **Objective:** replace templates with plans derived from evidence and explicit reasoning steps.
- **Features/systems:** `domain/rules.rs`, intelligence, persistence, report, plan UI.
- **Problems:** P-01.
- **Dependencies:** M2 evidence depth.
- **Expected changes:** multiple opportunity archetypes (packaged library, internal tool, service extraction, documentation asset); each plan generated from named evidence and named gaps; visible derivation trace ("because these files/tests/consumers…"); removal of constant MVP/roadmap text; explicit counter-evidence; plan comparison across artifacts.
- **Regression risks:** overclaiming, longer plans, new storage fields.
- **Required tests:** distinct plans across three dissimilar fixtures; every plan claim links to evidence; no plan generated without a tested capability; snapshot tests for derivation text.
- **Acceptance criteria:** 100% of plan assertions trace to stored evidence; plans differ structurally and textually across fixtures; a reviewer can reject a plan as unsupported using the UI alone.
- **Deliverables:** new rule engine, schema migration, UI, documentation.
- **Verification evidence:** fixture comparison report, trace audit.

### M4 — UX completion and accessibility

- **Objective:** remove the "unfinished desktop app" signals.
- **Features/systems:** routing/state, consent, excavation, report, settings, CSS.
- **Problems:** P-08, P-09, P-15, P-16, P-17.
- **Dependencies:** stable data model from M2/M3.
- **Expected changes:** deep-linkable view state and restore-last-view; explicit cancellation acknowledgement; HTML/PDF export; zoomable graph with large-graph fallback; bundled font; light/system theme; first-run onboarding; clearer report executive summary.
- **Regression risks:** state-machine regressions, export fidelity, theme contrast.
- **Required tests:** journey tests for every state transition; axe checks; 200% zoom; keyboard-only pass; screen-reader smoke test; visual regression snapshots.
- **Acceptance criteria:** zero critical/serious axe violations; WCAG 2.2 AA checklist signed off; reload restores the current artifact/view; cancel produces a visible state; PDF/HTML export verified.
- **Deliverables:** UX spec, implementation, accessibility report.
- **Verification evidence:** axe output, manual accessibility notes, screenshots.

### M5 — Data safety and lifecycle

- **Objective:** make the local vault trustworthy and portable.
- **Features/systems:** persistence, settings, commands, install/uninstall docs.
- **Problems:** P-05, P-20.
- **Dependencies:** M1 for executable tests.
- **Expected changes:** vault export/import (JSON), integrity check and repair, automatic pre-migration backup, configurable retention, explicit uninstall/retention behaviour, optional encryption decision (may remain out of scope with a documented rationale).
- **Regression risks:** migration bugs, accidental data loss, schema drift.
- **Required tests:** round-trip export/import; corrupt-database recovery; migration from v1/v2/v3 on disposable copies; uninstall/upgrade preservation test.
- **Acceptance criteria:** a backup restores byte-identical artifact semantics; corruption produces a recoverable message, not a crash; retention behaviour matches documentation.
- **Deliverables:** backup format spec, tooling, docs.
- **Verification evidence:** restore logs, migration matrix.

### M6 — Large-repository and performance programme

- **Objective:** quantify and improve scan/report performance.
- **Features/systems:** discovery, analysis, persistence, renderer.
- **Problems:** P-07, performance unknowns.
- **Dependencies:** M2, M5.
- **Expected changes:** incremental/persistent scan checkpoints, streaming persistence, cancellation latency targets, graph virtualisation, vault pagination at the query level, documented budgets.
- **Regression risks:** checkpoint complexity, partial-state bugs.
- **Required tests:** benchmark fixtures at 1k/10k/50k files; cancellation latency; memory ceiling; renderer large-graph test.
- **Acceptance criteria:** published budgets met or explicitly revised; a cancelled scan leaves no artifact; 50k-file behavior is explicit (partial with reason, not silent truncation).
- **Deliverables:** benchmark harness, performance report, revised limits.
- **Verification evidence:** benchmark tables.

### M7 — Release engineering: signing, versioning, updates

- **Objective:** make distributed binaries trustworthy and maintainable.
- **Features/systems:** CI, packaging, docs, versioning.
- **Problems:** P-03.
- **Dependencies:** M1, M5.
- **Expected changes:** code-signing decision and pipeline, reproducible version stamping, checksums, SBOM, update strategy (manual or signed auto-update), release checklist, installer-name consistency fix.
- **Regression risks:** signing-key handling, update-channel accidents.
- **Required tests:** signed installer installs on clean VM; signature verified; upgrade/downgrade behavior; checksum verification.
- **Acceptance criteria:** every distributed artifact is signed and verifiable; version is consistent across manifests; release notes match produced filenames.
- **Deliverables:** signing runbook, CI job, release checklist.
- **Verification evidence:** signature output, clean-VM install log.

### M8 — Licence, entitlement and support readiness

- **Objective:** establish the legal and commercial baseline.
- **Features/systems:** repository licence, in-app licence/terms, support path, diagnostics.
- **Problems:** P-03, P-14.
- **Dependencies:** M7.
- **Expected changes:** choose a licence or commercial EULA; add trial/entitlement only if a paid model is chosen; add privacy policy and terms; add support bundle (no code contents by default); define refund/support policy.
- **Regression risks:** over-engineering entitlement before demand is validated.
- **Required tests:** offline licence/trial behavior if implemented; support bundle excludes code and secrets.
- **Acceptance criteria:** a buyer can read the terms before installing; support can obtain diagnostics without receiving source; no network requirement is introduced for the core product.
- **Deliverables:** licence/EULA, privacy policy, support runbook.
- **Verification evidence:** legal review record, bundle inspection.

### M9 — Microsoft Store / MSIX distribution

- **Objective:** open the Store channel without breaking direct distribution.
- **Features/systems:** packaging, identity, data paths, CI.
- **Problems:** P-04, P-20.
- **Dependencies:** M5, M7; add or supersede the MSIX report.
- **Expected changes:** execute the `winapp` workflow; produce and test an MSIX in a clean VM; decide AppData virtualization and uninstall retention; define identity and version mapping; Store listing, privacy policy, screenshots; CI job.
- **Regression risks:** dual-install conflicts, data migration between package identities, WebView2 missing on clean images.
- **Required tests:** clean install, upgrade, uninstall, reinstall, vault access after upgrade, offline launch.
- **Acceptance criteria:** Store package installs and runs on a clean supported Windows image; upgrades preserve artifacts; uninstall behaviour matches documentation; no NSIS/MSIX collision.
- **Deliverables:** MSIX build job, manifest, Store assets, decision record.
- **Verification evidence:** VM test logs, Store submission record.

### M10 — Optional, local-first AI assistance

- **Objective:** add assistance only if it preserves the trust model.
- **Features/systems:** optional analysis provider, preview/consent, provider abstraction.
- **Problems:** differentiation; not a current defect.
- **Dependencies:** M2, M3, M5, M8; explicit owner decision.
- **Expected changes:** off-by-default, per-scan opt-in, preview of exactly what would leave the device, local-provider support first, claim types preserved, no automatic storage, revocable.
- **Regression risks:** privacy erosion, cost, model hallucination, support burden.
- **Required tests:** no network when disabled; preview matches transmitted payload; provider failure degrades gracefully; generated claims remain evidence-linked or are explicitly marked unverified.
- **Acceptance criteria:** the product remains fully functional offline; enabling AI requires explicit consent each time; no silent transmission.
- **Deliverables:** design per `docs/AI-POLICY.md`, provider abstraction, consent UI.
- **Verification evidence:** network capture with AI off, payload audit with AI on.

### N.1 Sequencing and combination notes

- M1 must come first; without executable verification everything else is faith-based.
- M2 and M3 can overlap only after M1; M3 depends on M2's richer evidence.
- M4 (UX) can run in parallel with M2/M3 if the data model changes are additive, but export and deep links should follow the final artifact shape.
- M5 should precede M7/M9; backup and retention decisions shape packaging.
- M7 precedes M9; do not package an unsigned or unlicensed product.
- M8 can be prepared in parallel with M7 but must complete before sale.
- M10 is post-GA optional and should be deferred until paid demand is demonstrated.

---

## O. Assumptions, unresolved questions and honest unknowns

### Assumptions made in this audit

- The assignment's MSIX conclusions are the externally supplied research described in the prompt; they were not re-executed.
- `docs/ENGINEERING-AUDIT.md`, `SECURITY.md` and `ARCHITECTURE.md` are authored by the project and treated as claims to verify, not independent evidence.
- The Application Control restriction is a property of this host, not of the product.
- The demo specimen is intentionally synthetic.

### Questions the owner must answer

1. **Licence and business model:** open source, source-available, perpetual commercial licence, or subscription? This blocks distribution.
2. **Primary channel:** direct download, Microsoft Store, or both? This changes identity and data-path design.
3. **Target buyer:** consultant, internal platform team, due-diligence firm, or hobbyist? This changes the report and pricing.
4. **Acceptable depth vs. privacy:** is a local LLM acceptable, or must the tool remain purely deterministic?
5. **Data retention:** should uninstall delete the vault, preserve it visibly, or prompt?
6. **Signing budget:** is an OV/EV certificate purchase approved, or should Store signing be the only path?
7. **Support model:** community only, email, or paid support? Determines diagnostics requirements.
8. **Windows-only horizon:** is macOS/Linux planned within 12 months? Affects architecture and packaging investment.
9. **Scale target:** what repository size must a paid user be able to scan? Current limits may be too low.
10. **AI policy:** is the existing `docs/AI-POLICY.md` still binding, and is M10 wanted at all?

### Unknowns

- No usage data, customer interviews, conversion data, or competitor benchmarks exist.
- No performance measurements exist for large repositories or large vaults.
- No packaged runtime verification was possible on this host.
- No independent security review or penetration test exists.
- The MSIX feasibility report is not in the repository; its external conclusions could not be re-verified.
- CI has not been observed running for this revision.

---

## P. Evidence index

| Area | File | What it establishes |
|---|---|---|
| Command surface | `src-tauri/src/lib.rs:78-89` | Exactly ten registered commands |
| Navigation policy | `src-tauri/src/lib.rs:30-43, 72-75` | Origin allow-list, new windows denied |
| Capabilities | `src-tauri/capabilities/default.json` | Only `core:event:default` |
| Source tokens | `src-tauri/src/app_state.rs:13, 51-93` | Opaque UUID registry, eviction, cancellation generations |
| Folder selection | `src-tauri/src/commands/mod.rs:427-444` | Path stays in Rust |
| Scan command | `src-tauri/src/commands/mod.rs:476-517` | Blocking worker, gate, progress |
| DTO boundary | `src-tauri/src/commands/mod.rs:28-408` | Serializable projections only |
| Discovery | `src-tauri/src/discovery/mod.rs:354-559` | Bounds, symlink refusal, partial status |
| Exclusion contract | `src-tauri/src/discovery/mod.rs:120-179` | Validation and matching semantics |
| Detectors | `src-tauri/src/detectors/mod.rs:25-45, 145-199` | Bounded reads, per-file caps, redaction |
| Supported manifests | `src-tauri/src/detectors/facts.rs:51-78, 213-228` | npm, Cargo, Python, Go, Composer, Bundler; no Maven/Gradle parsing |
| Git signal | `src-tauri/src/detectors/mod.rs:643-743` | Bounded reflog tail, root containment |
| Claim generation | `src-tauri/src/domain/rules.rs:29-125` | Capabilities, findings, opportunities |
| Graph | `src-tauri/src/domain/rules.rs:127-325` | Fixed layered projection |
| Resurrection template | `src-tauri/src/domain/rules.rs:327-448` | Constant plan text; empty `finding_ids` |
| Scan orchestration | `src-tauri/src/services/archaeology.rs:88-240` | Limits, reconciliation, commit/cancel cleanup |
| Demo specimen | `src-tauri/src/services/archaeology.rs:283-293, 463-552` | Synthetic, labelled |
| Preferences | `src-tauri/src/services/preferences.rs` | Validation, safe fallback |
| Persistence | `src-tauri/src/persistence/sqlite.rs:92-168, 176-199, 585-699` | Migrations, transactions, privacy/link checks |
| Schema | `src-tauri/migrations/0001-0003` | 21 tables, additive evolution |
| Export | `src-tauri/src/export/markdown.rs` | Markdown-only report, redaction, filename safety |
| App state machine | `src/App.tsx:56-59, 113-192` | Request counters, scan flow, silent cancel |
| Report model | `src/features/artifact/reportModel.ts:3-17` | 14 sections, filtering, ranking |
| Report UI | `src/features/artifact/ArtifactReport.tsx` | Summary, filters, outline, export status |
| Graph UI | `src/features/graph/OpportunityGraph.tsx` | Fixed 1400 px layout, keyboard overlay |
| Plan UI | `src/features/resurrection/ResurrectionPlan.tsx` | Evidence trail, assumptions, navigation |
| Evidence UI | `src/components/EvidenceList.tsx` | Disclosure, redaction marker, missing fallback |
| Error boundary | `src/components/ErrorBoundary.tsx` | Local-only failure copy |
| Styling | `src/styles/tokens.css`, `src/styles/app.css:1843` | Dark tokens, 4 media queries, reduced motion |
| Renderer tests | `tests/frontend/*` | 132 tests, 10 files |
| E2E skeleton | `tests/e2e/relic-journey.e2e.ts`, `wdio.conf.ts` | One demo journey; tool prerequisites |
| CI | `.github/workflows/ci.yml` | Renderer, Rust, tag-gated NSIS packaging; icons generated |
| Packaging | `src-tauri/tauri.conf.json` | NSIS currentUser, CSP, identifier, version |
| Product claims | `README.md` | Local-only, limits, limitations, licence gap |
| Security model | `docs/SECURITY.md` | T1–T15 threats and residual risks |
| Architecture claims | `docs/ARCHITECTURE.md` | Command/table counts, error codes, flows |
| AI policy | `docs/AI-POLICY.md` | Binding constraints for any future AI |
| Release docs | `release/QUICKSTART.md`, `release/RELEASE-NOTES-0.2.0.md` | Host limitations, installer naming drift |
| Prior audit | `docs/ENGINEERING-AUDIT.md` | Earlier self-authored baseline and defect history |

---

## Closing statement

RE.LIC has a credible, disciplined core and a genuinely differentiated trust story. Its weaknesses are concentrated in product intelligence, executable verification, and commercial release engineering — not in basic code hygiene. Fixing those three areas, in that order of dependency, is the shortest defensible path from an impressive prototype to a product that can be sold without overstating what it does.
