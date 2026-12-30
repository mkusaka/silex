param(
    [Parameter(Mandatory)][ValidateSet('hide','restore')][string]$Mode,
    [Parameter(Mandatory)][int]$ExemptPid,
    [Parameter(Mandatory)][int]$SelfPid,
    [Parameter(Mandatory)][long]$Cutoff
)
$ErrorActionPreference = 'Stop'
$ProgressPreference = 'SilentlyContinue'

function Invoke-SilexVisibility {
    param([object[]]$Items, [string]$Action, [int]$KeepPid, [long]$Before,
          [int]$Caller, [int]$Engine, [int]$Desktop, [string]$Account,
          [hashtable]$Tracked, [scriptblock]$Check, [scriptblock]$Observe, [scriptblock]$Move)
    $restore = $Action -eq 'restore'
    if (!$restore -and ($Action -ne 'hide' -or $KeepPid -le 0 -or $Before -le 0)) { return '0 0 1' }
    $scope = if ($restore) { 'all' } else { 'others' }
    $pending = @{}
    $confirmed = [Collections.Generic.List[string]]::new()
    $selected = @(foreach ($entry in $Items) {
        if (!$restore -and $entry.Id -eq $KeepPid) {
            if ($entry.Started -gt 0 -and $entry.Started -le $Before) { $entry }
            continue
        }
        $state = & $Observe $entry
        if (!$state -or $state.Minimized -ne $restore -or $state.Thread -le 0) { continue }
        $receipt = "$($entry.Id) $($entry.Started) $($entry.Window) $($state.Thread)"
        if ($restore -and !$Tracked.ContainsKey($receipt)) { continue }
        $pending[$entry.Id] = $receipt
        $entry
    })
    $operation = {
        param($candidate)
        $current = & $Observe $candidate
        if (!$current -or $current.Minimized -ne $restore) { return $false }
        $key = "$($candidate.Id) $($candidate.Started) $($candidate.Window) $($current.Thread)"
        if ($pending[$candidate.Id] -ne $key) { return $false }
        if (!(& $Move $candidate $restore)) { return $false }
        $confirmed.Add($key)
        return $true
    }
    $summary = Invoke-SilexQuitPlan -Rows $selected -Scope $scope -Keep $KeepPid -Launcher $Caller -HostId $Engine -Session $Desktop -Owner $Account -IsLive $Check -Request $operation
    $summary
    $confirmed
}

$tokens = @{}
if ($Mode -eq 'restore') {
    foreach ($line in ([Console]::In.ReadToEnd() -split '\r?\n')) {
        if ($line) { $tokens[$line] = $true }
    }
}
Add-Type -Name Windows -Namespace Silex -MemberDefinition @'
[DllImport("user32.dll")] public static extern bool IsIconic(IntPtr h);
[DllImport("user32.dll")] public static extern bool IsWindowVisible(IntPtr h);
[DllImport("user32.dll")] public static extern uint GetWindowThreadProcessId(IntPtr h, out uint pid);
[DllImport("user32.dll")] public static extern bool ShowWindowAsync(IntPtr h, int mode);
'@
Invoke-SilexWindowSnapshot {
    param($Rows,$IsLive,$Session,$Owner)
    $observe = {
        param($item)
        $window = [IntPtr]$item.Window
        [uint32]$ownerId = 0
        $thread = [Silex.Windows]::GetWindowThreadProcessId($window, [ref]$ownerId)
        if (!$thread -or $ownerId -ne $item.Id -or ![Silex.Windows]::IsWindowVisible($window)) { return $null }
        [pscustomobject]@{ Thread=$thread; Minimized=[Silex.Windows]::IsIconic($window) }
    }
    $move = {
        param($item,$show)
        # SW_SHOWNOACTIVATE or SW_MINIMIZE. Keep the taskbar entry recoverable
        # even if the launcher exits before receiving the reply.
        $verb = if ($show) { 4 } else { 6 }
        [Silex.Windows]::ShowWindowAsync([IntPtr]$item.Window, $verb)
    }
    Invoke-SilexVisibility -Items $Rows -Action $Mode -KeepPid $ExemptPid -Before $Cutoff -Caller $SelfPid -Engine $PID -Desktop $Session -Account $Owner -Tracked $tokens -Check $IsLive -Observe $observe -Move $move
}
