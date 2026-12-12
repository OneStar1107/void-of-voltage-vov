#requires -Version 5.1
<#
.SYNOPSIS
  Measure the process set behind the VOV taskbar band: vov.exe, its WebView2 children,
  and the shared IME processes (ctfmon / TextInputHost / MsCtfMonitor).

.DESCRIPTION
  The harness waits until no vov.exe is running (it never kills a vov.exe this script
  did not start), launches the given exe, waits for the band
  window to appear under Shell_TrayWnd, then lets the app settle for WaitSec seconds
  (VOV trims its working set about 7 s after launch, so an earlier snapshot would
  measure pages that are about to be released) and takes one snapshot. That cycle is
  repeated Trials times, one launch per trial.

  Files: one JSON per trial, trials.csv (one row per trial), summary.csv (median, min,
  max per metric), and run.json (metadata). Nothing else is written: the Run key is
  only read, Explorer and the taskbar are never restarted, and the only cleanup is
  stopping the vov processes this script started.

  Memory is recorded three ways per process:
    working set        (Get-Process WorkingSet64; includes shared code pages)
    private WS         (PROCESS_MEMORY_COUNTERS_EX2.PrivateWorkingSetSize; the
                        Task Manager Memory column and the AppMetrics convention)
    private commit     (Get-Process PrivateMemorySize64)

.PARAMETER Exe
  Path to vov.exe (installed copy or a build output).

.PARAMETER Args
  Raw command line for the exe, as one string; empty means a normal launch. Quotes are
  passed through to the child, for example the two-argument form --panel=void.

.PARAMETER Trials
  Number of launch, measure, kill cycles. Default 5.

.PARAMETER Out
  Output directory. Default: <repo>/.dsh-meow/ime/<yyyyMMdd-HHmmss>-<label>.

.PARAMETER WaitSec
  Band wait timeout AND the minimum time the app gets before the snapshot. Default 8.

.PARAMETER Label
  Arm label recorded in the files, for example webview-band or native-band.

.EXAMPLE
  pwsh -NoProfile -File tools/ime-measure.ps1 -Exe "E:/Void Of Voltage/vov.exe" -Trials 5 -Label webview-band

.EXAMPLE
  powershell -NoProfile -File tools/ime-measure.ps1 -Exe "./app/src-tauri/target/release/vov.exe" -Args "--deelevated" -Trials 5 -Label native-band -WaitSec 8
#>
[CmdletBinding()]
param(
    [Parameter(Mandatory = $true, Position = 0)]
    [string]$Exe,

    [Alias("Args")]
    [string]$InputArgs = "",

    [ValidateRange(1, 50)]
    [int]$Trials = 5,

    [string]$Out = "",

    [ValidateRange(2, 180)]
    [int]$WaitSec = 8,

    [string]$Label = ""
)

$ErrorActionPreference = "Stop"

$RunKeyPath = "HKCU:\Software\Microsoft\Windows\CurrentVersion\Run"
$RunKeyName = "Void Of Voltage"
$ImeNames = @("ctfmon.exe", "textinputhost.exe", "msctfmonitor.exe")

if (-not ("ImeMeasureNative" -as [type])) {
    Add-Type -TypeDefinition @"
using System;
using System.Collections.Generic;
using System.Runtime.InteropServices;
using System.Text;

public class ImeMeasureNative
{
    public class Wnd
    {
        public long Hwnd;
        public int Pid;
        public int Tid;
        public string Class;
        public string Title;
        public bool Visible;
        public int Left;
        public int Top;
        public int Width;
        public int Height;
    }

    public class Mem
    {
        public bool Ok;
        public long WorkingSet;
        public long PrivateWorkingSet;
        public long PrivateCommit;
    }

    public class Tok
    {
        public bool Ok;
        public bool Elevated;
        public int ElevationType;
        public string IntegritySid;
        public string IntegrityLevel;
    }

    public delegate bool EnumProc(IntPtr hWnd, IntPtr lParam);

    [StructLayout(LayoutKind.Sequential)]
    public struct RECT
    {
        public int Left;
        public int Top;
        public int Right;
        public int Bottom;
    }

    [StructLayout(LayoutKind.Sequential)]
    public struct PMC
    {
        public uint cb;
        public uint PageFaultCount;
        public UIntPtr PeakWorkingSetSize;
        public UIntPtr WorkingSetSize;
        public UIntPtr QuotaPeakPagedPoolUsage;
        public UIntPtr QuotaPagedPoolUsage;
        public UIntPtr QuotaPeakNonPagedPoolUsage;
        public UIntPtr QuotaNonPagedPoolUsage;
        public UIntPtr PagefileUsage;
        public UIntPtr PeakPagefileUsage;
        public UIntPtr PrivateUsage;
        public UIntPtr PrivateWorkingSetSize;
        public UIntPtr SharedCommitUsage;
    }

    [DllImport("user32.dll")]
    private static extern bool EnumWindows(EnumProc cb, IntPtr lParam);
    [DllImport("user32.dll")]
    private static extern bool EnumChildWindows(IntPtr parent, EnumProc cb, IntPtr lParam);
    [DllImport("user32.dll", CharSet = CharSet.Unicode)]
    private static extern int GetClassNameW(IntPtr hWnd, StringBuilder sb, int max);
    [DllImport("user32.dll", CharSet = CharSet.Unicode)]
    private static extern int GetWindowTextW(IntPtr hWnd, StringBuilder sb, int max);
    [DllImport("user32.dll")]
    private static extern bool IsWindowVisible(IntPtr hWnd);
    [DllImport("user32.dll")]
    private static extern bool GetWindowRect(IntPtr hWnd, out RECT rect);
    [DllImport("user32.dll")]
    private static extern uint GetWindowThreadProcessId(IntPtr hWnd, out uint pid);
    [DllImport("user32.dll", CharSet = CharSet.Unicode)]
    public static extern IntPtr FindWindowW(string cls, string title);

    [DllImport("kernel32.dll", SetLastError = true)]
    private static extern IntPtr OpenProcess(uint access, bool inherit, int pid);
    [DllImport("kernel32.dll", SetLastError = true)]
    private static extern bool CloseHandle(IntPtr handle);
    [DllImport("advapi32.dll", SetLastError = true)]
    private static extern bool OpenProcessToken(IntPtr process, uint access, out IntPtr token);
    [DllImport("advapi32.dll", SetLastError = true)]
    private static extern bool GetTokenInformation(IntPtr token, int infoClass, IntPtr info, uint len, out uint ret);
    [DllImport("advapi32.dll", SetLastError = true, CharSet = CharSet.Unicode)]
    private static extern bool ConvertSidToStringSidW(IntPtr sid, out IntPtr str);
    [DllImport("kernel32.dll")]
    private static extern IntPtr LocalFree(IntPtr handle);
    [DllImport("psapi.dll", SetLastError = true)]
    private static extern bool GetProcessMemoryInfo(IntPtr process, ref PMC counters, uint cb);

    public static List<Wnd> TopLevelWindows()
    {
        List<Wnd> list = new List<Wnd>();
        EnumWindows(delegate(IntPtr handle, IntPtr param)
        {
            list.Add(Read(handle));
            return true;
        }, IntPtr.Zero);
        return list;
    }

    public static List<Wnd> DescendantWindows(IntPtr parent)
    {
        List<Wnd> list = new List<Wnd>();
        if (parent == IntPtr.Zero)
        {
            return list;
        }
        EnumChildWindows(parent, delegate(IntPtr handle, IntPtr param)
        {
            list.Add(Read(handle));
            return true;
        }, IntPtr.Zero);
        return list;
    }

    public static List<Wnd> DescendantWindowsOf(long hwnd)
    {
        return DescendantWindows(new IntPtr(hwnd));
    }

    private static Wnd Read(IntPtr handle)
    {
        Wnd window = new Wnd();
        window.Hwnd = handle.ToInt64();
        uint pid = 0;
        window.Tid = (int)GetWindowThreadProcessId(handle, out pid);
        window.Pid = (int)pid;
        StringBuilder cls = new StringBuilder(256);
        GetClassNameW(handle, cls, cls.Capacity);
        window.Class = cls.ToString();
        StringBuilder title = new StringBuilder(512);
        GetWindowTextW(handle, title, title.Capacity);
        window.Title = title.ToString();
        window.Visible = IsWindowVisible(handle);
        RECT rect;
        if (GetWindowRect(handle, out rect))
        {
            window.Left = rect.Left;
            window.Top = rect.Top;
            window.Width = rect.Right - rect.Left;
            window.Height = rect.Bottom - rect.Top;
        }
        return window;
    }

    public static Mem Memory(int pid)
    {
        Mem mem = new Mem();
        IntPtr process = OpenProcess(0x1000 | 0x0010, false, pid);
        if (process == IntPtr.Zero)
        {
            return mem;
        }
        try
        {
            PMC counters = new PMC();
            counters.cb = (uint)Marshal.SizeOf(typeof(PMC));
            if (GetProcessMemoryInfo(process, ref counters, counters.cb))
            {
                mem.Ok = true;
                mem.WorkingSet = (long)counters.WorkingSetSize.ToUInt64();
                mem.PrivateWorkingSet = (long)counters.PrivateWorkingSetSize.ToUInt64();
                mem.PrivateCommit = (long)counters.PrivateUsage.ToUInt64();
            }
        }
        finally
        {
            CloseHandle(process);
        }
        return mem;
    }

    public static Tok Token(int pid)
    {
        Tok result = new Tok();
        IntPtr process = OpenProcess(0x1000, false, pid);
        if (process == IntPtr.Zero)
        {
            return result;
        }
        IntPtr token = IntPtr.Zero;
        try
        {
            if (!OpenProcessToken(process, 0x0008, out token))
            {
                return result;
            }
            IntPtr buffer = Marshal.AllocHGlobal(64);
            try
            {
                uint returned;
                if (GetTokenInformation(token, 20, buffer, 64, out returned))
                {
                    result.Elevated = Marshal.ReadInt32(buffer) != 0;
                }
                if (GetTokenInformation(token, 18, buffer, 64, out returned))
                {
                    result.ElevationType = Marshal.ReadInt32(buffer);
                }
            }
            finally
            {
                Marshal.FreeHGlobal(buffer);
            }
            IntPtr level = Marshal.AllocHGlobal(256);
            try
            {
                uint returned;
                if (GetTokenInformation(token, 25, level, 256, out returned))
                {
                    IntPtr sid = Marshal.ReadIntPtr(level);
                    IntPtr text;
                    if (ConvertSidToStringSidW(sid, out text))
                    {
                        result.IntegritySid = Marshal.PtrToStringUni(text);
                        LocalFree(text);
                    }
                }
            }
            finally
            {
                Marshal.FreeHGlobal(level);
            }
            result.Ok = true;
            result.IntegrityLevel = IntegrityName(result.IntegritySid);
            return result;
        }
        finally
        {
            if (token != IntPtr.Zero)
            {
                CloseHandle(token);
            }
            CloseHandle(process);
        }
    }

    private static string IntegrityName(string sid)
    {
        if (String.IsNullOrEmpty(sid))
        {
            return "unknown";
        }
        int cut = sid.LastIndexOf("-");
        string last = cut >= 0 ? sid.Substring(cut + 1) : sid;
        int rid = 0;
        if (!Int32.TryParse(last, out rid))
        {
            return "unknown";
        }
        if (rid >= 0x5000) return "Protected";
        if (rid >= 0x4000) return "System";
        if (rid >= 0x3000) return "High";
        if (rid >= 0x2100) return "MediumPlus";
        if (rid >= 0x2000) return "Medium";
        if (rid >= 0x1000) return "Low";
        return "Untrusted";
    }
}
"@
}

