$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName System.Windows.Forms
Add-Type -TypeDefinition @'
using System;
using System.Runtime.InteropServices;
public static class ActiveWindow {
 [StructLayout(LayoutKind.Sequential)] public struct Rect { public int x,y,right,bottom; }
 [StructLayout(LayoutKind.Sequential)] public struct Placement {
    public uint length,flags,show;
    public int minX,minY,maxX,maxY;
    public Rect normal;
 }
 public static Placement NewPlacement() {
    return new Placement {length=(uint)Marshal.SizeOf(typeof(Placement))};
 }
 [DllImport("user32.dll")] public static extern IntPtr SetThreadDpiAwarenessContext(IntPtr context);
 [DllImport("user32.dll")] public static extern IntPtr MonitorFromRect(ref Rect rect,uint flags);
 [DllImport("shcore.dll")] public static extern int GetDpiForMonitor(IntPtr monitor,int kind,out uint dx,out uint dy);
 [DllImport("user32.dll")] public static extern IntPtr GetForegroundWindow();
 [DllImport("user32.dll")] public static extern uint GetWindowThreadProcessId(IntPtr hwnd,out uint processId);
 [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr hwnd, out Rect rect);
 [DllImport("user32.dll")] public static extern bool GetWindowPlacement(IntPtr hwnd, ref Placement placement);
 [DllImport("user32.dll")] public static extern bool IsIconic(IntPtr hwnd);
 [DllImport("user32.dll")] public static extern bool IsZoomed(IntPtr hwnd);
 [DllImport("user32.dll")] public static extern bool IsHungAppWindow(IntPtr hwnd);
 [DllImport("user32.dll")] public static extern bool IsWindowVisible(IntPtr hwnd);
 [DllImport("user32.dll")] public static extern int GetWindowLongW(IntPtr hwnd,int index);
 [DllImport("user32.dll")] public static extern bool ShowWindowAsync(IntPtr hwnd,int action);
 [DllImport("user32.dll")] public static extern bool SetWindowPos(IntPtr hwnd,IntPtr after,int x,int y,int w,int h,uint flags);
 [DllImport("dwmapi.dll")] public static extern int DwmGetWindowAttribute(IntPtr hwnd,uint attribute,out Rect bounds,uint size);
 [DllImport("dwmapi.dll",EntryPoint="DwmGetWindowAttribute")] public static extern int ReadCloak(IntPtr hwnd,uint attribute,out uint value,uint size);
}
'@
function Assert-SilexTarget {
    $owner = [uint32]0
    $cloaked = [uint32]0
    if ([ActiveWindow]::GetForegroundWindow() -ne $h -or
        [ActiveWindow]::GetWindowThreadProcessId($h,[ref]$owner) -ne $threadId -or
        $owner -ne $ownerId -or ![ActiveWindow]::IsWindowVisible($h) -or
        [ActiveWindow]::IsHungAppWindow($h) -or
        [ActiveWindow]::ReadCloak($h,14,[ref]$cloaked,4) -ne 0 -or
        $cloaked -ne 0) { throw 'focus changed' }
}
function Request-SilexPlacement {
    $params = [long[]]($env:SILEX_WINDOW_REQUEST -split ' ')
    if ([ActiveWindow]::SetThreadDpiAwarenessContext([IntPtr](-4)) -eq [IntPtr]::Zero) {throw 'DPI context unavailable'}
    $h = [ActiveWindow]::GetForegroundWindow()
    $ownerId = [uint32]0
    $threadId = [ActiveWindow]::GetWindowThreadProcessId($h,[ref]$ownerId)
    if ($h -eq [IntPtr]::Zero -or !$threadId -or !$ownerId -or $ownerId -eq $params[0]) { throw 'no external foreground window' }
    Assert-SilexTarget
    if ($params.Count -gt 1) {
        if ($h.ToInt64() -ne $params[1] -or $ownerId -ne $params[2] -or $threadId -ne $params[3]) {throw 'stale window'}
        switch ($params[4]) {
            1 {
                if ([ActiveWindow]::IsIconic($h) -or [ActiveWindow]::IsZoomed($h)) {
                    if (![ActiveWindow]::ShowWindowAsync($h,9)) {throw 'restore failed'}
                    for ($i=0; $i -lt 40; $i++) {
                        Start-Sleep -Milliseconds 15
                        Assert-SilexTarget
                        if (![ActiveWindow]::IsIconic($h) -and ![ActiveWindow]::IsZoomed($h)) {break}
                    }
                    if ([ActiveWindow]::IsIconic($h) -or [ActiveWindow]::IsZoomed($h)) {throw 'restore pending'}
                }
            }
            2 {
                if ([ActiveWindow]::IsIconic($h) -or [ActiveWindow]::IsZoomed($h)) {throw 'not restored'}
                $style = [ActiveWindow]::GetWindowLongW($h,-16)
                if (!$style) {throw 'unknown style'}
                $flags = 0x4214
                if (($style -band 0x40000) -eq 0) { $flags = $flags -bor 1 }
                Assert-SilexTarget
                if (![ActiveWindow]::SetWindowPos($h,[IntPtr]::Zero,$params[5],$params[6],$params[7],$params[8],$flags)) {throw 'position refused'}
                return 'ok'
            }
            3 {
                $enter = $params[5] -eq 1
                if ([ActiveWindow]::IsZoomed($h) -ne $enter) {
                    $show = if ($enter) {3} else {9}
                    Assert-SilexTarget
                    if (![ActiveWindow]::ShowWindowAsync($h,$show)) {throw 'toggle failed'}
                }
                return 'ok'
            }
            default {throw 'bad action'}
        }
    }
    $iconic = [ActiveWindow]::IsIconic($h)
    $zoomed = [ActiveWindow]::IsZoomed($h)
    $outer = New-Object ActiveWindow+Rect
    if (![ActiveWindow]::GetWindowRect($h,[ref]$outer)) { throw 'no frame' }
    $r = $outer
    if ($iconic) {
        $placement = [ActiveWindow]::NewPlacement()
        if (![ActiveWindow]::GetWindowPlacement($h,[ref]$placement)) { throw 'no restored frame' }
        # WINDOWPLACEMENT uses workspace coordinates for ordinary top-level
        # windows. Offset by this display's panel insets, not its origin.
        $display = [System.Windows.Forms.Screen]::FromHandle($h)
        $left = $display.WorkingArea.X - $display.Bounds.X
        $top = $display.WorkingArea.Y - $display.Bounds.Y
        $r = $placement.normal
        $r.x += $left
        $r.right += $left
        $r.y += $top
        $r.bottom += $top
        $outer = $r
    } elseif (!$zoomed) {
        $visible = New-Object ActiveWindow+Rect
        if ([ActiveWindow]::DwmGetWindowAttribute($h,9,[ref]$visible,16) -eq 0 -and
            $visible.right -gt $visible.x -and $visible.bottom -gt $visible.y) { $r = $visible }
    }
    $data = @($ownerId,$h.ToInt64(),$r.x,$r.y,($r.right-$r.x),($r.bottom-$r.y))
    $dpi = @()
    $screens = [System.Windows.Forms.Screen]::AllScreens | Sort-Object {$_.Bounds.X},{$_.Bounds.Y}
    foreach ($screen in $screens) {
        $a = $screen.WorkingArea
        $m = New-Object ActiveWindow+Rect
        $m.x=$a.X; $m.y=$a.Y; $m.right=$a.Right; $m.bottom=$a.Bottom
        $monitor=[ActiveWindow]::MonitorFromRect([ref]$m,2)
        $dx=[uint32]0; $dy=[uint32]0
        if ([ActiveWindow]::GetDpiForMonitor($monitor,0,[ref]$dx,[ref]$dy) -ne 0) {throw 'Monitor DPI unavailable'}
        $dpi+=$dx
        $data+=@($a.X,$a.Y,$a.Width,$a.Height)
    }
    Assert-SilexTarget
    Write-Output ($data -join ' ')
    Write-Output ($dpi -join ' ')
    Write-Output (@($threadId,[int]$iconic,[int]$zoomed,$outer.x,$outer.y,($outer.right-$outer.x),($outer.bottom-$outer.y)) -join ' ')
}
Request-SilexPlacement
