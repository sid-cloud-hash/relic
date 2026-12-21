[CmdletBinding()]
param(
  [Parameter(Mandatory)][string] $Installer,
  [Parameter(Mandatory)][string] $ExpectedExecutable,
  [Parameter(Mandatory)][string] $PortableZip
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

function Assert-AppStartup {
  param([Parameter(Mandatory)][string] $Executable, [Parameter(Mandatory)][string] $Label)
  $app = Start-Process -FilePath $Executable -PassThru
  try {
    $timer = [Diagnostics.Stopwatch]::StartNew()
    do {
      $app.Refresh()
      if ($app.HasExited) {
        throw "The $Label application exited during startup (code $($app.ExitCode))."
      }
      if ($app.MainWindowHandle -ne [IntPtr]::Zero) { break }
      Start-Sleep -Milliseconds 250
    } while ($timer.Elapsed.TotalSeconds -lt 25)
    if ($app.MainWindowHandle -eq [IntPtr]::Zero) {
      throw "The $Label application did not open a window within 25 seconds."
    }
    Write-Output "$Label executable hash matched, and the application opened a window."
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
      throw "The $Label smoke test could not stop its application process."
    }
    $app.Dispose()
  }
}

# Verify and run the actual user-downloadable ZIP before testing the installed copy.
# The fixture covers a substituted payload and a wrong manifest independently.
$portableArchive = (Get-Item -LiteralPath $PortableZip).FullName
$portableDirectory = Join-Path $env:RUNNER_TEMP ('relic-portable-' + [guid]::NewGuid().ToString('N'))
try {
  Expand-Archive -LiteralPath $portableArchive -DestinationPath $portableDirectory
  $portableName = [IO.Path]::GetFileNameWithoutExtension($portableArchive) + '.exe'
  $portable = Join-Path $portableDirectory $portableName
  $portableHash = (Get-FileHash -LiteralPath $portable -Algorithm SHA256).Hash
  $expectedPortableHash = (Get-FileHash -LiteralPath $ExpectedExecutable -Algorithm SHA256).Hash
  if ($portableHash -ne $expectedPortableHash) {
    throw "Portable executable does not match the candidate build."
  }
  $manifest = @(Get-Content -LiteralPath (Join-Path $portableDirectory SHA256SUMS.txt))
  $expectedLine = "$($portableHash.ToLowerInvariant())  $portableName"
  if ($manifest.Count -ne 1 -or $manifest[0] -cne $expectedLine) {
    throw "Portable ZIP manifest does not match its executable."
  }
  Write-Output "Portable executable SHA-256: $portableHash"
  Assert-AppStartup -Executable $portable -Label Portable
} finally {
  if (Test-Path -LiteralPath $portableDirectory) {
    Remove-Item -LiteralPath $portableDirectory -Recurse -Force
  }
}

$expectedHash = Get-NsisCandidateHash -Path $ExpectedExecutable
$signature = (Get-AuthenticodeSignature -LiteralPath $installerPath).Status
Write-Output "Installer signature: $signature"
Write-Output "Installer SHA-256: $((Get-FileHash -LiteralPath $installerPath -Algorithm SHA256).Hash)"

# NSIS requires /D as the final argument. Use a fresh directory for this run.
$install = Start-Process -FilePath $installerPath -ArgumentList @('/S', "/D=$destination") -PassThru -Wait
if ($install.ExitCode -ne 0) {
  throw "Silent installation returned exit code $($install.ExitCode)."
}
$installed = Join-Path $destination $installedName
if ((Get-FileHash -LiteralPath $installed -Algorithm SHA256).Hash -ne $expectedHash) {
  throw "Installed executable does not match the candidate build."
}

Assert-AppStartup -Executable $installed -Label Installed
