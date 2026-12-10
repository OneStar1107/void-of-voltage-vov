# Ensure makensis is available for tools/build-installer.ps1.
#
# 0.7.0 required a manual NSIS download into %TEMP%\nsis310 - a machine-local
# dependency a fresh clone, CI or another user could not reproduce. 0.8.0
# vendors the NSIS 3.13 distribution as tools/vendor/nsis-3.13-win64.zip (NSIS
# is zlib/libpng licensed, see tools/vendor/NSIS-LICENSE.txt) and unpacks it
# into tools/vendor/nsis-3.13/ on first use.
#
# Lookup order: $env:NSISDIR -> PATH -> installed NSIS -> vendored copy ->
# winget. Prints the makensis.exe path as its last line.

$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent (Split-Path -Parent $MyInvocation.MyCommand.Path)
$vendor = Join-Path $root 'tools\vendor'
$unpacked = Join-Path $vendor 'nsis-3.13'
$zip = Join-Path $vendor 'nsis-3.13-win64.zip'

function Find-Makensis {
    if ($env:NSISDIR) {
        $candidate = Join-Path $env:NSISDIR 'makensis.exe'
        if (Test-Path $candidate) { return $candidate }
    }
    $command = Get-Command makensis.exe -ErrorAction SilentlyContinue
    if ($command) { return $command.Source }
    foreach ($guess in @(
            (Join-Path $unpacked 'makensis.exe'),
            'C:\Program Files (x86)\NSIS\makensis.exe',
            'C:\Program Files\NSIS\makensis.exe')) {
        if (Test-Path $guess) { return $guess }
    }
    return $null
}

$found = Find-Makensis
if (-not $found -and (Test-Path $zip)) {
    # The pinned distribution: no network, no admin, same bytes on every machine.
    Write-Host "Unpacking vendored NSIS 3.13 from $zip ..."
    if (Test-Path $unpacked) { Remove-Item $unpacked -Recurse -Force }
    New-Item -ItemType Directory -Force -Path $unpacked | Out-Null
    Add-Type -AssemblyName System.IO.Compression.FileSystem
    [System.IO.Compression.ZipFile]::ExtractToDirectory($zip, $unpacked)
    $found = Find-Makensis
}

if (-not $found -and (Get-Command winget -ErrorAction SilentlyContinue)) {
    Write-Host 'NSIS not found; installing NSIS.NSIS from winget...'
    try {
        winget install --id NSIS.NSIS -e --silent --accept-package-agreements --accept-source-agreements | Out-Host
    } catch {
        Write-Host "winget install failed: $($_.Exception.Message)"
    }
    $found = Find-Makensis
}

if (-not $found) {
    throw "NSIS is unavailable: $zip is missing and winget could not install it"
}
Write-Output $found
