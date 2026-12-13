$ErrorActionPreference = 'Stop'
$fixture = Join-Path ([IO.Path]::GetTempPath()) ([guid]::NewGuid().ToString('N'))
$previousTemp = $env:RUNNER_TEMP
$env:RUNNER_TEMP = $fixture
$fixtureContext = @{ Mode = ''; Launches = 0; Cleaned = 0 }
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
  $process = [pscustomobject]@{
    HasExited = $fixtureContext.Mode -eq 'early-exit'
    ExitCode = 7
    Fixture = $fixtureContext
    MainWindowHandle = if ($fixtureContext.Mode -eq 'early-exit') { [IntPtr]::Zero } else { [IntPtr]::new(1) }
  }
  $process | Add-Member ScriptMethod Refresh {}
  $process | Add-Member ScriptMethod Kill { $this.HasExited = $true; $this.Fixture.Cleaned++ }
  $process | Add-Member ScriptMethod WaitForExit { return $this.HasExited }
  $process | Add-Member ScriptMethod Dispose {}
  return $process
}

try {
  New-Item -ItemType Directory -Path $fixture | Out-Null
  $installer = Join-Path $fixture setup.exe
  $exe = Join-Path $fixture relic.exe
  Set-Content -LiteralPath $installer -Value 'synthetic installer'
  Set-Content -LiteralPath $exe -Value 'synthetic app'
  $fixtureContext.Launches = 0
  $fixtureContext.Cleaned = 0

  $fixtureContext.Mode = 'started'
  & $check -Installer $installer -ExpectedExecutable $exe
  if ($fixtureContext.Launches -ne 1 -or $fixtureContext.Cleaned -ne 1) { throw 'Did not launch and clean up the installed fixture' }

  # The bundler marks the installer's copy with its package type; that copy
  # still counts as the candidate build.
  Set-Content -LiteralPath $exe -Value 'synthetic app __TAURI_BUNDLE_TYPE_VAR_UNK'
  $fixtureContext.Mode = 'started'
  & $check -Installer $installer -ExpectedExecutable $exe
  if ($fixtureContext.Launches -ne 2 -or $fixtureContext.Cleaned -ne 2) { throw 'Rejected the bundle-marked installed fixture' }

  $fixtureContext.Mode = 'wrong-binary'
  try {
    & $check -Installer $installer -ExpectedExecutable $exe
    throw 'Accepted mismatching executable'
  } catch {
    if ($_.Exception.Message -notmatch 'does not match the candidate build') { throw }
  }
  if ($fixtureContext.Launches -ne 2) { throw 'Launched a mismatching executable' }

  $fixtureContext.Mode = 'early-exit'
  try {
    & $check -Installer $installer -ExpectedExecutable $exe
    throw 'Accepted app that exited during startup'
  } catch {
    if ($_.Exception.Message -notmatch 'exited during startup') { throw }
  }
  Write-Output 'Windows startup fixture passed: window shown, bundle-marked copy accepted, installed hash mismatch, and early exit.'
} finally {
  $env:RUNNER_TEMP = $previousTemp
  if (Test-Path -LiteralPath $fixture) {
    Remove-Item -LiteralPath $fixture -Recurse -Force
  }
}
