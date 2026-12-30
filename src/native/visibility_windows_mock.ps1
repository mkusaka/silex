# Extract only the pure selection functions. Window APIs, process discovery,
# process control and app sessions are never invoked in this fixture.
$ErrorActionPreference = 'Stop'
foreach ($sourceName in @('quit_windows','visibility_windows')) {
    $source = Get-Content -LiteralPath (Join-Path $PSScriptRoot "$sourceName.ps1") -Raw
    $tokens = $null
    $errors = $null
    $ast = [System.Management.Automation.Language.Parser]::ParseInput($source, [ref]$tokens, [ref]$errors)
    if ($errors.Count -gt 0) { throw 'Adapter parse failure' }
    $functions = @($ast.EndBlock.Statements | Where-Object {
        $_ -is [System.Management.Automation.Language.FunctionDefinitionAst] -and
        $_.Name -in @('Test-SilexProtectedWindow','Invoke-SilexQuitPlan','Invoke-SilexVisibility')
    })
    foreach ($definition in $functions) {
        . ([scriptblock]::Create($definition.Extent.Text))
    }
}

function New-Fixture([int]$Number, [string]$Name) {
    [pscustomobject]@{
        Id=$Number; Started=999; Window=$Number + 100; Owner='fixture'; Session=7
        Name=$Name; Path="C:\Example\$Name.exe"; Title="Example $Number"
        Live=$true; Minimized=$false; Thread=88
    }
}
$apps = @(
    New-Fixture 3 'Editor'
    New-Fixture 4 'Viewer'
    New-Fixture 5 'Editor'
    New-Fixture 6 'Explorer'
    New-Fixture 7 'ManuallyMinimized'
    New-Fixture 8 'Stale'
    New-Fixture 9 'OtherSession'
)
# Compile the production declarations, but call only pure predicates.
Add-Type -TypeDefinition (Get-Content -LiteralPath (Join-Path $PSScriptRoot 'visibility_windows.cs') -Raw)
if (![Silex.AppWindow]::Allowed('Editor', 1, 0, 0)) { throw 'Ordinary window rejected' }
foreach ($class in @('Progman','WorkerW','Shell_TrayWnd','Shell_SecondaryTrayWnd','IME','#32770')) {
    if ([Silex.AppWindow]::Allowed($class, 1, 0, 0)) { throw 'Shell or helper accepted' }
}
if ([Silex.AppWindow]::Allowed('Editor', 1, 128, 0) -or
    [Silex.AppWindow]::Allowed('Editor', 1, 0, 2) -or
    [Silex.AppWindow]::Allowed('Editor', 1073741824, 0, 0)) { throw 'Tool, cloaked or child accepted' }

function New-Frame([int]$Number, [long]$Handle, [bool]$Iconic) {
    $value = [Silex.AppWindow]::new()
    $value.OwnerPid = $Number
    $value.Thread = 88
    $value.Window = $Handle
    $value.Minimized = $Iconic
    return $value
}
$frames = @(foreach ($app in $apps) { New-Frame $app.Id $app.Window $false })
$frames += New-Frame 4 204 $false
$frames += New-Frame 4 304 $true
$frames += New-Frame 3 203 $false
$frames += New-Frame 5 205 $false
$frames[4].Minimized = $true
$apps[5].Live = $false
$apps[6].Session = 12
$log = [Collections.Generic.List[string]]::new()
$context = @{
    Items=$apps; Frames=$frames; Action='hide'; KeepPid=3; Before=1000; Caller=1; Engine=2; Desktop=7
    Account='fixture'; Tracked=@{}
    Check={ param($entry) $entry.Live }
    Move={ param($entry,$frame,$restore) $log.Add("$($frame.Window) $restore"); return $true }
}
$reply = @(Invoke-SilexVisibility @context)
if (($reply -join ',') -ne '2 5 0,4 999 104 88,4 999 204 88' -or
    ($log -join ',') -ne '104 False,204 False') { throw 'Unsafe multi-window hide' }
$log.Clear()
$context.Before = 998
if ((Invoke-SilexVisibility @context) -ne '0 0 1' -or $log.Count) { throw 'Reused foreground PID' }
$context.Before = 1000
$context.Frames = $frames + @($frames[1])
if ((Invoke-SilexVisibility @context) -ne '0 0 1' -or $log.Count) { throw 'Ambiguous window identity' }
$context.Frames = $frames
$context.Action = 'restore'
$context.KeepPid = 0
$frames[1].Minimized = $true
$frames[7].Minimized = $true
foreach ($id in @('4 999 104 89','4 999 105 88','4 998 104 88','5 999 104 88')) {
    $context.Tracked = @{}
    $context.Tracked[$id] = $true
    $null = Invoke-SilexVisibility @context
    if ($log.Count) { throw 'Unrelated window restored' }
}
$context.Tracked = @{'4 999 104 88'=$true; '4 999 204 88'=$true}
$frames[7].Thread = 89
$reply = @(Invoke-SilexVisibility @context)
if (($reply -join ',') -ne '1 0 0,4 999 104 88' -or ($log -join ',') -ne '104 True') { throw 'Restore mismatch' }
$log.Clear()
$frames[1].Minimized = $false
$null = Invoke-SilexVisibility @context
if ($log.Count) { throw 'Already visible window restored' }
$original = New-Frame 4 104 $false
if (!$original.Matches($frames[1])) { throw 'Stable window rejected' }
$frames[1].Thread = 7
if ($original.Matches($frames[1])) { throw 'Reused handle accepted' }
Write-Output 'Windows visibility policy fixtures passed'
