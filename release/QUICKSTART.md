# RE.LIC 0.3.0 — Windows quick start

RE.LIC is a local, read-only **code health check**. Point it at a project
folder, including an app built quickly with AI coding tools; it reads the
folder **read-only** — it never runs your code, package scripts, Git hooks, or
network requests — and produces an evidence-linked health report with a
health score, the top issues, possible leaked credentials and a fix-it plan.

Everything stays on your device. No account, no cloud, no remote AI.

This guide covers the single-file installer and the no-install zip. The
installer is distributed as `RELIC-0.3.0-windows-x64-setup.exe`; the zip
contains the portable executable and these documents.

## Install (single icon)

1. Run `RELIC-0.3.0-windows-x64-setup.exe`.
2. The installer is unsigned. Use it only on a test machine where policy
   permits unsigned software, and stop if Windows blocks it. The checksum
   below verifies file integrity, not the identity of the publisher.
3. Follow the installer. It installs for the current user only, so it does not
   ask for administrator rights, and adds:
   - a **RE.LIC** icon on the Desktop,
   - a **RE.LIC** entry in the Start Menu,
   - an uninstall entry under **Settings → Apps → Installed apps**.
4. Click the **RE.LIC** icon to open the app.

The app installs to `%LOCALAPPDATA%\RE.LIC`, which needs no administrator
access. Nothing else is installed or started automatically.

### No-install option

The zip `RELIC-0.3.0-windows-x64.zip` contains the same app as a portable
executable. Extract it and double-click `RELIC-0.3.0-windows-x64.exe`. Keep
the README files with it if you want them; the app itself is one file.

## Requirements

- Windows 10 or Windows 11, 64-bit.
- Microsoft Edge WebView2 Runtime. It ships with Windows 11 and current Windows
  10 updates. If it is missing, the installer tries to download and install it
  silently; that step needs internet access. The app itself never goes online.
- ~80 MB of free disk space.

No Rust, Node.js, or other runtime is required to run this package.

## First run

Choose **View a sample report** to explore the interface without reading any
files, or **Scan a folder** to check a real project from the **New scan**
screen. Dependency and build folders such as `node_modules`, `.git` and
`dist` are always skipped. Saved reports have a **Rescan** button; you can also
drop a folder on the window to scan it.

## Your data

- Saved reports live in `%APPDATA%\com.relic.app\relic.sqlite`, in a local
  SQLite database.
- Scans never leave the machine. Credentials found in source files are stored
  only as a redacted marker with a category and source location — never the
  raw value.
- Uninstalling removes the program but keeps your saved reports. To remove
  everything, close RE.LIC and delete that database file.

## What a scan does

- Reads file names, sizes, and bounded text from the folder you select.
- Limits: 5,000 files, 1 MiB per file, 64 MiB total, depth 32, 30 seconds.
  Reaching a limit marks the report `partial` and shows a banner, rather than
  failing.
- Skips symlinks, junctions, and `.git` pointers that resolve outside the
  selected folder.
- Does not follow links, execute anything, or make network requests.
- `Cancel scan` stops the walk and saves nothing.

Every conclusion is labeled **Found in code**, **Inferred**, **Educated
guess** or **Suggestion**, and every feature, finding and product idea links
to inspectable evidence.

## Verify the download

In PowerShell, open the folder containing the downloaded installer or ZIP
and the accompanying `SHA256SUMS.txt`. Run the line for your download:

```powershell
Get-FileHash .\RELIC-0.3.0-windows-x64-setup.exe -Algorithm SHA256
Get-FileHash .\RELIC-0.3.0-windows-x64.zip -Algorithm SHA256
```

Compare the result to the line for that filename in the accompanying
`SHA256SUMS.txt`. After extracting the ZIP, you can verify the portable app
against the separate `SHA256SUMS.txt` inside the extracted folder:

```powershell
Get-FileHash .\RELIC-0.3.0-windows-x64.exe -Algorithm SHA256
```

A matching checksum checks file integrity; it does not identify the publisher
or replace a digital signature.

## Uninstall

Use **Settings → Apps → Installed apps → RE.LIC → Uninstall**, or the Start
Menu uninstall entry. The Desktop and Start Menu icons are removed.

## Known limitations

- **Unsigned installer and app.** SmartScreen will warn; there is no
  code-signing certificate in this build.
- **No auto-update.** Install a newer version over this one to update.
- **Automated end-to-end UI tests have not been run.** Every pull request
  builds this installer on a GitHub-hosted Windows runner, installs it
  silently, checks that the installed program matches the build and that a
  window opens. The full Scan → Saved reports → Markdown journey is still checked by
  hand.
- **Corporate device policies.** If Windows reports *"blocked by your
  organization's Device Guard policy"*, the machine's application-control
  policy rejects unsigned executables. That is an IT policy decision, not an
  app error; ask your administrator or run it on a personal device.
- Saved reports can be deleted from the list after an inline confirmation.
  Deletion removes database rows only; it does not secure-erase SQLite pages.
  Remove the database file to clear all saved reports.

## Developer build

See `USAGE.md` for the source build, test commands, architecture, and
troubleshooting. The source project is not part of this package.