function Get-ScriptDirectory {
    if ($PSScriptRoot) { return $PSScriptRoot }
    return (Get-Location).Path
}

function ConvertTo-MiB([double]$bytes) {
    if ($bytes -le 0) { return 0.0 }
    return [math]::Round($bytes / 1048576.0, 2)
}

function Get-Median([object[]]$values) {
    $numbers = @($values | Where-Object { $null -ne $_ } | ForEach-Object { [double]$_ } | Sort-Object)
    if ($numbers.Count -eq 0) { return $null }
    $middle = [int][math]::Floor($numbers.Count / 2)
    if (($numbers.Count % 2) -eq 1) { return [double]$numbers[$middle] }
    return ([double]$numbers[$middle - 1] + [double]$numbers[$middle]) / 2.0
}

function Get-MinValue([object[]]$values) {
    $numbers = @($values | Where-Object { $null -ne $_ } | ForEach-Object { [double]$_ } | Sort-Object)
    if ($numbers.Count -eq 0) { return $null }
    return [double]$numbers[0]
}

function Get-MaxValue([object[]]$values) {
    $numbers = @($values | Where-Object { $null -ne $_ } | ForEach-Object { [double]$_ } | Sort-Object)
    if ($numbers.Count -eq 0) { return $null }
    return [double]$numbers[$numbers.Count - 1]
}

function Get-MinMax([object[]]$values) {
    $numbers = @($values | Where-Object { $null -ne $_ } | ForEach-Object { [double]$_ } | Sort-Object)
    if ($numbers.Count -eq 0) { return "" }
    if ($numbers.Count -eq 1) { return ("{0:0.0}" -f $numbers[0]) }
    return ("{0:0.0}..{1:0.0}" -f $numbers[0], $numbers[$numbers.Count - 1])
}

function Format-MedianRange([object[]]$values) {
    $median = Get-Median $values
    if ($null -eq $median) { return "-" }
    return ("{0:0.0} [{1}]" -f $median, (Get-MinMax $values))
}

function Get-RunKeyValue {
    try {
        $item = Get-ItemProperty -Path $RunKeyPath -Name $RunKeyName -ErrorAction Stop
        $property = $item.PSObject.Properties[$RunKeyName]
        if ($null -eq $property) { return $null }
        return [string]$property.Value
    } catch {
        return $null
    }
}

function Test-IsElevated {
    $identity = [Security.Principal.WindowsIdentity]::GetCurrent()
    $principal = New-Object Security.Principal.WindowsPrincipal($identity)
    return $principal.IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator)
}

function Get-VovProcesses {
    return @(Get-Process -Name vov -ErrorAction SilentlyContinue)
}

function Stop-OwnedVov([int[]]$ownedPids) {
    $watch = @($ownedPids | Where-Object { $_ -gt 0 } | Select-Object -Unique)
    if ($watch.Count -eq 0) { return $true }
    $deadline = (Get-Date).AddSeconds(15)
    while ($true) {
        $remaining = @()
        foreach ($processId in $watch) {
            if (Get-Process -Id $processId -ErrorAction SilentlyContinue) { $remaining += $processId }
        }
        if ($remaining.Count -eq 0) { break }
        if ((Get-Date) -gt $deadline) { return $false }
        foreach ($processId in $remaining) {
            try { Stop-Process -Id $processId -Force -ErrorAction SilentlyContinue } catch { }
        }
        Start-Sleep -Milliseconds 250
    }
    # Let WebView2 children and the user-data lock settle before the next launch;
    # a forced kill followed too quickly can make the next WebView2 environment
    # creation fail with ERROR_BUSY.
    Start-Sleep -Milliseconds 1500
    return $true
}

