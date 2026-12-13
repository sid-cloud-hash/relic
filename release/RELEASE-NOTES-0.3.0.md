# RE.LIC 0.3.0 release notes

**Release type:** first public Windows preview (unsigned)

**Supported platform:** Windows 10/11 x64 with the Microsoft Edge WebView2
Runtime. No macOS or Linux bundle is configured or validated.

0.3.0 is the first version published as a downloadable installer. It contains
everything described in the [0.2.0 notes](RELEASE-NOTES-0.2.0.md), which was
never published as a binary, plus the work below.

## Health check focus

0.3.0 repositions RE.LIC as a local code health check for apps built quickly
with AI coding tools, and makes the report lead with what needs fixing.

### Findings

- **Leaked credentials are findings now.** Each file with credential-shaped
  values gets its own finding (High for code, config and real `.env` files;
  Medium for docs and tests), linked to redacted evidence. Only the location
  and a `[REDACTED]` marker are ever stored or shown.
- More key formats are recognised (Stripe, OpenAI, Anthropic, Supabase,
  `SECRET_KEY`-style names, quoted JSON keys, connection-string passwords,
  Dockerfile `ENV`/`ARG`), and placeholders in `.env.example`, sample and
  template files or documented example keys are no longer flagged.
- New risk checks: server secrets exposed to the browser through
  `NEXT_PUBLIC_`/`VITE_`/`REACT_APP_`/`EXPO_PUBLIC_` names, SQL built from
  strings, shell injection, wildcard CORS (High with credentials), unsafe
  deserialization, debug mode or disabled TLS checks, and `.env` files that
  `.gitignore` does not cover.
- Fewer false alarms: Next.js, SvelteKit, Remix and Expo route files, `@/`
  path aliases and Python package imports no longer count as unused; tooling
  packages are not reported as unused dependencies; `literal_eval`,
  `model.eval()`, text inside strings and test files no longer match code
  evaluation; unused modules are grouped into one finding.
- Next.js route handlers and more FastAPI decorators are counted in the API
  surface; Supabase, Firebase, Drizzle, Stripe, OpenAI, Anthropic, Clerk and
  NextAuth are recognised in the stack.
- Severities rebalanced: unpinned dependencies are Low, code evaluation is
  Medium. Findings have direct titles instead of a repeated disclaimer.

### Interface

- Plain wording throughout: Scan a folder, Saved reports, Health report,
  Summary and Fix-it plan. Opportunity ideas move to a collapsed
  "Product ideas (experimental)" section at the end.
- The report opens with security (leaked credentials first), then testing,
  dependencies and maintainability. Leaked credentials cap the health score.
- Rescan from any saved report or the report header; a partial-scan banner;
  clearer errors, with Retry hidden where it cannot help.
- Accessibility: control borders meet 3:1 contrast, focus is kept after
  deleting a report and in the idea map drawer, and scan progress is
  announced less often. Long lists page in groups of 50.

### Security hardening

- Credentials inside dependency URLs (for example
  `git+https://token@host/...`) are redacted before storage, display and
  export, and storage rejects any that slip through.
- A `.git` pointer file that names a network share, an absolute path or a
  parent folder is rejected before any file access, so scanning a downloaded
  repository cannot make Windows contact another machine.
- Evidence previews are withheld for any file with a credential finding, and
  private-key blocks and quoted secret keys are masked.
- Markdown exports escape repository text, so a crafted dependency name cannot
  become a link, image or HTML.
- The startup log is written only under the app data folder; scan limits also
  apply inside a single very large folder; a preview must come from the
  folder that was scanned.
- Release provenance attestation runs only for version tags.

## Added since 0.2.0

### Report and resurrection

- Readiness overview for each opportunity: a 0–100 readiness score with the
  signals behind it, a step-by-step runbook linked to evidence paths, and a
  specification prompt you can copy.
