# Reports the private working set of the VOV process tree.
# The task manager's "Memory" column is exactly this number; WorkingSet64 is not.
param([string]$Scenario = "auto", [string]$Name = "vov.exe")
$all = Get-CimInstance Win32_Process | Select-Object ProcessId, ParentProcessId, Name
$roots = @($all | Where-Object { $_.Name -eq $Name } | Select-Object -ExpandProperty ProcessId)
if ($roots.Count -eq 0) { Write-Output ('{"error":"' + $Name + ' is not running"}'); exit 1 }
$seen = New-Object System.Collections.Generic.HashSet[int]
$queue = New-Object System.Collections.Generic.Queue[int]
foreach ($r in $roots) { [void]$seen.Add([int]$r); $queue.Enqueue([int]$r) }
while ($queue.Count -gt 0) {
  $p = $queue.Dequeue()
  foreach ($c in ($all | Where-Object { $_.ParentProcessId -eq $p })) {
    if (-not $seen.Contains([int]$c.ProcessId)) { [void]$seen.Add([int]$c.ProcessId); $queue.Enqueue([int]$c.ProcessId) }
  }
}
$perf = Get-CimInstance Win32_PerfFormattedData_PerfProc_Process | Where-Object { $seen.Contains([int]$_.IDProcess) }
$sum = 0
$rows = @()
foreach ($p in $perf) {
  $mb = [math]::Round($p.WorkingSetPrivate / 1MB, 2)
  $sum += $p.WorkingSetPrivate
  $rows += [pscustomobject]@{ name = ($p.Name -replace '#\d+$',''); pid = $p.IDProcess; private_ws_mb = $mb }
}
$total = [math]::Round($sum / 1MB, 2)
$verdict = if ($total -le 10.0) { 'pass' } else { 'fail' }
[pscustomobject]@{ scenario = $Scenario; processes = $perf.Count; total_private_ws_mb = $total; limit_mb = 10.0; verdict = $verdict; rows = $rows } | ConvertTo-Json -Depth 4