function Wait-ForNoVov([int]$timeoutSec) {
    $deadline = (Get-Date).AddSeconds($timeoutSec)
    while ($true) {
        if (@(Get-VovProcesses).Count -eq 0) { return $true }
        if ((Get-Date) -gt $deadline) { return $false }
        Start-Sleep -Milliseconds 500
    }
}

# A vov.exe is ours only when it is the process this script started, or a direct
# child of it (vov de-elevates itself through CreateProcessWithTokenW). Anything
# else belongs to the user or to another agent and is never killed.
function Update-OwnedVov([int]$launcherPid, [int[]]$owned) {
    $result = New-Object System.Collections.ArrayList
    foreach ($id in $owned) {
        if ($id -gt 0 -and -not ($result -contains [int]$id)) { [void]$result.Add([int]$id) }
    }
    if ($launcherPid -gt 0 -and -not ($result -contains $launcherPid)) { [void]$result.Add($launcherPid) }
    $rows = @(Get-CimInstance Win32_Process -Filter "Name='vov.exe'" -ErrorAction SilentlyContinue | Select-Object ProcessId, ParentProcessId)
    foreach ($row in $rows) {
        $processId = [int]$row.ProcessId
        if ($result -contains $processId) { continue }
        $parent = [int]$row.ParentProcessId
        if ($processId -eq $launcherPid -or $parent -eq $launcherPid -or ($result -contains $parent)) {
            [void]$result.Add($processId)
        }
    }
    return @($result)
}

function Get-ProcessTable {
    return @(Get-CimInstance Win32_Process -ErrorAction Stop | Select-Object ProcessId, ParentProcessId, Name, ExecutablePath, CommandLine)
}

function Get-DescendantIds([uint32[]]$roots, $table) {
    $children = @{}
    foreach ($row in $table) {
        $parent = [uint32]$row.ParentProcessId
        if (-not $children.ContainsKey($parent)) {
            $children[$parent] = New-Object System.Collections.ArrayList
        }
        [void]$children[$parent].Add([uint32]$row.ProcessId)
    }
    $seen = @{}
    $queue = New-Object System.Collections.Queue
    foreach ($root in $roots) {
        if (-not $seen.ContainsKey($root)) {
            $seen[$root] = $true
            $queue.Enqueue($root)
        }
    }
    $descendants = New-Object System.Collections.ArrayList
    while ($queue.Count -gt 0) {
        $current = [uint32]$queue.Dequeue()
        if (-not $children.ContainsKey($current)) { continue }
        foreach ($kid in $children[$current]) {
            if (-not $seen.ContainsKey($kid)) {
                $seen[$kid] = $true
                [void]$descendants.Add($kid)
                $queue.Enqueue($kid)
            }
        }
    }
    return @($descendants)
}

function Get-RoleFromRow($row) {
    if ($row.Name -ieq "vov.exe") { return "main" }
    $commandLine = [string]$row.CommandLine
    if ($commandLine -match "--type=renderer") { return "renderer" }
    if ($commandLine -match "--type=gpu-process") { return "gpu" }
    if ($commandLine -match "--type=utility") { return "utility" }
    if ($commandLine -match "--type=crashpad-handler") { return "crashpad" }
    if ($row.Name -ieq "msedgewebview2.exe") { return "browser" }
    return "process"
}

function Get-ProcessRecord($row) {
    $processId = [uint32]$row.ProcessId
    $process = Get-Process -Id ([int]$processId) -ErrorAction SilentlyContinue
    $memory = [ImeMeasureNative]::Memory([int]$processId)
    $workingSetBytes = 0.0
    $privateCommitBytes = 0.0
    if ($process) {
        $workingSetBytes = [double]$process.WorkingSet64
        $privateCommitBytes = [double]$process.PrivateMemorySize64
    } elseif ($memory.Ok) {
        $workingSetBytes = [double]$memory.WorkingSet
        $privateCommitBytes = [double]$memory.PrivateCommit
    }
    $privateWorkingSetBytes = 0.0
    if ($memory.Ok) { $privateWorkingSetBytes = [double]$memory.PrivateWorkingSet }
    return [pscustomobject]@{
        pid = [int]$processId
        parent = [int]$row.ParentProcessId
        name = [string]$row.Name
        role = (Get-RoleFromRow $row)
        workingSetMiB = ConvertTo-MiB $workingSetBytes
        privateWorkingSetMiB = ConvertTo-MiB $privateWorkingSetBytes
        privateCommitMiB = ConvertTo-MiB $privateCommitBytes
        workingSetBytes = [int64]$workingSetBytes
        privateWorkingSetBytes = [int64]$privateWorkingSetBytes
        privateCommitBytes = [int64]$privateCommitBytes
        memoryOk = [bool]$memory.Ok
        msctfLoaded = $null
        imm32Loaded = $null
    }
}

function Add-ModuleFlags($record) {
    $msctf = $false
    $imm32 = $false
    try {
        $process = Get-Process -Id $record.pid -ErrorAction Stop
        foreach ($module in $process.Modules) {
            $name = $module.ModuleName.ToLowerInvariant()
            if ($name -eq "msctf.dll") { $msctf = $true }
            if ($name -eq "imm32.dll") { $imm32 = $true }
        }
    } catch {
        # A process that exits mid-enumeration simply has no module flags.
    }
    $record.msctfLoaded = $msctf
    $record.imm32Loaded = $imm32
    return $record
}

function Get-GroupSummary($records) {
    $list = @($records)
    $workingSet = 0.0
    $privateWorkingSet = 0.0
    $privateCommit = 0.0
    foreach ($record in $list) {
        $workingSet += $record.workingSetBytes
        $privateWorkingSet += $record.privateWorkingSetBytes
        $privateCommit += $record.privateCommitBytes
    }
    return [pscustomobject]@{
        count = $list.Count
        workingSetMiB = ConvertTo-MiB $workingSet
        privateWorkingSetMiB = ConvertTo-MiB $privateWorkingSet
        privateCommitMiB = ConvertTo-MiB $privateCommit
        workingSetBytes = [int64]$workingSet
        privateWorkingSetBytes = [int64]$privateWorkingSet
        privateCommitBytes = [int64]$privateCommit
    }
}

function Get-ImeNameSummary($records, [string]$name) {
    $matched = @($records | Where-Object { $_.name.ToLowerInvariant() -eq $name })
    return Get-GroupSummary $matched
}

function Get-ImeProcesses($table) {
    return @($table | Where-Object { $ImeNames -contains $_.Name.ToLowerInvariant() })
}

function Get-WindowRecord($window) {
    return [pscustomobject]@{
        hwnd = ("0x{0:X}" -f $window.Hwnd)
        pid = [int]$window.Pid
        tid = [int]$window.Tid
        class = [string]$window.Class
        title = [string]$window.Title
        visible = [bool]$window.Visible
        left = [int]$window.Left
        top = [int]$window.Top
        width = [int]$window.Width
        height = [int]$window.Height
        areaPx = [int]$window.Width * [int]$window.Height
    }
}

function Get-ColdSnapshot {
    $table = Get-ProcessTable
    $imeRows = Get-ImeProcesses $table
    $imeRecords = @()
    foreach ($row in $imeRows) { $imeRecords += Get-ProcessRecord $row }
    $byName = @{}
    foreach ($name in $ImeNames) { $byName[$name] = Get-ImeNameSummary $imeRecords $name }
    return [pscustomobject]@{
        takenAt = (Get-Date).ToString("o")
        vovCount = @($table | Where-Object { $_.Name -ieq "vov.exe" }).Count
        vovPids = @($table | Where-Object { $_.Name -ieq "vov.exe" } | ForEach-Object { [int]$_.ProcessId })
        ime = $imeRecords
        imeSummary = (Get-GroupSummary $imeRecords)
        imeByName = $byName
        systemWebview2Count = @($table | Where-Object { $_.Name -ieq "msedgewebview2.exe" }).Count
    }
}

