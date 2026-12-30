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

function Invoke-SilexReveal {
    $item = Resolve-RevealPath $env:SILEX_REVEAL_PATH {
        param($path)
        $drive = [IO.DriveInfo]::new([IO.Path]::GetPathRoot($path))
        return ($drive.DriveType -in @('Fixed','Removable','CDRom','Ram') -and
            ([IO.File]::Exists($path) -or [IO.Directory]::Exists($path)))
    } {
        param($path)
        $shell = New-Object -ComObject WScript.Shell
        return $shell.CreateShortcut($path).TargetPath
    }
    [SilexReveal]::Select($item)
}
