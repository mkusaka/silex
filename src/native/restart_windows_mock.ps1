# Parse both files but load only the pure policy functions. No process,
# executable, session, window, or user discovery happens in this test.
$ErrorActionPreference = 'Stop'
foreach ($sourceName in @('quit_windows','restart_windows')) {
    $source = Get-Content -LiteralPath (Join-Path $PSScriptRoot "$sourceName.ps1") -Raw
    $tokens = $null
    $errors = $null
    $ast = [System.Management.Automation.Language.Parser]::ParseInput($source, [ref]$tokens, [ref]$errors)
    if ($errors.Count -gt 0) { throw 'Adapter parse failure' }
    $functions = @($ast.EndBlock.Statements | Where-Object {
        $_ -is [System.Management.Automation.Language.FunctionDefinitionAst] -and
        $_.Name -in @('Test-SilexProtectedWindow','Invoke-SilexRestart')
    })
    if ($functions.Count -ne 1) { throw 'Missing policy function' }
    . ([scriptblock]::Create($functions[0].Extent.Text))
}

$fixture = @{
    Id = 42; Session = 5; Owner = 'sample'; Window = 900; Started = 999
    Name = 'Fixture'; Title = 'Example'; Path = 'C:\Example Apps\Fixture.exe'
}
$log = [Collections.Generic.List[string]]::new()
$policy = @{
    Target = 42; Launcher = 123; HostId = 456; Before = 1000; Session = 5; Owner = 'sample'
    IsLive = { param($item) $log.Add('check'); return $item.Id -eq 42 }
    Close = { param($item) $log.Add('close'); return $true }
    Wait = { param($item) $log.Add('wait'); return $true }
    Reopen = { param($executable) $log.Add('launch'); return $executable -ceq $fixture.Path }
}

foreach ($fields in @(
    @{Id=0}, @{Id=99}, @{Session=6}, @{Owner='other'}, @{Window=0}, @{Title=''},
    @{Started=1001}, @{Started=0}, @{Name='Explorer';Path='C:\Windows\explorer.exe'},
    @{Name='Silex';Path='C:\Example Apps\silex.exe'}, @{Title='Windows Explorer'},
    @{Path='C:\Windows\SystemApps\Fixture.exe'}, @{Path='C:\Example Apps\Other.exe'},
    @{Path='Fixture.exe'}, @{Path='C:\Example Apps\Fixture.lnk'}
)) {
    $changed = $fixture.Clone()
    foreach ($key in $fields.Keys) { $changed[$key] = $fields[$key] }
    $report = Invoke-SilexRestart -Row $changed @policy
    if ($report -ne 'unavailable' -or $log.Count) { throw 'Unsafe target accepted' }
}
foreach ($field in @('HostId','Launcher')) {
    $options = $policy.Clone()
    $options[$field] = 42
    if ((Invoke-SilexRestart -Row $fixture @options) -ne 'unavailable' -or $log.Count) {
        throw 'Host or launcher accepted'
    }
}

foreach ($case in @(
    @{Key='IsLive';Result='unavailable';Expected='check'},
    @{Key='Close';Result='declined';Expected='check,close'},
    @{Key='Wait';Result='declined';Expected='check,close,wait'},
    @{Key='Reopen';Result='failed';Expected='check,close,wait,reopen'}
)) {
    $options = $policy.Clone()
    $options[$case.Key] = {
        $log.Add(@{IsLive='check';Close='close';Wait='wait';Reopen='reopen'}[$case.Key])
        return $false
    }
    $log.Clear()
    $report = Invoke-SilexRestart -Row $fixture @options
    if ($report -ne $case.Result -or ($log -join ',') -ne $case.Expected) {
        throw 'Incorrect refusal or operation order'
    }
}
$log.Clear()
$report = Invoke-SilexRestart -Row $fixture @policy
if ($report -ne 'started' -or ($log -join ',') -ne 'check,close,wait,launch') {
    throw 'Unexpected restart sequence'
}
Write-Output 'Windows restart policy fixtures passed'