function Get-WarmSnapshot([int[]]$rootPids) {
    $table = Get-ProcessTable
    $roots = @($rootPids | Where-Object { $_ -gt 0 })
    $descendants = @(Get-DescendantIds $roots $table)
    $byId = @{}
    foreach ($row in $table) { $byId[[uint32]$row.ProcessId] = $row }
    $foreignVov = @($table | Where-Object { $_.Name -ieq "vov.exe" -and -not ($roots -contains [int]$_.ProcessId) })

    $vovRecords = @()
    foreach ($root in $roots) {
        $row = $byId[[uint32]$root]
        if ($row) { $vovRecords += Get-ProcessRecord $row }
    }
    $webviewRecords = @()
    $otherRecords = @()
    foreach ($processId in $descendants) {
        $row = $byId[[uint32]$processId]
        if (-not $row) { continue }
        if ($row.Name -ieq "msedgewebview2.exe") {
            $webviewRecords += Get-ProcessRecord $row
        } else {
            $otherRecords += Get-ProcessRecord $row
        }
    }
    foreach ($record in @($vovRecords) + @($webviewRecords)) { [void](Add-ModuleFlags $record) }

    $imeRows = Get-ImeProcesses $table
    $imeRecords = @()
    foreach ($row in $imeRows) { $imeRecords += Get-ProcessRecord $row }

    $treeIds = @{}
    foreach ($processId in @($roots) + @($descendants)) { $treeIds[[int]$processId] = $true }
    $rootIds = @{}
    foreach ($processId in $roots) { $rootIds[[int]$processId] = $true }

    $taskbar = [ImeMeasureNative]::FindWindowW("Shell_TrayWnd", $null)
    $bandAll = @()
    if ($taskbar -ne [IntPtr]::Zero) { $bandAll = @([ImeMeasureNative]::DescendantWindows($taskbar)) }
    $bandOwned = @($bandAll | Where-Object { $treeIds.ContainsKey([int]$_.Pid) })
    $bandSized = @($bandOwned | Where-Object { $_.Width -gt 0 -and $_.Height -gt 0 })
    $bandHost = $bandSized | Where-Object { $_.Class -eq "Tauri Window" } | Select-Object -First 1
    if (-not $bandHost) { $bandHost = $bandSized | Select-Object -First 1 }
    $bandRecords = @()
    foreach ($window in $bandSized) { $bandRecords += Get-WindowRecord $window }
    $bandArea = 0
    foreach ($record in $bandRecords) { if ($record.areaPx -gt $bandArea) { $bandArea = $record.areaPx } }

    $topAll = @([ImeMeasureNative]::TopLevelWindows())
    $vovTop = @($topAll | Where-Object { $rootIds.ContainsKey([int]$_.Pid) })
    $topRecords = @()
    foreach ($window in $vovTop) { $topRecords += Get-WindowRecord $window }
    $visibleTop = @($topRecords | Where-Object { $_.visible -and $_.width -gt 0 -and $_.height -gt 0 })
    $topArea = 0
    foreach ($record in $visibleTop) { $topArea += $record.areaPx }
    # IME / MSCTFIME windows are created per thread by the IME stack and are not
    # app windows; count them apart so the two arms compare like with like.
    $appTop = @($topRecords | Where-Object { -not ($_.class -like "IME*" -or $_.class -like "MSCTFIME*") })
    $appVisible = @($appTop | Where-Object { $_.visible -and $_.width -gt 0 -and $_.height -gt 0 })
    $appArea = 0
    foreach ($record in $appTop) { $appArea += $record.areaPx }
    $appVisibleArea = 0
    foreach ($record in $appVisible) { $appVisibleArea += $record.areaPx }

    # IME / TSF windows are owned per thread; collect them across the whole tree.
    $imeWindows = @()
    $seenHwnd = @{}
    $windowPool = @($topAll) + @($bandAll)
    foreach ($window in $windowPool) {
        if (-not $treeIds.ContainsKey([int]$window.Pid)) { continue }
        if (-not ($window.Class -like "IME*" -or $window.Class -like "MSCTFIME*")) { continue }
        $key = "0x{0:X}" -f $window.Hwnd
        if ($seenHwnd.ContainsKey($key)) { continue }
        $seenHwnd[$key] = $true
        $imeWindows += Get-WindowRecord $window
    }

    $runKeyNow = Get-RunKeyValue
    $tokens = @()
    foreach ($record in $vovRecords) {
        $token = [ImeMeasureNative]::Token([int]$record.pid)
        $tokens += [pscustomobject]@{
            pid = $record.pid
            ok = $token.Ok
            elevated = $token.Elevated
            elevationType = $token.ElevationType
            integrity = $token.IntegrityLevel
            integritySid = $token.IntegritySid
        }
    }

    $rendererRecords = @($webviewRecords | Where-Object { $_.role -eq "renderer" })
    $browserRecords = @($webviewRecords | Where-Object { $_.role -eq "browser" })
    $gpuRecords = @($webviewRecords | Where-Object { $_.role -eq "gpu" })
    $helperRecords = @($webviewRecords | Where-Object { $_.role -eq "utility" -or $_.role -eq "crashpad" -or $_.role -eq "process" })

    return [pscustomobject]@{
        takenAt = (Get-Date).ToString("o")
        roots = $roots
        descendants = $descendants
        vov = $vovRecords
        webview = $webviewRecords
        otherDescendants = $otherRecords
        ime = $imeRecords
        tokens = $tokens
        systemWebview2Count = @($table | Where-Object { $_.Name -ieq "msedgewebview2.exe" }).Count
        vovSummary = (Get-GroupSummary $vovRecords)
        browser = $browserRecords
        renderer = $rendererRecords
        gpu = $gpuRecords
        helper = $helperRecords
        browserSummary = (Get-GroupSummary $browserRecords)
        rendererSummary = (Get-GroupSummary $rendererRecords)
        gpuSummary = (Get-GroupSummary $gpuRecords)
        helperSummary = (Get-GroupSummary $helperRecords)
        webviewSummary = (Get-GroupSummary $webviewRecords)
        treeSummary = (Get-GroupSummary (@($vovRecords) + @($webviewRecords)))
        imeSummary = (Get-GroupSummary $imeRecords)
        imeByName = @{
            "ctfmon.exe" = (Get-ImeNameSummary $imeRecords "ctfmon.exe")
            "textinputhost.exe" = (Get-ImeNameSummary $imeRecords "textinputhost.exe")
            "msctfmonitor.exe" = (Get-ImeNameSummary $imeRecords "msctfmonitor.exe")
        }
        bandHost = $bandHost
        bandWindows = $bandRecords
        bandAreaPx = $bandArea
        topLevel = $topRecords
        topLevelVisibleCount = $visibleTop.Count
        topLevelVisibleAreaPx = $topArea
        appTopLevelCount = $appTop.Count
        appTopLevelVisibleCount = $appVisible.Count
        appTopLevelAreaPx = $appArea
        appTopLevelVisibleAreaPx = $appVisibleArea
        imeWindows = $imeWindows
        runKeyNow = $runKeyNow
        foreignVov = $foreignVov
    }
}

