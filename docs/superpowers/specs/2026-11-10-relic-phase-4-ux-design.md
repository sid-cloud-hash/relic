# RE.LIC Phase 4 — UX, Accessibility, and Product Refinement

Status: approved in chat on 2026-11-10. This file records the approved design
so implementation and verification can be checked against it.

Scope: the full-scope option — refine every existing journey and add local-only
Markdown report export plus a small Settings surface persisted in the existing
`preference` table. No network, no telemetry, no cloud sync.

## 1. Context

RE.LIC is a local-first Tauri desktop application. The renderer talks to a
fixed set of IPC commands; the Rust process owns all filesystem access, the
SQLite store, and the scan pipeline. The renderer never receives an absolute
path, file content, or a raw secret value.

Phase 4 changes presentation, navigation, accessibility, and two bounded
product surfaces. It does not change the discovery, detection, intelligence, or
persistence models, and it does not add a migration.

## 2. Goals and non-goals

### Goals

- Make every core journey explicit: launch → choose folder → configure
  exclusions → scan → understand progress → inspect report → review evidence →
  export → review earlier scans.
- Give the vault enough hierarchy, search, and state handling to work as the
  product home.
- Make scan progress truthful and understandable at a glance.
- Turn the report from one long wall into a navigable document with an
  executive summary, filtering, and readable evidence.
- Remove raw identifiers from user-facing evidence.
- Add a local-only Markdown export that cannot be used to write arbitrary
  content or paths from the renderer.
- Add minimal Settings (default exclusions, reduced motion) persisted locally.
- Improve keyboard access, focus behavior, live announcements, and reduced
  motion.
- Remove measurable rendering waste without changing behavior.

### Non-goals

- No network requests, telemetry, analytics, crash reporting, or external AI.
- No Supabase or other remote sync.
- No new database migration and no destructive schema change.
- No router dependency; the existing view state machine is extended.
- No PDF, HTML, JSON, or DOCX export in this phase.
- No removal or silent replacement of an existing feature, including demo mode,
  partial-scan reporting, redaction, cancellation, or the evidence trail.
- No broad visual redesign of working screens for its own sake.

## 3. Current-state findings

1. `AppShell` has no navigation, skip link, or Settings entry. The five-view
   state machine has no breadcrumb or wayfinding beyond the page heading.
2. The vault lists raw ISO timestamps and offers no search, sort, counts,
   loading state, or distinct empty and error states. Delete is an inline
   two-step control inside each row.
3. The scan screen advances five decorative stages on a 700 ms timer while the
   backend already emits phase, file counts, bytes, and elapsed time. Slow work
   and stalled work look the same.
4. The report renders fourteen sections in one column. Its sidebar is not an
   active table of contents, findings cannot be filtered, and long sections
   cannot be collapsed.
5. Evidence lookups are linear per identifier, and graph and resurrection
   surfaces show raw evidence UUIDs instead of locations.
6. There is no report export and no settings surface. The `preference` table
   exists in the initial schema but is unused.
7. There is no reduced-motion handling beyond the browser default.

## 4. Design

### 4.1 App shell and navigation

- Add a skip link as the first focusable element, targeting `#main`.
- Render `<header>`, `<nav>`, `<main id="main">`, and a footer note.
- Brand control returns to the vault.
- A breadcrumb trail reflects the current view:
  - Vault
  - Vault → Settings
  - Vault → Scan
  - Vault → Consent
  - Vault → `<source name>`
  - Vault → `<source name>` → `<plan title>`
- The final crumb carries `aria-current="page"`. Crumbs are buttons, because
  navigation is state-based rather than URL-based.
- Settings is a header control with an accessible name.
- The existing “focus the `h1` on view change” behavior is preserved and
  extended so the breadcrumb does not steal focus.

### 4.2 Vault dashboard

- Summary row: artifact count, most recent scan date, partial-scan count.
- Search by source name with `useDeferredValue`.
- Sort by newest, name, or status.
- Each artifact row shows:
  - source name and friendly date (locale format, absolute time in `title`)
  - status badge (`complete`, `partial`, `empty`)
  - total finding count and high-severity count when greater than zero
