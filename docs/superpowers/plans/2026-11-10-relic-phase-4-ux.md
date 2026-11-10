# RE.LIC Phase 4 UX Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Make every RE.LIC journey navigable and state-complete, add local Markdown export and minimal Settings, and improve accessibility and rendering cost without weakening the local-only security model.

**Architecture:** Extend the existing React view state machine with a persistent shell, breadcrumbs, a vault dashboard, a navigable report, and a Settings view. Add three IPC commands: a Rust-rendered Markdown export that receives only an artifact UUID, and preference read/write over the existing `preference` table. No migration, no network, no new renderer filesystem access.

**Tech Stack:** Tauri 2.12, Rust 2021, React 19, TypeScript 5.9 strict, Vite 7, Vitest 3, Testing Library, SQLite/rusqlite.

**Spec:** `docs/superpowers/specs/2026-11-10-relic-phase-4-ux-design.md`

## Global Constraints

- No network requests, telemetry, analytics, external AI, or remote sync.
- No database migration and no destructive schema change. Reuse `preference`.
- The renderer never supplies a destination path or report content to Rust.
- No raw secret value may reach the UI, the Markdown file, or logs.
- No existing feature is removed; demo mode, cancellation, partial scans, redaction, and evidence trails stay.
- **Do not commit or push.** The user's standing instruction forbids Git commits without an explicit request. Every task ends with a verification checkpoint instead of a commit step.
- Run commands from the repository root except Cargo commands, which need `--manifest-path src-tauri/Cargo.toml`.
- If host Application Control blocks a freshly built test binary, report that it did not run; never claim it passed.

---

## Task 1: Vault summary counts

**Files:**
- Modify: `src-tauri/src/domain/model.rs`
- Modify: `src-tauri/src/commands/mod.rs`
- Modify: `src-tauri/src/persistence/sqlite.rs`
- Modify: `src/app/model.ts`
- Modify: `src/App.tsx`
- Modify: `tests/frontend/fixtures.ts`
- Test: `src-tauri/src/persistence/sqlite.rs` (test module)
- Test: `tests/frontend/HomeScreen.test.tsx`

**Interfaces:**
- Produces: `ArtifactSummary { id, source_name, scanned_at, status, finding_count: u32, high_severity_count: u32 }`
- Produces: `ArtifactSummaryDto { ..., finding_count, high_severity_count }` serialized as `findingCount`, `highSeverityCount`
- Produces: `ArtifactSummaryDto` TypeScript fields `findingCount: number`, `highSeverityCount: number`

- [ ] **Step 1: Write the failing Rust test**

Add to the `sqlite.rs` test module:

```rust
#[test]
fn list_artifact_summaries_reports_finding_counts() {
    let store = SqliteStore::in_memory().unwrap();
    let mut artifact = Artifact::for_test_with_redacted_secret();
    artifact.findings[0].severity = Severity::High;
    store.save_artifact(&artifact).unwrap();

    let summaries = store.list_artifact_summaries().unwrap();
    assert_eq!(summaries[0].finding_count, 1);
    assert_eq!(summaries[0].high_severity_count, 1);
}
```

- [ ] **Step 2: Run it and confirm it fails**

Run: `cargo test --manifest-path src-tauri/Cargo.toml list_artifact_summaries_reports_finding_counts`

Expected: compile error — `ArtifactSummary` has no `finding_count` / `high_severity_count`.

- [ ] **Step 3: Add the domain fields and query**

In `domain/model.rs`, add the two `u32` fields to `ArtifactSummary`.

In `sqlite.rs`, replace the summary query with:

```sql
SELECT s.id, src.name, s.completed_at, s.status,
       (SELECT COUNT(*) FROM finding f WHERE f.scan_id = s.id),
       (SELECT COUNT(*) FROM finding f WHERE f.scan_id = s.id AND f.severity = 'high')
FROM scan s JOIN source src ON src.id = s.source_id
ORDER BY s.completed_at DESC, s.rowid DESC
```

Read the counts as `i64`, convert with `u32::try_from(value).map_err(...)`, and populate the struct.

In `commands/mod.rs`, add the two fields to `ArtifactSummaryDto` and its `From` mapping.

- [ ] **Step 4: Run the Rust test**

Run: `cargo test --manifest-path src-tauri/Cargo.toml list_artifact_summaries`

Expected: PASS, including `list_artifacts_returns_newest_first`, which must now also assert `finding_count == 1` and `high_severity_count == 0` for its fixtures.

- [ ] **Step 5: Update the TypeScript contract and construct counts**

In `src/app/model.ts`:

```ts
export interface ArtifactSummaryDto {
  id: string;
  sourceName: string;
  scannedAt: string;
  status: "complete" | "partial" | "empty";
  findingCount: number;
  highSeverityCount: number;
}
```

In `src/App.tsx`, when building the summary after a scan:

```ts
findingCount: artifact.findings.length,
highSeverityCount: artifact.findings.filter((finding) => finding.severity === "high").length
```

Update `tests/frontend/fixtures.ts` with an exported summary fixture and update `HomeScreen.test.tsx`'s local artifact object with `findingCount: 0, highSeverityCount: 0`.

- [ ] **Step 6: Verify**

Run: `npm run typecheck`

Expected: PASS.

---

## Task 2: Persistent shell, skip link, breadcrumbs

**Files:**
- Modify: `src/app/AppShell.tsx`
- Create: `src/components/Breadcrumbs.tsx`
- Modify: `src/App.tsx`
- Modify: `src/styles/app.css`
- Test: `tests/frontend/AppShell.test.tsx`
- Test: `tests/frontend/AppJourney.test.tsx`

**Interfaces:**
- Produces: `type Crumb = { label: string; onClick?: () => void }`
- Produces: `AppShell({ children, demo?, crumbs, onHome })`
- Produces: `Breadcrumbs({ crumbs }: { crumbs: Crumb[] })`

- [ ] **Step 1: Write the failing shell test**

```tsx
import { fireEvent, render, screen } from "@testing-library/react";
import { vi } from "vitest";
import { AppShell } from "@/app/AppShell";

it("provides a skip link, landmarks, brand home, and current breadcrumb", () => {
  const onHome = vi.fn();
  render(
    <AppShell
      crumbs={[{ label: "Vault", onClick: onHome }, { label: "Report" }]}
      onHome={onHome}
    >
      <h1>Report</h1>
    </AppShell>
  );

  expect(screen.getByRole("link", { name: /skip to content/i })).toHaveAttribute("href", "#main");
  expect(screen.getByRole("main")).toHaveAttribute("id", "main");
  expect(screen.getByRole("navigation", { name: /breadcrumb/i })).toBeVisible();
  expect(screen.getByText("Report")).toHaveAttribute("aria-current", "page");

  fireEvent.click(screen.getByRole("button", { name: "RE.LIC" }));
  expect(onHome).toHaveBeenCalledTimes(1);
});
```

- [ ] **Step 2: Run it and confirm it fails**

Run: `npx vitest run tests/frontend/AppShell.test.tsx`

Expected: FAIL — required `crumbs` / `onHome` props do not exist.

- [ ] **Step 3: Implement**

`AppShell.tsx`:

```tsx
export type Crumb = { label: string; onClick?: () => void };

export function AppShell({ children, demo = false, crumbs, onHome }: PropsWithChildren<{
  demo?: boolean;
  crumbs: Crumb[];
  onHome: () => void;
}>) {
  return (
    <div className="app-shell">
      <a className="skip-link" href="#main">Skip to content</a>
      <header className="app-header">
        <button type="button" className="product-name" onClick={onHome}>RE.LIC</button>
        <Breadcrumbs crumbs={crumbs} />
        <div className="app-header-tools">
          {demo ? <DemoBadge /> : null}
          <p className="product-posture">Local-first archaeology</p>
        </div>
      </header>
      <main className="app-main" id="main">
        <ErrorBoundary>{children}</ErrorBoundary>
      </main>
    </div>
  );
}
```

