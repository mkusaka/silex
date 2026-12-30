param(
    [Parameter(Mandatory)][ValidateSet('all','others')][string]$Mode,
    [Parameter(Mandatory)][int]$ExemptPid,
    [Parameter(Mandatory)][int]$SelfPid
)

$ErrorActionPreference = 'Stop'
$ProgressPreference = 'SilentlyContinue'

# BEGIN pure policy
function Test-SilexProtectedWindow($Row) {
    $protected = @(
        'silex','silex-dev','silex dev','switchblade','switchblade-dev','switchblade dev',
        'explorer','file explorer','windows explorer','dwm','sihost','ctfmon','taskhostw',
        'searchhost','startmenuexperiencehost','shellexperiencehost','shellhost',
        'textinputhost','applicationframehost','widgets','widgetservicehost','lockapp',
        'winlogon','csrss','services','lsass','smss','wininit','fontdrvhost',
        'finder','dock','windowserver','systemuiserver','controlcenter','control center',
        'notificationcenter','notification center','loginwindow','usernotificationcenter',
        'coreservicesuiagent','runtimebroker','svchost','taskmgr','securityhealthsystray',
        'searchapp','searchui','systemsettings','dllhost','rundll32','consent','logonui',
        'cmd','conhost','openconsole','windowsterminal','windowsterminalpreview',
        'powershell','powershell_ise','pwsh','bash','wsl','mintty','wt','sh','zsh'
    )
    if ($Row.Path -notmatch '^[a-z]:\\.+\.exe$' -or
        $Row.Path -match '\\(SystemApps|Helpers|XPCServices|LoginItems|PrivateFrameworks|PrivilegedHelperTools)\\' -or
        $Row.Path -match '\.app\\Contents\\') { return $true }
    $stem = [IO.Path]::GetFileNameWithoutExtension($Row.Path).Trim()
    return (!$stem -or $stem -ne $Row.Name -or $protected -contains $stem -or
        $protected -contains $Row.Title.Trim() -or $stem -match '(?:[ ._-]helper|crashpad_handler)$')
}

function Invoke-SilexQuitPlan {
    param([object[]]$Rows, [string]$Scope, [int]$Keep, [int]$Launcher, [int]$HostId,
          [int]$Session, [string]$Owner, [scriptblock]$IsLive, [scriptblock]$Request)
    if ($Launcher -le 0 -or $HostId -le 0 -or $Session -le 0 -or !$Owner -or
        $Scope -notin @('all','others') -or ($Scope -eq 'all' -and $Keep -ne 0)) {
        return '0 0 1'
    }
    $requests = 0
    $skipped = 0
    $failures = 0
    $front = $null
    $seen = @{}
    $targets = foreach ($row in $Rows) {
        if ($seen.ContainsKey($row.Id)) { return '0 0 1' }
        $seen[$row.Id] = $true
        if ($row.Id -le 0 -or $row.Id -in @($Launcher,$HostId) -or
            $row.Session -ne $Session -or $row.Owner -ne $Owner -or
            !$row.Window -or [string]::IsNullOrWhiteSpace($row.Title) -or
            (Test-SilexProtectedWindow $row)) {
            $skipped++
            continue
        }
        if ($Scope -eq 'others' -and $row.Id -eq $Keep) { $front = $row }
        $row
    }
    # Never substitute "all" for a missing, protected or stale exemption.
    if ($Scope -eq 'others' -and (!$front -or !(& $IsLive $front))) {
        return '0 0 1'
    }
    foreach ($target in $targets) {
        if ($front -and $target.Path -eq $front.Path) { $skipped++; continue }
        if (!(& $IsLive $target)) { $skipped++; continue }
        if ($front -and !(& $IsLive $front)) {
            $failures++
            break
        }
        try {
            if (& $Request $target) { $requests++ } else { $failures++ }
        } catch { $failures++ }
    }
    return "$requests $skipped $failures"
}
# END pure policy

# Retain a process handle before querying the owner. Reject exits and handle
# changes, including a main window replaced by a different dialog during review.
function Invoke-SilexWindowSnapshot([scriptblock]$Act) {
    $identity = [Security.Principal.WindowsIdentity]::GetCurrent()
    $sessionId = [Diagnostics.Process]::GetCurrentProcess().SessionId
    $processes = @(Get-Process)
    try {
        $rows = @(foreach ($process in $processes) {
            try {
                if ($process.SessionId -ne $sessionId -or $process.MainWindowHandle -eq [IntPtr]::Zero) { continue }
                $null = $process.Handle
                $record = Get-CimInstance -ClassName Win32_Process -Filter "ProcessId=$($process.Id)"
                if (!$record -or $record.SessionId -ne $sessionId) { continue }
                $ownerInfo = Invoke-CimMethod -InputObject $record -MethodName GetOwnerSid
                if ($ownerInfo.ReturnValue -ne 0 -or $process.HasExited) { continue }
                [pscustomobject]@{
                    Started = $process.StartTime.ToUniversalTime().ToFileTimeUtc()
                    Id = $process.Id; Name = $process.ProcessName; Path = $process.MainModule.FileName
                    Session = $process.SessionId; Owner = $ownerInfo.Sid; Title = $process.MainWindowTitle
                    Window = $process.MainWindowHandle.ToInt64(); Process = $process
                }
            } catch { continue }
        })
        $live = {
            param($item)
            try {
                $p = $item.Process
                $p.Refresh()
                return (!$p.HasExited -and $p.SessionId -eq $item.Session -and
                    $p.MainWindowHandle.ToInt64() -eq $item.Window -and
                    $p.MainWindowTitle -ceq $item.Title -and $p.MainModule.FileName -eq $item.Path)
            } catch { return $false }
        }
        & $Act $rows $live $sessionId $identity.User.Value
    } finally {
        foreach ($process in $processes) { $process.Dispose() }
        $identity.Dispose()
    }
}
# END window helpers

Invoke-SilexWindowSnapshot {
    param($Items,$IsLive,$Session,$Owner)
    $request = { param($item) $item.Process.CloseMainWindow() }
    Invoke-SilexQuitPlan -Rows $Items -Scope $Mode -Keep $ExemptPid -Launcher $SelfPid -HostId $PID -Session $Session -Owner $Owner -IsLive $IsLive -Request $request
}
