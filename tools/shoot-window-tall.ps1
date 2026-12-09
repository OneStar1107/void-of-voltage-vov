param([string]$Match='porcelain', [string]$Out, [int]$Height=1700)
Add-Type -AssemblyName System.Drawing
Add-Type @"
using System;
using System.Text;
using System.Runtime.InteropServices;
public class VovT {
  public delegate bool EnumProc(IntPtr h, IntPtr l);
  [DllImport("user32.dll")] public static extern bool EnumWindows(EnumProc cb, IntPtr l);
  [DllImport("user32.dll", CharSet=CharSet.Unicode)] public static extern int GetWindowTextW(IntPtr h, StringBuilder s, int n);
  [DllImport("user32.dll")] public static extern bool IsWindowVisible(IntPtr h);
  [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr h, out RECT r);
  [DllImport("user32.dll")] public static extern bool PrintWindow(IntPtr h, IntPtr hdc, uint flags);
  [DllImport("user32.dll")] public static extern bool SetWindowPos(IntPtr h, IntPtr after, int x, int y, int cx, int cy, uint flags);
  [DllImport("user32.dll")] public static extern uint GetWindowThreadProcessId(IntPtr h, out uint procId);
  [DllImport("user32.dll")] public static extern bool SetProcessDPIAware();
  [StructLayout(LayoutKind.Sequential)] public struct RECT { public int Left, Top, Right, Bottom; }
}
"@
[VovT]::SetProcessDPIAware() | Out-Null
$script:best=[IntPtr]::Zero; $script:bw=0; $script:rect=New-Object VovT+RECT
$cb = [VovT+EnumProc]{ param($h,$l)
  if(-not [VovT]::IsWindowVisible($h)){return $true}
  $sb=New-Object System.Text.StringBuilder 512
  [VovT]::GetWindowTextW($h,$sb,512)|Out-Null; $t=$sb.ToString()
  if($t.Length -eq 0 -or $t.IndexOf($Match,[StringComparison]::OrdinalIgnoreCase) -lt 0){return $true}
  $procId=0; [VovT]::GetWindowThreadProcessId($h,[ref]$procId)|Out-Null
  $p=Get-Process -Id $procId -ErrorAction SilentlyContinue
  if(-not $p -or $p.ProcessName -ne 'vov'){return $true}
  $r=New-Object VovT+RECT; [VovT]::GetWindowRect($h,[ref]$r)|Out-Null
  $w=$r.Right-$r.Left
  if($w -gt $script:bw){$script:bw=$w; $script:best=$h; $script:rect=$r}
  return $true
}
[VovT]::EnumWindows($cb,[IntPtr]::Zero)|Out-Null
if($script:best -eq [IntPtr]::Zero){Write-Output 'NOWINDOW'; exit 1}
$r=$script:rect
$w=$r.Right-$r.Left; $origH=$r.Bottom-$r.Top
[VovT]::SetWindowPos($script:best,[IntPtr]::Zero,$r.Left,$r.Top,$w,$Height,0x0014)|Out-Null
Start-Sleep -Milliseconds 700
$r2=New-Object VovT+RECT; [VovT]::GetWindowRect($script:best,[ref]$r2)|Out-Null
$h2=$r2.Bottom-$r2.Top
$bmp=New-Object System.Drawing.Bitmap($w,$h2)
$g=[System.Drawing.Graphics]::FromImage($bmp); $hdc=$g.GetHdc()
[VovT]::PrintWindow($script:best,$hdc,2)|Out-Null
$g.ReleaseHdc($hdc); $g.Dispose()
$bmp.Save($Out,[System.Drawing.Imaging.ImageFormat]::Png); $bmp.Dispose()
[VovT]::SetWindowPos($script:best,[IntPtr]::Zero,$r.Left,$r.Top,$w,$origH,0x0014)|Out-Null
Write-Output ("OK " + $w + "x" + $h2 + " " + $Out)
