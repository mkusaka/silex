# Parse the complete script. Evaluate only the two pure functions, never the
# process collector or the production request callback.
$ErrorActionPreference = 'Stop'
$source = Get-Content -LiteralPath (Join-Path $PSScriptRoot 'quit_windows.ps1') -Raw
$tokens = $null
$errors = $null
$ast = [System.Management.Automation.Language.Parser]::ParseInput($source, [ref]$tokens, [ref]$errors)
if ($errors.Count -gt 0) { throw 'Adapter parse failure' }
$functions = @($ast.EndBlock.Statements | Where-Object {
    $_ -is [System.Management.Automation.Language.FunctionDefinitionAst] -and
    $_.Name -in @('Test-SilexProtectedWindow','Invoke-SilexQuitPlan')
})
if ($functions.Count -ne 2) { throw 'Missing policy functions' }
foreach ($functionAst in $functions) {
    . ([scriptblock]::Create($functionAst.Extent.Text))
}

function New-Fixture([int]$Number, [string]$Name) {
    [pscustomobject]@{
        Id = $Number; Name = $Name; Path = "C:\Fixture\$Name.exe"; Session = 6
        Owner = 'fixture-user'; Title = "Sample $Number"; Window = $Number + 10
        Live = $true
    }
}

$log = [Collections.Generic.List[int]]::new()
$context = @{
    Launcher = 1; HostId = 2; Session = 6; Owner = 'fixture-user'
    IsLive = { param($entry) $entry.Live }
    Request = {
        param($entry)
        $log.Add($entry.Id)
        if ($entry.Id -eq 14) { throw 'Synthetic error' }
        return $entry.Id -ne 15
    }
}
$apps = @(
    New-Fixture 1 'Launcher'
    New-Fixture 2 'Host'
    New-Fixture 3 'Editor'
    New-Fixture 4 'Viewer'
    New-Fixture 5 'EDITOR'
    New-Fixture 6 'Silex'
    New-Fixture 7 'Explorer'
    New-Fixture 8 'OtherUser'
    New-Fixture 9 'OtherSession'
    New-Fixture 10 'NoWindow'
    New-Fixture 11 'Shell'
    New-Fixture 12 'Background'
    New-Fixture 13 'Closed'
    New-Fixture 14 'Refused'
    New-Fixture 15 'Busy'
    New-Fixture 16 'pwsh'
    New-Fixture 17 'Switchblade-dev'
)
$apps[7].Owner = 'stranger'
$apps[8].Session = 42
$apps[9].Window = 0
$apps[10].Title = 'File Explorer'
$apps[11].Path = 'C:\Windows\SystemApps\Example\Background.exe'
$apps[12].Live = $false

$report = Invoke-SilexQuitPlan @context -Rows $apps -Scope others -Keep 3
if ($report -ne '1 14 2' -or ($log -join ',') -ne '4,14,15') { throw 'Incorrect exclusion or counts' }
$log.Clear()
$report = Invoke-SilexQuitPlan @context -Rows $apps -Scope all -Keep 0
if ($report -ne '3 12 2' -or ($log -join ',') -ne '3,4,5,14,15') { throw 'Incorrect application scope' }
$log.Clear()
foreach ($keep in @(0,1,2,6,7,8,9,10,11,12,13,16,17,800)) {
    $report = Invoke-SilexQuitPlan @context -Rows $apps -Scope others -Keep $keep
    if ($report -ne '0 0 1' -or $log.Count) { throw 'Missing or stale exemption allowed requests' }
}
$state = @{ Checks = 0 }
$context.IsLive = {
    param($entry)
    if ($entry.Id -eq 3) { $state.Checks++; return $state.Checks -eq 1 }
    return $true
}
$report = Invoke-SilexQuitPlan @context -Rows $apps -Scope others -Keep 3
if ($report -ne '0 12 1' -or $state.Checks -ne 2 -or $log.Count) { throw 'Exemption was not revalidated' }
Write-Output 'Windows quit policy fixtures passed'