`Breadcrumbs.tsx` renders `<nav aria-label="Breadcrumb"><ol>`; each crumb with `onClick` is a button, the last is a `<span aria-current="page">`, and separators use CSS or `aria-hidden` text.

`App.tsx` computes crumbs from the view:

```ts
function crumbsFor(view: AppView, goHome: () => void, goReport: () => void): Crumb[] {
  switch (view.kind) {
    case "home": return [{ label: "Vault" }];
    case "consent": return [{ label: "Vault", onClick: goHome }, { label: "Consent" }];
    case "excavating": return [{ label: "Vault", onClick: goHome }, { label: "Scan" }];
    case "artifact": return [{ label: "Vault", onClick: goHome }, { label: view.artifact.sourceName }];
    case "resurrection": return [
      { label: "Vault", onClick: goHome },
      { label: view.artifact.sourceName, onClick: goReport },
      { label: view.artifact.resurrections.find((plan) => plan.opportunityId === view.opportunityId)?.title ?? "Plan" }
    ];
  }
}
```

Keep the existing “Back to vault” and “Back to report” buttons; they are still explicit actions and existing tests depend on them.

Add `.skip-link` styles that move it on-screen on focus, a header grid, and breadcrumb styles.

- [ ] **Step 4: Verify**

Run: `npx vitest run tests/frontend/AppShell.test.tsx tests/frontend/AppJourney.test.tsx`

Expected: PASS. `AppJourney` may render `AppShell` with the new props through `App`; no test should need changes unless it queries the header.

---

## Task 3: Vault dashboard states, search, sort, and deletion focus

**Files:**
- Create: `src/lib/format.ts`
- Create: `src/components/StatusBadge.tsx`
- Modify: `src/features/home/HomeScreen.tsx`
- Modify: `src/App.tsx`
- Modify: `src/styles/app.css`
- Test: `tests/frontend/HomeScreen.test.tsx`
- Test: `tests/frontend/AppJourney.test.tsx`

**Interfaces:**
- Produces: `formatDate(iso: string): string`
- Produces: `formatCount(value: number): string`
- Produces: `HomeScreen({ artifacts, loading, error, onRetry, onExcavate, onOpenDemo, onOpenArtifact, onDeleteArtifact })`
- Produces: `StatusBadge({ status })`

- [ ] **Step 1: Write failing vault tests**

```tsx
it("shows a loading state before the vault resolves", () => {
  render(<HomeScreen artifacts={[]} loading error={null} {...handlers} />);
  expect(screen.getByRole("status", { name: /loading artifacts/i })).toBeVisible();
  expect(screen.getByRole("heading", { name: "Local artifacts" }).closest("section"))
    .toHaveAttribute("aria-busy", "true");
});

it("filters and sorts artifacts", () => {
  render(<HomeScreen artifacts={[older, newer]} loading={false} error={null} {...handlers} />);
  fireEvent.change(screen.getByLabelText(/search artifacts/i), { target: { value: "client" } });
  expect(screen.getByText("relic-client")).toBeVisible();
  expect(screen.queryByText("relic-server")).toBeNull();

  fireEvent.change(screen.getByLabelText(/sort artifacts/i), { target: { value: "name" } });
  expect(screen.getAllByRole("listitem")[0]).toHaveTextContent("relic-client");
});

it("shows counts and a friendly date", () => {
  render(<HomeScreen artifacts={[newer]} loading={false} error={null} {...handlers} />);
  expect(screen.getByText(/23 Sep 2026/)).toBeVisible();
  expect(screen.getByText(/2 findings/i)).toBeVisible();
  expect(screen.getByText(/1 high/i)).toBeVisible();
});

it("focuses the safe action when deletion is requested", () => {
  render(<HomeScreen artifacts={[newer]} loading={false} error={null} {...handlers} />);
  fireEvent.click(screen.getByRole("button", { name: /delete relic-client/i }));
  expect(screen.getByRole("button", { name: "Cancel" })).toHaveFocus();
});

it("shows an error with retry", () => {
  const onRetry = vi.fn();
  render(<HomeScreen artifacts={[]} loading={false} error="The local artifact vault couldn’t be read." onRetry={onRetry} {...handlers} />);
  expect(screen.getByRole("alert")).toHaveTextContent(/couldn’t be read/i);
  fireEvent.click(screen.getByRole("button", { name: /retry/i }));
  expect(onRetry).toHaveBeenCalledTimes(1);
});
```

- [ ] **Step 2: Run and confirm failure**

Run: `npx vitest run tests/frontend/HomeScreen.test.tsx`

Expected: FAIL — missing props, search, sort, counts, focus.

- [ ] **Step 3: Implement the vault**

`format.ts`:

```ts
const DATE = new Intl.DateTimeFormat("en-GB", {
  day: "2-digit", month: "short", year: "numeric", hour: "2-digit", minute: "2-digit"
});

export function formatDate(iso: string): string {
  const date = new Date(iso);
  return Number.isNaN(date.getTime()) ? iso : DATE.format(date);
}

export function formatCount(value: number): string {
  return value.toLocaleString("en-US");
}
```

`HomeScreen`:

- `const [query, setQuery] = useState("")`, `const deferredQuery = useDeferredValue(query)`, `const [sort, setSort] = useState<"newest" | "name" | "status">("newest")`.
- Derive `visible` with `useMemo`: filter `sourceName.toLowerCase().includes(...)`, then sort.
- Stats: total, latest date, partial count.
- Render `<section className="vault" aria-busy={loading}>`.
- Loading: `<p role="status" aria-label="Loading artifacts">Loading artifacts…</p>` plus skeleton rows.
- Error: `<div role="alert">` + Retry.
- Empty (no artifacts): keep the existing “No specimens yet.” copy and add a scan button.
- No matches: “No artifacts match “<query>”.”
- Row button keeps its accessible name starting with the source name and a year, e.g. `<span className="vault-name">{sourceName}</span><span>{formatDate(...)}</span>`. Keep `title={artifact.scannedAt}` on `<time>`.
- Show `<StatusBadge status={...} />`, `<span>{formatCount(findingCount)} findings</span>`, and high count when > 0.
- Delete panel: `<div role="alertdialog" aria-labelledby={...} aria-describedby={...}>`; `useEffect` focuses the Cancel button via ref when `pendingDeleteId` changes. Keep button names “Delete”, “Delete artifact”, “Cancel”.
- `StatusBadge` labels: `complete` → “Complete”, `partial` → “Partial”, `empty` → “Empty”.

`App.tsx`:

- Add `const [vaultLoading, setVaultLoading] = useState(true)` and `const [vaultError, setVaultError] = useState<string | null>(null)`.
- In the initial and refresh loads, set loading true, and on settle set false; on error set the existing notice text and error.
- Pass `loading`, `error`, `onRetry={refreshVault}`.

- [ ] **Step 4: Verify**

Run: `npx vitest run tests/frontend/HomeScreen.test.tsx tests/frontend/AppJourney.test.tsx`

Expected: PASS. Update the old “quiet empty state” expectation only if the copy changed; keep “No specimens yet” to preserve it.

---

## Task 4: Consent validation, chips, and defaults

**Files:**
- Create: `src/lib/exclusions.ts`
- Modify: `src/features/excavation/SourceConsent.tsx`
- Modify: `src/App.tsx`
- Modify: `src/styles/app.css`
- Test: `tests/frontend/SourceConsent.test.tsx`
- Test: `tests/frontend/AppJourney.test.tsx`

**Interfaces:**
- Produces: `MAX_EXCLUSIONS = 32`
- Produces: `parseExclusions(raw: string): string[]`
- Produces: `validateExclusions(entries: string[]): string | null`
- Produces: `COMMON_EXCLUSIONS: readonly string[]`
- Produces: `SourceConsent({ onConfirm, defaultExclusions? })`

- [ ] **Step 1: Write failing consent tests**

