# RE.LIC Local-First MVP Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Build the offline desktop workflow that turns one user-selected local project into a traceable artifact report, deterministic opportunity graph, and resurrection plan.

**Architecture:** A React renderer calls narrow Tauri commands. A Rust core performs bounded, non-executing discovery and deterministic detection, writes structured scan results to local SQLite, and projects evidence into artifacts, opportunities, and resurrections. Remote GitHub, Supabase, and AI integrations remain inactive adapters outside this MVP.

**Tech Stack:** Tauri 2, Rust, React, TypeScript, Vite, Vitest, Testing Library, SQLite through `rusqlite`, `walkdir`, `ignore`, `git2`, `regex`, `serde`, custom CSS, and custom SVG.

**Spec:** `docs/superpowers/specs/2026-09-22-relic-phase-0-design.md`

## Global Constraints

- Use Tauri 2, React, and TypeScript; support Windows first without platform-specific domain logic.
- Read only a user-selected local directory and the app-local SQLite database.
- Never execute repository code, package scripts, Git hooks, or network requests during a scan.
- Keep all scans, evidence, artifacts, and settings local; do not add GitHub, Supabase, Hugging Face, or any remote AI calls.
- Persist no raw secret value. Evidence, errors, and logs may contain only a secret category, redacted marker, and source location.
- Present every conclusion as `ObservedFact`, `InferredInsight`, `Hypothesis`, or `Recommendation`.
- Every capability, finding, and opportunity must link to one or more evidence IDs.
- Use custom CSS and a custom SVG graph; do not add a dashboard kit, graph editor, or UI framework.
- Do not create Git commits unless the user explicitly requests them.

---

## File Structure

```text
package.json                              # scripts and frontend dependencies
vite.config.ts                            # Vite and Vitest configuration
src/
  main.tsx                                # React bootstrap
  App.tsx                                 # application state and route switch
  app/model.ts                            # renderer-side DTOs shared by features
  app/tauri.ts                            # typed command client
  app/AppShell.tsx                        # cinematic frame and navigation
  components/ClaimBadge.tsx               # claim taxonomy presentation
  components/EvidenceList.tsx             # evidence traceability list
  components/ScanStage.tsx                # scanning progress state
  features/home/HomeScreen.tsx            # vault and demo/source entry points
  features/excavation/SourceConsent.tsx   # local-only consent and source selection
  features/excavation/ExcavationScreen.tsx# scan progress and error state
  features/artifact/ArtifactReport.tsx    # identity, anatomy, capability, dormancy report
  features/graph/OpportunityGraph.tsx     # layered SVG graph and inspected node
  features/resurrection/ResurrectionPlan.tsx # selected product-direction plan
  styles/tokens.css                       # color, type, spacing, motion tokens
  styles/app.css                          # component layouts and accessible states
src-tauri/
  Cargo.toml                              # Rust and Tauri dependencies
  migrations/0001_initial.sql             # local SQLite schema and indexes
  src/main.rs                             # Tauri application entry point
  src/app_state.rs                        # app service composition
  src/error.rs                            # safe command error DTOs
  src/domain/model.rs                     # evidence, claims, artifacts, graphs, resurrections
  src/domain/rules.rs                     # deterministic capability/opportunity rules
  src/discovery/mod.rs                    # limits, path containment, bounded walking
  src/detectors/mod.rs                    # manifest, source, docs, test, marker, secret, Git detection
  src/persistence/sqlite.rs               # migrations and repository methods
  src/services/archaeology.rs             # scan orchestration and persistence
  src/commands/mod.rs                     # scan, artifact, source commands
  tests/archaeology_flow.rs               # service integration tests
tests/
  fixtures/relic-mini-repo/               # safe, deterministic miniature source repository
  frontend/                               # renderer integration tests
  e2e/                                    # Tauri-driver desktop journey test
```

## Task 1: Establish the desktop foundation and test harness

**Files:**
- Create: `package.json`, `vite.config.ts`, `tsconfig.json`, `index.html`
- Create: `src/main.tsx`, `src/App.tsx`, `src/app/model.ts`, `src/app/tauri.ts`, `src/app/AppShell.tsx`
- Create: `src/styles/tokens.css`, `src/styles/app.css`, `src/test/setup.ts`
- Create: `src-tauri/Cargo.toml`, `src-tauri/tauri.conf.json`, `src-tauri/src/main.rs`
- Test: `tests/frontend/AppShell.test.tsx`

