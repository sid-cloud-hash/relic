# RE.LIC Phase 0: Product and Technical Specification

**Status:** Draft for review  
**Scope:** Architecture and implementation plan only; no application code

## 1. Product definition

RE.LIC is a local-first desktop product-archaeology system. It inspects a developer-selected project directory and turns verifiable repository evidence into a traceable artifact report, an opportunity graph, and a resurrection plan.

The product is not a generic repository dashboard, chatbot, or startup-idea generator. Its value comes from making dormant work legible: what is demonstrably present, what can plausibly be reused, and what would be required to turn it into a focused product.

### MVP outcome

Within minutes, a user can select a local project, run a safe scan, inspect concrete recovered capabilities, follow each conclusion back to its evidence, explore a small opportunity graph, and open a bounded resurrection plan. It works with no account, cloud service, paid API, or network connection.

### Claim taxonomy

Every user-visible conclusion carries exactly one label:

| Label | Meaning | Source |
| --- | --- | --- |
| Observed fact | Directly detected from a file, manifest, or Git metadata. | Evidence object(s) |
| Inferred insight | A deterministic conclusion from observed facts. | Rule ID and evidence |
| Hypothesis | A possible user or market connection requiring validation. | Explicit heuristic and supporting evidence |
| Recommendation | A proposed next action. | Rule or optional AI interpretation |

A result never upgrades from hypothesis to fact merely because it is phrased confidently.

## 2. MVP scope

### Included

- Windows-first Tauri 2 desktop application using React and TypeScript.
- User-selected local folder analysis only.
- Built-in, explicitly labeled demo excavation for immediate onboarding.
- Safe deterministic discovery of project structure, languages, manifests, frameworks, dependencies, entry points, source tests, documentation, TODO/FIXME markers, and Git activity when `.git` is available.
- Local secret-pattern detection that stores only the category, location, and a redacted marker; it never stores or displays a matched value.
- Artifact report with identity, anatomy, capabilities, dormancy, signals, opportunities, and resurrection sections.
- A deterministic layered opportunity graph: repository → capability → problem hypothesis → audience hypothesis → product concept → monetization hypothesis → resurrection plan.
- Local SQLite persistence of structured metadata and evidence references.
- Explicit operational/error states for inaccessible directories, empty folders, limits reached, unsupported content, and unavailable optional integrations.

### Excluded from the MVP

- GitHub OAuth, remote repository scanning, and private-repository support.
- Supabase authentication or synchronization.
- AI inference, Hugging Face calls, embeddings, or source uploads.
- Payment, team workspaces, collaboration, or feature gating.
- Automated remediation, code execution, package installation, or test execution against the scanned project.
- A claim that a repository is secure, market-ready, or commercially viable.

## 3. Product experience

### Core journey

1. **Boot:** a short local-only statement establishes the product’s purpose and privacy posture.
2. **Home / Vault:** recent local artifacts, demo entry point, and a clear “Excavate folder” action.
3. **Source consent:** user selects a directory and sees exactly what will be read, what will remain local, and the scan limits.
4. **Excavation:** meaningful stages report discovery, manifest reading, code-shape detection, history review, security-pattern checks, evidence assembly, and opportunity synthesis.
5. **Artifact report:** evidence-backed facts and inferences are presented as an archival specimen, not a scorecard.
6. **Opportunity graph:** a layered, inspectable graph shows the path from source evidence to a possible product direction. Selecting a node exposes claim type, confidence, rule, and links to evidence.
7. **Resurrection:** one selected direction becomes a practical plan: existing assets, missing pieces, MVP, validation experiment, assumptions, and next technical steps.

### Visual direction

The interface uses a dark, cinematic archival-laboratory visual language: restrained accent light, thin technical rules, generous negative space, display type paired with monospace metadata, and motion only for scan state or relationship discovery. The graph is a custom SVG layered visualization rather than a generic node-editor surface. Demo content must be visually distinct and permanently labeled `DEMO SPECIMEN`.

