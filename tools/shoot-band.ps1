# Capture the taskbar band of a running vov.exe, for visual verification.
#
#   powershell -ExecutionPolicy Bypass -File tools\shoot-band.ps1 -Out shots\band.png [-LaunchArgs '--band-form=chip']
#
# It starts the given exe (default: the release build), waits for a child window of
# Shell_TrayWnd that belongs to a vov process, crops that window plus 10 px of
# margin, writes a PNG and prints the window rect and process id. The app is
# stopped again, so the caller can loop over skins/forms/themes without leaving
# one copy running into the next trial.
param(
  [string]$Exe = 'app/src-tauri/target/release/vov.exe',
  [string]$LaunchArgs = '--boot-trace',
  [string]$Out = 'shots/band.png',
  [int]$WaitMs = 6000,
  [int]$Margin = 10,
  [switch]$KeepRunning
)
$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent (Split-Path -Parent $MyInvocation.MyCommand.Path)
Set-Location $root

Add-Type -AssemblyName System.Drawing
Add-Type @'
using System;
using System.Runtime.InteropServices;
using System.Text;
public class VovBandWin {
  [DllImport("user32.dll")] public static extern IntPtr FindWindow(string cls, string title);
  [DllImport("user32.dll")] public static extern bool EnumChildWindows(IntPtr parent, EnumProc cb, IntPtr lp);
  [DllImport("user32.dll")] public static extern uint GetWindowThreadProcessId(IntPtr hwnd, out uint pid);
  [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr hwnd, out RECT rect);
  [DllImport("user32.dll")] public static extern bool IsWindowVisible(IntPtr hwnd);
  [DllImport("user32.dll")] public static extern bool SetProcessDPIAware();
  public delegate bool EnumProc(IntPtr hwnd, IntPtr lp);
  [StructLayout(LayoutKind.Sequential)] public struct RECT { public int Left, Top, Right, Bottom; }
}
'@

[VovBandWin]::SetProcessDPIAware() | Out-Null
$pattern = 'vov'
if ($Exe -match '([^\\/]+)\.exe$') { $pattern = $Matches[1] }
Get-Process -Name $pattern -ErrorAction SilentlyContinue | Stop-Process -Force -ErrorAction SilentlyContinue
Start-Sleep -Milliseconds 400

$launch = @()
if ($LaunchArgs) { $launch = @($LaunchArgs -split '\s+' | Where-Object { $_ }) }
$proc = Start-Process -FilePath (Resolve-Path $Exe) -ArgumentList $launch -PassThru
Start-Sleep -Milliseconds $WaitMs

$tray = [VovBandWin]::FindWindow('Shell_TrayWnd', $null)
if ($tray -eq [IntPtr]::Zero) { throw 'Shell_TrayWnd not found' }
$script:found = [IntPtr]::Zero
$script:foundPid = 0
$me = @(Get-Process -Name $pattern -ErrorAction SilentlyContinue | Select-Object -ExpandProperty Id)
$callback = [VovBandWin+EnumProc]{
  param($hwnd, $lp)
  $procId = 0
  [VovBandWin]::GetWindowThreadProcessId($hwnd, [ref]$procId) | Out-Null
  if ($me -contains [int]$procId) {
    $rect = New-Object VovBandWin+RECT
    if ([VovBandWin]::GetWindowRect($hwnd, [ref]$rect)) {
      $w = $rect.Right - $rect.Left
      $h = $rect.Bottom - $rect.Top
      if ($w -gt 20 -and $h -gt 8) {
        $script:found = $hwnd
        $script:foundPid = $procId
        return $false
      }
    }
  }
  return $true
}
[VovBandWin]::EnumChildWindows($tray, $callback, [IntPtr]::Zero) | Out-Null
if ($script:found -eq [IntPtr]::Zero) {
  if (-not $KeepRunning) { Stop-Process -Id $proc.Id -Force -ErrorAction SilentlyContinue }
  throw 'no vov child window inside Shell_TrayWnd was found'
}
$rect = New-Object VovBandWin+RECT
[VovBandWin]::GetWindowRect($script:found, [ref]$rect) | Out-Null
$x = [Math]::Max(0, $rect.Left - $Margin)
$y = [Math]::Max(0, $rect.Top - $Margin)
$w = $rect.Right - $rect.Left + 2 * $Margin
$h = $rect.Bottom - $rect.Top + 2 * $Margin
$bmp = New-Object System.Drawing.Bitmap($w, $h)
$g = [System.Drawing.Graphics]::FromImage($bmp)
$g.CopyFromScreen($x, $y, 0, 0, (New-Object System.Drawing.Size($w, $h)))
$g.Dispose()
$dir = Split-Path -Parent $Out
if ($dir -and -not (Test-Path $dir)) { New-Item -ItemType Directory -Path $dir | Out-Null }
$bmp.Save((Join-Path $root $Out), [System.Drawing.Imaging.ImageFormat]::Png)
$bmp.Dispose()
Write-Output ("OK {0} pid={1} hwnd={2} rect={3},{4} {5}x{6}" -f $Out, $script:foundPid, $script:found, $rect.Left, $rect.Top, ($rect.Right - $rect.Left), ($rect.Bottom - $rect.Top))
if (-not $KeepRunning) { Stop-Process -Id $proc.Id -Force -ErrorAction SilentlyContinue }