**Interfaces:**
- Produces `ClaimType`, `EvidenceDto`, `ArtifactDto`, `OpportunityDto`, and `ResurrectionDto` in `src/app/model.ts`.
- Produces `tauriApi` in `src/app/tauri.ts`; Tasks 6–8 consume it.

- [ ] **Step 1: Create the Vite/Tauri scaffold with explicit scripts**

Use a React TypeScript Vite renderer and a Tauri 2 Rust application. Configure these scripts:

```json
{
  "scripts": {
    "dev": "vite",
    "build": "tsc -b && vite build",
    "typecheck": "tsc --noEmit",
    "test": "vitest run",
    "test:watch": "vitest",
    "tauri": "tauri",
    "test:e2e": "wdio run tests/e2e/wdio.conf.ts"
  }
}
```

Configure Vitest with `environment: "jsdom"`, `setupFiles: ["./src/test/setup.ts"]`, and a `@` alias resolving to `src`.

- [ ] **Step 2: Write the failing renderer-shell test**

```tsx
import { render, screen } from "@testing-library/react";
import { AppShell } from "@/app/AppShell";

it("identifies the product and its local-only posture", () => {
  render(<AppShell><div>Specimen content</div></AppShell>);
  expect(screen.getByText("RE.LIC")).toBeInTheDocument();
  expect(screen.getByText(/local-first archaeology/i)).toBeInTheDocument();
});
```

- [ ] **Step 3: Run the test to verify the missing shell fails**

Run: `npm test -- tests/frontend/AppShell.test.tsx`  
Expected: FAIL because `AppShell` is not exported.

- [ ] **Step 4: Define the renderer DTOs and minimal shell**

Use these types in `src/app/model.ts`:

```ts
export type ClaimType = "ObservedFact" | "InferredInsight" | "Hypothesis" | "Recommendation";

export interface EvidenceDto {
  id: string;
  category: string;
  observation: string;
  relativePath: string;
  lineStart: number | null;
  lineEnd: number | null;
  confidence: number;
  redacted: boolean;
  ruleId: string;
}

export interface ArtifactDto {
  id: string;
  sourceName: string;
  scannedAt: string;
  status: "complete" | "partial";
  findings: FindingDto[];
  capabilities: CapabilityDto[];
  evidence: EvidenceDto[];
  opportunities: OpportunityDto[];
}
```

Define `FindingDto`, `CapabilityDto`, `OpportunityDto`, `GraphNodeDto`, `GraphEdgeDto`, and `ResurrectionDto` with `id`, `claimType`, `confidence`, and evidence-ID relationships where applicable. `AppShell` must render `RE.LIC`, `Local-first archaeology`, and a `main` landmark around `children`.

- [ ] **Step 5: Establish typed Tauri invocation**

```ts
import { invoke } from "@tauri-apps/api/core";
import type { ArtifactDto } from "./model";

export const tauriApi = {
  selectSourceDirectory: () => invoke<string | null>("select_source_directory"),
  scanSource: (rootPath: string) => invoke<ArtifactDto>("scan_source", { rootPath }),
  getArtifact: (artifactId: string) => invoke<ArtifactDto>("get_artifact", { artifactId }),
  listArtifacts: () => invoke<ArtifactDto[]>("list_artifacts"),
  loadDemo: () => invoke<ArtifactDto>("load_demo_artifact")
};
```

Set up `src-tauri/src/main.rs` to create a Tauri application with an empty command list; Task 5 registers the commands.

- [ ] **Step 6: Run the foundation checks**

Run: `npm run typecheck && npm test -- tests/frontend/AppShell.test.tsx`  
Expected: PASS.

Run from `src-tauri`: `cargo test`  
Expected: PASS with no tests yet.

## Task 2: Define traceable domain types and local persistence

**Files:**
- Create: `src-tauri/src/domain/model.rs`, `src-tauri/src/persistence/sqlite.rs`, `src-tauri/migrations/0001_initial.sql`
- Modify: `src-tauri/src/main.rs`
- Test: `src-tauri/src/persistence/sqlite.rs` unit test module

**Interfaces:**
- Produces `ClaimType`, `Evidence`, `Capability`, `Finding`, `Opportunity`, `Resurrection`, `Artifact`, `GraphNode`, and `GraphEdge`.
- Produces `SqliteStore::{open, save_artifact, get_artifact, list_artifacts, delete_source}`.

