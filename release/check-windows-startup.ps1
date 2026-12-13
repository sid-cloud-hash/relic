[CmdletBinding()]
param(
  [Parameter(Mandatory)][string] $Installer,
  [Parameter(Mandatory)][string] $ExpectedExecutable
)

$ErrorActionPreference = 'Stop'
$installerPath = (Get-Item -LiteralPath $Installer).FullName
$destination = Join-Path $env:RUNNER_TEMP ('relic-candidate-' + [guid]::NewGuid().ToString('N'))
$installedName = (Get-Item -LiteralPath $ExpectedExecutable).Name
$expectedHash = (Get-FileHash -LiteralPath $ExpectedExecutable -Algorithm SHA256).Hash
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
