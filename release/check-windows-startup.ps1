[CmdletBinding()]
param(
  [Parameter(Mandatory)][string] $Installer,
  [Parameter(Mandatory)][string] $ExpectedExecutable
)

$ErrorActionPreference = 'Stop'
$installerPath = (Get-Item -LiteralPath $Installer).FullName
$destination = Join-Path $env:RUNNER_TEMP ('relic-candidate-' + [guid]::NewGuid().ToString('N'))
$installedName = (Get-Item -LiteralPath $ExpectedExecutable).Name

# Tauri's bundler writes the package type into the copy of the executable that
# goes into the installer (it swaps the marker below for the NSIS one), then
# puts the unmarked file back in target/release. Make the same swap before
# hashing, so the installed file is compared with what was actually built.
function Get-NsisCandidateHash {
  param([Parameter(Mandatory)][string] $Path)
  $bytes = [IO.File]::ReadAllBytes((Get-Item -LiteralPath $Path).FullName)
  $latin1 = [Text.Encoding]::GetEncoding(28591)
  $index = $latin1.GetString($bytes).IndexOf('__TAURI_BUNDLE_TYPE_VAR_UNK', [StringComparison]::Ordinal)
  if ($index -ge 0) {
    $marker = $latin1.GetBytes('__TAURI_BUNDLE_TYPE_VAR_NSS')
    [Array]::Copy($marker, 0, $bytes, $index, $marker.Length)
  }
  $sha = [Security.Cryptography.SHA256]::Create()
  try { return [BitConverter]::ToString($sha.ComputeHash($bytes)).Replace('-', '') }
  finally { $sha.Dispose() }
}

$expectedHash = Get-NsisCandidateHash -Path $ExpectedExecutable
$signature = (Get-AuthenticodeSignature -LiteralPath $installerPath).Status
Write-Output "Installer signature: $signature"

# NSIS requires /D as the final argument. Use a fresh directory for this run.
$install = Start-Process -FilePath $installerPath -ArgumentList @('/S', "/D=$destination") -PassThru -Wait
if ($install.ExitCode -ne 0) {
  throw "Silent installation returned exit code $($install.ExitCode)."
}
$installed = Join-Path $destination $installedName
if ((Get-FileHash -LiteralPath $installed -Algorithm SHA256).Hash -ne $expectedHash) {
  throw "Installed executable does not match the candidate build."
}

$app = Start-Process -FilePath $installed -PassThru
try {
  $timer = [Diagnostics.Stopwatch]::StartNew()
  do {
    $app.Refresh()
    if ($app.HasExited) {
      throw "The installed application exited during startup (code $($app.ExitCode))."
    }
    if ($app.MainWindowHandle -ne [IntPtr]::Zero) { break }
    Start-Sleep -Milliseconds 250
  } while ($timer.Elapsed.TotalSeconds -lt 25)
  if ($app.MainWindowHandle -eq [IntPtr]::Zero) {
    throw "The installed application did not open a window within 25 seconds."
  }
  Write-Output "Installed executable hash matched, and the application opened a window."
} finally {
  $app.Refresh()
  if (-not $app.HasExited) {
    try { $app.Kill() }
    catch {
      $app.Refresh()
      if (-not $app.HasExited) { throw }
    }
  }
  if (-not $app.WaitForExit(10000)) {
    throw "The installer smoke test could not stop its application process."
  }
  $app.Dispose()
}