- [ ] **Step 1: Write the failing persistence round-trip test**

```rust
#[test]
fn saves_an_artifact_without_secret_values() {
    let store = SqliteStore::in_memory().unwrap();
    let artifact = Artifact::for_test_with_redacted_secret();
    store.save_artifact(&artifact).unwrap();

    let saved = store.get_artifact(&artifact.id).unwrap().unwrap();
    assert!(saved.evidence[0].redacted);
    assert_eq!(saved.evidence[0].observation, "Potential credential detected [REDACTED]");
    assert!(!saved.evidence[0].observation.contains("unit_test_value"));
}
```

- [ ] **Step 2: Run the test to verify it fails**

Run from `src-tauri`: `cargo test saves_an_artifact_without_secret_values`  
Expected: FAIL because `SqliteStore` and `Artifact` do not exist.

- [ ] **Step 3: Define the immutable domain model**

Use these Rust types:

```rust
pub enum ClaimType { ObservedFact, InferredInsight, Hypothesis, Recommendation }

pub struct Evidence {
    pub id: Uuid,
    pub category: String,
    pub observation: String,
    pub relative_path: String,
    pub line_start: Option<u32>,
    pub line_end: Option<u32>,
    pub file_fingerprint: String,
    pub confidence: f32,
    pub redacted: bool,
    pub rule_id: String,
}

pub struct EvidenceLink { pub evidence_id: Uuid }

pub struct Capability {
    pub id: Uuid,
    pub name: String,
    pub description: String,
    pub claim_type: ClaimType,
    pub confidence: f32,
    pub evidence_ids: Vec<Uuid>,
}
```

Require non-empty `evidence_ids` on every `Capability`, `Finding`, and `Opportunity`. Define `Artifact` as one immutable scan projection containing its evidence and related projections.

- [ ] **Step 4: Create the SQLite migration**

Create tables `source`, `scan`, `evidence`, `finding`, `finding_evidence`, `capability`, `capability_evidence`, `opportunity`, `opportunity_capability`, `opportunity_evidence`, `resurrection`, and `preference`. Include these indexes:

```sql
CREATE INDEX idx_scan_source_completed ON scan(source_id, completed_at DESC);
CREATE INDEX idx_evidence_scan_category ON evidence(scan_id, category);
CREATE INDEX idx_finding_scan_claim_type ON finding(scan_id, claim_type);
CREATE INDEX idx_capability_scan ON capability(scan_id);
CREATE INDEX idx_opportunity_scan_status ON opportunity(scan_id, status);
```

Store only a redacted observation in `evidence.observation`; no column stores a secret value or file body.

- [ ] **Step 5: Implement `SqliteStore` with transactional writes**

`save_artifact` must begin one transaction, insert its source and scan, insert evidence first, then insert projections and link rows. `get_artifact` reconstructs linked evidence IDs. `delete_source` deletes the source and all scans/projections through foreign-key cascades.

- [ ] **Step 6: Run storage tests**

Run from `src-tauri`: `cargo test persistence`  
Expected: PASS.

## Task 3: Build bounded local discovery and deterministic detectors

**Files:**
- Create: `src-tauri/src/discovery/mod.rs`, `src-tauri/src/detectors/mod.rs`
- Modify: `src-tauri/src/main.rs`
- Create: `tests/fixtures/relic-mini-repo/package.json`, `tests/fixtures/relic-mini-repo/README.md`, `tests/fixtures/relic-mini-repo/src/client.ts`, `tests/fixtures/relic-mini-repo/src/client.test.ts`, `tests/fixtures/relic-mini-repo/.env.example`
- Test: inline Rust tests in `discovery/mod.rs` and `detectors/mod.rs`

**Interfaces:**
- Produces `ScanLimits`, `DiscoveredFile`, `DiscoveryResult`, `Detector`, and `detect_all`.
- Consumes `Evidence` from Task 2.

- [ ] **Step 1: Write failing containment and redaction tests**

```rust
#[test]
fn discovery_skips_dependency_output_and_does_not_follow_symlinks() {
    let result = discover(fixture_root(), ScanLimits::for_test()).unwrap();
    assert!(result.files.iter().all(|file| !file.relative_path.starts_with("node_modules/")));
    assert!(result.files.iter().all(|file| !file.is_symlink));
}

#[test]
fn secret_detector_emits_a_redacted_observation_only() {
    let evidence = detect_all(&fixture_file(".env.example"));
    assert_eq!(evidence[0].observation, "Potential credential detected [REDACTED]");
    assert!(!format!("{:?}", evidence).contains("unit_test_value"));
}
```