# ---------------------------------------------------------------- main
$scriptDirectory = Get-ScriptDirectory
$repoRoot = Split-Path -Parent $scriptDirectory
if (-not $Label) { $Label = [System.IO.Path]::GetFileNameWithoutExtension($Exe) }
$labelSafe = ($Label -replace "[^A-Za-z0-9._-]", "-")
if (-not $Out) {
    $stamp = Get-Date -Format "yyyyMMdd-HHmmss"
    $imeRoot = Join-Path (Join-Path $repoRoot ".dsh-meow") "ime"
    $Out = Join-Path $imeRoot ($stamp + "-" + $labelSafe)
}
if (-not (Test-Path -LiteralPath $Exe)) { throw ("Exe not found: " + $Exe) }
$Exe = [System.IO.Path]::GetFullPath($Exe)
$Out = [System.IO.Path]::GetFullPath($Out)
if (-not (Test-Path -LiteralPath $Out)) { [void](New-Item -ItemType Directory -Force -Path $Out) }

$expectedRunKey = Get-RunKeyValue
$startedAt = Get-Date

Write-Host ""
Write-Host "VOV band / IME measurement"
Write-Host ("  exe        : " + $Exe)
Write-Host ("  args       : " + $InputArgs)
Write-Host ("  trials     : " + $Trials + "   wait: " + $WaitSec + " s")
Write-Host ("  output     : " + $Out)
Write-Host ("  launch shell elevated: " + (Test-IsElevated))
Write-Host ("  Run key    : " + $(if ($null -eq $expectedRunKey) { "<absent>" } else { $expectedRunKey }))

$trialRows = New-Object System.Collections.ArrayList
$runWarnings = New-Object System.Collections.ArrayList

$contaminated = $false
$foreignVovSeen = New-Object System.Collections.ArrayList
$ownedPids = @()
$retryUsed = @{}

