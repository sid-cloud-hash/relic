# RE.LIC security and privacy

**Scope:** RE.LIC 0.3.0 (Tauri 2.12.5, Rust 2021, React 19) as built in this
repository. This document is a threat model and a record of the Phase 3
hardening work. It is **not** a security certification, a penetration-test
report, or a statement that the product is free of vulnerabilities.

## 1. Security objectives

1. Inspected project files are untrusted input. Reading them must never execute
   repository code, package scripts, Git hooks, or network requests.
2. A scan must read only beneath the folder the user selected, using the user's
   own permissions, and must not follow links out of that tree.
3. Secret values must never reach an artifact, DTO, export, error, log, or
   diagnostic message. Only a category, a fixed redacted marker, a relative
   path, and a line number may be retained.
4. The renderer must not be able to name an arbitrary filesystem path. It
   receives an opaque handle for the folder chosen in the native picker.
5. No source code, evidence, or telemetry leaves the device. Optional external
   AI is not implemented and no AI call exists in this build.
6. A user can delete local artifacts without touching the inspected folder.
7. Schema upgrades must preserve existing vault rows; they must not silently
   destroy user data.

## 2. Assets

| Asset | Where it lives | Sensitivity |
| --- | --- | --- |
| Inspected source text | User-selected folder (read-only) | High; may contain credentials |
| Selected folder path | Rust process memory only; bounded token registry | Medium; local path disclosure |
| Evidence and findings | Local SQLite vault | Medium; relative paths, line numbers, redacted markers |
| Artifact vault | `relic.sqlite` in the per-user Tauri app-data directory | Medium; derived from source |
| Pickle/secret material | Not collected by design | N/A |
| Signing key / release pipeline | Outside this repository | High (out of scope for the app runtime) |

## 3. Trust boundaries

```
 untrusted project tree
        |
        | (1) filesystem boundary: metadata + bounded text, no execution
        v
 Rust discovery -> detectors -> rules -> artifact
        ^                         |
        | (2) IPC boundary        | (3) storage boundary
        | opaque token only       v
 React renderer  <----------  SQLite vault (per-user ACL)
        |
        | (4) webview boundary: bundled origin only
        v
 no network destination
```

1. **Filesystem -> backend.** Repository-controlled names, links, reparse
   points, file sizes, and bytes are hostile input.
2. **Renderer -> backend.** The main webview is the only IPC caller. Custom
   Tauri commands are not capability-gated in Tauri 2, so their validation is
   the barrier. A renderer compromise must not yield arbitrary path access.
3. **Backend -> storage.** Artifact fields are untrusted for persistence
   validation and SQL parameter binding.
4. **Webview -> network.** No application code performs network I/O. Navigation
   is restricted to the bundled origin and new windows are denied.
5. **Native picker -> renderer.** The absolute path stays in Rust; only a random
   token crosses the boundary.

## 4. Threat model