- [ ] **Step 2: Run the discovery tests to verify they fail**

Run from `src-tauri`: `cargo test discovery_skips_dependency_output_and_does_not_follow_symlinks && cargo test secret_detector_emits_a_redacted_observation_only`  
Expected: FAIL because discovery and detectors are absent.

- [ ] **Step 3: Implement bounded discovery**

```rust
pub struct ScanLimits {
    pub max_files: usize,
    pub max_file_bytes: u64,
    pub max_total_bytes: u64,
    pub max_depth: usize,
}

pub fn discover(root: &Path, limits: ScanLimits) -> Result<DiscoveryResult, ScanError>;
```

Canonicalize `root`, require it to be a directory, use `WalkDir` with `follow_links(false)`, skip `.git`, `node_modules`, `target`, `dist`, `build`, `.next`, binary files, and files that exceed limits. Stop safely with a partial-scan status when any aggregate limit is reached. Never spawn a process.

- [ ] **Step 4: Implement detectors that produce evidence, not claims**

Implement detectors for:

- file extension/language;
- `package.json`, `Cargo.toml`, `pyproject.toml`, and `requirements.txt` manifests;
- README and documentation files;
- test-file conventions;
- source entry-point conventions;
- `TODO`, `FIXME`, and `HACK` markers;
- `.env`-style credential patterns, returning only `Potential credential detected [REDACTED]`;
- local Git activity via `git2` when `.git` is present.

Every emitted record includes a relative path, optional line range, detector ID, and confidence. Detectors may read bounded text files but must not persist full file content.

- [ ] **Step 5: Run detector coverage**

Run from `src-tauri`: `cargo test discovery detectors`  
Expected: PASS.

## Task 4: Derive capabilities, opportunities, graph, and resurrection plans

**Files:**
- Create: `src-tauri/src/domain/rules.rs`
- Modify: `src-tauri/src/domain/model.rs`
- Test: inline Rust tests in `domain/rules.rs`

**Interfaces:**
- Produces `derive_capabilities`, `derive_findings`, `derive_opportunities`, and `build_resurrection`.
- Produces `OpportunityGraph { nodes: Vec<GraphNode>, edges: Vec<GraphEdge> }` consumed by Tasks 5 and 7.

- [ ] **Step 1: Write the failing traceability test**

```rust
#[test]
fn opportunity_requires_capability_and_evidence_links() {
    let evidence = fixture_evidence_for_tested_http_client();
    let capabilities = derive_capabilities(&evidence);
    let opportunities = derive_opportunities(&capabilities, &evidence);

    assert_eq!(opportunities.len(), 1);
    assert_eq!(opportunities[0].claim_type, ClaimType::Hypothesis);
    assert!(!opportunities[0].capability_ids.is_empty());
    assert!(!opportunities[0].evidence_ids.is_empty());
}
```

- [ ] **Step 2: Run the rule test to verify it fails**

Run from `src-tauri`: `cargo test opportunity_requires_capability_and_evidence_links`  
Expected: FAIL because the rules are absent.

- [ ] **Step 3: Implement conservative, versioned rules**

Use a `RuleId` string on every output. Implement these rules:

- manifest plus source files → stack `ObservedFact`;
- reusable client/module plus associated test evidence → reusable capability `InferredInsight`;
- Git inactivity or high marker density → dormancy finding `InferredInsight`;
- reusable tested capability → product-direction `Hypothesis`;
- selected opportunity → scoped validation action `Recommendation`.

A rule must return no output if its required evidence is absent. It must not claim market demand, security, licensing safety, or revenue as facts.

- [ ] **Step 4: Build the deterministic graph and resurrection projection**

Each graph uses ordered node layers: `Repository`, `Capability`, `Problem`, `Audience`, `Product`, `Monetization`, and `Resurrection`. Each edge carries `evidence_ids`. `build_resurrection` creates existing assets, missing pieces, MVP scope, technical roadmap, launch experiment, assumptions, and uncertainty directly from its selected opportunity and linked capabilities.

- [ ] **Step 5: Run rule tests**

Run from `src-tauri`: `cargo test domain::rules`  
Expected: PASS.

## Task 5: Orchestrate scans behind narrow Tauri commands