```tsx
it("rejects control characters before opening the picker", () => {
  render(<SourceConsent onConfirm={vi.fn()} />);
  fireEvent.change(screen.getByLabelText(/skip folders or files/i), {
    target: { value: "bad\u0001path" }
  });
  expect(screen.getByRole("alert")).toHaveTextContent(/control characters/i);
  expect(screen.getByRole("button", { name: /select folder/i })).toBeDisabled();
  expect(selectSourceDirectory).not.toHaveBeenCalled();
});

it("adds and removes a common exclusion chip without duplicates", () => {
  render(<SourceConsent onConfirm={vi.fn()} />);
  const chip = screen.getByRole("button", { name: "node_modules" });
  fireEvent.click(chip);
  expect(screen.getByLabelText(/skip folders or files/i)).toHaveValue("node_modules");
  expect(chip).toHaveAttribute("aria-pressed", "true");
  fireEvent.click(chip);
  expect(screen.getByLabelText(/skip folders or files/i)).toHaveValue("");
  expect(chip).toHaveAttribute("aria-pressed", "false");
});

it("pre-populates default exclusions once", () => {
  render(<SourceConsent onConfirm={vi.fn()} defaultExclusions={["dist", "target"]} />);
  expect(screen.getByLabelText(/skip folders or files/i)).toHaveValue("dist\ntarget");
});

it("blocks more than 32 entries", () => {
  render(<SourceConsent onConfirm={vi.fn()} />);
  fireEvent.change(screen.getByLabelText(/skip folders or files/i), {
    target: { value: Array.from({ length: 33 }, (_, index) => `skip-${index}`).join("\n") }
  });
  expect(screen.getByRole("alert")).toHaveTextContent(/at most 32 exclusions/i);
  expect(screen.getByRole("button", { name: /select folder/i })).toBeDisabled();
});
```

- [ ] **Step 2: Run and confirm failure**

Run: `npx vitest run tests/frontend/SourceConsent.test.tsx`

Expected: FAIL — no chips, no inline alert, no disabled state for invalid input.

- [ ] **Step 3: Implement**

`exclusions.ts`:

```ts
export const MAX_EXCLUSIONS = 32;
export const MAX_EXCLUSION_LENGTH = 200;
export const COMMON_EXCLUSIONS = ["node_modules", ".git", "dist", "build", "target", ".venv", "vendor"] as const;

export function parseExclusions(raw: string): string[] {
  const seen = new Set<string>();
  for (const entry of raw.split(/[\n,]/)) {
    const trimmed = entry.trim();
    if (trimmed.length > 0) seen.add(trimmed);
  }
  return [...seen];
}

export function validateExclusions(entries: string[]): string | null {
  if (entries.length > MAX_EXCLUSIONS) return `At most ${MAX_EXCLUSIONS} exclusions can be applied to one scan.`;
  if (entries.some((entry) => entry.length > MAX_EXCLUSION_LENGTH)) return `Keep each exclusion under ${MAX_EXCLUSION_LENGTH} characters.`;
  if (entries.some((entry) => /[\u0000-\u001f\u007f]/.test(entry))) return "Exclusions cannot contain control characters.";
  return null;
}
```

`SourceConsent`:

- Initialize `exclusionText` from `defaultExclusions` using a lazy initializer.
- Derive `entries`, `validationError`.
- Textarea gets `aria-invalid={Boolean(validationError)}`, `aria-describedby="scan-exclusions-hint scan-exclusions-error"`.
- Render `validationError` in `<p id="scan-exclusions-error" role="alert">`.
- Disable the picker button when `selecting || validationError !== null`.
- Add a chip row using buttons with `aria-pressed`, toggling the entry in the textarea.
- Keep the picker-failure notice as `role="status"`.
- Keep the local-only copy and the exact limit list.

Update the existing tests that expect `getByRole("status")` for the 32-entry limit to expect `role="alert"` instead.

- [ ] **Step 4: Verify**

Run: `npx vitest run tests/frontend/SourceConsent.test.tsx tests/frontend/AppJourney.test.tsx`

Expected: PASS after updating the two limit assertions to `alert`.

---

## Task 5: Truthful scan progress

**Files:**
- Modify: `src/features/excavation/ExcavationScreen.tsx`
- Modify: `src/App.tsx` (only if progress subscription needs no change)
- Modify: `src/styles/app.css`
- Test: `tests/frontend/ExcavationScreen.test.tsx`
- Test: `tests/frontend/AppJourney.test.tsx`

**Interfaces:**
- Consumes: existing `ScanProgressDto { phase, filesFound, totalFiles, bytesFound, elapsedMs }`
- Produces: two-phase rendering; no timer-driven stage state.

- [ ] **Step 1: Replace the timer tests with phase tests**

Update `ExcavationScreen.test.tsx`:

```tsx
const phases = ["Discovering files", "Analyzing files"];

it("renders only the reported phases and never completes one on a timer", () => {
  vi.useFakeTimers();
  render(<ExcavationScreen state={{ kind: "running" }} onRetry={vi.fn()} />);
  for (const phase of phases) expect(screen.getByText(phase)).toBeVisible();
  act(() => vi.advanceTimersByTime(10_000));
  expect(screen.getAllByRole("listitem").filter((item) => item.dataset.status === "done")).toHaveLength(0);
});

it("exposes a determinate progress bar while analyzing", () => {
  render(
    <ExcavationScreen
      state={{ kind: "running" }}
      progress={{ phase: "analyzing", filesFound: 300, totalFiles: 1200, bytesFound: 1048576, elapsedMs: 80 }}
      onRetry={vi.fn()}
    />
  );
  const bar = screen.getByRole("progressbar");
  expect(bar).toHaveAttribute("aria-valuenow", "300");
  expect(bar).toHaveAttribute("aria-valuemax", "1200");
  expect(bar).toHaveAttribute("aria-valuetext", "Analyzing files: 300 of 1,200, 1.0 MiB read.");
});

it("keeps discovery indeterminate", () => {
  render(
    <ExcavationScreen
      state={{ kind: "running" }}
      progress={{ phase: "discovering", filesFound: 42, totalFiles: 0, bytesFound: 1536, elapsedMs: 10 }}
      onRetry={vi.fn()}
    />
  );
  expect(screen.getByRole("progressbar")).not.toHaveAttribute("aria-valuenow");
});
```

Remove the two tests that assert timer advancement and the five-stage completion behavior.

- [ ] **Step 2: Run and confirm failure**

Run: `npx vitest run tests/frontend/ExcavationScreen.test.tsx`

Expected: FAIL — five stages and timer logic still present.

- [ ] **Step 3: Implement**

- Replace `STAGES`, `STAGE_INTERVAL_MS`, and the interval effect with:

```ts
const PHASES = [
  { key: "discovering", label: "Discovering files" },
  { key: "analyzing", label: "Analyzing files" }
] as const;
```

- `activePhase` = `progress?.phase ?? "discovering"`.
- Status: index 0 is active when discovering and done when analyzing; index 1 is active when analyzing and pending otherwise.
- Keep `progressText` exactly as-is so existing copy assertions still pass.
- Render the visible progress text in a normal `<p className="scan-progress">`.
- Add a visually hidden live region:

```tsx
<p className="sr-only" role="status" aria-live="polite">
  {announcedText}
</p>
```

Use `useThrottledValue(progressText(progress), 500)` for `announcedText` (create `src/lib/useThrottledValue.ts` in Task 11 if it does not exist yet; for this task, a simple `useEffect` with a 500 ms timer and a ref to the latest text is acceptable).
- Render `role="progressbar"` on a `.progress-track` div when `progress` exists:
  - analyzing and `totalFiles > 0`: `aria-valuemin={0}`, `aria-valuemax={totalFiles}`, `aria-valuenow={Math.min(filesFound, totalFiles)}`, width percentage.
  - otherwise omit `aria-valuenow` and use an indeterminate class.
  - always set `aria-valuetext={progressText(progress)}`.
- Replace the “steps advance” note with: “Counts come from the local scanner. The analyzing phase stays active until results arrive.”
- Preserve error/cancel/retry behavior and copy.

- [ ] **Step 4: Verify**

Run: `npx vitest run tests/frontend/ExcavationScreen.test.tsx tests/frontend/AppJourney.test.tsx`

Expected: PASS.

---

## Task 6: Report summary, table of contents, and collapsible sections