| # | Threat | Mitigation | Residual risk |
| --- | --- | --- | --- |
| T1 | A malicious repository escapes the scan root with `..`, absolute paths, symlinks, junctions, or reparse points | Root must be absolute, a real directory, and not a link. The walk never follows links. Every emitted path is a validated relative forward-slash path. Detector reads re-resolve and re-check the path. A `.git` pointer file is judged on its text before any filesystem call: a UNC (`\\host\share`, `//host/share`), rooted, drive-letter, colon-bearing, or `..` target is ignored, so the scan never opens a network share; a plain relative target is followed only through non-link components and must canonicalize under the root | A same-user attacker who swaps a path between the re-check and `File::open` could win a narrow TOCTOU race. No privilege boundary is crossed; see §8 |
| T2 | Malicious file names inject paths, control characters, or UI content | Non-UTF-8 and control-character names are skipped during discovery (the scan is marked `partial`); stored source names reject separators/control characters; observations use fixed text; React escapes rendered strings | A legitimate folder name can contain quotes or semicolons; it is stored as data and rendered as text |
| T3 | A huge or malformed file exhausts memory/time or crashes a detector | 5,000 files, 1 MiB/file, 64 MiB total, depth 32, 50,000 entries, 30 s, 64 KiB detector reads, 64 evidence/file, 5,000 evidence/scan | Bounded scans can be `partial`; completeness is deliberately traded for safety |
| T4 | A compromised renderer asks the backend to scan `C:\` or another arbitrary folder | `select_source_directory` stores the picker result and returns a random UUID token. `scan_source` rejects malformed tokens and accepts only a token issued by this process | The renderer can replay a token for a folder the user already selected, and can reselect via the native picker. It cannot invent a path. Tokens have no TTL and stay in RAM until eight later picker calls evict them, so they may appear in a crash dump |
| T5 | Source content or a link navigates the webview to a remote page or opens an external window | `on_navigation` requires an exact scheme+host+port match: `tauri://localhost`, `http://tauri.localhost`, or the Vite origin (`localhost:5173`) in dev only. `on_new_window` denies all. CSP restricts `default-src`, `script-src`, `object-src`, `base-uri`, `frame-ancestors`, `frame-src`, and `form-action` | A future feature that needs external links requires an explicit, reviewed allowlist. Dev builds load code from the Vite server, so dev mode is not a hostile-origin test |
| T6 | SQL injection through artifact names, paths, observations, or dependency fields | Every value is bound with `rusqlite` parameters. Dynamic SQL uses only `&'static str` table/column identifiers from internal call sites | None identified |
| T7 | A secret appears in evidence, an error, a log, an export, or a crash message | Secret detectors emit only `Potential credential detected [REDACTED]` plus a line number. Persistence rejects unredacted or non-marker credential evidence. Dependency names, version requirements and resolved versions drop URL userinfo (`https://[REDACTED]@host/...`) and become `[REDACTED]` when the credential heuristics flag them; persistence refuses dependency rows that still carry either. Errors are fixed strings. Markdown export renders only the stored redacted artifact, escapes Markdown metacharacters in repository-derived text so a name cannot become a live link or remote image, re-reads no file, and adds no body or secret value. There is no log of file content | Detectors are pattern-based and cannot find every credential format. A secret in an unsupported file type or past the read cap is not reported. Detection is not a substitute for secret scanning in CI |
| T8 | Another local user reads the vault | The database lives under the current user's AppData profile. On Unix, open attempts to set 0600 on the DB and existing WAL/SHM files | Windows relies on the inherited per-user ACL. The chmod runs once after WAL is enabled; a rollback journal and sidecars recreated later inherit the umask. Unix permissions are best effort, not a guarantee. Full-disk encryption is the user's responsibility |
| T9 | Artifacts are retained forever with no user control | `delete_artifact` and a confirmed vault action delete the scan and source rows in one transaction; foreign keys cascade; an unknown ID returns `NotFound` instead of silently succeeding. The inspected folder is never modified | The inline confirmation is renderer state, so a compromised renderer could delete vault rows without a gesture. Only derived data is lost. Deletion is logical, not a secure erase; filesystem free-space remnants and SQLite/WAL pages may persist until overwritten. Backups are outside the app's control |
| T10 | A schema upgrade destroys existing rows | `PRAGMA user_version` gate; migrations are additive and run in order; a newer schema is refused rather than downgraded | A future destructive migration must be reviewed explicitly; none exists today |
| T11 | A crafted project triggers regex denial of service | Regexes are compiled once, use the linear-time Rust `regex` engine, contain no backreferences, and scan at most 64 KiB per file | Very large numbers of matches are capped by the evidence limits |
| T12 | Hidden telemetry or silent source upload | No HTTP client, updater, account, or remote endpoint exists in the runtime. The AI policy is local and no model is called. The dialog plugin is invoked in Rust for the native picker only | Build tooling may contact package registries; that is development-time, not app runtime |
| T13 | An unsigned installer is replaced or SmartScreen is bypassed | Documented as unsigned; no auto-update | Users must verify the installer source. Code signing remains a release risk |
| T14 | A compromised renderer writes an arbitrary file or exfiltrates report content through export | `export_artifact_markdown` accepts only an artifact UUID. Rust renders the content from the stored artifact; the destination comes solely from the native save dialog, and the command returns only the saved file name. No renderer-supplied string is written | A compromised renderer can request export of any artifact the user can already open, and could repeat the request after a gesture. The report contains only data already visible in the vault; it never contains file bodies, absolute paths, or secret values |
| T15 | Preferences store control characters, hostile strings, or unbounded data | `save_preferences` enforces at most 32 entries, 128 characters each, relative paths only (no backslashes, drive letters, or `.`/`..` segments), no control characters, and 8 KiB serialized; the read path drops invalid entries and falls back to defaults | Preferences are device-global and contain no secrets. A local user who can write the database can change them; that is outside the app boundary |

### Tauri-specific notes (2.12.5)

- The `main` window's capability grants no permissions at all: scan progress
  uses a channel and drag-drop paths are staged in Rust. There are no `event`,
  `fs`, `shell`, `process`, `http`, or updater permissions. The dialog plugin
  is called from Rust for both folder selection and report saving; the renderer
  has no dialog or filesystem plugin permission.
