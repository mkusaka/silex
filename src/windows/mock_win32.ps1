$env:SILEX_WINDOW_REQUEST = '987'
$frames = @(Request-SilexPlacement)
if ($frames.Count -ne 3 -or $frames[0] -ne '42 123 30 50 534 451 -1280 0 1280 800 0 20 1280 800' -or
    $frames[1] -ne '144 96' -or $frames[2] -ne '77 0 0 23 50 548 458') { throw 'unexpected frame' }
[MockActiveWindow]::Iconic = $true
$min = @(Request-SilexPlacement)
if (!$min[0].StartsWith('42 123 100 120 600 400 ')) {throw 'workspace origin'}
[MockScreens]::Secondary = $true
$secondary = @(Request-SilexPlacement)
if (!$secondary[0].StartsWith('42 123 -1100 100 600 400 ')) {throw 'secondary workspace origin'}
[MockScreens]::Secondary = $false
$env:SILEX_WINDOW_REQUEST = '987 123 42 77 1'
$restored = @(Request-SilexPlacement)
if ([MockActiveWindow]::LastShow -ne 9 -or $restored[0] -ne $frames[0]) {throw 'restore'}
$env:SILEX_WINDOW_REQUEST = '987 123 42 77 2 -7 20 1294 807'
if ((Request-SilexPlacement) -ne 'ok' -or [MockActiveWindow]::Flags -ne 0x4214) {throw 'frame'}
[MockActiveWindow]::Cloaked = $true
$denied = $false
try { Request-SilexPlacement } catch { $denied = $true }
if (!$denied -or [MockActiveWindow]::Moves -ne 1) {throw 'cloaked window'}
[MockActiveWindow]::Cloaked = $false
[MockActiveWindow]::FixedSize = $true
if ((Request-SilexPlacement) -ne 'ok' -or [MockActiveWindow]::Flags -ne 0x4215) {throw 'fixed'}
$env:SILEX_WINDOW_REQUEST = '987 123 42 77 3 1'
if ((Request-SilexPlacement) -ne 'ok' -or [MockActiveWindow]::LastShow -ne 3) {throw 'zoom'}
$env:SILEX_WINDOW_REQUEST = '987 123 42 77 3 0'
if ((Request-SilexPlacement) -ne 'ok' -or [MockActiveWindow]::LastShow -ne 9) {throw 'unzoom'}
$env:SILEX_WINDOW_REQUEST = '987 123 42 78 2 -7 20 1294 807'
$stale = $false
try { Request-SilexPlacement } catch { $stale = $true }
if (!$stale -or [MockActiveWindow]::Moves -ne 2) {throw 'stale target'}
'ok'