**Files:**
- Create: `src/features/artifact/reportModel.ts`
- Create: `src/features/artifact/ReportSection.tsx`
- Create: `src/features/artifact/FindingCard.tsx`
- Create: `src/features/artifact/DependencyInventory.tsx`
- Modify: `src/features/artifact/ArtifactReport.tsx`
- Modify: `src/components/EvidenceList.tsx` (prop change deferred to Task 8; keep its current array API for now)
- Modify: `src/styles/app.css`
- Test: `tests/frontend/ArtifactReport.test.tsx`

**Interfaces:**
- Produces: `REPORT_SECTIONS: { id: string; title: string }[]` — the fourteen existing sections in order.
- Produces: `classifyFindings(findings: FindingDto[]): { architecture, debt, testing, security, dormancy, dependencyNotes, signals }`
- Produces: `severityCounts(findings): Record<Severity, number>`
- Produces: `ReportSection({ id, title, count?, open, onToggle, children, note? })`
- Produces: `FindingCard` unchanged externally: `{ finding, evidence }`

- [ ] **Step 1: Write failing report tests**

```tsx
it("shows an executive summary with severity counts and top recommendations", () => {
  render(<ArtifactReport artifact={artifactFixture} onSelectOpportunity={vi.fn()} />);
  const summary = screen.getByRole("region", { name: /report summary/i });
  expect(within(summary).getByText(/2 findings/i)).toBeVisible();
  expect(within(summary).getByText(/1 medium/i)).toBeVisible();
  expect(within(summary).getByText(/confirm whether the project is still maintained/i)).toBeVisible();
});

it("offers a section table of contents with an active entry", () => {
  render(<ArtifactReport artifact={artifactFixture} onSelectOpportunity={vi.fn()} />);
  const nav = screen.getByRole("navigation", { name: /report sections/i });
  expect(within(nav).getAllByRole("link")).toHaveLength(14);
  expect(within(nav).getByRole("link", { name: /identity/i })).toHaveAttribute("aria-current", "location");
});

it("collapses and expands a section", () => {
  render(<ArtifactReport artifact={artifactFixture} onSelectOpportunity={vi.fn()} />);
  const toggle = screen.getByRole("button", { name: /collapse architecture & technology/i });
  fireEvent.click(toggle);
  expect(toggle).toHaveAttribute("aria-expanded", "false");
  expect(screen.getByRole("heading", { name: "Architecture & Technology" })).toBeVisible();
  expect(screen.getByText(/no architecture observations/i)).toBeVisible();
});
```

Keep the existing fourteen-heading test unchanged.

- [ ] **Step 2: Run and confirm failure**

Run: `npx vitest run tests/frontend/ArtifactReport.test.tsx`

Expected: FAIL — no summary region, no TOC navigation, no collapse controls.

- [ ] **Step 3: Implement**

`reportModel.ts`:

- Move `ARCHITECTURE_RULES`, `DEBT_RULES`, `TESTING_RULES`, `SECURITY_RULES`, `isDependencyFinding`, `severityRank`, and `prioritizedRecommendations` out of `ArtifactReport.tsx`.
- `classifyFindings` preserves the current “first match wins” `used` set behavior.
- `REPORT_SECTIONS` lists: Identity, Anatomy, Project Measurements, Architecture & Technology, Dependency Inventory, Maintainability & Technical Debt, Testing Maturity, Potential Security Concerns, Recovered Capabilities, Dormancy, Signals, Prioritized Recommendations, What this report cannot verify, Opportunities — with the existing IDs.

`ReportSection.tsx`:

```tsx
export function ReportSection({ id, title, count, open, onToggle, note, children }: {
  id: string; title: string; count?: number; open: boolean;
  onToggle: () => void; note?: string; children: ReactNode;
}) {
  return (
    <section className="report-section" aria-labelledby={id}>
      <div className="report-section-heading">
        <h2 id={id}>{title}{count !== undefined ? <span className="section-count"> ({count})</span> : null}</h2>
        <button type="button" className="button button-quiet" aria-expanded={open} aria-controls={`${id}-body`}
          onClick={onToggle}>
          {open ? `Collapse ${title}` : `Expand ${title}`}
        </button>
      </div>
      {note ? <p className="quiet-note">{note}</p> : null}
      <div id={`${id}-body`} hidden={!open}>{children}</div>
    </section>
  );
}
```

`ArtifactReport.tsx`:

- Hold `const [openSections, setOpenSections] = useState(() => new Set(REPORT_SECTIONS.map((section) => section.id)))`.
- Toggle helper.
- `useMemo` classification and severity counts.
- Summary region before the sections:

```tsx
<section className="report-summary" aria-labelledby="report-summary-title">
  <h2 id="report-summary-title">Report summary</h2>
  ... counts, claim mix, top three recommendations ...
</section>
```

- Convert each existing section to `ReportSection` (Dependency Inventory can start collapsed).
- Sidebar: add `<nav className="section-nav" aria-label="Report sections">` with one `<a href={`#${id}`}>` per section. On click: prevent default, open the section, then `document.getElementById(id)?.scrollIntoView({ block: "start" })`.
- Active section: a `useEffect` with `IntersectionObserver` (guard `typeof IntersectionObserver === "undefined"` and default to the first ID). Store `activeId`; set `aria-current="location"` on the matching link.
- Keep the existing sidebar facts and demo badge below the nav.

`FindingCard.tsx` and `DependencyInventory.tsx`: move the existing implementations unchanged.

- [ ] **Step 4: Verify**

Run: `npx vitest run tests/frontend/ArtifactReport.test.tsx`

Expected: PASS, including the original fourteen headings, four claim cards, dependency summary, and recommendation count.

---

## Task 7: Finding and dependency filtering, search, and capped rendering

**Files:**
- Modify: `src/features/artifact/ArtifactReport.tsx`
- Modify: `src/features/artifact/FindingCard.tsx`
- Modify: `src/features/artifact/DependencyInventory.tsx`
- Modify: `src/features/artifact/reportModel.ts`
- Modify: `src/styles/app.css`
- Test: `tests/frontend/ArtifactReport.test.tsx`

**Interfaces:**
- Produces: `filterFindings(findings, { query, severity }): FindingDto[]`
- Produces: `FindingCard` wrapped in `memo`.
- Produces: `DEPENDENCY_PAGE_SIZE = 50`, `FINDING_PAGE_SIZE = 50`

- [ ] **Step 1: Write failing filter tests**

```tsx
it("filters findings by severity and announces the count", () => {
  render(<ArtifactReport artifact={artifactFixture} onSelectOpportunity={vi.fn()} />);
  fireEvent.click(screen.getByRole("button", { name: "High" }));
  expect(screen.getByRole("status")).toHaveTextContent(/0 findings/i);
  expect(screen.getByText(/no findings match/i)).toBeVisible();
});

it("searches findings across sections", () => {
  render(<ArtifactReport artifact={artifactFixture} onSelectOpportunity={vi.fn()} />);
  fireEvent.change(screen.getByLabelText(/search findings/i), { target: { value: "dormancy" } });
  expect(screen.getByText("Signs of dormancy")).toBeVisible();
  expect(screen.queryByText("Detected technology stack")).toBeNull();
  expect(screen.getByRole("status")).toHaveTextContent(/1 finding/i);
});

it("filters dependencies and shows a direct-only view", () => {
  render(<ArtifactReport artifact={artifactFixture} onSelectOpportunity={vi.fn()} />);
  fireEvent.click(screen.getByText(/3 declared dependencies/i));
  fireEvent.change(screen.getByLabelText(/filter dependencies/i), { target: { value: "vitest" } });
  expect(screen.getByText("vitest")).toBeVisible();
  expect(screen.queryByText("ky")).toBeNull();
  fireEvent.click(screen.getByLabelText(/direct dependencies only/i));
  expect(screen.getByText(/showing 1 of 3/i)).toBeVisible();
});

it("caps a large finding set and offers Show more", () => {
  const findings = Array.from({ length: 60 }, (_, index) => ({
    ...artifactFixture.findings[0],
    id: `finding-${index}`,
    title: `Finding ${index}`
  }));
  render(<ArtifactReport artifact={{ ...artifactFixture, findings }} onSelectOpportunity={vi.fn()} />);
  expect(document.querySelectorAll("article.claim-card")).toHaveLength(50);
  fireEvent.click(screen.getByRole("button", { name: /show more findings/i }));
  expect(document.querySelectorAll("article.claim-card")).toHaveLength(60);
});
```