- The window is created in `setup` with `WebviewWindowBuilder::from_config` so
  the navigation and new-window policy is installed before the first page load.
  The config window uses `"create": false`.
- CSP: `default-src 'self'; script-src 'self'; style-src 'self'
  'unsafe-inline'; connect-src 'self' ipc: http://ipc.localhost; object-src
  'none'; base-uri 'none'; frame-ancestors 'none'; frame-src 'none';
  form-action 'none'`. `'self'` is the bundled origin itself, so
  `connect-src` permits same-origin requests and IPC, not a remote host.
  `style-src 'unsafe-inline'` is retained because the existing
  stylesheet/component styles require it; moving to nonces would be a separate,
  testable change. A separate `devCsp` allows only the Vite HMR socket and
  inline dev scripts; production keeps `script-src 'self'`.
- Custom commands are callable by the main webview. Content trust therefore
  rests on bundled assets, CSP, and per-command validation. This is a deliberate
  Tauri 2 model, stated here so it is not mistaken for capability enforcement.

## 5. Secret detection and redaction

Detected in bounded text (64 KiB/file) and in well-known credential file names:

- Environment files (`.env`, `.env.*`, `*.env`) with credential-like uppercase
  assignments.
- Provider-shaped tokens: AWS access-key IDs, GitHub tokens and fine-grained
  PATs, Slack user/bot/app tokens, Stripe live keys, Google API keys and OAuth
  client secrets, SendGrid keys, Azure storage keys and SAS keys, npm tokens,
  JWTs, and PEM/OpenSSH/PGP/encrypted private-key headers.
- Database URLs with an inline password, including an empty user
  (`postgres`, `mysql`, `mongodb`, `redis`, `amqp`, `mssql`).
- Quoted literal assignments to credential-like names anywhere in scanned text,
  and unquoted YAML/TOML/ini assignments.
- Key/credential file names (`.pem`, `.key`, `.p12`, `.pfx`, `id_rsa`,
  `id_ed25519`, `.npmrc`, `.pypirc`, `.netrc`, `.pgpass`, `.git-credentials`,
  `.htpasswd`, `credentials`, `secrets.yaml|yml`, `service-account.json`).

Template placeholders and interpolation (`${...}`, `{{...}}`, `process.env`,
`changeme`, `example`, `your_`, `dummy`, `redacted`, `****`, and values starting
with `$`, `%`, or `!`) are ignored as noise for line-level findings. An `.env`
file itself still produces one file-level credential marker because the file
type is credential-bearing by convention.

Evidence preview reads a bounded window of a file only for a live folder token
whose folder is the one the artifact was scanned from. It is refused outright
for a credential-bearing file name or when any evidence for the same file is a
credential. In the window, every line of a `-----BEGIN ... PRIVATE KEY-----`
block, every line the credential heuristics flag, and every line with a quoted
credential-like key (`"password": ...`) or a `Password=` connection-string
value is replaced by `[REDACTED LINE]`.

Credential evidence is exempt from the per-file 64-row cap: a file full of
markers cannot hide a provider token. The matched value is never copied into an
`Evidence` struct, observation, fingerprint, `Debug` output, error, or DTO.
Tests assert the marker, the relative path, the line, `redacted = true`, and
the absence of the synthetic value in formatted output.

Limitations: this is pattern matching, not entropy analysis or a dedicated
secret scanner. Binary files, assets, minified bundles, lockfiles, and content
after 64 KiB are not inspected for secrets. A finding means "review this line",
not "this is definitely a live credential".

## 6. Data privacy and retention

- **Stored:** source folder *name*, relative paths, line numbers, fixed
  observations, inferred dependencies, measured profile counts, findings, and
  redacted markers.
- **Not stored:** file bodies, absolute paths, secret values, environment
  variables, account identifiers, or telemetry.
- **Location:** SQLite `relic.sqlite` in the per-user Tauri app-data directory.
  The app creates no temporary files; the startup-failure log is written only
  under the app data directory and is skipped if that directory is unknown. It writes one kind of export file, a
  Markdown report, only after the user picks a destination in the native save
  dialog; a cancelled dialog writes nothing.
- **Retention:** until the user deletes the artifact or removes the app data.
  Deletion is available from the vault with an inline confirmation.
- **Migrations:** additive, versioned, and refused when the file is newer than
  the application supports.
- **Network:** none at runtime. There is no Supabase, GitHub, Hugging Face,
  analytics, crash reporting, or remote model call. The optional AI policy in
  `docs/AI-POLICY.md` describes a future opt-in path; it is not wired into this
  build.

## 7. Security testing performed

