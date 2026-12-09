param([int]$X=0,[int]$Y=1530,[int]$W=1000,[int]$H=70,[string]$Out)
Add-Type -AssemblyName System.Drawing
Add-Type @"
using System;
using System.Runtime.InteropServices;
public class VovS {
  [DllImport("user32.dll")] public static extern bool SetProcessDPIAware();
}
"@
[VovS]::SetProcessDPIAware()|Out-Null
$bmp=New-Object System.Drawing.Bitmap($W,$H)
$g=[System.Drawing.Graphics]::FromImage($bmp)
$g.CopyFromScreen($X,$Y,0,0,(New-Object System.Drawing.Size($W,$H)))
$g.Dispose()
$bmp.Save($Out,[System.Drawing.Imaging.ImageFormat]::Png); $bmp.Dispose()
Write-Output ("OK " + $Out)
