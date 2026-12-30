# Only a leaf name from the native reader can be passed to this script.
$ErrorActionPreference = 'Stop'
[Console]::InputEncoding = [Text.UTF8Encoding]::new($false)
$leaf = [Console]::In.ReadToEnd()
if (!$leaf -or $leaf -match '[\\/:]' -or [IO.Path]::GetExtension($leaf) -notin '.vcf','.contact') { throw 'Invalid card' }
$folder = (New-Object -ComObject Shell.Application).NameSpace('shell:Contacts').Self.Path
if (!$folder) { $folder = Join-Path $env:USERPROFILE 'Contacts' }
if (!$folder -or $folder.StartsWith('\\')) { throw 'No local contacts folder' }
$file = Get-Item -LiteralPath (Join-Path $folder $leaf)
if ($file.PSIsContainer -or ($file.Attributes -band [IO.FileAttributes]::ReparsePoint) -or
    $file.Name -cne $leaf -or $file.Extension -notin '.vcf','.contact') { throw 'Refresh Contacts' }
Invoke-Item -LiteralPath $file.FullName
[Console]::Write('opened')