for ($trialIndex = 1; $trialIndex -le $Trials; $trialIndex++) {
    Write-Host ("[trial {0}/{1}] waiting for exclusive vov.exe ownership (up to 60 s)" -f $trialIndex, $Trials)
    if (-not (Wait-ForNoVov 60)) {
        $foreignIds = @(Get-VovProcesses | ForEach-Object { [int]$_.Id })
        foreach ($foreignId in $foreignIds) { if (-not ($foreignVovSeen -contains $foreignId)) { [void]$foreignVovSeen.Add($foreignId) } }
        [void]$runWarnings.Add("foreign vov.exe still running before trial " + $trialIndex + ": " + ($foreignIds -join ",") + "; trial not started, run marked contaminated")
        $contaminated = $true
        break
    }

    $cold = Get-ColdSnapshot
    if ($cold.vovCount -ne 0) {
        throw ("A vov.exe process is still running before launch: " + ($cold.vovPids -join ","))
    }

    $launchTime = Get-Date
    $launcherPid = 0
    try {
        if ($InputArgs) {
            $launcher = Start-Process -FilePath $Exe -ArgumentList $InputArgs -PassThru
        } else {
            $launcher = Start-Process -FilePath $Exe -PassThru
        }
        if ($launcher) { $launcherPid = $launcher.Id }
    } catch {
        throw ("Could not start " + $Exe + ": " + $_.Exception.Message)
    }

    $bandReady = $false
    $bandReadyMs = $null
    $bandDeadline = $launchTime.AddSeconds($WaitSec)
    $bandWindowCountAtReady = 0
    $readyMainPids = @()
    $ownedPids = @()
    $seenVovIds = @{}
    $foreignStreak = 0
    $trialContaminated = $false
    while ((Get-Date) -lt $bandDeadline) {
        $currentVov = @(Get-VovProcesses)
        $newVov = @($currentVov | Where-Object { -not $seenVovIds.ContainsKey([int]$_.Id) })
        if ($newVov.Count -gt 0) {
            $ownedPids = @(Update-OwnedVov $launcherPid $ownedPids)
            foreach ($process in $currentVov) { $seenVovIds[[int]$process.Id] = $true }
        }
        $nowProcs = @($currentVov | Where-Object { $ownedPids -contains [int]$_.Id })
        $foreignNow = @($currentVov | Where-Object { -not ($ownedPids -contains [int]$_.Id) -and [int]$_.Id -ne $launcherPid })
        if ($foreignNow.Count -gt 0) {
            $foreignStreak++
            foreach ($process in $foreignNow) {
                if (-not ($foreignVovSeen -contains [int]$process.Id)) { [void]$foreignVovSeen.Add([int]$process.Id) }
            }
            if ($foreignStreak -ge 3) {
                $trialContaminated = $true
                [void]$runWarnings.Add("foreign vov.exe appeared during trial " + $trialIndex + ": " + (($foreignNow | ForEach-Object { [int]$_.Id }) -join ",") + "; trial aborted, run marked contaminated")
                break
            }
        } else {
            $foreignStreak = 0
        }
        if ($nowProcs.Count -gt 0) {
            $nowIds = @($nowProcs | ForEach-Object { [int]$_.Id })
            $taskbar = [ImeMeasureNative]::FindWindowW("Shell_TrayWnd", $null)
            if ($taskbar -ne [IntPtr]::Zero) {
                $desc = @([ImeMeasureNative]::DescendantWindows($taskbar))
                $hit = @($desc | Where-Object { $nowIds -contains [int]$_.Pid -and $_.Width -gt 0 -and $_.Height -gt 0 })
                if ($hit.Count -gt 0) {
                    $bandReady = $true
                    $bandReadyMs = ((Get-Date) - $launchTime).TotalMilliseconds
                    $bandWindowCountAtReady = $hit.Count
                    $readyMainPids = @($nowIds)
                    break
                }
            }
        }
        Start-Sleep -Milliseconds 250
    }

    if ($trialContaminated) {
        $contaminated = $true
        if (-not (Stop-OwnedVov $ownedPids)) { [void]$runWarnings.Add("could not stop the vov.exe this script started after trial " + $trialIndex) }
        break
    }

    # Settle floor: the app trims its working set about 7 s after launch.
    $settleAt = $launchTime.AddSeconds($WaitSec)
    $remainingMs = ($settleAt - (Get-Date)).TotalMilliseconds
    if ($remainingMs -gt 0) { Start-Sleep -Milliseconds ([int][math]::Ceiling($remainingMs)) }

    $snapshot = Get-WarmSnapshot $ownedPids
    $foreignAtSnapshot = @($snapshot.foreignVov | ForEach-Object { [int]$_.ProcessId })
    if ($foreignAtSnapshot.Count -gt 0) {
        foreach ($foreignId in $foreignAtSnapshot) { if (-not ($foreignVovSeen -contains $foreignId)) { [void]$foreignVovSeen.Add($foreignId) } }
        $trialContaminated = $true
        [void]$runWarnings.Add("foreign vov.exe present in the snapshot of trial " + $trialIndex + ": " + ($foreignAtSnapshot -join ",") + "; trial marked contaminated")
    }

    # A band host without its WebView2 tree is a failed start, not a valid arm:
    # the WebView2 environment occasionally fails to come up right after a forced
    # kill. Retry the trial once instead of mixing zeros into the medians.
    $invalidReasons = @()
    if ($snapshot.vov.Count -eq 0) { $invalidReasons += "no vov.exe at snapshot" }
    if ($snapshot.browser.Count -eq 0) { $invalidReasons += "no WebView2 browser process at snapshot" }
    if ($snapshot.renderer.Count -eq 0) { $invalidReasons += "no WebView2 renderer process at snapshot" }
    if ($bandReady -and $readyMainPids.Count -gt 0) {
        $snapshotMainPids = @($snapshot.vov | ForEach-Object { $_.pid })
        foreach ($readyId in $readyMainPids) {
            if (-not ($snapshotMainPids -contains $readyId)) {
                $invalidReasons += ("main vov pid changed from " + $readyId + " to " + ($snapshotMainPids -join ","))
            }
        }
    }
    if ($invalidReasons.Count -gt 0) {
        $reasonText = (($invalidReasons | Select-Object -Unique) -join "; ")
        if (-not $retryUsed.ContainsKey($trialIndex)) { $retryUsed[$trialIndex] = 0 }
        if ($retryUsed[$trialIndex] -lt 1) {
            $retryUsed[$trialIndex]++
            Write-Warning ("[trial {0}] invalid attempt: {1}; relaunching once" -f $trialIndex, $reasonText)
            [void]$runWarnings.Add("trial " + $trialIndex + " attempt invalid: " + $reasonText + "; relaunched once")
            if (-not (Stop-OwnedVov $ownedPids)) { throw "Could not stop the vov.exe this script started." }
            $trialIndex--
            continue
        }
        $contaminated = $true
        [void]$runWarnings.Add("trial " + $trialIndex + " still invalid after retry: " + $reasonText + "; run marked contaminated")
        $invalidReport = [ordered]@{
            trial = $trialIndex
            invalid = $true
            reasons = $invalidReasons
            startedAt = $launchTime.ToString("o")
            invalidAt = (Get-Date).ToString("o")
            payload = [ordered]@{
                vov = $snapshot.vovSummary
                browser = $snapshot.browserSummary
                renderer = $snapshot.rendererSummary
                webview2 = $snapshot.webviewSummary
                ime = $snapshot.imeSummary
                bandReady = $bandReady
                bandReadyMs = $bandReadyMs
                foreignVov = @($foreignAtSnapshot)
            }
        }
        $invalidPath = Join-Path $Out ("trial-{0:00}-invalid.json" -f $trialIndex)
        $invalidReport | ConvertTo-Json -Depth 6 | Set-Content -LiteralPath $invalidPath -Encoding UTF8
        if (-not (Stop-OwnedVov $ownedPids)) { [void]$runWarnings.Add("could not stop the vov.exe this script started after an invalid trial") }
        break
    }

    $warnings = @()
    $mainProcesses = @($snapshot.vov)
    if (-not $bandReady) { $warnings += ("band window not found under Shell_TrayWnd within " + $WaitSec + " s") }
    if ($mainProcesses.Count -eq 0) { $warnings += "no vov.exe process after launch" }
    if ($mainProcesses.Count -gt 1) { $warnings += ("more than one vov.exe process: " + (($mainProcesses | ForEach-Object { $_.pid }) -join ",")) }
    if ($snapshot.renderer.Count -eq 0) { $warnings += "no WebView2 renderer process in the vov tree" }
    foreach ($token in $snapshot.tokens) {
        if ($token.ok -and $token.elevated) {
            $warnings += ("vov pid " + $token.pid + " is elevated (" + $token.integrity + "); the band cannot attach to Explorer")
        }
    }
    $runKeyUnchanged = ([string]$expectedRunKey -ceq [string]$snapshot.runKeyNow)
    if (-not $runKeyUnchanged) {
        $warnings += ("Run key changed: expected [" + $expectedRunKey + "] actual [" + $snapshot.runKeyNow + "]")
    }

    $ctfmon = $snapshot.imeByName["ctfmon.exe"]
    $textInputHost = $snapshot.imeByName["textinputhost.exe"]
    $msCtfMonitor = $snapshot.imeByName["msctfmonitor.exe"]
    $deltaImeCount = $snapshot.imeSummary.count - $cold.imeSummary.count
    $deltaImeWorkingSet = [math]::Round($snapshot.imeSummary.workingSetMiB - $cold.imeSummary.workingSetMiB, 2)
    $deltaImePrivateWorkingSet = [math]::Round($snapshot.imeSummary.privateWorkingSetMiB - $cold.imeSummary.privateWorkingSetMiB, 2)
    $deltaImePrivateCommit = [math]::Round($snapshot.imeSummary.privateCommitMiB - $cold.imeSummary.privateCommitMiB, 2)

    $mainMsctf = $false
    $mainImm32 = $false
    foreach ($record in $snapshot.vov) {
        if ($record.msctfLoaded) { $mainMsctf = $true }
        if ($record.imm32Loaded) { $mainImm32 = $true }
    }
    $browserMsctf = $false
    foreach ($record in $snapshot.browser) { if ($record.msctfLoaded) { $browserMsctf = $true } }
    $rendererMsctf = $false
    foreach ($record in $snapshot.renderer) { if ($record.msctfLoaded) { $rendererMsctf = $true } }

    $trial = [ordered]@{
        trial = $trialIndex
        label = $Label
        exe = $Exe
        args = $InputArgs
        waitSec = $WaitSec
        startedAt = $launchTime.ToString("o")
        finishedAt = (Get-Date).ToString("o")
        launch = [ordered]@{
            launcherPid = $launcherPid
            mainPids = @($mainProcesses | ForEach-Object { $_.pid })
            bandReady = $bandReady
            bandReadyMs = $(if ($null -ne $bandReadyMs) { [math]::Round($bandReadyMs, 0) } else { $null })
            bandWindowCountAtReady = $bandWindowCountAtReady
        }
        integrity = $snapshot.tokens
        cold = [ordered]@{
            takenAt = $cold.takenAt
            ime = $cold.ime
            imeSummary = $cold.imeSummary
            systemWebview2Count = $cold.systemWebview2Count
        }
        processes = [ordered]@{
            vov = $snapshot.vov
            webview2 = $snapshot.webview
            otherDescendants = $snapshot.otherDescendants
            ime = $snapshot.ime
            systemWebview2Count = $snapshot.systemWebview2Count
        }
        totals = [ordered]@{
            vov = $snapshot.vovSummary
            browser = $snapshot.browserSummary
            renderer = $snapshot.rendererSummary
            gpu = $snapshot.gpuSummary
            helper = $snapshot.helperSummary
            webview2 = $snapshot.webviewSummary
            vovTree = $snapshot.treeSummary
            ime = $snapshot.imeSummary
            coldIme = $cold.imeSummary
            deltaIme = [ordered]@{
                count = $deltaImeCount
                workingSetMiB = $deltaImeWorkingSet
                privateWorkingSetMiB = $deltaImePrivateWorkingSet
                privateCommitMiB = $deltaImePrivateCommit
            }
        }
        windows = [ordered]@{
            bandAreaPx = $snapshot.bandAreaPx
            bandHost = $(if ($snapshot.bandHost) { Get-WindowRecord $snapshot.bandHost } else { $null })
            bandWindows = $snapshot.bandWindows
            topLevelCount = $snapshot.topLevel.Count
            topLevelVisibleCount = $snapshot.topLevelVisibleCount
            topLevelVisibleAreaPx = $snapshot.topLevelVisibleAreaPx
            appTopLevelCount = $snapshot.appTopLevelCount
            appTopLevelVisibleCount = $snapshot.appTopLevelVisibleCount
            appTopLevelAreaPx = $snapshot.appTopLevelAreaPx
            appTopLevelVisibleAreaPx = $snapshot.appTopLevelVisibleAreaPx
            topLevel = $snapshot.topLevel
            imeWindowCount = $snapshot.imeWindows.Count
            imeWindows = $snapshot.imeWindows
        }
        runKey = [ordered]@{
            name = $RunKeyName
            expected = $expectedRunKey
            actual = $snapshot.runKeyNow
            unchanged = $runKeyUnchanged
        }
        contaminated = $trialContaminated
        foreignVov = @($foreignAtSnapshot)
        warnings = $warnings
    }

    $jsonPath = Join-Path $Out ("trial-{0:00}.json" -f $trialIndex)
    $trial | ConvertTo-Json -Depth 12 | Set-Content -LiteralPath $jsonPath -Encoding UTF8

    $row = [pscustomobject]@{
        trial = $trialIndex
        label = $Label
        startedAt = $launchTime.ToString("o")
        bandReady = $bandReady
        bandReadyMs = $(if ($null -ne $bandReadyMs) { [math]::Round($bandReadyMs, 0) } else { $null })
        launcherPid = $launcherPid
        mainPids = (@($mainProcesses | ForEach-Object { $_.pid }) -join ";")
        mainCount = $snapshot.vovSummary.count
        mainWorkingSetMiB = $snapshot.vovSummary.workingSetMiB
        mainPrivateWorkingSetMiB = $snapshot.vovSummary.privateWorkingSetMiB
        mainPrivateCommitMiB = $snapshot.vovSummary.privateCommitMiB
        browserCount = $snapshot.browserSummary.count
        browserWorkingSetMiB = $snapshot.browserSummary.workingSetMiB
        browserPrivateWorkingSetMiB = $snapshot.browserSummary.privateWorkingSetMiB
        browserPrivateCommitMiB = $snapshot.browserSummary.privateCommitMiB
        rendererCount = $snapshot.rendererSummary.count
        rendererWorkingSetMiB = $snapshot.rendererSummary.workingSetMiB
        rendererPrivateWorkingSetMiB = $snapshot.rendererSummary.privateWorkingSetMiB
        rendererPrivateCommitMiB = $snapshot.rendererSummary.privateCommitMiB
        webviewHelperCount = $snapshot.helperSummary.count
        webviewHelperWorkingSetMiB = $snapshot.helperSummary.workingSetMiB
        webviewHelperPrivateWorkingSetMiB = $snapshot.helperSummary.privateWorkingSetMiB
        webviewHelperPrivateCommitMiB = $snapshot.helperSummary.privateCommitMiB
        webviewCount = $snapshot.webviewSummary.count
        webviewWorkingSetMiB = $snapshot.webviewSummary.workingSetMiB
        webviewPrivateWorkingSetMiB = $snapshot.webviewSummary.privateWorkingSetMiB
        webviewPrivateCommitMiB = $snapshot.webviewSummary.privateCommitMiB
        treeCount = $snapshot.treeSummary.count
        treeWorkingSetMiB = $snapshot.treeSummary.workingSetMiB
        treePrivateWorkingSetMiB = $snapshot.treeSummary.privateWorkingSetMiB
        treePrivateCommitMiB = $snapshot.treeSummary.privateCommitMiB
        ctfmonCount = $ctfmon.count
        ctfmonPid = $(if ($ctfmon.count -gt 0) { (@($snapshot.ime | Where-Object { $_.name -ieq "ctfmon.exe" })[0]).pid } else { $null })
        ctfmonWorkingSetMiB = $ctfmon.workingSetMiB
        ctfmonPrivateWorkingSetMiB = $ctfmon.privateWorkingSetMiB
        ctfmonPrivateCommitMiB = $ctfmon.privateCommitMiB
        textInputHostCount = $textInputHost.count
        textInputHostPid = $(if ($textInputHost.count -gt 0) { (@($snapshot.ime | Where-Object { $_.name -ieq "textinputhost.exe" })[0]).pid } else { $null })
        textInputHostWorkingSetMiB = $textInputHost.workingSetMiB
        textInputHostPrivateWorkingSetMiB = $textInputHost.privateWorkingSetMiB
        textInputHostPrivateCommitMiB = $textInputHost.privateCommitMiB
        msCtfMonitorCount = $msCtfMonitor.count
        msCtfMonitorWorkingSetMiB = $msCtfMonitor.workingSetMiB
        msCtfMonitorPrivateWorkingSetMiB = $msCtfMonitor.privateWorkingSetMiB
        msCtfMonitorPrivateCommitMiB = $msCtfMonitor.privateCommitMiB
        imeCount = $snapshot.imeSummary.count
        imeWorkingSetMiB = $snapshot.imeSummary.workingSetMiB
        imePrivateWorkingSetMiB = $snapshot.imeSummary.privateWorkingSetMiB
        imePrivateCommitMiB = $snapshot.imeSummary.privateCommitMiB
        coldImeCount = $cold.imeSummary.count
        coldImeWorkingSetMiB = $cold.imeSummary.workingSetMiB
        coldImePrivateWorkingSetMiB = $cold.imeSummary.privateWorkingSetMiB
        coldImePrivateCommitMiB = $cold.imeSummary.privateCommitMiB
        deltaImeCount = $deltaImeCount
        deltaImeWorkingSetMiB = $deltaImeWorkingSet
        deltaImePrivateWorkingSetMiB = $deltaImePrivateWorkingSet
        deltaImePrivateCommitMiB = $deltaImePrivateCommit
        systemWebview2Count = $snapshot.systemWebview2Count
        vovTopLevelCount = $snapshot.topLevel.Count
        vovTopLevelVisibleCount = $snapshot.topLevelVisibleCount
        vovTopLevelVisibleAreaPx = $snapshot.topLevelVisibleAreaPx
        appTopLevelCount = $snapshot.appTopLevelCount
        appTopLevelVisibleAreaPx = $snapshot.appTopLevelVisibleAreaPx
        bandWindowCount = $snapshot.bandWindows.Count
        bandAreaPx = $snapshot.bandAreaPx
        imeWindowCount = $snapshot.imeWindows.Count
        elevated = $(if ($snapshot.tokens.Count -gt 0) { $snapshot.tokens[0].elevated } else { $null })
        integrity = $(if ($snapshot.tokens.Count -gt 0) { $snapshot.tokens[0].integrity } else { "" })
        msctfInMain = $mainMsctf
        imm32InMain = $mainImm32
        msctfInBrowser = $browserMsctf
        msctfInRenderer = $rendererMsctf
        runKeyUnchanged = $runKeyUnchanged
        runKeyValue = [string]$snapshot.runKeyNow
        warnings = ($warnings -join " | ")
    }
    if ($trialContaminated) {
        $contaminated = $true
        if (-not (Stop-OwnedVov $ownedPids)) { [void]$runWarnings.Add("could not stop the vov.exe this script started after trial " + $trialIndex) }
        break
    }
    [void]$trialRows.Add($row)

    Write-Host ("[trial {0}/{1}] band={2} in {3} ms; vov {4:0.0} MiB private WS; renderers {5}; webview {6:0.0} MiB private WS; IME {7:0.0} MiB private WS (delta {8:0.0})" -f $trialIndex, $Trials, $bandReady, $(if ($null -ne $bandReadyMs) { [int]$bandReadyMs } else { -1 }), $snapshot.vovSummary.privateWorkingSetMiB, $snapshot.rendererSummary.count, $snapshot.webviewSummary.privateWorkingSetMiB, $snapshot.imeSummary.privateWorkingSetMiB, $deltaImePrivateWorkingSet)
    foreach ($warning in $warnings) { Write-Warning ("[trial {0}] {1}" -f $trialIndex, $warning) }

    if (-not (Stop-OwnedVov $ownedPids)) { throw "Could not stop the vov.exe this script started." }
}