- [ ] **Step 2: Run and confirm failure**

Run: `npx vitest run tests/frontend/ArtifactReport.test.tsx`

Expected: FAIL — no filter controls, no caps.

- [ ] **Step 3: Implement**

`reportModel.ts`:

```ts
export function filterFindings(
  findings: FindingDto[],
  filter: { query: string; severity: Severity | "all" }
): FindingDto[] {
  const needle = filter.query.trim().toLowerCase();
  return findings.filter((finding) => {
    if (filter.severity !== "all" && finding.severity !== filter.severity) return false;
    if (!needle) return true;
    return [finding.title, finding.summary, finding.recommendation]
      .some((value) => value.toLowerCase().includes(needle));
  });
}
```

`ArtifactReport`:

- `const [findingQuery, setFindingQuery] = useState("")`, `const deferredFindingQuery = useDeferredValue(findingQuery)`, `const [severity, setSeverity] = useState<Severity | "all">("all")`.
- `const filteredFindings = useMemo(() => filterFindings(artifact.findings, { query: deferredFindingQuery, severity }), [artifact.findings, deferredFindingQuery, severity])`.
- Classify `filteredFindings`, not `artifact.findings`.
- Controls above the sections: label “Search findings”, severity chips `All/High/Medium/Low/Info` with `aria-pressed`, and a polite status: `${filteredFindings.length} findings`.
- Pass `emptyNote` as “No findings match the current filter.” when a filter is active.
- `FindingCard` in `memo(...)`.
- Section body caps at `FINDING_PAGE_SIZE` with a “Show more findings” button; reset the cap when the filter changes by keying the section component on `${severity}:${deferredFindingQuery}` or using an effect.

`DependencyInventory`:

- Local `query` and `directOnly` state; `useDeferredValue` for query.
- Filter by `name`, `ecosystem`, or `manifestPath`.
- Add a caption: `<caption className="sr-only">Declared dependencies</caption>`.
- Add label “Filter dependencies” and checkbox “Direct dependencies only”.
- Show “Showing X of Y declared dependencies” when filtered.
- Cap rows at 50 with “Show more dependencies”.
- Keep the `<details>` summary text exactly as before.

- [ ] **Step 4: Verify**

Run: `npx vitest run tests/frontend/ArtifactReport.test.tsx`

Expected: PASS. Ensure the original evidence, claim-badge, and dependency tests still pass.

---

## Task 8: Evidence index, readable evidence, and plan navigation

**Files:**
- Create: `src/lib/evidence.ts`
- Modify: `src/components/EvidenceList.tsx`
- Modify: `src/features/artifact/ArtifactReport.tsx`
- Modify: `src/features/artifact/FindingCard.tsx`
- Modify: `src/features/graph/OpportunityGraph.tsx`
- Modify: `src/features/resurrection/ResurrectionPlan.tsx`
- Modify: `src/App.tsx`
- Modify: `src/styles/app.css`
- Test: `tests/frontend/ArtifactReport.test.tsx`
- Test: `tests/frontend/OpportunityGraph.test.tsx`
- Test: `tests/frontend/ResurrectionPlan.test.tsx`
- Test: `tests/frontend/AppJourney.test.tsx`

**Interfaces:**
- Produces: `buildEvidenceIndex(items: EvidenceDto[]): Map<string, EvidenceDto>`
- Produces: `evidenceLocation(item: EvidenceDto): string` → `path:start–end` or `path`
- Produces: `evidenceSummary(item: EvidenceDto): string` → `path:line — observation`
- Changes: `EvidenceList({ evidenceIds, evidenceById })` where `evidenceById` is a `Map`
- Changes: `OpportunityGraph({ graph, evidence, onSelectOpportunity })`
- Changes: `ResurrectionPlan({ resurrection, evidence, demo?, onBack, onPrevious?, onNext?, previousLabel?, nextLabel? })`

- [ ] **Step 1: Write failing evidence tests**

In `OpportunityGraph.test.tsx`, replace UUID assertions:

```tsx
it("shows readable evidence instead of raw identifiers", () => {
  render(<OpportunityGraph graph={artifactFixture.graph} evidence={artifactFixture.evidence} onSelectOpportunity={vi.fn()} />);
  fireEvent.click(screen.getByRole("button", { name: /relicclient revival kit, hypothesis/i }));
  expect(screen.getByText(/package\.json/)).toBeVisible();
  expect(screen.getByText(/detected npm package manifest/i)).toBeVisible();
  expect(screen.queryByText(/evidence id:/i)).toBeNull();
  expect(screen.queryByText("evidence-manifest")).toBeNull();
});
```

In `ResurrectionPlan.test.tsx`:

```tsx
it("shows readable evidence in the trail", () => {
  render(<ResurrectionPlan resurrection={resurrectionFixture} evidence={artifactFixture.evidence} onBack={vi.fn()} />);
  expect(screen.getByText(/package\.json/)).toBeVisible();
  expect(screen.getByText(/test file detected/i)).toBeVisible();
  expect(screen.queryByText(/evidence id:/i)).toBeNull();
});

it("moves between plans", () => {
  const onPrevious = vi.fn();
  const onNext = vi.fn();
  render(<ResurrectionPlan resurrection={resurrectionFixture} evidence={artifactFixture.evidence} onBack={vi.fn()} onPrevious={onPrevious} onNext={onNext} />);
  fireEvent.click(screen.getByRole("button", { name: /previous plan/i }));
  fireEvent.click(screen.getByRole("button", { name: /next plan/i }));
  expect(onPrevious).toHaveBeenCalledTimes(1);
  expect(onNext).toHaveBeenCalledTimes(1);
});
```

- [ ] **Step 2: Run and confirm failure**

Run: `npx vitest run tests/frontend/OpportunityGraph.test.tsx tests/frontend/ResurrectionPlan.test.tsx`

Expected: FAIL — props missing and UUIDs still rendered.

- [ ] **Step 3: Implement**

`evidence.ts`:

```ts
export function buildEvidenceIndex(items: EvidenceDto[]): Map<string, EvidenceDto> {
  return new Map(items.map((item) => [item.id, item]));
}

export function evidenceLocation(item: EvidenceDto): string {
  if (item.lineStart === null) return item.relativePath;
  const end = item.lineEnd ?? item.lineStart;
  return end === item.lineStart
    ? `${item.relativePath}:${item.lineStart}`
    : `${item.relativePath}:${item.lineStart}–${end}`;
}

export function evidenceSummary(item: EvidenceDto): string {
  return `${evidenceLocation(item)} — ${item.observation}`;
}
```

`ArtifactReport` builds `const evidenceById = useMemo(() => buildEvidenceIndex(artifact.evidence), [artifact.evidence])` and passes it down. `EvidenceList` uses `evidenceById.get(id)`. Keep the existing row copy (“Evidence unavailable”, confidence, Redacted, rule ID).

`OpportunityGraph`:

- Accept `evidence: EvidenceDto[]`; `const evidenceById = useMemo(() => buildEvidenceIndex(evidence), [evidence])`.
- Replace the UUID list with a `<ul>` of `evidenceSummary(item)` or “Evidence unavailable”.
- Keep the selected-node prompt and `aria-live`.

`ResurrectionPlan`:

- Accept `evidence: EvidenceDto[]`; build the index with `useMemo`.
- Evidence Trail lists `evidenceLocation(item)` and the observation, or “Evidence unavailable”.
- Add previous/next buttons in the footer when handlers exist. Use labels “Previous plan” and “Next plan”, and disable at the boundaries via optional handlers.

`App.tsx`:

