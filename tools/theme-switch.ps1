# Switch the Windows taskbar between dark and light for a screenshot run, then put
# it back. Only SystemUsesLightTheme is touched: the taskbar band follows the Windows
# mode (not the app mode), which is the same key VOV's taskbar ink reads.
#
#   powershell -ExecutionPolicy Bypass -File tools\theme-switch.ps1 -Light $true
#   powershell -ExecutionPolicy Bypass -File tools\theme-switch.ps1 -Restore
#
# The original value is saved to %TEMP%\vov-theme-backup.txt on the first call so a
# -Restore works even from another shell.
param([switch]$Light, [switch]$Restore)
$ErrorActionPreference = 'Stop'
$path = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Themes\Personalize'
$backup = Join-Path $env:TEMP 'vov-theme-backup.txt'

Add-Type @'
using System;
using System.Runtime.InteropServices;
public class VovTheme {
  [DllImport("user32.dll", CharSet = CharSet.Unicode)]
  public static extern IntPtr SendMessageTimeout(IntPtr hWnd, uint msg, IntPtr wParam, string lParam, uint flags, uint timeout, out IntPtr result);
}
'@

if ($Restore) {
  if (-not (Test-Path $backup)) { throw 'no theme backup; nothing to restore' }
  $value = (Get-Content $backup | Select-Object -First 1).Trim()
  Set-ItemProperty -Path $path -Name 'SystemUsesLightTheme' -Value ([int]$value)
} else {
  $current = (Get-ItemProperty -Path $path -Name 'SystemUsesLightTheme').SystemUsesLightTheme
  if (-not (Test-Path $backup)) { Set-Content -Path $backup -Value $current -Encoding ASCII }
  Set-ItemProperty -Path $path -Name 'SystemUsesLightTheme' -Value ([int][bool]$Light)
}
Start-Sleep -Milliseconds 200
$out = [IntPtr]::Zero
[VovTheme]::SendMessageTimeout([IntPtr]0xffff, 0x001A, [IntPtr]::Zero, 'ImmersiveColorSet', 2, 2000, [ref]$out) | Out-Null
$now = (Get-ItemProperty -Path $path -Name 'SystemUsesLightTheme').SystemUsesLightTheme
Write-Output ('SystemUsesLightTheme=' + $now)