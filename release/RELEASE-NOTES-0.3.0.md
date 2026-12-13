# RE.LIC 0.3.0 release notes

**Release type:** first public Windows preview (unsigned)

**Supported platform:** Windows 10/11 x64 with the Microsoft Edge WebView2
Runtime. No macOS or Linux bundle is configured or validated.

0.3.0 is the first version published as a downloadable installer. It contains
everything described in the [0.2.0 notes](RELEASE-NOTES-0.2.0.md), which was
never published as a binary, plus the work below.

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
| `npm test` | Linux | pass, 141 tests in 12 files |
| `npm run build` | Linux | pass |
| `npm audit --omit=dev --audit-level=moderate` | Linux | 0 vulnerabilities |
| `npm audit --audit-level=high` | Linux | pass (12 moderate, all in the WebdriverIO dev tooling) |
| `cargo fmt --check`, `cargo clippy --all-targets -D warnings` | Linux | pass |
| `cargo test --all-targets` | Linux | pass, 176 tests |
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