- Pass `evidence={view.artifact.evidence}` to `OpportunityGraph` and `ResurrectionPlan`.
- Compute the plan index and pass `onPrevious`/`onNext` that set the neighboring plan.
- Pass `evidenceById` into `ArtifactReport`? No — ArtifactReport builds it from `artifact.evidence`; its prop stays `artifact`.

- [ ] **Step 4: Verify**

Run: `npx vitest run tests/frontend/ArtifactReport.test.tsx tests/frontend/OpportunityGraph.test.tsx tests/frontend/ResurrectionPlan.test.tsx tests/frontend/AppJourney.test.tsx`

Expected: PASS after updating the old UUID assertions.

---

## Task 9: Local Markdown export

**Files:**
- Create: `src-tauri/src/export/mod.rs`
- Create: `src-tauri/src/export/markdown.rs`
- Modify: `src-tauri/src/lib.rs`
- Modify: `src-tauri/src/commands/mod.rs`
- Modify: `src/app/tauri.ts`
- Modify: `src/app/model.ts` (export state type only)
- Modify: `src/App.tsx`
- Modify: `src/features/artifact/ArtifactReport.tsx`
- Modify: `src/styles/app.css`
- Test: `src-tauri/src/export/markdown.rs` (test module)
- Test: `tests/frontend/ArtifactReport.test.tsx`
- Test: `tests/frontend/AppJourney.test.tsx`

**Interfaces:**
- Produces: `render_markdown(artifact: &Artifact) -> String`
- Produces: `default_file_name(artifact: &Artifact) -> String`
- Produces: command `export_artifact_markdown(artifact_id: String) -> Result<Option<String>, AppError>` returning the saved file name
- Produces: `tauriApi.exportArtifactMarkdown(artifactId: string): Promise<string | null>`
- Produces: `type ExportState = { kind: "idle" } | { kind: "exporting" } | { kind: "saved"; fileName: string } | { kind: "error" }`

- [ ] **Step 1: Write failing Rust renderer tests**

In `markdown.rs`:

```rust
#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::model::Artifact;

    #[test]
    fn markdown_covers_metadata_findings_evidence_and_limits() {
        let artifact = Artifact::for_test_with_redacted_secret();
        let markdown = render_markdown(&artifact);
        assert!(markdown.starts_with("# RE.LIC artifact report"));
        assert!(markdown.contains("relic-mini-repo"));
        assert!(markdown.contains("## Report summary"));
        assert!(markdown.contains("Detected technology stack"));
        assert!(markdown.contains("package.json"));
        assert!(markdown.contains("What this report cannot verify"));
    }

    #[test]
    fn markdown_contains_only_the_redacted_marker() {
        let artifact = Artifact::for_test_with_redacted_secret();
        let markdown = render_markdown(&artifact);
        assert!(markdown.contains("Potential credential detected [REDACTED]"));
        assert!(!markdown.contains("fingerprint-secret"));
    }

    #[test]
    fn default_file_name_is_bounded_and_path_free() {
        let mut artifact = Artifact::for_test_with_redacted_secret();
        artifact.source_name = "../../Weird\\Name\u{1}".to_string();
        let name = default_file_name(&artifact);
        assert!(name.starts_with("relic-"));
        assert!(name.ends_with(".md"));
        assert!(!name.contains('/') && !name.contains('\\'));
        assert!(!name.chars().any(char::is_control));
        assert!(name.len() <= 80);
    }
}
```

- [ ] **Step 2: Run and confirm failure**

Run: `cargo test --manifest-path src-tauri/Cargo.toml markdown_`

Expected: compile error — module/functions do not exist.

- [ ] **Step 3: Implement the renderer**

`export/mod.rs`: `pub mod markdown;`

`markdown.rs`:

- `fn inline(value: &str) -> String` — replace `\r`/`\n` with spaces, trim.
- `fn cell(value: &str) -> String` — `inline` plus `|` → `\|`.
- `render_markdown` writes:
  - `# RE.LIC artifact report`
  - source, scan date, status, demo marker
  - partial/empty explanation
  - `## Report summary` with severity counts and top three recommendations
  - `## Findings` grouped by severity (high → info), each with claim type, confidence, summary, recommendation, and evidence `path:line — observation`
  - `## Recovered capabilities`, `## Opportunities`, `## Dependencies`, `## Resurrection plans`
  - `## What this report cannot verify` with the same six limitations as the UI
- Evidence lookup: build `HashMap<Uuid, &Evidence>` once.
- `default_file_name`:
  - date portion from `artifact.scanned_at` first 10 chars if it matches `YYYY-MM-DD`, else `report`.
  - sanitize source name: keep ASCII alphanumerics, `-`, `_`, `.`; map whitespace to `-`; drop everything else; collapse `-`; trim `-.`; truncate to 60; fallback `artifact`.
  - return `relic-{slug}-{date}.md`.

- [ ] **Step 4: Add the command**

In `commands/mod.rs`:

```rust
#[tauri::command(async)]
pub fn export_artifact_markdown(
    app: AppHandle,
    state: State<'_, AppState>,
    artifact_id: String,
) -> Result<Option<String>, AppError> {
    let id = parse_artifact_id(&artifact_id)?;
    let artifact = with_service(&state, |service| service.get_artifact(id))?
        .ok_or_else(not_found)?;
    let markdown = crate::export::markdown::render_markdown(&artifact);
    let file_name = crate::export::markdown::default_file_name(&artifact);
    let Some(target) = app
        .dialog()
        .file()
        .add_filter("Markdown", &["md"])
        .set_file_name(&file_name)
        .blocking_save_file()
    else {
        return Ok(None);
    };
    let path = target.into_path().map_err(|_| {
        AppError::new("ExportFailed", "That location cannot be written to.")
    })?;
    std::fs::write(&path, markdown).map_err(|_| {
        AppError::new("ExportFailed", "The report could not be written to that location.")
    })?;
    Ok(path.file_name().and_then(|name| name.to_str()).map(str::to_string))
}
```

Register `commands::export_artifact_markdown` in `lib.rs`. Add `pub mod export;`.

- [ ] **Step 5: Wire the frontend**

- `tauri.ts`: `exportArtifactMarkdown: (artifactId: string) => invoke<string | null>("export_artifact_markdown", { artifactId })`.
- `App.tsx`: `exportState`; `exportArtifact(artifact)` sets exporting, calls the API, sets saved/error, and ignores stale results with a ref.
- `ArtifactReport` gains `onExport: () => void` and `exportState`. Render an “Export Markdown” button in the report header, disabled while exporting, and a polite status:
  - saved: `Report exported as <fileName>.`
  - error: “The report could not be exported.”
  - cancel (`null`): no message, return to idle.
- No full path is rendered or announced.

- [ ] **Step 6: Verify**

Run:

```bash
cargo test --manifest-path src-tauri/Cargo.toml markdown_
npx vitest run tests/frontend/ArtifactReport.test.tsx tests/frontend/AppJourney.test.tsx
```

Expected: PASS.

---

## Task 10: Preferences and Settings

**Files:**
- Create: `src-tauri/src/services/preferences.rs`
- Modify: `src-tauri/src/services/mod.rs`
- Modify: `src-tauri/src/services/archaeology.rs`
- Modify: `src-tauri/src/persistence/sqlite.rs`
- Modify: `src-tauri/src/commands/mod.rs`
- Modify: `src-tauri/src/lib.rs`
- Create: `src/features/settings/SettingsScreen.tsx`
- Modify: `src/app/model.ts`
- Modify: `src/app/tauri.ts`
- Modify: `src/app/AppShell.tsx`
- Modify: `src/App.tsx`
- Modify: `src/features/excavation/SourceConsent.tsx`
- Modify: `src/styles/app.css`
- Test: `src-tauri/src/services/preferences.rs`
- Test: `tests/frontend/SettingsScreen.test.tsx` (create)
- Test: `tests/frontend/AppJourney.test.tsx`
- Test: `tests/frontend/AppShell.test.tsx`

