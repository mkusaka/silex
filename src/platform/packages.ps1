$ErrorActionPreference = 'Stop'
[Console]::OutputEncoding = New-Object System.Text.UTF8Encoding($false)
foreach ($item in (Get-StartApps)) {
    $id = [string]$item.AppID
    $name = [string]$item.Name
    if (!$id.Contains('!') -or $id -match '[\x00-\x1f\x7f]' -or $name -match '[\x00-\x1f\x7f]') {continue}
    [Console]::WriteLine($id + "`t" + $name)
}
