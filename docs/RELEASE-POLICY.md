# RE.LIC release policy

This document records the distribution and verification terms for RE.LIC. It is
deliberately conservative until a signed and update-capable release exists.

## Current distribution position

RE.LIC 0.2.0 is an **unsigned Windows preview**:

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
5. `npm audit --audit-level=high` and `cargo audit` report no unresolved
   high/critical advisories; any accepted advisory is recorded with an owner
   and expiry.
6. `LICENSE` is present and the README license section points to it.
7. The installer and executable are Authenticode-signed, or the release is
   explicitly published as an unsigned preview with the warning above.
8. SBOM files and SHA-256 checksums are attached to the release.
9. The release notes state the update policy and the database/schema
   compatibility policy.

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
