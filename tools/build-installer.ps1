# Build the VOV installer (NSIS wizard) from the current release binary.
#
# Needs makensis 3.10. It looks for it in $env:NSISDIR, on PATH, then in
# %TEMP%\nsis310\nsis-3.10 (where a portable download usually lands).
#
# Produces dist\VOV-<version>-win64-setup.exe. No admin rights are involved:
# the installer is per-user (HKCU + %LOCALAPPDATA%\Programs).

$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent (Split-Path -Parent $MyInvocation.MyCommand.Path)
Push-Location $root

try {
  # The public release number lives in [package.metadata] release-version and may
  # be four parts (0.9.2.0) while Cargo keeps three (0.9.2). Read the public one
  # first so the installer file name, Add/Remove entry and About page agree.
  $release = (Select-String -Path 'app/src-tauri/Cargo.toml' -Pattern '^release-version = "(.*)"').Matches
  $version = if ($release.Count -gt 0) {
    $release[0].Groups[1].Value
  } else {
    (Select-String -Path 'app/src-tauri/Cargo.toml' -Pattern '^version = "(.*)"').Matches[0].Groups[1].Value
  }
  "version: $version"

  # Read and write as UTF-8 explicitly: Windows PowerShell 5.1 reads a BOM-less
  # UTF-8 file as ANSI, which silently turns every Chinese string into mojibake
  # and then makensis fails on an unterminated string.
  $nsi = [System.IO.File]::ReadAllText((Join-Path $root 'tools/installer/vov.nsi'), [System.Text.Encoding]::UTF8)
  $nsi = [regex]::Replace($nsi, '(!define APPVER )"[^"]*"', ('$1"' + $version + '"'))
  # VIProductVersion takes exactly four numbers. The public release number may
  # carry five parts (0.9.4.0.0.1), so keep the first four for the binary
  # version resource and let APPVER/Add-Remove show the full string.
  $parts = @($version -split '\.')
  $vi = if ($parts.Count -ge 4) { ($parts[0..3] -join '.') } else { "$version.0" }
  $nsi = [regex]::Replace($nsi, 'VIProductVersion "[^"]*"', ('VIProductVersion "' + $vi + '"'))

  $stage = Join-Path $env:TEMP 'vov-inst'
  if (Test-Path $stage) { Remove-Item $stage -Recurse -Force }
  New-Item -ItemType Directory -Path $stage | Out-Null

  $rel = 'app/src-tauri/target/release'
  Copy-Item "$rel/vov.exe", "$rel/deskband11lib.dll" $stage
  Copy-Item 'README.md', 'CHANGELOG.md', 'RUN.txt', 'LICENSE', 'TRADEMARK.md' $stage
  Copy-Item 'app/src-tauri/icons/icon.ico' $stage
  Copy-Item 'assets/installer/void-panel.bmp', 'assets/installer/void-banner.bmp', 'assets/installer/void-header.bmp' $stage
  # makensis with "Unicode true" wants the script as UTF-8 with a BOM.
  [System.IO.File]::WriteAllText((Join-Path $stage 'vov.nsi'), $nsi, (New-Object System.Text.UTF8Encoding($true)))

  # One resolver for every machine: env override, PATH, installed NSIS, the
  # distribution vendored in tools/vendor (0.8.0), then winget. No manual
  # download into %TEMP%.
  # Run the resolver in a child process with an explicit policy: a machine set
  # to AllSigned/RemoteSigned must not be able to fail the build on an unsigned
  # local script (the same reason this file is usually launched with -File).
  $fetch = Join-Path $root 'tools/fetch-nsis.ps1'
  $mk = (& powershell.exe -NoProfile -ExecutionPolicy Bypass -File $fetch | Select-Object -Last 1)
  if (-not $mk -or -not (Test-Path $mk)) { throw 'makensis.exe not found (tools/fetch-nsis.ps1 failed)' }
  "makensis: $mk"

  Push-Location $stage
  & $mk /V2 /NOCD /INPUTCHARSET UTF8 'vov.nsi'
  if ($LASTEXITCODE -ne 0) { throw "makensis failed with $LASTEXITCODE" }
  Pop-Location

  $dist = Join-Path $root 'dist'
  if (-not (Test-Path $dist)) { New-Item -ItemType Directory -Path $dist | Out-Null }
  # Product name + version, the way TIM ships: VOV0.7.0.exe
  $out = Join-Path $dist "VOV$version.exe"
  if (Test-Path $out) { Remove-Item $out -Force }
  Copy-Item (Join-Path $stage "VOV$version.exe") $out
  "installer: $out (" + (Get-Item $out).Length + ' bytes)'
}
finally {
  Pop-Location
}
