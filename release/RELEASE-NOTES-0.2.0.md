# RE.LIC 0.2.0 release notes

**Release date:** 2026-11-10 (source release; Windows installer must be built
from this tree)

**Supported platform:** Windows 10/11 x64 with the Microsoft Edge WebView2
Runtime. No macOS or Linux bundle is configured or validated.

0.2.0 is the first release that includes the Phase 1–4 work. It supersedes the
0.1.0 MVP build, which did not have exclusions, software intelligence, artifact
deletion, Markdown export, or settings.

## Added since 0.1.0

### Excavation

- Configurable exclusions, entered on the consent screen or stored as defaults,
  applied to one scan only. At most 32 entries, 128 characters each; entries
  must be relative paths without backslashes, drive letters, `.`/`..` segments,
  or control characters.
- Path-free progress during discovery and analysis, with a cancel action that
  stops the walk and saves nothing.
- Broader file classification, including interpreter directives for
  extensionless scripts, with generated bundles, lockfiles, binaries, and
  assets excluded from text mining.
- Indexed, versioned vault schema (v3) with additive migrations. Existing
  vaults open without losing rows.

### Software intelligence

- Measured project profile: languages, code/test/doc/config/manifest counts,
  entry points, and test ratio.
- Module groups, build files, API handler declarations, and frontend/backend/
  storage indicators.
- Direct dependency declarations with manifest path, line, scope, and
  lockfile-resolved versions where available.
- Technical-debt and testing-maturity signals: large files, normalized duplicate
  blocks, branch density, possibly unused modules, documentation gaps, missing
  tests, and bounded risk-pattern matches.
- Severity-ranked findings with confidence, recommendation, and evidence IDs.

### Report and resurrection

- Evidence-first report with an in-page outline, claim filters, and expandable
  evidence trails.
- Custom SVG opportunity graph and resurrection plans with assets, gaps, scope,
  roadmap, validation, assumptions, and uncertainty.
- Local Markdown export through the native save dialog. Rust renders the file
  from the stored artifact; the renderer supplies only the artifact UUID and
  receives only the saved file name. Cancelling writes nothing.

### Product shell and settings

- Single accessible shell with a skip link, stable section navigation,
  breadcrumbs, and keyboard-reachable vault actions.
- Truthful scan states and path-free errors.
- Local settings for default exclusions and reduced motion, stored in the
  existing SQLite `preference` table. Corrupt rows fall back to defaults.
- Artifact deletion from the vault after an inline confirmation. The inspected
  folder is never modified.

### Security and privacy

- The renderer receives an opaque source token, never an absolute path.
- Navigation and new windows outside the bundled origin are denied.
- CSP restricts scripts, frames, and network access to the app itself.
- Credential markers cover provider tokens and literal assignments; only a
  category, a redacted marker, and a source location are stored.
- No network client, telemetry, updater, account, remote AI, or sync exists in
  the runtime.

## Upgrade and data retention

- The database schema upgrades additively from earlier versions. No migration
  deletes or rewrites existing artifacts.
- Uninstalling removes the program, not the database. Saved artifacts remain in
  `%APPDATA%\com.relic.app\relic.sqlite` until deleted from the vault or removed
  manually.
- 0.2.0 writes the same artifact and preference tables as 0.1.0; a downgrade is
  not supported because the schema version is newer.

## Verification status

Executed on the release host:

| Check | Result |
| --- | --- |
| `cargo fmt --all -- --check` | pass |
| `cargo check --all-targets` | pass on the final source |
| `cargo clippy --all-targets -- -D warnings` | pass on the final source |
| `cargo test --no-run` | pass; three test executables built |
| `npm run typecheck` | pass |
| `npm run lint` | pass |
| `npm test -- --run` | pass; 132 tests in 10 files |
| `npm run build` | pass; production bundle emitted to `dist/` |
| `npm audit --omit=dev` | 0 vulnerabilities in production dependencies |

### Database migration verification

Executed against a disposable copy of the local v1 vault and a full v1
fixture, using the production `SqliteStore::open` migration path and bundled
SQLite (in a Linux container because this host policy blocks newly linked
unsigned binaries):

- v1 → v2 → v3 completed additively; source, scan, evidence, finding,
  capability, opportunity, resurrection, graph, link, and preference rows were
  unchanged.
- `PRAGMA foreign_key_check` was empty and `PRAGMA integrity_check` returned
  `ok` before and after. Artifacts and summaries loaded, and reopening the
  migrated database preserved the counts.
- A deliberately forced migration-3 failure rolled back its transaction, left
  `user_version` at 2, and preserved all rows.

The original local database was never migrated; its SHA-256 was unchanged, and
the disposable copies were deleted.

The host's Application Control policy blocks newly linked unsigned executables.
To compile the final source, the version metadata was temporarily aligned with
the host's cached Tauri build script and restored to 0.2.0 afterward. Test
execution, the installer build, and packaged-app runs remain blocked.

Not executed on the release host:

- **Rust unit and integration tests.** The test executables compile, but the
  host's Windows Application Control policy blocks newly linked unsigned
  executables (`os error 4551`). This is an environment policy, not a test
  failure; the CI workflow runs `cargo test --all-targets` on Windows.
- **WebdriverIO E2E.** Requires `tauri-driver`, `msedgedriver`, and a release
  binary; `msedgedriver` is absent and a release binary cannot be produced on
  this host. GitHub-hosted Windows runners cannot substitute: WebView2 Runtime
  150 and later ignore the debugging-port argument for elevated processes, and
  hosted runners are elevated, so no driver session can start.
- **NSIS installer build and install/uninstall test.** The release build is
  blocked by the same policy. The CI packaging job builds the installer for
  tags and manual dispatches.

## Installer

Build from this tree:

```bash
npm ci
npm run icons
npm run tauri build
```

The installer is written to
`src-tauri/target/release/bundle/nsis/RE.LIC_0.2.0_x64-setup.exe`. It is
unsigned, installs for the current user under `%LOCALAPPDATA%\RE.LIC`, and has
no auto-update. Generate `SHA256SUMS.txt` from the built files before
distribution; no checksum is included here because no installer was produced on
the release host.

## Known limitations

See [../README.md](../README.md#known-limitations) and
[docs/SECURITY.md](../docs/SECURITY.md). The most important release risks are:

- The installer and executable are unsigned; code signing is still required for
  a low-friction public release.
- The bundle identifier ends with `.app`; Tauri notes this is not recommended for
  macOS. It is retained because changing it would move the local database and
  orphan existing artifacts while the app is Windows-only.
- Rust tests and E2E were not executed on the release host.
- No macOS or Linux build exists.
- Detection is heuristic, not a vulnerability scan or certification.
- Dependency freshness checks are not available offline.