**Files:**
- Create: `src-tauri/src/app_state.rs`, `src-tauri/src/error.rs`, `src-tauri/src/services/archaeology.rs`, `src-tauri/src/commands/mod.rs`
- Modify: `src-tauri/src/main.rs`
- Test: `src-tauri/tests/archaeology_flow.rs`

**Interfaces:**
- Produces commands `select_source_directory()`, `scan_source(root_path: String)`, `get_artifact(artifact_id: String)`, `list_artifacts()`, and `load_demo_artifact()`.
- Consumes Tasks 2–4. Matches `tauriApi` from Task 1 exactly.

- [ ] **Step 1: Write the failing service integration test**

```rust
#[test]
fn scan_creates_a_traceable_local_artifact() {
    let service = test_service();
    let artifact = service.scan_source(fixture_root()).unwrap();

    assert_eq!(artifact.status, ScanStatus::Complete);
    assert!(!artifact.evidence.is_empty());
    assert!(artifact.opportunities.iter().all(|item| !item.evidence_ids.is_empty()));
    assert_eq!(service.list_artifacts().unwrap().len(), 1);
}
```

- [ ] **Step 2: Run the integration test to verify it fails**

Run from `src-tauri`: `cargo test --test archaeology_flow scan_creates_a_traceable_local_artifact`  
Expected: FAIL because `ArchaeologyService` is absent.

- [ ] **Step 3: Implement orchestration and safe errors**

```rust
pub struct ArchaeologyService { pub store: SqliteStore, pub limits: ScanLimits }

impl ArchaeologyService {
    pub fn scan_source(&self, root: PathBuf) -> Result<Artifact, AppError>;
    pub fn get_artifact(&self, id: Uuid) -> Result<Option<Artifact>, AppError>;
    pub fn list_artifacts(&self) -> Result<Vec<Artifact>, AppError>;
}
```

Map internal errors to only `InvalidSource`, `InaccessibleSource`, `LimitReached`, `UnsupportedSource`, and `StorageFailure` with user-safe messages. Do not return canonical paths, file content, or error chains to the renderer. Convert Rust domain values to the DTO field names from Task 1.

- [ ] **Step 4: Register commands and demo data**

Register only the five command handlers listed above. `select_source_directory` opens a native directory picker and returns only the user-selected path or `null`; it does not inspect the filesystem. `load_demo_artifact` must load a built-in structured artifact with `demo: true` and every screen must display `DEMO SPECIMEN`; it must not route through an AI provider or imply a real scan.

- [ ] **Step 5: Run backend verification**

Run from `src-tauri`: `cargo test --all-targets`  
Expected: PASS.

## Task 6: Implement source consent, vault, and excavation states

**Files:**
- Create: `src/features/home/HomeScreen.tsx`, `src/features/excavation/SourceConsent.tsx`, `src/features/excavation/ExcavationScreen.tsx`, `src/components/ScanStage.tsx`
- Modify: `src/App.tsx`, `src/styles/app.css`
- Test: `tests/frontend/SourceConsent.test.tsx`, `tests/frontend/ExcavationScreen.test.tsx`

**Interfaces:**
- Consumes `tauriApi.scanSource`, `tauriApi.listArtifacts`, and `tauriApi.loadDemo` from Task 1.
- Produces `onArtifactReady(artifact: ArtifactDto)` for Task 7.

- [ ] **Step 1: Write failing privacy-copy and error-state tests**

```tsx
it("states that source code remains local before excavation", () => {
  render(<SourceConsent onConfirm={vi.fn()} />);
  expect(screen.getByText(/source code remains on this device/i)).toBeVisible();
  expect(screen.getByRole("button", { name: /select folder/i })).toBeEnabled();
});

it("renders a safe scanner failure", () => {
  render(<ExcavationScreen state={{ kind: "error", code: "LimitReached" }} onRetry={vi.fn()} />);
  expect(screen.getByText(/scan limit reached/i)).toBeVisible();
  expect(screen.queryByText(/C:\\|\/Users\//)).not.toBeInTheDocument();
});
```

- [ ] **Step 2: Run the tests to verify they fail**

Run: `npm test -- tests/frontend/SourceConsent.test.tsx tests/frontend/ExcavationScreen.test.tsx`  
Expected: FAIL because the screens are absent.

- [ ] **Step 3: Implement the source-to-scan flow**

