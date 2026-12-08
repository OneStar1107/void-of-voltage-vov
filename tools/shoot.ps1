param(
  [Parameter(Mandatory=$true)][string]$Page,
  [Parameter(Mandatory=$true)][string]$Name,
  [int]$W = 1440,
  [int]$H = 900,
  [int]$Budget = 4000,
  [string]$Root = (Join-Path $PSScriptRoot "..\design\prototypes"),
  [string]$OutDir = (Join-Path $PSScriptRoot "..\assets\screens")
)
# 说明：无头 Edge 的 --screenshot 在“中文/全角括号路径”上会失败，且 file:// URL 必须逐段百分号编码。
# 因此：URL 编码 + 先写 ASCII 临时路径，再复制到目标目录。
$ErrorActionPreference = "Continue"
$edge = "C:\Program Files (x86)\Microsoft\Edge\Application\msedge.exe"
New-Item -ItemType Directory -Force -Path $OutDir | Out-Null
$tmpShot = Join-Path $env:TEMP $Name
if (Test-Path $tmpShot) { Remove-Item $tmpShot -Force }
$segments = $Root.Replace("\","/").TrimStart("/").Split("/") | ForEach-Object { [uri]::EscapeDataString($_) }
$url = "file:///" + ($segments -join "/") + "/" + $Page
$ud = Join-Path $env:TEMP ("vov_" + [guid]::NewGuid().ToString("N").Substring(0,8))
$argList = @("--headless=new","--disable-gpu","--hide-scrollbars","--no-first-run","--no-default-browser-check","--user-data-dir=$ud","--window-size=$W,$H","--virtual-time-budget=$Budget","--run-all-compositor-stages-before-draw","--screenshot=$tmpShot",$url)
Start-Process -FilePath $edge -ArgumentList $argList -Wait -WindowStyle Hidden
for ($k = 0; $k -lt 60; $k++) { if (Test-Path $tmpShot) { break }; Start-Sleep -Milliseconds 250 }
if (Test-Path $tmpShot) {
  Copy-Item $tmpShot (Join-Path $OutDir $Name) -Force
  Write-Output ("OK " + (Get-Item $tmpShot).Length + " " + $Name)
} else { Write-Output ("FAIL " + $Name) }
