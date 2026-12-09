param([string]$Match='porcelain', [string]$Out)
Add-Type -AssemblyName System.Drawing
Add-Type @"
using System;
using System.Text;
using System.Runtime.InteropServices;
public class VovP {
  public delegate bool EnumProc(IntPtr h, IntPtr l);
  [DllImport("user32.dll")] public static extern bool EnumWindows(EnumProc cb, IntPtr l);
  [DllImport("user32.dll", CharSet=CharSet.Unicode)] public static extern int GetWindowTextW(IntPtr h, StringBuilder s, int n);
  [DllImport("user32.dll")] public static extern bool IsWindowVisible(IntPtr h);
  [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr h, out RECT r);
  [DllImport("user32.dll")] public static extern bool PrintWindow(IntPtr h, IntPtr hdc, uint flags);
  [DllImport("user32.dll")] public static extern uint GetWindowThreadProcessId(IntPtr h, out uint procId);
  [DllImport("user32.dll")] public static extern bool SetProcessDPIAware();
  [StructLayout(LayoutKind.Sequential)] public struct RECT { public int Left, Top, Right, Bottom; }
}
"@
[VovP]::SetProcessDPIAware() | Out-Null
$script:best = [IntPtr]::Zero; $script:bw = 0; $script:bh = 0
$cb = [VovP+EnumProc]{ param($h,$l)
  if (-not [VovP]::IsWindowVisible($h)) { return $true }
  $sb = New-Object System.Text.StringBuilder 512
  [VovP]::GetWindowTextW($h, $sb, 512) | Out-Null
  $t = $sb.ToString()
  if ($t.Length -eq 0 -or $t.IndexOf($Match, [StringComparison]::OrdinalIgnoreCase) -lt 0) { return $true }
  $procId = 0
  [VovP]::GetWindowThreadProcessId($h, [ref]$procId) | Out-Null
  $p = Get-Process -Id $procId -ErrorAction SilentlyContinue
  if (-not $p -or $p.ProcessName -ne 'vov') { return $true }
  $r = New-Object VovP+RECT
  [VovP]::GetWindowRect($h, [ref]$r) | Out-Null
  $w = $r.Right - $r.Left; $ht = $r.Bottom - $r.Top
  if ($w -gt $script:bw) { $script:bw=$w; $script:bh=$ht; $script:best=$h }
  return $true
}
[VovP]::EnumWindows($cb, [IntPtr]::Zero) | Out-Null
if ($script:best -eq [IntPtr]::Zero) { Write-Output 'NOWINDOW'; exit 1 }
$r = New-Object VovP+RECT
[VovP]::GetWindowRect($script:best, [ref]$r) | Out-Null
$w = $r.Right - $r.Left; $ht = $r.Bottom - $r.Top
$bmp = New-Object System.Drawing.Bitmap($w, $ht)
$g = [System.Drawing.Graphics]::FromImage($bmp)
$hdc = $g.GetHdc()
$ok = [VovP]::PrintWindow($script:best, $hdc, 2)
$g.ReleaseHdc($hdc)
$g.Dispose()
$bmp.Save($Out, [System.Drawing.Imaging.ImageFormat]::Png)
$bmp.Dispose()
Write-Output ("PRINT " + $ok + " " + $w + "x" + $ht + " " + $Out)