- Distinct states:
  - loading: skeleton rows and `aria-busy`
  - empty: explanation plus a primary scan action
  - error: an alert with Retry; the previous list is not silently discarded
  - filtering with no matches: a separate “no matches” message
- Delete uses a focus-managed inline confirmation with
  `role="alertdialog"`, a labelled description, initial focus on the safe
  action, and a live confirmation after removal.
- `findingCount` and `highSeverityCount` are added to the vault summary DTO.
  They are computed in the existing summary query with correlated subqueries,
  so no migration is required and no per-row round trip is introduced.

### 4.3 Consent and exclusions

- Validate exclusions while typing and on blur:
  - maximum 32 entries
  - non-empty after trimming
  - no control characters
  - bounded entry length
- Show `aria-invalid`, `aria-describedby`, and a specific message.
- Disable the scan action while the entries are invalid; focus the first
  invalid field if submission is attempted from the keyboard.
- Offer common exclusion chips (`node_modules`, `.git`, `dist`, `build`,
  `target`, `.venv`, `vendor`). Activating a chip adds or removes the entry
  without creating duplicates.
- Pre-populate the field from Settings defaults once, without overwriting a
  value the user has already edited.
- Keep the statement that the folder and its contents stay on the device, and
  point to Settings for default exclusions.
- Keep the native picker as the only way to select a source.

### 4.4 Scan progress

- Remove the independent stage timer.
- Derive presentation from the reported phase:
  - `discovering`: indeterminate progress, files found, bytes seen, elapsed
  - `analyzing`: determinate progress from `filesFound / totalFiles`, with
    counts, bytes, and elapsed
- Show a two-item phase list whose active item follows the reported phase.
  The analyzing item never claims completion before the command returns.
- Use `role="progressbar"` with `aria-valuemin`, `aria-valuemax`,
  `aria-valuenow` when determinate, and `aria-valuetext`.
- Put the changing summary in a polite live region and throttle updates so a
  fast scan does not flood assistive technology.
- Preserve Cancel and the existing error copy and Retry/Choose-folder actions.

### 4.5 Report

Preserve every existing section heading. Add:

- **Executive summary** before the sections:
  - severity counts (high, medium, low, info)
  - claim-type mix
  - top three recommendations
  - scan date, status, and a partial-scan explanation when relevant
- **Table of contents** in the sticky sidebar with section counts and the
  active section highlighted via `IntersectionObserver`. Links use
  `scroll-margin-top` so the heading is not hidden.
- **Collapsible sections** using buttons with `aria-expanded` and
  `aria-controls`. Findings and recommendations start expanded; long inventories
  start collapsed. Following a table-of-contents anchor expands its section
  before scrolling.
- **Findings controls**: severity filter chips, text search, severity sort, a
  polite result count, and a filter-empty state. Filtering does not mutate the
  artifact.
- **Dependency inventory**: name search, direct-only filter, result count, a
  table caption, and `scope` on headers.
- The report stays readable at 900 px and below with the existing responsive
  breakpoint.

### 4.6 Evidence

- Build one `Map<evidenceId, EvidenceDto>` with `useMemo` and use it for every
  lookup.
- Each finding keeps its disclosure control and gains a readable evidence
  detail: `relativePath:lineStart–lineEnd`, observation, confidence, redaction
  state, and rule ID.
- Evidence references in the opportunity graph and resurrection plan use the
  readable location and observation, never a bare UUID.
- Resurrection plans gain previous/next navigation within the plan list.
- If an evidence ID is missing, render an explicit “evidence unavailable”
  message rather than an empty row.

### 4.7 Local Markdown export

- A new command `export_artifact_markdown(artifact_id: String)`.
- The renderer sends only an artifact UUID. It never sends report content, a
  file name, or a destination path.
- Rust loads the stored artifact, renders Markdown from the redacted domain
  model, opens the native save dialog, and writes only to the user-chosen path.
- Cancelling the dialog returns no outcome and writes nothing.
- The default file name is derived from the source name, with control
  characters, path separators, and reserved characters removed and the length
  capped. The dialog adds a Markdown filter.
