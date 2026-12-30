$ErrorActionPreference = 'Stop'
Add-Type -TypeDefinition @'
using System;
using System.Runtime.InteropServices;

public static class SilexReveal {
    [DllImport("shell32.dll", CharSet=CharSet.Unicode, ExactSpelling=true)]
    static extern IntPtr ILCreateFromPathW(string path);
    [DllImport("shell32.dll")]
    static extern void ILFree(IntPtr pidl);
    [DllImport("shell32.dll")]
    static extern int SHOpenFolderAndSelectItems(IntPtr item, uint count, IntPtr children, uint flags);

    public static void Select(string path) {
        IntPtr item = ILCreateFromPathW(path);
        if (item == IntPtr.Zero) throw new InvalidOperationException();
        try {
            Marshal.ThrowExceptionForHR(SHOpenFolderAndSelectItems(item, 0, IntPtr.Zero, 0));
        } finally {
            ILFree(item);
        }
    }
}
'@

function Test-RevealPath([string]$path) {
    return ($path -match '^[A-Za-z]:\\[^\\:*?"<>|\x00-\x1f][^:*?"<>|\x00-\x1f]*$' -and
        $path -notmatch '\\\.{1,2}(\\|$)' -and !$path.Contains('/'))
}

function Resolve-RevealPath([string]$path, [scriptblock]$exists, [scriptblock]$shortcut) {
    if (!(Test-RevealPath $path) -or !(& $exists $path)) { throw 'Local item unavailable' }
    if ($path -match '\.lnk$') {
        try {
            $target = & $shortcut $path
            if ((Test-RevealPath $target) -and (& $exists $target)) { return $target }
        } catch {
            # Unreadable shortcuts are still ordinary files that can be selected.
        }
    }
    return $path
}

function Resolve-RevealUpdater([string]$updater, [string]$arguments, [scriptblock]$folders, [scriptblock]$isFile) {
    # Only inspect a literal executable basename. Never expand, invoke or forward arguments.
    if ([IO.Path]::GetFileName($updater) -ine 'Update.exe' -or $arguments.Length -gt 8192) {
        return $updater
    }
    $pattern = '(?:^|[ \t])--processStart(?:AndWait)?(?:=|[ \t]+)(?:"([^"]+)"|([^ \t"]+))(?=$|[ \t])'
    if ($arguments -notmatch $pattern) { return $updater }
    $name = [string]$Matches[1] + [string]$Matches[2]
    if ($name.Length -gt 255 -or $name -notmatch '^[^\\/:*?"<>|\x00-\x1f]+\.exe$') {
        return $updater
    }
    $root = [IO.Path]::GetDirectoryName($updater)
    try {
        $best = $null
        $selected = $null
        foreach ($child in (& $folders $root)) {
            if ($child -notmatch '^app-([0-9]{1,9}(?:\.[0-9]{1,9}){1,3})(?:[-+][A-Za-z0-9.-]+)?$') { continue }
            $version = [version]$Matches[1]
            $item = [IO.Path]::Combine($root,$child,$name)
            if (($null -eq $best -or $version -gt $best -or
                ($version -eq $best -and $item -gt $selected)) -and (& $isFile $item)) {
                $best = $version
                $selected = $item
            }
        }
        if ($selected) { return $selected }
        $item = [IO.Path]::Combine($root,'current',$name)
        if (& $isFile $item) { return $item }
    } catch {
        # A vanished version or inaccessible directory must not open anything.
    }
    return $updater
}

function Test-RevealLocal([string]$path) {
    if (!(Test-RevealPath $path)) { return $false }
    $drive = [IO.DriveInfo]::new([IO.Path]::GetPathRoot($path))
    return ($drive.DriveType -in @('Fixed','Removable','CDRom','Ram') -and
        ([IO.File]::Exists($path) -or [IO.Directory]::Exists($path)))
}

function Invoke-SilexReveal {
    $item = Resolve-RevealPath $env:SILEX_REVEAL_PATH {
        param($path)
        Test-RevealLocal $path
    } {
        param($path)
        $shell = New-Object -ComObject WScript.Shell
        $link = $shell.CreateShortcut($path)
        $target = $link.TargetPath
        if (!(Test-RevealLocal $target)) { return $path }
        Resolve-RevealUpdater $target $link.Arguments {
            param($root)
            $count = 0
            foreach ($folder in [IO.Directory]::EnumerateDirectories($root, 'app-*')) {
                if (++$count -gt 256) { throw 'Excessive version directories' }
                [IO.Path]::GetFileName($folder)
            }
        } {
            param($candidate)
            [IO.File]::Exists($candidate)
        }
    }
    [SilexReveal]::Select($item)
}