**Interfaces:**
- Produces: `Preferences { default_exclusions: Vec<String>, reduce_motion: bool }`
- Produces: `parse_preferences(exclusions_json: Option<&str>, motion: Option<&str>) -> Preferences`
- Produces: `validate_preferences(&Preferences) -> Result<(), String>`
- Produces: store methods `get_preference(&self, key: &str)` and `set_preferences(&self, entries: &[(&str, &str)])`
- Produces: service methods `get_preferences()` / `save_preferences(&Preferences)`
- Produces: `tauriApi.getPreferences()` / `savePreferences(preferences)`
- Produces: `PreferencesDto { defaultExclusions: string[]; reduceMotion: boolean }`

- [ ] **Step 1: Write failing Rust preference tests**

```rust
#[test]
fn preferences_round_trip_through_the_store() {
    let store = SqliteStore::in_memory().unwrap();
    let preferences = Preferences { default_exclusions: vec!["dist".into(), "target".into()], reduce_motion: true };
    save_preferences(&store, &preferences).unwrap();
    assert_eq!(load_preferences(&store).unwrap(), preferences);
}

#[test]
fn missing_or_corrupt_values_fall_back_safely() {
    let store = SqliteStore::in_memory().unwrap();
    store.set_preferences(&[("default_exclusions", "{not json".into()), ("reduce_motion", "maybe".into())]).unwrap();
    assert_eq!(load_preferences(&store).unwrap(), Preferences::default());
}

#[test]
fn invalid_preferences_are_rejected() {
    let too_many = Preferences { default_exclusions: (0..33).map(|index| format!("skip-{index}")).collect(), reduce_motion: false };
    assert!(validate_preferences(&too_many).is_err());
    let control = Preferences { default_exclusions: vec!["bad\u{1}".into()], reduce_motion: false };
    assert!(validate_preferences(&control).is_err());
    let long = Preferences { default_exclusions: vec!["x".repeat(201)], reduce_motion: false };
    assert!(validate_preferences(&long).is_err());
}
```

- [ ] **Step 2: Run and confirm failure**

Run: `cargo test --manifest-path src-tauri/Cargo.toml preferences`

Expected: compile error — module and store methods do not exist.

- [ ] **Step 3: Implement persistence and service**

`sqlite.rs`:

```rust
pub fn get_preference(&self, key: &str) -> Result<Option<String>, StoreError> {
    Ok(self.conn.query_row(
        "SELECT value FROM preference WHERE key = ?1",
        params![key],
        |row| row.get(0),
    ).optional()?)
}

pub fn set_preferences(&self, entries: &[(&str, &str)]) -> Result<(), StoreError> {
    let tx = self.conn.unchecked_transaction()?;
    for (key, value) in entries {
        tx.execute(
            "INSERT INTO preference (key, value) VALUES (?1, ?2)
             ON CONFLICT(key) DO UPDATE SET value = excluded.value",
            params![key, value],
        )?;
    }
    tx.commit()?;
    Ok(())
}
```

`services/preferences.rs`:

- Constants `DEFAULT_EXCLUSIONS_KEY`, `REDUCE_MOTION_KEY`, `MAX_EXCLUSIONS = 32`, `MAX_EXCLUSION_LENGTH = 128`, `MAX_PREFERENCES_BYTES = 8 * 1024`.
- `#[derive(Debug, Clone, PartialEq, Serialize)] #[serde(rename_all = "camelCase")] pub struct Preferences { ... }` plus `Default`.
- `parse_preferences`: parse the JSON array tolerantly; accept only strings; trim, drop empty/control/over-long/unsafe (absolute or dot-segment) entries; dedupe preserving order; cap 32. Motion is true only for `"true"`.
- `validate_preferences`: strict; rejects >32, control characters, >128 chars, backslashes/drive letters, absolute paths, `.`/`..` segments, and a serialized size over 8 KiB.
- `load_preferences(&SqliteStore)` reads both keys and parses.
- `save_preferences(&SqliteStore, &Preferences)` validates, serializes with `serde_json`, writes both keys in one call.

`services/archaeology.rs`:

```rust
pub fn get_preferences(&self) -> Result<Preferences, AppError> {
    let store = self.store()?;
    load_preferences(&store).map_err(|_| AppError::new("StorageFailure", "Preferences could not be read."))
}

pub fn save_preferences(&self, preferences: &Preferences) -> Result<(), AppError> {
    validate_preferences(preferences)
        .map_err(|message| AppError::new("InvalidPreferences", &message))?;
    let store = self.store()?;
    save_preferences(&store, preferences)
        .map_err(|_| AppError::new("StorageFailure", "Preferences could not be saved."))
}
```

Commands:

```rust
#[tauri::command(async)]
pub fn get_preferences(state: State<'_, AppState>) -> Result<Preferences, AppError> {
    with_service(&state, |service| service.get_preferences())
}

#[tauri::command(async)]
pub fn save_preferences(state: State<'_, AppState>, preferences: Preferences) -> Result<(), AppError> {
    with_service(&state, |service| service.save_preferences(&preferences))
}
```

Register both in `lib.rs`.

- [ ] **Step 4: Build the Settings view**

`PreferencesDto` in `model.ts`. `tauriApi.getPreferences` / `savePreferences`.

`SettingsScreen` props:

```ts
{
  preferences: PreferencesDto;
  state: "loading" | "ready" | "saving";
  error: string | null;
  onSave: (next: PreferencesDto) => void;
}
```

- Heading “Settings”, back-to-vault handled by shell crumbs.
- Textarea labelled “Default exclusions” with the same validation as consent; reuse `parseExclusions` / `validateExclusions`.
- Checkbox “Reduce motion”.
- Save button disabled when invalid or saving.
- Status region: “Preferences saved.”; alert for errors.
- Copy: “These preferences stay on this device.”

`App.tsx`:

- Load preferences on mount; default to `{ defaultExclusions: [], reduceMotion: false }` on failure without blocking the UI.
- Apply an effect:

```ts
document.documentElement.dataset.reducedMotion = preferences.reduceMotion ? "true" : "false";
```

- Add `settings` to `AppView`; render `SettingsScreen`; save through `tauriApi.savePreferences` and update state only on success.
- Pass `defaultExclusions={preferences.defaultExclusions}` to `SourceConsent`.
- Add `onSettings` to `AppShell` and a header button labelled “Settings”.

Add CSS:

```css
:root[data-reduced-motion="true"] *,
:root[data-reduced-motion="true"] *::before,
:root[data-reduced-motion="true"] *::after {
  animation-duration: 0.01ms !important;
  animation-iteration-count: 1 !important;
  transition-duration: 0.01ms !important;
  scroll-behavior: auto !important;
}

@media (prefers-reduced-motion: reduce) {
  *, *::before, *::after {
    animation-duration: 0.01ms !important;
    animation-iteration-count: 1 !important;
    transition-duration: 0.01ms !important;
    scroll-behavior: auto !important;
  }
}
```

- [ ] **Step 5: Update App test mocks**

Add `getPreferences`, `savePreferences`, and `exportArtifactMarkdown` to the hoisted `tauriApi` mock in `AppJourney.test.tsx`, and default `getPreferences` to `{ defaultExclusions: [], reduceMotion: false }` in `beforeEach`. Without this, every App render rejects on preferences.

- [ ] **Step 6: Verify**

Run:

```bash
cargo test --manifest-path src-tauri/Cargo.toml preferences
npx vitest run tests/frontend/SettingsScreen.test.tsx tests/frontend/AppJourney.test.tsx tests/frontend/AppShell.test.tsx
```

Expected: PASS.

---

## Task 11: Accessibility pass

**Files:**
- Modify: `src/styles/app.css`
- Modify: `src/app/AppShell.tsx`
- Modify: `src/features/home/HomeScreen.tsx`
- Modify: `src/features/excavation/SourceConsent.tsx`
- Modify: `src/features/excavation/ExcavationScreen.tsx`
- Modify: `src/features/artifact/ArtifactReport.tsx`
- Modify: `src/features/artifact/DependencyInventory.tsx`
- Create: `src/lib/useThrottledValue.ts`
- Test: `tests/frontend/AppShell.test.tsx`
- Test: `tests/frontend/SourceConsent.test.tsx`
- Test: `tests/frontend/ExcavationScreen.test.tsx`
- Test: `tests/frontend/ArtifactReport.test.tsx`

