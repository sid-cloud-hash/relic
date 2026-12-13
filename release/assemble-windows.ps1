[CmdletBinding()]
param(
  [Parameter(Mandatory)][string] $Version,
  [Parameter(Mandatory)][string] $PortableExecutable,
  [Parameter(Mandatory)][string] $InstallerExecutable,
  [Parameter(Mandatory)][string] $ReleaseDirectory
)

$ErrorActionPreference = 'Stop'
$name = "RELIC-$version-windows-x64"
$setupName = "$name-setup.exe"
$zipName = "$name.zip"
$exeName = "$name.exe"
$setup = Join-Path $ReleaseDirectory $setupName
$zip = Join-Path $ReleaseDirectory $zipName
$scratch = Join-Path ([IO.Path]::GetTempPath()) ([guid]::NewGuid().ToString())
$stage = Join-Path $scratch payload
$extracted = Join-Path $scratch extracted
function Get-ChecksumLine($Directory, $FileName) {
  $hash = (Get-FileHash -LiteralPath (Join-Path $Directory $FileName) -Algorithm SHA256).Hash.ToLowerInvariant()
  "$hash  $FileName"
}
try {
  New-Item -ItemType Directory -Path $stage -Force | Out-Null
  Copy-Item -LiteralPath $PortableExecutable (Join-Path $stage $exeName)
  Copy-Item -LiteralPath (Join-Path $ReleaseDirectory QUICKSTART.md), (Join-Path $ReleaseDirectory USAGE.md) -Destination $stage
  Copy-Item -LiteralPath $InstallerExecutable -Destination $setup
  $innerLine = Get-ChecksumLine $stage $exeName
  Set-Content -LiteralPath (Join-Path $stage SHA256SUMS.txt) -Value $innerLine -Encoding ascii
  Compress-Archive -Path "$stage/*" -DestinationPath $zip -Force

  # Verify the actual ZIP before upload, not just the staging directory.
  Expand-Archive -LiteralPath $zip -DestinationPath $extracted
  $expected = @($exeName, 'QUICKSTART.md', 'USAGE.md', 'SHA256SUMS.txt')
  $actual = @(Get-ChildItem -LiteralPath $extracted -Force | ForEach-Object Name)
  if (Compare-Object -ReferenceObject $expected -DifferenceObject $actual) {
    throw "Unexpected portable ZIP contents"
  }
  $actualLines = @(Get-Content -LiteralPath (Join-Path $extracted SHA256SUMS.txt))
  if ($actualLines.Count -ne 1 -or $actualLines[0] -cne $innerLine -or
      (Get-ChecksumLine $extracted $exeName) -cne $innerLine) {
    throw "Portable ZIP checksum verification failed"
  }

  # The outer manifest covers the two files distributed beside it.
  @(
    Get-ChecksumLine $ReleaseDirectory $setupName
    Get-ChecksumLine $ReleaseDirectory $zipName
  ) | Set-Content -LiteralPath (Join-Path $ReleaseDirectory SHA256SUMS.txt) -Encoding ascii
} finally {
  if (Test-Path -LiteralPath $scratch) {
    Remove-Item -LiteralPath $scratch -Recurse -Force
  }
}
