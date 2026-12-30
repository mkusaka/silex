# The production entry point is not called. Inject a closed set of synthetic files.
$link = 'Q:\Synthetic Files\Example.lnk'
$exe = 'Q:\Synthetic Files\Example & Notes.exe'
$exists = { param($item) $item -in @($link, $exe) }
if ((Resolve-RevealPath $link $exists { $exe }) -ne $exe) { throw 'Target missing' }
if ((Resolve-RevealPath $exe $exists { throw 'Not a link' }) -ne $exe) { throw 'Wrong selection' }
foreach ($invalid in @('shell:AppsFolder\example','\\host\share\Example.exe',
        'Q:\..\test.exe','https://example.invalid','Q:\stream:payload','relative.exe')) {
    if (Test-RevealPath $invalid) { throw 'Expected an invalid path' }
    if ((Resolve-RevealPath $link $exists { $invalid }) -ne $link) { throw 'Bad link fallback' }
}
if ((Resolve-RevealPath $link $exists { 'Q:\missing.exe' }) -ne $link) { throw 'Missing target' }
if ((Resolve-RevealPath $link $exists { throw 'Unavailable' }) -ne $link) { throw 'Unreadable link' }
[Console]::WriteLine('ok')
