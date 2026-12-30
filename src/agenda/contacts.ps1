# Read regular vCards and XML cards from the Windows Contacts known folder.
$ErrorActionPreference = 'Stop'
[Console]::OutputEncoding = [Text.UTF8Encoding]::new($false)
$folder = (New-Object -ComObject Shell.Application).NameSpace('shell:Contacts').Self.Path
if (!$folder) { $folder = Join-Path $env:USERPROFILE 'Contacts' }
if (!$folder -or $folder.StartsWith('\\')) { throw 'No local contacts folder' }
$options = [Xml.XmlReaderSettings]::new()
$options.DtdProcessing = [Xml.DtdProcessing]::Prohibit
$options.XmlResolver = $null
$options.MaxCharactersInDocument = 8388608
function Values($node, $path) {
    foreach ($child in $node.SelectNodes($path)) { $child.InnerText }
}
$rows = @(
    $size = 0
    $count = 0
    foreach ($file in (Get-ChildItem -LiteralPath $folder -File)) {
        if ($file.Extension -notin '.vcf','.contact' -or
            ($file.Attributes -band [IO.FileAttributes]::ReparsePoint)) { continue }
        $size += $file.Length
        $count += 1
        if ($size -gt 8388608 -or $count -gt 4096) { throw 'Collection too large' }
        if ($file.Extension -eq '.vcf') {
            @{ leaf = $file.Name; vcard = [IO.File]::ReadAllText($file.FullName, [Text.UTF8Encoding]::new($false,$true)) }
            continue
        }
        $doc = [Xml.XmlDocument]::new()
        $doc.XmlResolver = $null
        $stream = $file.OpenRead()
        try {
            $reader = [Xml.XmlReader]::Create($stream, $options)
            try { $doc.Load($reader) } finally { $reader.Dispose() }
        } finally { $stream.Dispose() }
        $name = Values $doc "//*[local-name()='FormattedName']"
        if (!$name) { $name = (Values $doc "//*[local-name()='GivenName' or local-name()='FamilyName']") -join ' ' }
        @{
            leaf = $file.Name
            FN = $name
            GIVEN = Values $doc "//*[local-name()='Name']/*[local-name()='GivenName']"
            FAMILY = Values $doc "//*[local-name()='Name']/*[local-name()='FamilyName']"
            ORG = Values $doc "//*[local-name()='Organization']/*[local-name()='Name']"
            TITLE = Values $doc "//*[local-name()='Organization']/*[local-name()='Title']"
            NICKNAME = Values $doc "//*[local-name()='Nickname']"
            TEL = @(Values $doc "//*[local-name()='PhoneNumber']/*[local-name()='Number']")
            EMAIL = @(Values $doc "//*[local-name()='EmailAddress']/*[local-name()='Address']")
            ADR = @(foreach ($a in $doc.SelectNodes("//*[local-name()='PhysicalAddress']")) {
                (Values $a "*[local-name()='Street' or local-name()='City' or local-name()='PostalCode' or local-name()='State' or local-name()='Country']") -join ', '
            })
        }
    }
)
ConvertTo-Json -InputObject $rows -Depth 4 -Compress
