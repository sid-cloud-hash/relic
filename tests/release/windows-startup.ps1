$ErrorActionPreference = 'Stop'
$fixture = Join-Path ([IO.Path]::GetTempPath()) ([guid]::NewGuid().ToString('N'))
$previousTemp = $env:RUNNER_TEMP
$env:RUNNER_TEMP = $fixture
$fixtureContext = @{ Mode = ''; Launches = 0; Cleaned = 0; Installs = 0 }
$check = Join-Path $PSScriptRoot ../../release/check-windows-startup.ps1

function Get-AuthenticodeSignature {
  param([string] $LiteralPath)
  if (-not (Test-Path -LiteralPath $LiteralPath -PathType Leaf)) { throw 'Fixture installer missing' }
  [pscustomobject]@{ Status = 'NotSigned' }
}

function Start-Process {
  param([string] $FilePath, [string[]] $ArgumentList, [switch] $PassThru, [switch] $Wait)
  if ((Split-Path -Leaf $FilePath) -eq 'setup.exe') {
    if (-not $Wait -or -not $PassThru -or $ArgumentList[0] -ne '/S' -or $ArgumentList[1] -notlike '/D=*') {
      throw 'Wrong installer arguments'
    }
    $fixtureContext.Installs++
    $destination = $ArgumentList[1].Substring(3)
    New-Item -ItemType Directory -Path $destination | Out-Null
    $output = Join-Path $destination relic.exe
    if ($fixtureContext.Mode -eq 'wrong-binary') { Set-Content -LiteralPath $output -Value 'different binary' }
    else {
      # Like Tauri's bundler, mark the installed copy with the NSIS package type.
      $built = Get-Content -LiteralPath (Join-Path $env:RUNNER_TEMP relic.exe) -Raw
      Set-Content -LiteralPath $output -Value $built.Replace('__TAURI_BUNDLE_TYPE_VAR_UNK', '__TAURI_BUNDLE_TYPE_VAR_NSS') -NoNewline
    }
    return [pscustomobject]@{ ExitCode = 0 }
  }

  $fixtureContext.Launches++
  $isPortable = (Split-Path -Leaf $FilePath) -eq 'relic-preview.exe'
  $earlyExit = ($isPortable -and $fixtureContext.Mode -eq 'portable-exit') -or
    (-not $isPortable -and $fixtureContext.Mode -eq 'early-exit')
  $process = [pscustomobject]@{
    HasExited = $earlyExit
    ExitCode = 7
    Fixture = $fixtureContext
    MainWindowHandle = if ($earlyExit) { [IntPtr]::Zero } else { [IntPtr]::new(1) }
  }
  $process | Add-Member ScriptMethod Refresh {}
  $process | Add-Member ScriptMethod Kill { $this.HasExited = $true; $this.Fixture.Cleaned++ }
  $process | Add-Member ScriptMethod WaitForExit { return $this.HasExited }
  $process | Add-Member ScriptMethod Dispose {}
  return $process
}

function New-PortableFixture {
  param([switch] $WrongBinary, [switch] $WrongManifest)
  $payload = Join-Path $fixture payload
  New-Item -ItemType Directory -Path $payload -Force | Out-Null
  $file = Join-Path $payload relic-preview.exe
  if ($WrongBinary) { Set-Content -LiteralPath $file -Value 'different portable binary' }
  else { Copy-Item -LiteralPath $exe -Destination $file -Force }
  $hash = (Get-FileHash -LiteralPath $file -Algorithm SHA256).Hash.ToLowerInvariant()
  if ($WrongManifest) { $hash = '0' * 64 }
  Set-Content -LiteralPath (Join-Path $payload SHA256SUMS.txt) -Value "$hash  relic-preview.exe" -Encoding ascii
  Compress-Archive -Path "$payload/*" -DestinationPath $zip -Force
}

function Reset-Counts {
  $fixtureContext.Launches = 0
  $fixtureContext.Cleaned = 0
  $fixtureContext.Installs = 0
}