- The command returns only the saved file name, not the full path. The UI
  announces “Report exported as `<name>`” in a status region.
- Markdown contains: title, scan metadata, status/limitations, executive
  summary, findings grouped by severity with recommendations and evidence
  locations, capabilities, opportunities, dependencies, resurrection plans,
  and the existing “cannot verify” limitations.
- The renderer is a pure function in Rust with unit tests. It must never emit a
  raw secret; it only sees the stored redacted artifact.
- The export is local-file-only. No network request is made.

### 4.8 Settings

- New `settings` view reachable from the header and the vault.
- Fields:
  - default exclusions, using the same validation and chips as consent
  - reduced motion
- New commands:
  - `get_preferences() -> PreferencesDto`
  - `save_preferences(preferences: PreferencesDto)`
- Persistence uses the existing `preference` table:
  - `default_exclusions`: JSON array of strings
  - `reduce_motion`: `"true"` or `"false"`
- Rust validates:
  - key allowlist only
  - at most 32 exclusions
  - each exclusion trimmed, non-empty, relative only (no backslashes, drive
    letters, or `.`/`..` segments), at most 128 characters, no control
    characters
  - total serialized exclusions at most 8 KiB
- Missing or unreadable values fall back to empty exclusions and motion
  enabled. Corrupt data never blocks the app.
- Saving announces success through a status region and does not navigate away.
- Reduced motion applies a root data attribute. CSS also honors
  `prefers-reduced-motion: reduce`.
- Settings copy states that preferences stay on this device.

### 4.9 Accessibility

- One `h1` per view; heading order stays sequential.
- Landmarks and a skip link.
- `aria-current="page"` on the active crumb.
- Disclosure controls use buttons with `aria-expanded` and `aria-controls`.
- Filter chips use `aria-pressed`.
- Tables have captions, header `scope`, and visible or screen-reader labels for
  icon-only controls.
- Live regions:
  - scan progress, polite and throttled
  - scan failure, assertive
  - export result and preference save, polite
  - filter result counts, polite
- Focus:
  - view change focuses the `h1`
  - delete confirmation focuses the cancel action and returns focus on close
  - export success leaves focus on the export control
  - invalid consent submission focuses the first invalid control
- Visible `:focus-visible` styling on every interactive element.
- Reduced motion disables non-essential transitions and graph movement.
- The graph keeps keyboard-operable node buttons and `aria-pressed`.

### 4.10 Performance

- One memoized evidence index.
- Deferred search inputs.
- Cap initial rendering for large finding and dependency sets at 50 with a
  “Show more” control; counts always reflect the full filtered set.
- Apply `React.memo` only where profiling or obvious prop stability justifies
  it.
- Derive counts and filtered lists with `useMemo`; do not duplicate state.
- Keep artifact loading on demand; the vault continues to list summaries only.
- No synchronous filesystem or database work in the renderer.

## 5. IPC, DTO, and persistence contracts

### New commands

| Command | Input | Output | Notes |
| --- | --- | --- | --- |
| `export_artifact_markdown` | `artifact_id: String` | `Option<String>` (saved file name) | Native save dialog; `None` on cancel |
| `get_preferences` | none | `PreferencesDto` | Defaults on missing/corrupt values |
| `save_preferences` | `PreferencesDto` | `()` | Validated allowlist; no arbitrary keys |

The command count rises from seven to ten and stays fixed.

### DTO changes

- `ArtifactSummaryDto` gains `findingCount: u32` and
  `highSeverityCount: u32`.
- New `PreferencesDto` with `defaultExclusions: Vec<String>` and
  `reduceMotion: bool`.
- No existing field is removed or renamed.

### Persistence

- `list_artifact_summaries` gains two correlated count subqueries.
- New `SqliteStore` methods read and write the two allowed preference keys in
  one transaction.
- `ArchaeologyService` exposes preferences through the existing store mutex.
- No migration and no change to artifact tables.

## 6. State matrix

