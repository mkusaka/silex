param(
    [Parameter(Mandatory)][ValidateSet('hide','restore')][string]$Mode,
    [Parameter(Mandatory)][int]$ExemptPid,
    [Parameter(Mandatory)][int]$SelfPid,
    [Parameter(Mandatory)][long]$Cutoff
)
$ErrorActionPreference = 'Stop'
$ProgressPreference = 'SilentlyContinue'

function Invoke-SilexVisibility {
    param([object[]]$Items, [object[]]$Frames, [string]$Action, [int]$KeepPid, [long]$Before,
          [int]$Caller, [int]$Engine, [int]$Desktop, [string]$Account,
          [hashtable]$Tracked, [scriptblock]$Check, [scriptblock]$Move)
    $restore = $Action -eq 'restore'
    if (!$restore -and ($Action -ne 'hide' -or $KeepPid -le 0 -or $Before -le 0)) { return '0 0 1' }
    $scope = if ($restore) { 'all' } else { 'others' }
    $windows = @{}
    $handles = @{}
    foreach ($frame in $Frames) {
        if ($frame.Window -le 0 -or $frame.Thread -le 0 -or $frame.OwnerPid -le 0) { continue }
        if ($handles.ContainsKey($frame.Window)) { return '0 0 1' }
        $handles[$frame.Window] = $true
        if ($frame.Minimized -ne $restore) { continue }
        $ownerKey = [int]$frame.OwnerPid
        if (!$windows.ContainsKey($ownerKey)) { $windows[$ownerKey] = [Collections.Generic.List[object]]::new() }
        $windows[$ownerKey].Add($frame)
    }
    $originRow = $null
    $confirmed = [Collections.Generic.List[string]]::new()
    $missed = [Collections.Generic.List[long]]::new()
    $selected = @(foreach ($entry in $Items) {
        if (!$restore -and $entry.Id -eq $KeepPid) {
            if ($entry.Started -gt 0 -and $entry.Started -le $Before) {
                $originRow = $entry
                $entry
            }
        } elseif ($entry.Started -gt 0 -and $windows.ContainsKey($entry.Id)) {
            $entry
        }
    })
    $operation = {
        param($candidate)
        foreach ($frame in $windows[$candidate.Id]) {
            $key = "$($candidate.Id) $($candidate.Started) $($frame.Window) $($frame.Thread)"
            if ($restore -and !$Tracked.ContainsKey($key)) { continue }
            if (!$restore -and !(& $Check $originRow)) { return $false }
            if (& $Move $candidate $frame $restore) { $confirmed.Add($key) }
            else { $missed.Add($frame.Window) }
        }
        return $true
    }
    $summary = Invoke-SilexQuitPlan -Rows $selected -Scope $scope -Keep $KeepPid -Launcher $Caller -HostId $Engine -Session $Desktop -Owner $Account -IsLive $Check -Request $operation
    $counts = $summary.Split(' ')
    $failures = [int]$counts[2] + $missed.Count
    "$($confirmed.Count) $($counts[1]) $failures"
    $confirmed
}

$tokens = @{}
if ($Mode -eq 'restore') {
    foreach ($line in ([Console]::In.ReadToEnd() -split '\r?\n')) {
        if ($line) { $tokens[$line] = $true }
    }
}
Invoke-SilexWindowSnapshot {
    param($Rows,$IsLive,$Session,$Owner)
    $frames = [Silex.AppWindow]::Snapshot()
    $move = {
        param($item,$frame,$show)
        # A prior minimize can change Process.MainWindowHandle. Revalidate
        # the retained process separately from each remaining window.
        $p = $item.Process
        $p.Refresh()
        return (!$p.HasExited -and $p.SessionId -eq $item.Session -and
            $p.StartTime.ToUniversalTime().ToFileTimeUtc() -eq $item.Started -and
            $p.MainModule.FileName -eq $item.Path -and $frame.OwnerPid -eq $item.Id -and
            $frame.Apply($show))
    }
    Invoke-SilexVisibility -Items $Rows -Frames $frames -Action $Mode -KeepPid $ExemptPid -Before $Cutoff -Caller $SelfPid -Engine $PID -Desktop $Session -Account $Owner -Tracked $tokens -Check $IsLive -Move $move
}
