$ErrorActionPreference = 'Stop'
[Console]::OutputEncoding = New-Object System.Text.UTF8Encoding($false)
Add-Type -TypeDefinition ([Console]::In.ReadToEnd()) -Language CSharp
[Console]::Write([FileHandlers]::Run($env:SILEX_OPEN_FILE,$env:SILEX_OPEN_HANDLER))