| Surface | Loading | Empty | Error | Success |
| --- | --- | --- | --- | --- |
| Vault | skeleton + `aria-busy` | scan call to action | alert + Retry | list with counts |
| Consent | picker pending | no folder chosen | validation message per field | scan enabled |
| Scan | reported phases + progress | not applicable | existing alert + Retry | report opens |
| Report | fetching state | empty sections keep explicit copy | load error + back to vault | sections and summary |
| Export | “Exporting…” disabled control | not applicable | status alert | “Report exported as …” |
| Settings | loading state | defaults shown | save error alert | saved status |

## 7. Testing

### Rust

- Summary counts reflect findings and high-severity findings, including v3
  defaults.
- Preference round-trip in an in-memory store; defaults when absent; corrupt
  values fall back safely.
- Preference validation rejects too many entries, over-long entries, control
  characters, and excess payload size.
- Markdown renderer covers metadata, summary, findings, evidence locations,
  limitations, and the fixed redaction marker.
- Markdown renderer never contains a fixture secret value.
- File-name sanitization removes separators and control characters and caps
  length.

### Frontend

- Vault: loading, empty, error, search, sort, status badges, counts, delete
  focus flow.
- Consent: invalid entries block scanning, chips toggle without duplicates,
  defaults pre-populate once.
- Scan: phase text comes from events; no timer-driven stage completion; the
  progressbar exposes valid ARIA values.
- Report: existing fourteen headings remain; executive summary counts; severity
  filter and search; filter-empty state; TOC active state; collapse controls;
  evidence detail; readable graph and resurrection references.
- Export: success, cancel, and error announcements.
- Settings: load, save, validation, reduced-motion attribute.
- Shell: skip link, landmarks, `aria-current`.

### Existing tests

- Preserve existing assertions unless the approved design deliberately changes
  structure. Update the report heading expectation only to add new headings,
  never to drop the original fourteen.

## 8. Iterations and verification

### Iteration 1

Shell, breadcrumbs, skip link, vault states/search/counts, consent validation
and chips, truthful scan progress.

### Iteration 2

Report summary, TOC, collapse, filters, evidence detail, graph/resurrection
labels, Markdown export, Settings.

### Iteration 3

Accessibility pass (keyboard traversal, focus, live regions, table semantics,
reduced motion, contrast), performance pass, regression sweep, and only
measured refinements.

### Verification commands

- `cargo fmt --check --manifest-path src-tauri/Cargo.toml`
- `cargo clippy --manifest-path src-tauri/Cargo.toml --all-targets -- -D warnings`
- `cargo test --manifest-path src-tauri/Cargo.toml`
- `npx tsc --noEmit`
- `npm run lint`
- `npm test`
- `npm run build`

If host Application Control blocks a freshly built integration-test binary, the
report must state that the binary was blocked and must not claim it ran.

## 9. Risks and limitations

- The vault summary query gains two subqueries. If it measurably slows a large
  vault, the counts are removed rather than introducing pagination.
- Export is plain Markdown. Styling and embedded images are out of scope.
- Settings are device-local and intentionally minimal.
- The renderer still holds a loaded artifact in memory. Large artifacts can
  still be heavy; this phase caps rendered lists but does not stream a report.
- Native save-dialog blocking behavior follows the existing picker pattern.
  The command runs off the main thread.
- No security guarantee is weakened: no new path or content input crosses IPC,
  and no network surface is added.

## 10. Acceptance criteria

- All core workflows remain functional, including demo mode, cancellation,
  partial scans, redaction, and evidence trails.
- Loading, empty, error, and success states are explicit on every major
  surface.
- The report keeps all existing sections and adds a usable summary and
  navigation.
- Evidence references are human-readable; no raw UUID is shown.
- Markdown export writes only a stored, redacted artifact to a user-chosen
  local path.
- Settings persist locally and apply to consent and motion.
- Keyboard access, focus visibility, announcements, and reduced motion are
  improved and verified.
- Large scan results remain responsive through capped rendering and memoized
  lookup.
- No existing feature is silently removed.
- The final report lists executed verification, honestly reports anything that
  could not run, and does not claim certification or a penetration test.
