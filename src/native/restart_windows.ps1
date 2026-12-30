param(
    [Parameter(Mandatory)][int]$TargetPid,
    [Parameter(Mandatory)][int]$SelfPid,
    [Parameter(Mandatory)][long]$Cutoff
)

function Invoke-SilexRestart {
    param($Row, [int]$Target, [int]$Launcher, [int]$HostId, [long]$Before,
          [int]$Session, [string]$Owner, [scriptblock]$IsLive,
          [scriptblock]$Close, [scriptblock]$Wait, [scriptblock]$Reopen)
    if ($Target -le 0 -or $Target -in @($Launcher, $HostId) -or
        $Target -ne $Row.Id -or $Session -le 0 -or $Session -ne $Row.Session -or
        !$Owner -or $Row.Owner -ne $Owner -or !$Row.Window -or
        [string]::IsNullOrWhiteSpace($Row.Title) -or
        $Row.Started -le 0 -or $Row.Started -gt $Before -or
        (Test-SilexProtectedWindow $Row)) { return 'unavailable' }
    try {
        if (!(& $IsLive $Row)) { return 'unavailable' }
        if (!(& $Close $Row) -or !(& $Wait $Row)) { return 'declined' }
    } catch { return 'declined' }
    try {
        if (& $Reopen $Row.Path) { return 'started' }
    } catch { return 'failed' }
    return 'failed'
}

$ErrorActionPreference = 'Stop'
$ProgressPreference = 'SilentlyContinue'
$process = $null
$stream = $null
$identity = [Security.Principal.WindowsIdentity]::GetCurrent()
try {
    $process = Get-Process -Id $TargetPid
    # Keep the process handle and a read-only executable handle alive through
    # the request. No command-line argument, working directory or verb is reused.
    $null = $process.Handle
    $record = Get-CimInstance -ClassName Win32_Process -Filter "ProcessId=$TargetPid"
    if (!$record -or $process.HasExited) { return 'unavailable' }
    $ownerInfo = Invoke-CimMethod -InputObject $record -MethodName GetOwnerSid
    if ($ownerInfo.ReturnValue -ne 0) { return 'unavailable' }
    $entry = [pscustomobject]@{
        Id = $process.Id; Name = $process.ProcessName; Path = $process.MainModule.FileName
        Session = $process.SessionId; Owner = $ownerInfo.Sid; Title = $process.MainWindowTitle
        Started = $process.StartTime.ToUniversalTime().ToFileTimeUtc()
        Window = $process.MainWindowHandle.ToInt64(); Process = $process
    }
    $sessionId = [Diagnostics.Process]::GetCurrentProcess().SessionId
    if ($entry.Owner -ne $identity.User.Value -or $entry.Session -ne $sessionId -or
        (Test-SilexProtectedWindow $entry)) { return 'unavailable' }
    $file = [IO.FileInfo]::new($entry.Path)
    if ($file.Attributes -band [IO.FileAttributes]::ReparsePoint) { return 'unavailable' }
    for ($part = $file.Directory; $null -ne $part; $part = $part.Parent) {
        if ($part.Attributes -band [IO.FileAttributes]::ReparsePoint) { return 'unavailable' }
    }
    $stream = [IO.File]::Open($entry.Path, [IO.FileMode]::Open, [IO.FileAccess]::Read, [IO.FileShare]::Read)
    $live = {
        param($item)
        $p = $item.Process
        $p.Refresh()
        return (!$p.HasExited -and $p.SessionId -eq $item.Session -and
            $p.StartTime.ToUniversalTime().ToFileTimeUtc() -eq $item.Started -and
            $p.MainWindowHandle.ToInt64() -eq $item.Window -and
            $p.MainWindowTitle -ceq $item.Title -and $p.MainModule.FileName -eq $item.Path)
    }
    $close = { param($item) $item.Process.CloseMainWindow() }
    $wait = { param($item) $item.Process.WaitForExit(5000) }
    $reopen = {
        param($executable)
        $start = [Diagnostics.ProcessStartInfo]::new()
        $start.FileName = $executable
        $start.WorkingDirectory = [IO.Path]::GetDirectoryName($executable)
        $start.UseShellExecute = $false
        $child = [Diagnostics.Process]::Start($start)
        if (!$child) { return $false }
        $child.Dispose()
        return $true
    }
    Invoke-SilexRestart -Row $entry -Target $TargetPid -Launcher $SelfPid -HostId $PID -Before $Cutoff -Session $sessionId -Owner $identity.User.Value -IsLive $live -Close $close -Wait $wait -Reopen $reopen
} finally {
    if ($stream) { $stream.Dispose() }
    if ($process) { $process.Dispose() }
    $identity.Dispose()
}