`HomeScreen` loads local artifacts and offers `Excavate a folder` and `Open demo specimen`. `SourceConsent` collects a selected local path through the Tauri dialog integration, displays the local-only notice and scan limits, then calls `onConfirm(path)`. `ExcavationScreen` uses named stages `Preparing specimen`, `Mapping structure`, `Recovering evidence`, `Reconstructing capabilities`, and `Projecting opportunities`; errors use only command error codes and friendly copy.

- [ ] **Step 4: Wire application state without a state library**

Use a discriminated union in `App.tsx`:

```ts
export type AppView =
  | { kind: "home" }
  | { kind: "consent" }
  | { kind: "excavating"; rootPath: string }
  | { kind: "artifact"; artifact: ArtifactDto }
  | { kind: "resurrection"; artifact: ArtifactDto; opportunityId: string };
```

Call `tauriApi.scanSource` only after consent. On success, transition to `artifact`; on failure, retain the user-safe error state.

- [ ] **Step 5: Run frontend checks**

Run: `npm run typecheck && npm test -- tests/frontend/SourceConsent.test.tsx tests/frontend/ExcavationScreen.test.tsx`  
Expected: PASS.

## Task 7: Render the evidence-backed artifact report and graph

**Files:**
- Create: `src/components/ClaimBadge.tsx`, `src/components/EvidenceList.tsx`, `src/features/artifact/ArtifactReport.tsx`, `src/features/graph/OpportunityGraph.tsx`
- Modify: `src/styles/app.css`
- Test: `tests/frontend/ArtifactReport.test.tsx`, `tests/frontend/OpportunityGraph.test.tsx`

**Interfaces:**
- Consumes `ArtifactDto` from Task 1.
- Produces `onSelectOpportunity(opportunityId: string)` consumed by Task 8.

- [ ] **Step 1: Write failing traceability and graph tests**

```tsx
it("shows a claim type and its evidence trail", () => {
  render(<ArtifactReport artifact={artifactFixture} onSelectOpportunity={vi.fn()} />);
  expect(screen.getByText("Hypothesis")).toBeVisible();
  expect(screen.getByRole("button", { name: /show evidence/i })).toBeEnabled();
});

it("selects a graph node without using a generic graph canvas", () => {
  render(<OpportunityGraph graph={artifactFixture.graph} onSelectOpportunity={vi.fn()} />);
  expect(screen.getByRole("img", { name: /opportunity graph/i })).toBeVisible();
  expect(screen.getByText(/evidence id/i)).toBeVisible();
});
```

- [ ] **Step 2: Run the report tests to verify they fail**

Run: `npm test -- tests/frontend/ArtifactReport.test.tsx tests/frontend/OpportunityGraph.test.tsx`  
Expected: FAIL because report and graph components are absent.

- [ ] **Step 3: Implement report sections and evidence disclosure**

`ArtifactReport` renders Identity, Anatomy, Recovered Capabilities, Dormancy, Signals, and Opportunities. Every displayed finding, capability, and opportunity shows `ClaimBadge` and a `Show evidence` control that reveals only the DTO’s path, line range, observation, confidence, redacted status, and rule ID. Never render source excerpts or a secret value.

- [ ] **Step 4: Implement the layered SVG graph**

Lay nodes out by their `layer` in seven fixed columns, draw SVG edge paths, and expose each node as a keyboard-focusable `<button>` with an accessible label. On selection, show its claim type, confidence, linked evidence IDs, and a `Open resurrection` control only for product-direction opportunities. Include `role="img"` and `aria-label="Opportunity graph"` on the SVG wrapper.

- [ ] **Step 5: Run report verification**

Run: `npm test -- tests/frontend/ArtifactReport.test.tsx tests/frontend/OpportunityGraph.test.tsx`  
Expected: PASS.

## Task 8: Build the resurrection view and offline demo journey

**Files:**
- Create: `src/features/resurrection/ResurrectionPlan.tsx`
- Modify: `src/App.tsx`, `src/features/home/HomeScreen.tsx`, `src/styles/app.css`
- Create: `tests/frontend/ResurrectionPlan.test.tsx`, `tests/e2e/wdio.conf.ts`, `tests/e2e/relic-journey.e2e.ts`

**Interfaces:**
- Consumes `ArtifactDto` and `opportunityId` from Tasks 6–7.
- Produces the completed user journey described in the spec.

- [ ] **Step 1: Write a failing resurrection test**

