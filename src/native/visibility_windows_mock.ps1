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
$apps[4].Minimized = $true
$apps[5].Live = $false
$apps[6].Session = 12
$log = [Collections.Generic.List[string]]::new()
$context = @{
    Items=$apps; Action='hide'; KeepPid=3; Before=1000; Caller=1; Engine=2; Desktop=7
    Account='fixture'; Tracked=@{}
    Check={ param($entry) $entry.Live }
    Observe={ param($entry) $entry }
    Move={ param($entry,$restore) $log.Add("$($entry.Id) $restore"); return $true }
}
$reply = @(Invoke-SilexVisibility @context)
if (($reply -join ',') -ne '1 5 0,4 999 104 88' -or ($log -join ',') -ne '4 False') { throw 'Unsafe hide' }
$log.Clear()
$context.Before = 998
if ((Invoke-SilexVisibility @context) -ne '0 0 1' -or $log.Count) { throw 'Reused foreground PID' }
$context.Action = 'restore'
$context.KeepPid = 0
$apps[1].Minimized = $true
foreach ($id in @('4 999 104 89','4 999 105 88','4 998 104 88','5 999 104 88')) {
    $context.Tracked = @{}
    $context.Tracked[$id] = $true
    $null = Invoke-SilexVisibility @context
    if ($log.Count) { throw 'Unrelated window restored' }
}
$context.Tracked = @{'4 999 104 88'=$true}
$reply = @(Invoke-SilexVisibility @context)
if (($reply -join ',') -ne '1 0 0,4 999 104 88' -or ($log -join ',') -ne '4 True') { throw 'Restore mismatch' }
$log.Clear()
$apps[1].Minimized = $false
$null = Invoke-SilexVisibility @context
if ($log.Count) { throw 'Already visible window restored' }
Write-Output 'Windows visibility policy fixtures passed'