## 4. Technical architecture

```text
React renderer
  └─ typed Tauri commands
       └─ Rust application service
            ├─ repository discovery
            ├─ deterministic detectors
            ├─ evidence and claim assembly
            ├─ opportunity heuristics
            └─ local SQLite repository

Future, opt-in adapters (outside the deterministic core)
  ├─ GitHub source adapter
  ├─ AI provider adapter
  └─ Supabase sync adapter
```

### Boundary rules

- The React renderer does not access the filesystem, SQLite database, shell, Git, or network directly.
- Tauri commands expose small, typed operations rather than a general filesystem or SQL interface.
- The Rust engine does not execute a scanned project, invoke package scripts, or mutate the selected directory.
- Deterministic detectors emit facts and evidence only. Opportunity logic can emit inferences, hypotheses, and recommendations, never observed facts.
- Future providers receive a sanitized evidence packet, not raw repository content, unless the user separately grants source-excerpt consent.

### Major modules

| Module | Responsibility |
| --- | --- |
| `discovery` | Safely enumerate permitted files and repository metadata within limits. |
| `detectors` | Identify languages, manifests, frameworks, tests, docs, entry points, markers, and secret patterns. |
| `evidence` | Produce immutable, traceable observations with source references and redaction state. |
| `assessment` | Derive capability, dormancy, documentation, and quality signals through versioned rules. |
| `opportunity` | Transform qualifying evidence into constrained hypotheses and recommendations. |
| `artifact` | Assemble the report, graph, and resurrection-plan projections. |
| `persistence` | Store local structured records, scan configuration, and versioned rule output. |
| `providers` | Define opt-in AI, GitHub, and sync interfaces; MVP contains no active remote provider. |

## 5. Data model

### Local SQLite model (MVP)

`source`
: Selected folder metadata: ID, display name, canonical local path, source fingerprint, created/last-scanned timestamps. Paths are stored locally only.

`scan`
: Immutable run record: ID, source ID, scanner/rule version, limits, status, started/completed timestamps, and non-sensitive error summary.

`evidence`
: ID, scan ID, category, observation, relative path, line range, file fingerprint, confidence, redaction flag, and detector/rule ID. It contains no raw secret values.

`finding`
: ID, scan ID, claim type, title, narrative, confidence, status, and originating rule ID.

`finding_evidence`
: Many-to-many traceability between findings and evidence.

`capability`
: ID, scan ID, name, description, confidence, and claim type.

`capability_evidence`
: Many-to-many traceability between capabilities and evidence.

`opportunity`
: ID, scan ID, title, problem hypothesis, audience hypothesis, product concept, monetization hypothesis, confidence, and status.

`opportunity_capability` and `opportunity_evidence`
: Graph links that explain why an opportunity exists.

`resurrection`
: ID, opportunity ID, selected direction, existing assets, missing pieces, MVP scope, roadmap, validation experiment, assumptions, and uncertainty.

`preference`
: Local-only application preferences including appearance, scan limits, and future consent settings.

Indexes: `scan(source_id, completed_at DESC)`, `evidence(scan_id, category)`, `finding(scan_id, claim_type)`, `capability(scan_id)`, and `opportunity(scan_id, status)`.

### Future Supabase model

Supabase is a sync and identity layer, not the primary source-code store. Add `profile`, `workspace`, `workspace_member`, `source_metadata`, `scan_metadata`, `artifact`, `evidence_metadata`, `finding`, `capability`, `opportunity`, `resurrection`, `preference`, and normalized link tables mirroring the local relationships. Private source contents and secret values are never synchronized by default.

Every user-owned table has an owner or workspace key. RLS policies permit a user only when `auth.uid()` owns the record or has an active workspace membership; nested artifact records use an `exists` check against the owned parent. Service-role access is reserved for controlled server-side jobs and is never embedded in the desktop application.

## 6. Deterministic analysis and evidence flow