All results below come from commands run in this session, with the Rust
execution exception stated in the table.

| Check | Result |
| --- | --- |
| `cargo test --manifest-path src-tauri/Cargo.toml` | **Blocked at execution**: the test binaries compile, then the host Application Control policy refuses to start them (`os error 4551`). No Rust test result is claimed in this environment; CI runs the suite on Windows |
| `cargo clippy --manifest-path src-tauri/Cargo.toml --all-targets -- -D warnings` | passed |
| `cargo fmt --manifest-path src-tauri/Cargo.toml --all --check` | passed after formatting |
| `npm run typecheck` | passed |
| `npm run lint` | passed |
| `npm test -- --run` | 132 tests in 10 files passed |
| `npm run build` | passed (278 kB JS, 27.8 kB CSS before gzip) |

New or strengthened regression tests cover:

- malformed and unknown source tokens, bounded eviction, and no path echo;
- navigation allowlisting for `tauri:`, `tauri.localhost`, remote HTTPS,
  `file:`, and `javascript:` URLs, plus rejection of another loopback port and
  a lookalike `tauri:` host;
- path traversal, absolute paths, backslashes, control characters, symlinked
  roots/files/directories, oversized files, non-UTF-8 names, and names with
  control characters that must be skipped rather than failing the scan;
- SQL-injection-shaped source names stored as data with the schema intact;
- embedded provider credentials, quoted and unquoted assignments, placeholder
  rejection, credential evidence surviving the per-file cap, and redaction of
  every synthetic value;
- persistence rejection of unredacted credential evidence, plus a scan-level
  assertion that no absolute path or secret value reaches the DTO;
- artifact deletion cascading through all projection rows and returning
  `NotFound` for an unknown ID;
- additive schema upgrades preserving existing rows;
- Markdown export containing the redacted credential marker but no synthetic
  secret, and a suggested file name that is bounded and free of path
  separators, control characters, and extensions other than `.md`;
- preference reads that tolerate corrupt JSON and unknown motion values, plus
  rejection of oversized, over-long, and control-character exclusions.

Test data is synthetic. No real credential, customer file, or production
database is used.

## 8. Remaining risks and manual work

1. **TOCTOU on detector reads.** The path is re-checked as a link immediately
   before opening, but a same-user process could swap it in between. Closing
   this fully needs handle-based no-follow opens and platform-specific code
   (`O_NOFOLLOW` / `FILE_FLAG_OPEN_REPARSE_POINT`) plus a race test harness. The
   current exposure is limited to the user's own permissions.
2. **Windows ACLs.** Database confidentiality depends on the per-user AppData
   ACL. Verify the installed app's data directory on a target machine; BitLocker
   is recommended for devices at risk of physical access.
3. **Secret detection is incomplete by design.** Add a dedicated scanner in CI
   or a future phase if credential assurance must be stronger. Do not treat a
   clean RE.LIC report as proof that a repository has no secrets.
4. **Deletion is not secure erasure.** SQLite and the filesystem may retain
   pages/free blocks. Documented so users do not overestimate it.
5. **Unsigned build.** Authenticode signing and reproducible releases remain
   release-engineering work.
6. **No runtime E2E security test.** Navigation/new-window/CSP behaviour should
   be exercised in the packaged WebView2 app, including an attempt to navigate
   to a remote URL and to open a new window. Automated UI E2E is still absent.
7. **Dependency advisories.** This build was verified with pinned dependencies
   and offline commands; no advisory database was queried. Run `cargo audit`
   and an npm audit in CI with network access before release.
8. **Capability model.** Custom commands are not capability-gated in Tauri 2.
   Any future command that touches the filesystem, shell, or network must add
   its own validation and should be reviewed against this threat model.
9. **Renderer compromise is vault-destructive.** Script that runs in the main
   webview can call the fixed command set: list artifacts, replay a token for
   a previously selected folder, delete rows (the inline confirmation is
   renderer state), request a Markdown export, and change device-local
   preferences. It cannot invent a path, choose an export destination, modify
   source files, or read secret values, because those are never stored. Bundled
   assets, strict navigation, and CSP reduce the chance of injection but are not
   a substitute for reviewing renderer changes.
10. **Source tokens live in memory.** Selected paths stay in the Rust registry
    (at most eight) until eviction or process exit, with no TTL. A crash dump or
    a debugger attached to the process can reveal them. They are never written
    to the database.

## 9. Reporting

Security issues should be reported privately to the maintainer rather than in a
public issue with exploit details. Include the version, platform, reproduction
steps, and whether real user data was involved. No bug-bounty or formal
disclosure SLA is offered by this document.