function Assert-Counts {
  param([int] $Launches, [int] $Cleaned, [int] $Installs)
  if ($fixtureContext.Launches -ne $Launches -or $fixtureContext.Cleaned -ne $Cleaned -or $fixtureContext.Installs -ne $Installs) {
    throw "Unexpected startup counters: $($fixtureContext | Out-String)"
  }
  if (@(Get-ChildItem -LiteralPath $fixture -Directory -Filter 'relic-portable-*').Count -ne 0) {
    throw 'Portable extraction was not cleaned up'
  }
}

try {
  New-Item -ItemType Directory -Path $fixture | Out-Null
  $installer = Join-Path $fixture setup.exe
  $exe = Join-Path $fixture relic.exe
  $zip = Join-Path $fixture relic-preview.zip
  Set-Content -LiteralPath $installer -Value 'synthetic installer'
  Set-Content -LiteralPath $exe -Value 'synthetic app'

  $fixtureContext.Mode = 'started'
  New-PortableFixture
  & $check -Installer $installer -ExpectedExecutable $exe -PortableZip $zip
  Assert-Counts -Launches 2 -Cleaned 2 -Installs 1

  # Tauri marks the installed copy, but the portable copy must stay unchanged.
  Set-Content -LiteralPath $exe -Value 'synthetic app __TAURI_BUNDLE_TYPE_VAR_UNK'
  New-PortableFixture
  Reset-Counts
  & $check -Installer $installer -ExpectedExecutable $exe -PortableZip $zip
  Assert-Counts -Launches 2 -Cleaned 2 -Installs 1

  Reset-Counts
  New-PortableFixture -WrongBinary
  try {
    & $check -Installer $installer -ExpectedExecutable $exe -PortableZip $zip
    throw 'Accepted mismatching portable executable'
  } catch {
    if ($_.Exception.Message -notmatch 'Portable executable does not match the candidate build') { throw }
  }
  Assert-Counts -Launches 0 -Cleaned 0 -Installs 0

  Reset-Counts
  New-PortableFixture -WrongManifest
  try {
    & $check -Installer $installer -ExpectedExecutable $exe -PortableZip $zip
    throw 'Accepted mismatching portable manifest'
  } catch {
    if ($_.Exception.Message -notmatch 'Portable ZIP manifest does not match its executable') { throw }
  }
  Assert-Counts -Launches 0 -Cleaned 0 -Installs 0

  Reset-Counts
  New-PortableFixture
  $fixtureContext.Mode = 'portable-exit'
  try {
    & $check -Installer $installer -ExpectedExecutable $exe -PortableZip $zip
    throw 'Accepted portable app that exited during startup'
  } catch {
    if ($_.Exception.Message -notmatch 'Portable application exited during startup') { throw }
  }
  Assert-Counts -Launches 1 -Cleaned 0 -Installs 0

  Reset-Counts
  $fixtureContext.Mode = 'wrong-binary'
  try {
    & $check -Installer $installer -ExpectedExecutable $exe -PortableZip $zip
    throw 'Accepted mismatching installed executable'
  } catch {
    if ($_.Exception.Message -notmatch 'Installed executable does not match the candidate build') { throw }
  }
  Assert-Counts -Launches 1 -Cleaned 1 -Installs 1

  Reset-Counts
  $fixtureContext.Mode = 'early-exit'
  try {
    & $check -Installer $installer -ExpectedExecutable $exe -PortableZip $zip
    throw 'Accepted installed app that exited during startup'
  } catch {
    if ($_.Exception.Message -notmatch 'Installed application exited during startup') { throw }
  }
  Assert-Counts -Launches 2 -Cleaned 1 -Installs 1
  Write-Output 'Windows startup fixture passed: portable and installed windows, bundle marker, payload and manifest mismatches, early exit, and cleanup.'
} finally {
  $env:RUNNER_TEMP = $previousTemp
  if (Test-Path -LiteralPath $fixture) {
    Remove-Item -LiteralPath $fixture -Recurse -Force
  }
}