```text
Selected folder
  → preflight and scope confirmation
  → bounded discovery
  → file/manifests/Git detectors
  → redacted evidence objects
  → rule-based findings and capabilities
  → opportunity heuristics
  → artifact, graph, and resurrection projections
  → local persistence and rendering
```

Discovery applies a configurable maximum file count, per-file byte limit, total-byte limit, nesting depth, and elapsed-time limit. It skips `.git`, dependency caches, build output, binaries, symlink escapes, and ignored/generated directories by default. Git metadata is read only when present and never fetched from a remote.

The opportunity engine uses a versioned local rule catalog. For example, a detected reusable API client plus test coverage may create a `Hypothesis` about extracting a developer-facing integration package. The rule must cite the capabilities and evidence that triggered it, and the user can dismiss it. It must not assert demand, pricing, or security posture as facts.

## 7. Security and privacy model

- **Consent:** directory selection is explicit; future source-excerpt AI consent is separate, off by default, granular, and revocable.
- **Least privilege:** the application accesses only the selected folder and its local app-data directory. Future GitHub integration begins with public-repository read access only.
- **No execution:** scanning never evaluates code, imports modules, runs Git hooks, invokes package managers, or opens untrusted files in a webview.
- **Path safety:** canonicalize the selected root; reject traversal and symlinks resolving outside it; use relative paths for evidence.
- **Secret hygiene:** detect locally; persist category/location/redacted status only; redact logs and errors; never include secret-bearing evidence in AI packets.
- **Data minimization:** SQLite stores structured results and references, not complete private repositories. Deleting a source offers deletion of every linked local scan and report.
- **Trustworthy messaging:** “no issues detected” means only that the enabled deterministic rules found none; it is never a security certification.
- **Webview safety:** strict CSP, no remote scripts by default, no unsafe HTML rendering from repository content, and all report text is escaped.

## 8. AI provider architecture

The MVP runs with `NoProvider`: deterministic archaeology remains available and the UI states that AI interpretation is unavailable.

The future interface is:

```text
AIProvider
  analyze(EvidencePacket, Consent) -> ProviderAnalysis
```

`EvidencePacket` contains structured, redacted facts and evidence IDs. A source excerpt is absent unless the user granted a matching consent scope. Provider output is schema-validated, size-bounded, labeled as AI-generated, and downgraded to hypothesis/recommendation when it cannot be independently observed. Failed, malformed, or unavailable providers do not block local analysis.

- `MockProvider`: only supplies static, deterministic demo responses marked `DEMO / NOT AI`.
- `HuggingFaceProvider`: optional future adapter with explicit network and data consent, rate-limit handling, and no architectural dependency on paid inference.
- `LocalProvider`: future placeholder for an on-device model.

## 9. Proposed repository structure

```text
src/
  app/                    # routing, shell, theme, Tauri client
  features/
    onboarding/
    excavation/
    artifact/
    opportunity-graph/
    resurrection/
    graveyard/
    settings/
  components/              # reusable visual primitives
  lib/                     # types, formatters, view-model helpers
  styles/                  # tokens, global styles, motion
src-tauri/
  src/
    commands/              # narrow IPC surface
    application/           # orchestration services
    domain/                # evidence, claims, artifacts, opportunities
    infrastructure/
      discovery/
      detectors/
      persistence/
      providers/
    security/
  migrations/              # local SQLite migrations
  tests/                   # Rust integration fixtures and tests
tests/
  fixtures/                # safe miniature repositories
  e2e/                     # desktop workflow coverage
docs/
  superpowers/specs/
```

Avoid a UI framework, generic dashboard kit, graph editor, or state-management library until a concrete need proves one necessary. Use custom CSS tokens and an SVG graph to preserve the product’s visual identity and minimize dependencies.

## 10. Testing strategy

### Unit and fixture tests