```tsx
it("separates existing assets, missing work, and uncertainty", () => {
  render(<ResurrectionPlan resurrection={resurrectionFixture} onBack={vi.fn()} />);
  expect(screen.getByRole("heading", { name: /existing assets/i })).toBeVisible();
  expect(screen.getByRole("heading", { name: /missing pieces/i })).toBeVisible();
  expect(screen.getByRole("heading", { name: /assumptions and uncertainty/i })).toBeVisible();
});
```

- [ ] **Step 2: Run the test to verify it fails**

Run: `npm test -- tests/frontend/ResurrectionPlan.test.tsx`  
Expected: FAIL because the component is absent.

- [ ] **Step 3: Implement the resurrection projection**

Render exactly these sections: Product Concept, Target Customer, Problem Statement, Value Proposition, Existing Assets, Missing Pieces, MVP Scope, Technical Roadmap, Validation Experiment, Assumptions and Uncertainty. Use the claim badge for all hypothesis/recommendation content. Provide a route back to the artifact report.

- [ ] **Step 4: Add the labeled demo path**

The home screen demo action calls `tauriApi.loadDemo`. Demo artifact, report, graph, and resurrection screens display `DEMO SPECIMEN` and never use language that indicates the user’s code was scanned.

- [ ] **Step 5: Add a desktop end-to-end test**

Configure `tauri-driver` and WebdriverIO to launch the built app. Test this journey:

```ts
it("opens the demo specimen through resurrection", async () => {
  await browser.$("button=Open demo specimen").click();
  await expect(browser.$("text=DEMO SPECIMEN")).toBeDisplayed();
  await browser.$("button=Open resurrection").click();
  await expect(browser.$("h1=Resurrection")).toBeDisplayed();
});
```

- [ ] **Step 6: Run frontend and desktop tests**

Run: `npm test -- tests/frontend/ResurrectionPlan.test.tsx`  
Expected: PASS.

Run: `npm run test:e2e`  
Expected: PASS on a Windows desktop environment with the Tauri WebDriver prerequisites available.

## Task 9: Execute the MVP quality gate and package a test build

**Files:**
- Modify: `README.md` (only if the project needs a run/test guide)
- Modify: test files from Tasks 2–8 only when a quality-gate failure identifies a defect

**Interfaces:**
- Consumes the full MVP.
- Produces a verified local build and an explicit limitation statement.

- [ ] **Step 1: Run the complete Rust suite**

Run from `src-tauri`: `cargo fmt --check && cargo test --all-targets`  
Expected: PASS.

- [ ] **Step 2: Run the complete frontend suite**

Run: `npm run typecheck && npm test`  
Expected: PASS.

- [ ] **Step 3: Run privacy regression assertions**

Run: `cargo test secret_detector_emits_a_redacted_observation_only saves_an_artifact_without_secret_values` from `src-tauri`.  
Expected: PASS; no test output contains fixture credential text.

- [ ] **Step 4: Run the desktop workflow**

Run: `npm run test:e2e`  
Expected: PASS, or document the missing local WebDriver prerequisite without claiming the end-to-end workflow passed.

- [ ] **Step 5: Build the application**

Run: `npm run build && npm run tauri build`  
Expected: a Windows desktop build completes with no network service required at runtime.

- [ ] **Step 6: Manually verify the golden path and error paths**

Use the desktop app to verify:

1. source consent says code remains local;
2. demo specimen remains labeled through resurrection;
3. a real fixture scan reaches report, graph, and resurrection;
4. empty or inaccessible source shows a safe error with no local path leakage;
5. evidence marked redacted never displays its matched value;
6. no provider configuration is required for every preceding step.

Record only observed results and known limitations in the final implementation summary.

## Spec coverage review

- Local Tauri/React foundation: Task 1.
- Structured evidence, traceability, and SQLite persistence: Task 2.
- Bounded deterministic analysis, Git metadata, security patterns, and no execution: Task 3.
- Capabilities, opportunity graph, claim taxonomy, and resurrection derivation: Task 4.
- Typed desktop boundary, local artifact lifecycle, safe errors, and demo data: Task 5.
- Local-only consent and live scan state: Task 6.
- Artifact report and visually distinctive graph: Task 7.
- Resurrection workflow and end-to-end demo: Task 8.
- Unit, integration, UI, E2E, privacy, build, and manual verification: Task 9.
- GitHub, Supabase, and AI adapters are explicitly deferred by the approved MVP scope.