# ---------------------------------------------------------------- files
$trialsCsv = Join-Path $Out "trials.csv"
$summaryCsv = Join-Path $Out "summary.csv"
$runJson = Join-Path $Out "run.json"
$trialRows | Export-Csv -LiteralPath $trialsCsv -NoTypeInformation -Encoding UTF8

function Get-ColumnValues($rows, [string]$column) {
    return @($rows | ForEach-Object { $_.$column })
}

$metrics = @(
    @("vov_privateWorkingSet_MiB", "mainPrivateWorkingSetMiB"),
    @("renderer_count", "rendererCount"),
    @("renderer_privateWorkingSet_MiB", "rendererPrivateWorkingSetMiB"),
    @("webview_privateWorkingSet_MiB", "webviewPrivateWorkingSetMiB"),
    @("vov_tree_privateWorkingSet_MiB", "treePrivateWorkingSetMiB"),
    @("ime_count", "imeCount"),
    @("ime_privateWorkingSet_MiB", "imePrivateWorkingSetMiB"),
    @("ime_delta_privateWorkingSet_MiB", "deltaImePrivateWorkingSetMiB"),
    @("bandReady_ms", "bandReadyMs"),
    @("band_area_px", "bandAreaPx"),
    @("vov_topLevel_windows", "vovTopLevelCount"),
    @("app_topLevel_windows", "appTopLevelCount")
)
$summaryRows = @()
foreach ($metric in $metrics) {
    $values = Get-ColumnValues $trialRows $metric[1]
    $summaryRows += [pscustomobject]@{
        metric = $metric[0]
        median = (Get-Median $values)
        min = (Get-MinValue $values)
        max = (Get-MaxValue $values)
        n = @($values | Where-Object { $null -ne $_ }).Count
    }
}
$summaryRows | Export-Csv -LiteralPath $summaryCsv -NoTypeInformation -Encoding UTF8

