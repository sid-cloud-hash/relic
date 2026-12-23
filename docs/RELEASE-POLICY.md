# RE.LIC release policy

This document records the distribution and verification terms for RE.LIC. It is
deliberately conservative until a signed and update-capable release exists.

## Current distribution position

RE.LIC v0.3.0 is an **unsigned Windows prerelease**:

- The NSIS installer and standalone executable are not Authenticode-signed.
- Windows SmartScreen may warn on first launch.
- There is no auto-update mechanism and no update-signing key.
- The only supported installation path is the NSIS package built from this
  repository for Windows 10/11 x64.

An unsigned build must not be described as a stable public v1.0.0 release. The
installer and executable are the primary supply-chain risk until signing and
reproducible release provenance are in place.

## v1.0.0 release gates

A v1.0.0 tag requires all of the following evidence:

1. The exact tagged SHA passes renderer typecheck, lint, tests, and production
   build in CI.
2. The exact tagged SHA passes Rust formatting, Clippy with warnings denied,
   Rust tests, and the NSIS package job in CI.
3. The packaged installer is installed and launched on a clean Windows 10/11
   x64 machine, and the demo journey and one real-folder scan complete.
4. The WebdriverIO E2E journey runs against the release binary.
5. `npm run audit` and `cargo audit` report no unresolved
   high/critical advisories; any accepted advisory is recorded with an owner
   and expiry.
6. `LICENSE` is present and the README license section points to it.
7. The installer and executable are Authenticode-signed, or the release is
   explicitly published as an unsigned preview with the warning above.
8. SBOM files and SHA-256 checksums are attached to the release.
9. The release notes state the update policy and the database/schema
   compatibility policy.

## Temporary development dependency override

The December 2026 advisory [GHSA-wp8c-jm64-5g84](https://github.com/advisories/GHSA-wp8c-jm64-5g84)
affects the HTML parser used by the renderer test environment and WebdriverIO.
The lockfile pins parse5 8.1.1, the upstream patched version, while the parents
still request 7.x. The production dependency tree does not contain it. Node 24
is required; normal HTML parsing, serialization, streaming and the
WebdriverIO module import are covered by dependencyInterop.test.ts.
This is a temporary major-version override, not proof of native E2E
compatibility. Remove it once the upstream test dependencies support a patched
release directly. Keep all audit gates enabled.

The 23 December full development audit also reports high findings in
[domutils](https://github.com/advisories/GHSA-42h4-gpjh-8xhf) via WebdriverIO
→ Cheerio and moderate css-what findings. The production audit is clean.
Cheerio 1.2.0 requires domutils 3.x, which has no patched release; upstream
notes it is incompatible with 4.x. Do not force that major override (a 23
December attempt broke dependencyInterop.test.ts with `adapter.isTag is not a
function`). The owner accepted the two high domutils advisories as known
test-only findings under item 5: they are listed by ID and package in
`audit-known-advisories.json` with an owner and a review date, and
`npm run audit` (scripts/audit-dev.ts) fails on any other high or critical
advisory, on the same ID in another package, or once the review date passes.
The production audit keeps no exceptions. Remove the entries when a
compatible upstream test-tooling upgrade ships. The smoke suite uses synthetic
inputs.

## Rebuild an exact draft candidate locally

Use a fresh Windows 10/11 x64 checkout at the full draft commit SHA. Install
the Windows build prerequisites in the README, then run these from the repo root
in PowerShell:

```powershell
npm ci
npm run icons
npm run tauri build
```

Stop on any failed command. The NSIS setup file is in
`src-tauri/target/release/bundle/nsis/` (or under your configured
`CARGO_TARGET_DIR`). Record `git rev-parse HEAD` and the setup file's
`Get-FileHash -Algorithm SHA256` output. This is a local rebuild, not the
exact bytes from CI. Pull-request workflows do not upload installers. The
existing v0.3.0 prerelease is a separate candidate, not a build of the draft.

## Hosted Windows package startup evidence

Before an artifact is uploaded, the package job checks the unmodified
executable from the assembled portable ZIP against both the candidate
build and its inner manifest. It starts and stops that extracted executable,
then installs and starts the NSIS copy and checks its build identity. The job
records the portable executable and installer SHA-256 values. These checks
apply to same-repository PR, manual and tag package jobs; PR binaries remain
unshared.

A passing startup check establishes that each form opens a window on the
Windows runner, not a full offline workflow or a publisher signature.

## Installed Windows scan and export regression check

Use a clean Windows 10/11 x64 test account. Record the exact candidate SHA,
installer SHA-256, Windows version, and signing status. Use the installed
application, not the browser or an unpackaged development build. Disconnect
after installing required prerequisites. Do not bypass Windows trust warnings.
If policy blocks the installer, record that result rather than claiming a pass.

1. Make a disposable folder named `relic-picker-fixture` with one harmless
   `README.md` containing a short invented project description. Put no
   production files or credentials in it. Open the built-in sample report
   first: it should explain that Markdown export is for real folder scans,
   not offer an export button that cannot work.
2. Open **New scan**, click **Select folder**, then cancel the native dialog.
   The picker should open and close without a hang. No new scan should appear
   in the Vault, and **Select folder** should be ready to use again.
3. Open the picker again and select the disposable folder. Verify that the
   scan completes and its report appears in the Vault. Restart RE.LIC and
   reopen that report from the Vault. Use the rescan action and cancel the
   reopened folder dialog; verify there is no second report. Reopen the picker
   and select the same fixture. Verify one new scan appears. A native dialog
   may block other clicks while open; the renderer regression separately
   covers a delayed picker response after navigation.
4. From the real report, choose **Export Markdown**. Cancel once, then repeat
   and save outside the scanned folder. Open the saved Markdown and check
   that it identifies the fixture and does not expose its absolute source
   path. Check that the source folder still contains only the unchanged
   fixture.

The Rust integration test `saved_scan_can_export_the_same_report_after_vault_restarts_without_source`
checks the real scan service, a file-backed SQLite Vault, and Markdown rendering
after the source fixture has been moved away. It checks that the report remains
identical, the synthetic source bytes are unchanged, and the Markdown omits
the absolute path and fixture credential value. It does not exercise the native
picker or save dialog. The renderer regression also keeps a pending export
blocked across navigation until it settles (success, cancel, or error).

Report each step separately. An installer window or a mocked renderer test
does not establish that the native dialogs and full journey passed.

## Manual steps that cannot be automated without secrets

- **Authenticode signing:** requires a code-signing certificate and timestamp
  service. Do not embed a certificate or private key in the repository. Sign
  the installer and executable in the release job using repository secrets.
- **SmartScreen reputation:** follows signed, consistent publisher identity and
  download history; it cannot be guaranteed by CI.
- **Updater:** requires a separate signed update channel, key management, and a
  rollback design. Until then, users update by downloading and installing a
  newer package over the existing installation.
- **Public repository activation:** visibility, license terms, and security
  reporting contact are deliberate repository-owner decisions.

## Update and compatibility policy

- Updates are manual until a signed updater is implemented.
- The SQLite schema is additive and versioned. A vault created by a newer
  schema is rejected at startup rather than modified.
- Uninstall removes the program but leaves the user's local vault. Users who
  need a full reset must remove the database file themselves.