**Interfaces:**
- Produces: `useThrottledValue<T>(value: T, intervalMs: number): T`
- Produces: `.sr-only` CSS utility.

- [ ] **Step 1: Write failing accessibility tests**

```tsx
// AppShell
it("moves focus to the main landmark from the skip link", () => {
  render(<AppShell crumbs={[{ label: "Vault" }]} onHome={vi.fn()}><h1>Vault</h1></AppShell>);
  fireEvent.click(screen.getByRole("link", { name: /skip to content/i }));
  expect(screen.getByRole("main")).toHaveFocus();
});

// ArtifactReport
it("labels the dependency table", () => {
  render(<ArtifactReport artifact={artifactFixture} onSelectOpportunity={vi.fn()} />);
  fireEvent.click(screen.getByText(/3 declared dependencies/i));
  expect(screen.getByRole("table", { name: /declared dependencies/i })).toBeVisible();
});

// ExcavationScreen
it("throttles the live announcement without delaying the visible counts", () => {
  vi.useFakeTimers();
  const { rerender } = render(<ExcavationScreen state={{ kind: "running" }} progress={{ phase: "discovering", filesFound: 10, totalFiles: 0, bytesFound: 100, elapsedMs: 1 }} onRetry={vi.fn()} />);
  rerender(<ExcavationScreen state={{ kind: "running" }} progress={{ phase: "discovering", filesFound: 20, totalFiles: 0, bytesFound: 200, elapsedMs: 2 }} onRetry={vi.fn()} />);
  expect(screen.getByText(/20 found/)).toBeVisible();
  act(() => vi.advanceTimersByTime(500));
  expect(screen.getByRole("status")).toHaveTextContent(/20 found/);
});
```

- [ ] **Step 2: Run and confirm failure**

Run: `npx vitest run tests/frontend/AppShell.test.tsx tests/frontend/ArtifactReport.test.tsx tests/frontend/ExcavationScreen.test.tsx`

Expected: FAIL — main does not receive focus, table has no accessible name, no throttled status.

- [ ] **Step 3: Implement**

- `AppShell`: skip link `onClick` prevents default, focuses `main` (`tabIndex={-1}`), and sets the hash.
- `.sr-only` utility:

```css
.sr-only {
  position: absolute; width: 1px; height: 1px; padding: 0; margin: -1px;
  overflow: hidden; clip: rect(0, 0, 0, 0); white-space: nowrap; border: 0;
}
```

- Dependency table: `<caption className="sr-only">Declared dependencies</caption>`.
- `useThrottledValue`:

```ts
export function useThrottledValue<T>(value: T, intervalMs: number): T {
  const [throttled, setThrottled] = useState(value);
  const lastRef = useRef(0);
  useEffect(() => {
    const elapsed = Date.now() - lastRef.current;
    if (elapsed >= intervalMs) {
      lastRef.current = Date.now();
      setThrottled(value);
      return;
    }
    const timer = window.setTimeout(() => {
      lastRef.current = Date.now();
      setThrottled(value);
    }, intervalMs - elapsed);
    return () => window.clearTimeout(timer);
  }, [value, intervalMs]);
  return throttled;
}
```

- Use it only for the hidden scan status text; visible counts stay immediate.
- Ensure focus-visible outlines remain on all controls; add them for chips, TOC links, and section toggles.
- Confirm `aria-current` on breadcrumbs, `aria-pressed` on chips, `aria-expanded` on disclosures, and `aria-live` on export/preference statuses.
- Ensure the delete dialog returns focus to the triggering Delete button on Cancel; add a test if the focus assertion is not already covered in Task 3.

- [ ] **Step 4: Verify**

Run: `npx vitest run tests/frontend/AppShell.test.tsx tests/frontend/SourceConsent.test.tsx tests/frontend/ExcavationScreen.test.tsx tests/frontend/ArtifactReport.test.tsx`

Expected: PASS.

---

## Task 12: Performance pass

**Files:**
- Modify: `src/features/artifact/ArtifactReport.tsx`
- Modify: `src/features/artifact/FindingCard.tsx`
- Modify: `src/features/home/HomeScreen.tsx`
- Test: `tests/frontend/ArtifactReport.test.tsx`
- Test: `tests/frontend/HomeScreen.test.tsx`

- [ ] **Step 1: Confirm the bounds**

- Evidence index is built once per artifact with `useMemo`.
- Finding classification and severity counts are `useMemo` over filtered findings.
- Vault and finding searches use `useDeferredValue`.
- Finding and dependency lists render at most 50 rows until “Show more”.
- `FindingCard` is wrapped in `memo`, with `finding` and `evidenceById` as the only props; the map is stable across filter typing, so cards outside the filter result do not re-render.

- [ ] **Step 2: Add a bounded-render regression test**

The 60-finding cap test from Task 7 is the regression test. Add a vault test with 300 artifacts that asserts only the filtered list is rendered (the vault intentionally lists all; if this is slow, do not paginate in this phase — document it as a limitation).

- [ ] **Step 3: Verify**

Run: `npx vitest run tests/frontend/ArtifactReport.test.tsx tests/frontend/HomeScreen.test.tsx`

Expected: PASS.

---

## Task 13: Documentation, full verification, and final report

**Files:**
- Modify: `README.md`
- Modify: `docs/ARCHITECTURE.md`
- Modify: `docs/SECURITY.md`
- Modify: `docs/ENGINEERING-AUDIT.md`

- [ ] **Step 1: Update documentation**

- Command list: seven → ten (`export_artifact_markdown`, `get_preferences`, `save_preferences`).
- Export guarantees: artifact UUID only, stored redacted artifact, native save dialog, no network, file name only returned.
- Settings: stored in `preference` key/value table; no migration; device-local.
- UX: shell, vault states, truthful scan progress, report TOC/filters/evidence.
- Accessibility: skip link, focus management, live regions, reduced motion.
- Keep the existing security claims accurate; do not claim certification.

- [ ] **Step 2: Run the full gate**

```bash
cargo fmt --check --manifest-path src-tauri/Cargo.toml
cargo clippy --manifest-path src-tauri/Cargo.toml --all-targets -- -D warnings
cargo test --manifest-path src-tauri/Cargo.toml
npm run typecheck
npm run lint
npm test
npm run build
```

- [ ] **Step 3: Handle failures honestly**

- Fix formatting, Clippy, type, lint, test, and build failures.
- If Application Control blocks a compiled test binary, record the exact error and state that those tests did not execute. Do not mark them passed.
- Re-run the failed command after any fix.

- [ ] **Step 4: Manual workflow check**

If the app can launch on this host, run `npm run tauri dev` and verify:

1. Vault loads, search/sort work, empty and error states are reachable.
2. Consent validates and chips update the textarea.
3. A scan shows only reported phases and real counts.
4. Report summary, TOC, collapse, filters, and evidence details work by keyboard.
5. Export writes a Markdown file to a chosen path; cancel writes nothing.
6. Settings persists after a restart and reduced motion removes transitions.

If the app cannot launch because of host policy, say so explicitly in the report.

- [ ] **Step 5: Deliver the final report**

Include: UX improvements, screens/components changed, accessibility findings, performance changes, executed test results with counts, unexecuted checks with reasons, and remaining design limitations.

---

## Self-Review Notes

- **Spec coverage:** every numbered design section maps to a task (shell 2, vault 2-3, consent 4, progress 5, report 6-7, evidence 8, export 9, settings 10, accessibility 11, performance 12, verification 13).
- **No migration:** preferences reuse the existing table; summary counts are query-only.
- **No commit steps:** intentionally omitted per the user's standing instruction.
- **Type consistency:** `evidenceById` is always `Map<string, EvidenceDto>`; `findingCount` / `highSeverityCount` are the only new summary fields; preferences use `defaultExclusions` / `reduceMotion` in TypeScript and `default_exclusions` / `reduce_motion` on disk.