$leftover = @(Get-VovProcesses)
$foreignLeftover = @($leftover | Where-Object { -not ($ownedPids -contains [int]$_.Id) })
if ($foreignLeftover.Count -gt 0) {
    [void]$runWarnings.Add("vov.exe not started by this script is running: " + (($foreignLeftover | ForEach-Object { $_.Id }) -join ","))
}
if (-not (Stop-OwnedVov $ownedPids)) {
    [void]$runWarnings.Add("could not stop the vov.exe this script started")
}
$leftoverAfter = @(Get-VovProcesses).Count

$runInfo = [ordered]@{
    tool = "tools/ime-measure.ps1"
    label = $Label
    exe = $Exe
    args = $InputArgs
    trials = $Trials
    waitSec = $WaitSec
    startedAt = $startedAt.ToString("o")
    finishedAt = (Get-Date).ToString("o")
    osVersion = [System.Environment]::OSVersion.VersionString
    psVersion = $PSVersionTable.PSVersion.ToString()
    launchShellElevated = (Test-IsElevated)
    expectedRunKey = $expectedRunKey
    finalRunKey = (Get-RunKeyValue)
    leftoverVov = $leftoverAfter
    contaminated = $contaminated
    foreignVov = $foreignVovSeen
    warnings = $runWarnings
    medians = $summaryRows
}
$runInfo | ConvertTo-Json -Depth 6 | Set-Content -LiteralPath $runJson -Encoding UTF8

# ---------------------------------------------------------------- print
function Write-TableRow([string]$label, [string]$countColumn, [string]$workingSetColumn, [string]$privateWorkingSetColumn, [string]$privateCommitColumn, $rows) {
    $counts = Get-ColumnValues $rows $countColumn
    $countMedian = Get-Median $counts
    $countText = "-"
    if ($null -ne $countMedian) { $countText = ("{0:0.#}" -f $countMedian) }
    $workingText = Format-MedianRange (Get-ColumnValues $rows $workingSetColumn)
    $privateText = Format-MedianRange (Get-ColumnValues $rows $privateWorkingSetColumn)
    $commitText = Format-MedianRange (Get-ColumnValues $rows $privateCommitColumn)
    Write-Host ("{0,-34} {1,6} {2,-24} {3,-24} {4,-24}" -f $label, $countText, $workingText, $privateText, $commitText)
}

Write-Host ""
Write-Host ("Medians over " + $trialRows.Count + " trial(s), arm: " + $Label + "  (range in brackets; MiB)")
Write-Host ("{0,-34} {1,6} {2,-24} {3,-24} {4,-24}" -f "group", "procs", "working set", "private WS", "private commit")
Write-Host ("-" * 120)
Write-TableRow "vov.exe (main)" "mainCount" "mainWorkingSetMiB" "mainPrivateWorkingSetMiB" "mainPrivateCommitMiB" $trialRows
Write-TableRow "WebView2 browser" "browserCount" "browserWorkingSetMiB" "browserPrivateWorkingSetMiB" "browserPrivateCommitMiB" $trialRows
Write-TableRow "WebView2 renderer(s)" "rendererCount" "rendererWorkingSetMiB" "rendererPrivateWorkingSetMiB" "rendererPrivateCommitMiB" $trialRows
Write-TableRow "WebView2 GPU+utility+crashpad" "webviewHelperCount" "webviewHelperWorkingSetMiB" "webviewHelperPrivateWorkingSetMiB" "webviewHelperPrivateCommitMiB" $trialRows
Write-TableRow "msedgewebview2 total (vov tree)" "webviewCount" "webviewWorkingSetMiB" "webviewPrivateWorkingSetMiB" "webviewPrivateCommitMiB" $trialRows
Write-TableRow "vov tree total" "treeCount" "treeWorkingSetMiB" "treePrivateWorkingSetMiB" "treePrivateCommitMiB" $trialRows
Write-TableRow "ctfmon.exe" "ctfmonCount" "ctfmonWorkingSetMiB" "ctfmonPrivateWorkingSetMiB" "ctfmonPrivateCommitMiB" $trialRows
Write-TableRow "TextInputHost.exe" "textInputHostCount" "textInputHostWorkingSetMiB" "textInputHostPrivateWorkingSetMiB" "textInputHostPrivateCommitMiB" $trialRows
Write-TableRow "MsCtfMonitor.exe (if present)" "msCtfMonitorCount" "msCtfMonitorWorkingSetMiB" "msCtfMonitorPrivateWorkingSetMiB" "msCtfMonitorPrivateCommitMiB" $trialRows
Write-TableRow "IME total" "imeCount" "imeWorkingSetMiB" "imePrivateWorkingSetMiB" "imePrivateCommitMiB" $trialRows
Write-TableRow "pre-launch IME baseline" "coldImeCount" "coldImeWorkingSetMiB" "coldImePrivateWorkingSetMiB" "coldImePrivateCommitMiB" $trialRows
Write-TableRow "delta vs pre-launch IME" "deltaImeCount" "deltaImeWorkingSetMiB" "deltaImePrivateWorkingSetMiB" "deltaImePrivateCommitMiB" $trialRows
Write-Host ("-" * 120)

$bandHits = @($trialRows | Where-Object { $_.bandReady }).Count
$bandMsValues = Get-ColumnValues $trialRows "bandReadyMs"
$rendererValues = Get-ColumnValues $trialRows "rendererCount"
$integrityText = (@($trialRows | ForEach-Object { $_.integrity }) | Select-Object -Unique) -join ","
Write-Host ("band found under Shell_TrayWnd: " + $bandHits + "/" + $trialRows.Count + "; median " + (Format-MedianRange $bandMsValues) + " ms; area " + (Format-MedianRange (Get-ColumnValues $trialRows "bandAreaPx")) + " px")
Write-Host ("WebView2 renderers per trial: median " + (Format-MedianRange $rendererValues) + " (two = band renderer + panel renderer)")
Write-Host ("top-level app windows (IME/TSF excluded): median " + (Format-MedianRange (Get-ColumnValues $trialRows "appTopLevelCount")) + " per trial; visible area median " + (Format-MedianRange (Get-ColumnValues $trialRows "appTopLevelVisibleAreaPx")) + " px")
Write-Host ("IME windows owned by the vov tree: median " + (Format-MedianRange (Get-ColumnValues $trialRows "imeWindowCount")) + " per trial")
Write-Host ("main process integrity: " + $integrityText)

$keyUnchanged = @($trialRows | Where-Object { $_.runKeyUnchanged }).Count
Write-Host ("Run key unchanged: " + $keyUnchanged + "/" + $trialRows.Count + "; value: " + (Get-RunKeyValue))
if ($runWarnings.Count -gt 0) {
    Write-Host "Warnings:"
    foreach ($warning in $runWarnings) { Write-Host ("  - " + $warning) }
}
Write-Host ("leftover vov.exe: " + $leftoverAfter)
Write-Host ("files: " + $Out)
Write-Host ""
