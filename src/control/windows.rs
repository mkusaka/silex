//! Local Windows AF_UNIX endpoints inherit access restrictions from a
//! dedicated directory. There is no TCP fallback and no shell interpolation.
use std::{
    env, fs, io,
    os::windows::{fs::MetadataExt, process::CommandExt},
    path::{Component, Path, PathBuf, Prefix},
    process::{Command, Stdio},
};

const REPARSE_POINT: u32 = 0x400;

// Windows PowerShell supplies .NET Framework ACL APIs. Create missing
// directories privately, and refuse broad existing permissions instead of
// editing an existing directory owned by the user.
const VERIFY_PARENT: &str = r#"
$ErrorActionPreference = 'Stop'
$path = $env:SILEX_SOCKET_DIR
$drive = [IO.DriveInfo]::new([IO.Path]::GetPathRoot($path))
if ($drive.DriveType -ne [IO.DriveType]::Fixed) { exit 1 }
$me = [Security.Principal.WindowsIdentity]::GetCurrent().User
if (![IO.Directory]::Exists($path) -and $env:SILEX_BIND -eq '1') {
    $security = [Security.AccessControl.DirectorySecurity]::new()
    $security.SetAccessRuleProtection($true,$false)
    $security.SetOwner($me)
    $rule = [Security.AccessControl.FileSystemAccessRule]::new($me,'FullControl','ContainerInherit, ObjectInherit','None','Allow')
    $security.AddAccessRule($rule)
    [void][IO.Directory]::CreateDirectory($path,$security)
}
$acl = [IO.Directory]::GetAccessControl($path)
$trusted = @($me.Value,'S-1-5-18','S-1-5-32-544','S-1-3-0')
if ($trusted -notcontains $acl.GetOwner([Security.Principal.SecurityIdentifier]).Value) { exit 2 }
$mine = $false
foreach ($rule in $acl.GetAccessRules($true,$true,[Security.Principal.SecurityIdentifier])) {
    if ($rule.AccessControlType -ne 'Allow') { continue }
    if ($trusted -notcontains $rule.IdentityReference.Value) { exit 3 }
    if ($rule.IdentityReference.Value -eq $me.Value -and ($rule.InheritanceFlags -band [Security.AccessControl.InheritanceFlags]::ObjectInherit)) { $mine = $true }
}
if (!$mine) { exit 4 }
exit 0
"#;

fn invalid() -> io::Error {
    io::Error::new(
        io::ErrorKind::InvalidInput,
        "use a short local socket path inside a private directory",
    )
}
fn validate(path: &Path) -> io::Result<PathBuf> {
    if path.components().any(|part| match part {
        Component::Prefix(p) => !matches!(p.kind(), Prefix::Disk(_)),
        Component::ParentDir => true,
        Component::Normal(name) => name.to_str().is_none_or(|s| {
            s.contains(['*', '?', ':'])
                || s.ends_with(['.', ' '])
                || s.chars().any(char::is_control)
        }),
        _ => false,
    }) || path.file_name().is_none()
    {
        return Err(invalid());
    }
    let path = std::path::absolute(path)?;
    if !matches!(path.components().next(),Some(Component::Prefix(p)) if matches!(p.kind(),Prefix::Disk(_)))
        || path.to_str().is_none_or(|s| s.len() >= 108)
    {
        return Err(invalid());
    }
    Ok(path)
}

fn verify_ancestors(parent: &Path, allow_missing: bool) -> io::Result<()> {
    for dir in parent.ancestors() {
        match fs::symlink_metadata(dir) {
            Ok(meta) if meta.is_dir() && meta.file_attributes() & REPARSE_POINT == 0 => {}
            Err(e) if allow_missing && e.kind() == io::ErrorKind::NotFound => {}
            _ => return Err(invalid()),
        }
    }
    Ok(())
}
pub(super) fn path(path: &Path, create: bool) -> io::Result<PathBuf> {
    let path = validate(path)?;
    let parent = path.parent().ok_or_else(invalid)?;
    verify_ancestors(parent, create)?;
    let powershell = PathBuf::from(env::var_os("SystemRoot").ok_or_else(invalid)?)
        .join(r"System32\WindowsPowerShell\v1.0\powershell.exe");
    let status = Command::new(powershell)
        .args(["-NoProfile", "-NonInteractive", "-Command", VERIFY_PARENT])
        .env("SILEX_SOCKET_DIR", parent)
        .env("SILEX_BIND", if create { "1" } else { "0" })
        .creation_flags(0x08000000)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()?;
    if !status.success() {
        return Err(io::Error::new(
            io::ErrorKind::PermissionDenied,
            "use a private Windows socket directory with inheritable user access",
        ));
    }
    verify_ancestors(parent, false)?;
    Ok(path)
}

pub(super) fn identity(path: &Path) -> io::Result<(u64, u64)> {
    let metadata = fs::symlink_metadata(path)?;
    if metadata.file_attributes() & REPARSE_POINT == 0 || metadata.is_dir() || metadata.is_symlink()
    {
        return Err(invalid());
    }
    Ok((metadata.creation_time(), metadata.file_attributes().into()))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn reject_network_device_paths_and_alternate_streams() {
        for path in [
            r"\\server\share\sock",
            r"\\.\pipe\name",
            r"C:\x\..\y",
            r"C:\x\sock:other",
            r"C:\x\*.sock",
            r"C:\x\socket.",
        ] {
            assert!(validate(Path::new(path)).is_err(), "{path}");
        }
        assert!(validate(Path::new(&format!("C:/{}", "a".repeat(108)))).is_err());
        assert!(validate(Path::new(r"C:\user\silex\control.sock")).is_ok());
    }
}
