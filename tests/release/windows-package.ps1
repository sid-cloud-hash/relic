$ErrorActionPreference = 'Stop'
$assembler = Join-Path $PSScriptRoot ../../release/assemble-windows.ps1
$fixture = Join-Path ([IO.Path]::GetTempPath()) ([guid]::NewGuid().ToString())
$release = Join-Path $fixture release output
$extracted = Join-Path $fixture extracted
$name = 'RELIC-0.0.0-windows-x64'
$portable = Join-Path $fixture portable.exe
$installer = Join-Path $fixture installer.exe

function Assert-Manifest($Directory, [string[]]$Names) {
  $lines = @(Get-Content -LiteralPath (Join-Path $Directory SHA256SUMS.txt))
  if ($lines.Count -ne $Names.Count) { throw "Wrong number of checksum entries in $Directory" }
  foreach ($file in $Names) {
    $hash = (Get-FileHash -LiteralPath (Join-Path $Directory $file)).Hash
    if ($lines -notcontains "$hash  $file") { throw "Missing or incorrect checksum for $file" }
  }
}

try {
  New-Item -ItemType Directory -Path $release -Force | Out-Null
  Set-Content -LiteralPath $portable -Value 'portable fixture, not executable'
  Set-Content -LiteralPath $installer -Value 'installer fixture, not executable'
  Set-Content -LiteralPath (Join-Path $release QUICKSTART.md) -Value 'quick start fixture'
  Set-Content -LiteralPath (Join-Path $release USAGE.md) -Value 'usage fixture'

  & $assembler -Version 0.0.0 -PortableExecutable $portable -InstallerExecutable $installer -ReleaseDirectory $release
  Assert-Manifest $release @("$name-setup.exe", "$name.zip")
  Expand-Archive -LiteralPath (Join-Path $release "$name.zip") -DestinationPath $extracted
  Assert-Manifest $extracted @("$name.exe")
  if ((Get-FileHash -LiteralPath (Join-Path $extracted "$name.exe")).Hash -ne (Get-FileHash -LiteralPath $portable).Hash) {
    throw 'The extracted executable differs from the input'
  }
  if ((Get-FileHash -LiteralPath (Join-Path $release "$name-setup.exe")).Hash -ne (Get-FileHash -LiteralPath $installer).Hash) {
    throw 'The output installer differs from the input'
  }
  Write-Output 'Verified both release manifests and their payloads.'
} finally {
  if (Test-Path -LiteralPath $fixture) {
    Remove-Item -LiteralPath $fixture -Recurse -Force
  }
}