- Language, framework, manifest, dependency, documentation, test, and entry-point detection.
- Git metadata parsing across present, absent, shallow, and malformed repositories.
- Secret-pattern detection with assertions that values never enter evidence, logs, persistence, or UI projections.
- Evidence references, claim-type assignment, redaction, and traceability links.
- Opportunity-rule transformations, including evidence requirements and correct hypothesis/recommendation labels.
- SQLite migrations, deletion cascade, and rule-version compatibility.
- Provider contracts, no-provider operation, malformed AI response rejection, and consent enforcement.

### Integration and UI tests

- Tauri command authorization, path containment, scan cancellation, and limit enforcement.
- Source selection → scan → artifact → evidence drill-in → opportunity graph → resurrection workflow.
- Empty folder, inaccessible path, invalid Git metadata, oversized project, unsupported file, and scanner timeout states.
- Demo labeling, no-AI messaging, and no-source-upload privacy settings.

### Acceptance test

A deterministic fixture repository must demonstrate the full journey without internet access and yield the same artifact, graph, and resurrection result on every run.

## 11. Development roadmap

0. **Phase 0 — Specification:** approve this document and derive a detailed implementation plan.
1. **Foundation:** create the Tauri/React shell, design tokens, command contract, SQLite migration runner, and fixture harness.
2. **Archaeology engine:** build bounded discovery, core detectors, evidence model, and scanner tests.
3. **Artifact system:** persist results and render identity, anatomy, capabilities, dormancy, and signals.
4. **Opportunity engine:** implement versioned local rules, graph projections, and resurrection-plan templates.
5. **MVP experience:** implement source consent, scanning states, custom graph, demo specimen, and accessible error states.
6. **Quality gate:** run unit, integration, UI, and end-to-end tests; perform privacy/security and UX review.
7. **GitHub adapter:** add public repositories first, using least-privilege authorization and the same evidence boundary.
8. **Supabase sync:** add opt-in auth, metadata sync, RLS, and authorization tests.
9. **AI adapters:** add consented AI interpretation, provider fallbacks, and schema validation.
10. **Hardening and release:** performance tuning, packaging, signed update strategy, documentation, and telemetry only with consent.

## 12. Smallest impressive MVP

The smallest credible slice is one offline workflow:

1. Start RE.LIC and choose a local project folder or the labeled demo specimen.
2. Run a bounded deterministic scan.
3. Receive a polished artifact report with technology, structure, Git dormancy, documentation/tests, recovered capabilities, and masked security observations.
4. Select a capability-backed product hypothesis in a layered opportunity graph.
5. Open a resurrection plan that distinguishes existing assets, missing work, assumptions, and a validation experiment.
6. Inspect any conclusion’s evidence trail.

This is impressive because it converts real local code into a trustworthy, navigable narrative without pretending AI, requiring credentials, or transmitting source code. It is intentionally not a broad “analyze everything” platform.

## 13. Major risks and decisions

| Risk | Decision / mitigation |
| --- | --- |
| Large or hostile directories | Strict limits, cancellation, ignored paths, no execution, and explicit partial-scan status. |
| Low-quality opportunity suggestions | Rule catalog requires evidence links, conservative language, dismissible output, and no market claims as facts. |
| Secret exposure | Local pattern matching, redacted storage, sanitized logs, no source sync by default, and tests against leakage. |
| Loss of visual distinctiveness | Custom tokens, archival interaction patterns, and custom SVG graph instead of dashboard templates. |
| Cloud scope obscures core value | Local-only MVP; GitHub, Supabase, and AI are isolated later adapters. |
| Cross-platform filesystem differences | Canonical path handling, fixture coverage, Windows-first testing, and platform-neutral domain code. |
| SQLite schema drift | Versioned migrations, immutable scan records, and scanner/rule version stored on each scan. |

## 14. Phase 0 exit criteria

Phase 0 is complete when this specification is approved, the MVP boundary is accepted, and a detailed implementation plan can be derived without unresolved product, privacy, data-model, or ownership decisions. No application code is part of this phase.
