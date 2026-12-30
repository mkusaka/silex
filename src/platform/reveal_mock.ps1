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
# Squirrel and Velopack shortcut arguments are data. No filesystem is read.
$updater = 'Q:\Synthetic Files\Update.exe'
$versions = { 'app-1.0.9'; 'app-1.0.10'; 'app-1.0.2'; 'app-1.0.11'; 'app-2.0\bad' }
$newest = 'Q:\Synthetic Files\app-1.0.10\My App.exe'
$older = 'Q:\Synthetic Files\app-1.0.9\My App.exe'
$current = 'Q:\Synthetic Files\current\My App.exe'
$files = { param($p) $p -in @($older, $newest, $current) }
foreach ($request in @('--processStartAndWait "My App.exe"', '--processStart="My App.exe" --other')) {
    if ((Resolve-RevealUpdater $updater $request $versions $files) -ne $newest) {
        throw 'Expected the newest installed version'
    }
    if ((Resolve-RevealUpdater $updater $request {} $files) -ne $current) {
        throw 'Expected current as a fallback'
    }
    if ((Resolve-RevealUpdater $updater $request $versions { $false }) -ne $updater) {
        throw 'Expected the original updater when no application exists'
    }
}
if ((Resolve-RevealUpdater $updater '--processStart Demo.exe --other' {} { $true }) -ne
        'Q:\Synthetic Files\current\Demo.exe') { throw 'Unquoted name' }
foreach ($request in @('--processStart ..\bad.exe', '--processStart Q:\bad.exe',
        '--processStart "unterminated.exe', '--processStart bad.txt', '--processStart=*.exe',
        '--processStart invalid:stream.exe', '--processStarter bad.exe')) {
    if ((Resolve-RevealUpdater $updater $request $versions { $true }) -ne $updater) {
        throw 'Invalid updater target accepted'
    }
}
[Console]::WriteLine('ok')