- Interactive opportunity graph with a bounded evidence drawer.
- Rescan comparison: scanning the same folder again shows what changed since
  the previous scan (findings added and resolved, dependencies added and
  removed, and changed project metrics), using a stored source history rather
  than the folder path.

### Scanning

- Drag and drop a folder onto the window to start a scan. The path is staged in
  Rust; the renderer only receives an opaque token.
- Scan progress is delivered over a channel, so the window needs no event or
  filesystem permissions at all.
- Rescan a saved artifact from the vault.

### Interface

- Light and dark themes (or follow the system), stored with the other local
  settings.
- Refined report styling built on shared design tokens.
- A background scan that finishes no longer moves you away from the screen you
  are on.

### Startup and release engineering

- If the app cannot start (for example, the vault cannot be opened), Windows
  shows a native error dialog and a path-free line is written to
  `relic-startup.log` in the app data folder.
- The release job builds the NSIS installer and a portable ZIP, writes
  `SHA256SUMS.txt`, verifies the ZIP contents and checksums before upload,
  attaches CycloneDX SBOMs for the npm and Rust dependencies, and records
  build provenance for tagged releases. For a version tag, the files are
  attached to that tag's GitHub release automatically.
- Pull requests build the installer, install it silently and check that the
  installed executable matches the build and opens a window.
- CI runs `npm audit` and `cargo audit` on every change.
- Version numbers in `package.json`, `tauri.conf.json` and `Cargo.toml` must
  match the tag, or the release job stops.

### Fixes

- The vault summary query read six of the seven columns it selects, so the Rust
  crate did not compile on the 0.2.0 gap-closure branch. Fixed, together with
  three Clippy errors.
- Installer and portable checksum manifests now list the files that actually
  sit beside them.
- Rust dependencies updated to versions with published security fixes:
  cookie, serde_json, url, tokio, and rusqlite 0.44 with its newer bundled
  SQLite. `cargo audit` now reports no vulnerabilities.

### Licence

- RE.LIC is now open source under the MIT License, replacing the earlier
  evaluation-only notice.

## Upgrade and data retention

- The database schema upgrades additively (migration 0004 adds source history).
  Existing artifacts are kept.
- Uninstalling removes the program, not the database in
  `%APPDATA%\com.relic.app\relic.sqlite`.
- Downgrading to an earlier version is not supported: a vault created by a
  newer schema is rejected at startup rather than modified.

## Verification

Checked on the combined source before release:

| Check | Where | Result |
| --- | --- | --- |
| `npm run typecheck`, `npm run lint` | Linux | pass |
| `npm test` | Linux | pass, 161 tests in 12 files |
| `npm run build` | Linux | pass |
| `npm audit --omit=dev --audit-level=moderate` | Linux | 0 vulnerabilities |
| `npm audit --audit-level=high` | Linux | pass (moderate findings only, all in the WebdriverIO dev tooling) |
| `cargo fmt --check`, `cargo clippy --all-targets -D warnings` | Linux | pass |
| `cargo test --all-targets` | Linux | pass, 201 tests |
| Rust checks, installer build and installed-start check | Windows (CI) | see the pull request and release run |

Not executed:

- **WebdriverIO E2E.** GitHub-hosted Windows runners run elevated, and WebView2
  150+ ignores the debugging port for elevated processes, so `tauri-driver`
  cannot start a session there. It needs a non-elevated interactive Windows
  host.
- **Code signing.** No certificate is configured; see
  [docs/RELEASE-POLICY.md](../docs/RELEASE-POLICY.md).

## Install

Download `RELIC-0.3.0-windows-x64-setup.exe` and `SHA256SUMS.txt` from the
GitHub release, then follow [QUICKSTART.md](QUICKSTART.md). Windows SmartScreen
warns because the installer is unsigned: choose **More info → Run anyway**.

## Known limitations

See [../README.md](../README.md#known-limitations). The most important are the
unsigned installer, no auto-update, and no automated end-to-end UI run.
