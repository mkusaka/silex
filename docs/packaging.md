# Native packages

The **Unsigned preview packages** workflow runs `tools/package.py` from
the project root after a native release build. Packaging changes run a native smoke test. Only manual runs upload artifacts for review
without publishing a release. SHA-256 sidecars detect changes to the files.
They do not authenticate the publisher.

| Host | Outputs | Local verification |
| --- | --- | --- |
| Linux | tar.gz and Debian package | Isolated extraction and CLI smoke test |
| macOS | ZIP and DMG with Silex.app | Synthetic ZIP layout and plist only |
| Windows | ZIP with silex.exe | Synthetic ZIP layout only |

After a native release build, run `python3 tools/package.py` from the project
root with Python 3.11 or newer. Add `--archive-only` for a tar.gz on Linux
without dpkg, or for a ZIP on macOS without creating a disk image. Output
goes to `dist`. Only artifacts built by this invocation receive new checksum
files. Use a clean output directory before uploading the whole directory.

ZIP and tar headers use relative names, fixed timestamps and explicit modes.
The tar headers omit local user and group names. ZIP files retain the macOS
executable bit and go through a CRC check. Sidecars use LF on all hosts.
These rules cover archive metadata. They cannot remove paths embedded inside
a compiled executable. The release workflow remaps build paths during
compilation. Use a scrubbed release build for distribution.

Linux packaging uses the host architecture from `dpkg --print-architecture`.
Supply a native executable. The Debian package places the launcher at
`/usr/bin/silex` and its license under `/usr/share/doc/silex`. It currently
declares no shared-library dependencies. Verify runtime libraries on the target
distribution before distributing the preview.

## Per-user archive installation

The ZIPs, tar archive and macOS disk image include a standalone
`install.py` alongside the executable, license and README. Use a trusted
build for your OS and architecture. Keep the extracted directory intact.
The installer uses Python 3.11 or later and the standard library. You can
also launch directly from an extracted archive without installing.

From the extracted directory, preview the destination first. Apply only
after checking the source, platform signature where available and target
account. On Windows, use `py -3` in place of `python3`.

```sh
python3 -I -B install.py install
python3 -I -B install.py install --apply
python3 -I -B install.py status
```

| OS | Installed launcher |
| --- | --- |
| Linux | `~/.local/opt/Silex/silex` |
| macOS | `~/Applications/Silex/Silex.app` |
| Windows | `%LOCALAPPDATA%\Programs\Silex\silex.exe` |

Run the launcher at the path shown by the installer. The Windows layout
uses the per-user Programs directory, following the reference installer's
placement. The macOS bundle stays together inside a dedicated folder so
the installation receipt and documentation remain outside the signed app.
The installer does not edit PATH, add login items, register services,
change package databases or create shortcuts. It has no custom destination
flag and refuses a redirected Windows Local AppData outside the user profile.
It never asks for elevation. Launch from the archive instead where these
constraints do not fit the environment.

To remove a managed installation, quit Silex and any resident process.
Run these commands from the original extracted archive. Existing profile
settings, aliases and user files remain in place.

```sh
python3 -I -B install.py uninstall
python3 -I -B install.py uninstall --apply
```

Installation refuses an existing destination. To replace a version,
uninstall its verified files before installing the next trusted archive.
The installer checks the fixed payload and compares a local SHA-256 receipt
before removal. Missing, edited, additional or linked files stop removal.
Inspect the directory manually when this happens. The receipt detects
changes and accidental collisions. It cannot authenticate a publisher.
The installer only removes the listed files and empty managed directories.
A locked file or concurrent change can interrupt removal. Close other
processes first and retain the original archive until work is complete.

## Verify a native archive

Run the following command after packaging on Linux, macOS or Windows.
It uses Python 3.11 or newer and the version in this checkout's Cargo.toml.
Only run it against trusted builds because it executes the archive's binary.

```sh
python3 tools/native_archive.py
```

The script reads the existing `dist` directory. Use `--dist PATH` to select
another directory. Each tar.gz, ZIP, deb and DMG file must have a matching
SHA-256 sidecar. Missing or orphaned sidecars, checksum mismatches, links,
subdirectories and unexpected file types stop the check before launch.

The script selects the archive matching the host OS, machine and version.
It unpacks the expected files, checks the macOS metadata when applicable,
and runs the bundled installer with an isolated account and temporary home.
It checks the installer against the current checkout before running it.
Both installation and removal previews run before applying each change.
The installed script must verify its own receipt. The installation and test home both exercise paths with
spaces. Signed runs verify each new payload before executing it.

The first installation runs the [footprint probe](performance.md), checks
the version, demo calculator, settings and command inventory, and requires
an untouched demo home. It then saves a window gap and an alias in a new
disposable live profile. The script uninstalls the application, keeps the
profile, installs a second copy of the payload and checks both preferences
across restarts. It restores the defaults, removes the second installation
and verifies the profile survives before discarding the entire test tree.

This exercises an extracted installation on the host OS. No system
directories, package databases or real profiles are changed. No disk image
is mounted. Unsigned deb and DMG files receive only a checksum check here.
The Linux smoke test below separately examines the Debian payload.

Run `python3 -B tools/install_smoke.py` for the three synthetic layouts
without a compiled binary. The checks cover preview behavior, ownership
boundaries, conflicting directories, unknown files, modified receipts,
changed payloads, links when supported and profile retention. These tests
use inert bytes and temporary roots. Only the native archive verification
runs the actual launcher.

## Opt-in local signing

Use a release build from a trusted checkout on a dedicated build host. Set
`SILEX_SIGN_IDENTITY` in the local process environment to an independently
verified public fingerprint from the appropriate store. Use full hexadecimal
digits with no spaces or separators. Keep keys, account details and signing
logs outside the repository. The signed artifacts can identify the publisher.
Review them before sharing anything.

| Host | Required local material | Signed content |
| --- | --- | --- |
| Linux | GnuPG and an unlocked signing key or subkey with its exact 40- or 64-digit fingerprint | Each tar.gz and deb gets a detached ASCII-armored .asc file |
| macOS | Developer ID Application identity in Keychain with its 40-digit certificate fingerprint | Silex.app before packaging and the resulting DMG |
| Windows | Windows SDK SignTool on PATH and a current-user Authenticode certificate with its 40-digit thumbprint | silex.exe before ZIP creation |

Windows signing also requires `SILEX_TIMESTAMP_URL`, a trusted HTTPS RFC 3161
endpoint with no credentials, query or fragment. Both Windows and macOS
request timestamps over the network. The scripts neither provision keys nor
handle passwords. Linux requires an available agent if the key is protected.
Use an existing trusted public keyring on a Linux verifier.

```sh
python3 tools/package.py --sign
python3 tools/native_archive.py --signed
```

Signed runs use `target/signed`. Move an earlier output aside before rebuilding.
Add `--archive-only` to the first command to skip the deb or DMG. Always pass
`--signed` to verification for a signed build, including with `--dist PATH`.
Without this flag the verifier only checks integrity and layout before launch.
Keep the expected fingerprint independent of the artifact source.

Signing verifies each output before the staging directory is promoted. The
second command repeats verification before any packaged code runs. It checks
the pinned OpenPGP signer on every Linux artifact, the Developer ID requirement
and pinned leaf on the extracted app and any DMG, or Authenticode validity,
thumbprint and timestamp on the extracted executable. The Windows and macOS
ZIP wrappers and their loose README and license files have checksum coverage
only. No tool uploads, notarizes or publishes a release. The unsigned CI jobs
exercise missing-identity failures without creating credentials.

The macOS bundle declares purposes for camera, Apple events, Bluetooth,
application removal, Downloads, Desktop and Documents access. The signed app
uses hardened runtime with camera and Apple events entitlements. The preview
uses video only. Permissions still depend on the OS and any external helper
the user launches. Signing has a separate purpose from [update verification](updates.md).

## Linux smoke test

Use Python 3.11 or newer on a Linux host with `dpkg` and `dpkg-deb`. Run this
after a local Ohm debug build, or pass an existing release binary.

```sh
python3 tools/package_smoke.py
python3 tools/package_smoke.py --binary target/release/silex
```

Run either command independently. Each creates a temporary project under
`target`, copies the selected binary into its release layout, and runs the
same packaging script as CI. The temporary project has its own home directory
and build output. The original binary, real release directory, and existing
`dist` files are left alone. Allow roughly six times the binary size in free
space. No build, root access, publication, or package database change occurs.

In the first local run, packaging with default Debian compression
exceeded a five-minute timeout for a 95 MiB debug executable under concurrent load.
The smoke test now requests gzip level 1 through the dpkg environment and
allows ten minutes for packaging. The release workflow still uses the host's
default compression.

The Linux CI job uses the existing CLI-only debug build. It also runs the
Windows and macOS ZIP branches in separate staging trees with simulated
platform names and placeholder bytes. It checks archive layout, executable
permissions, bundle version, executable name and checksums. Native Windows
and macOS execution and DMG creation still require their respective runners.

For Linux, the test checks both checksum sidecars, the archive file list, README and
license contents, and the Debian name, version, architecture and payload.
It extracts the Debian package with `dpkg-deb --extract` into a temporary
prefix. Both extracted executables must match the input byte for byte, have
execute permission, report the manifest version, and return `120` from
`--demo ctl search "20% off 150"` without writing to the test home.
The test removes its temporary tree on success and on Python exceptions.

The smoke test exercises the CLI on the build host. It leaves clean-machine
dependency resolution, system installation and removal, desktop startup,
signing and notarization unverified. RPM and AppImage are unsupported.
Neither `rpmbuild` nor `appimagetool` was available for local validation.


## Clean installation and removal checklist

Use an isolated VM or test machine matching the package OS and architecture.
Start with a fresh ordinary user, no prior Silex install, no custom profile
variables and a snapshot you can restore. Record the commit, version, OS
version, architecture and artifact digest. Exclude account names, paths,
screenshots containing private data and signing logs from public evidence.

1. Verify the archive with the matching checkout as above. For release
   candidates, require the independently pinned signer. Keep the verified
   files unchanged. Stop on a signature, integrity or platform policy error.
2. Install one format per clean snapshot.
   - On Debian or Ubuntu, inspect the verified deb with `dpkg-deb --info`
     and `dpkg-deb --contents`. Install the local file with the package
     manager and confirm the version with `dpkg-query -W silex`. Check for
     missing runtime libraries. For tar.gz, extract to an empty test folder
     and use its executable directly.
   - On macOS, verify the disk image with `hdiutil verify`, mount it read-only
     and copy Silex.app to Applications. Eject the image before launch.
     For ZIP, extract and copy the bundled app. For external distribution
     require notarization and a successful `spctl --assess --type execute`
     check of the installed app. Leave Gatekeeper enabled.
   - On Windows, expand the verified ZIP to an empty test folder. Inspect
     the executable's Digital Signatures tab for a signed candidate. Keep
     Windows security controls enabled. There is no MSI installation step.
3. Run the installed executable with `--version`, then with
   `--demo ctl search "20% off 150"`. Expect the manifest version and
   `120`. On macOS the executable is inside `Contents/MacOS` in Silex.app.
   Open the desktop in demo mode, type the same expression and dismiss the
   launcher. Check for unexpected prompts or profile changes.
4. Start normally. Verify search, hide and summon on supported desktops,
   change one harmless preference, quit and restart, then restore its default.
   Decline optional permission prompts and confirm the launcher stays usable.
   Record any missing helper or blocked feature without granting broad access.
5. Quit the launcher and any test daemon. Remove the Debian package with
   the package manager, or remove only the test app or extraction folder.
   Confirm there is no installed executable or running process left. Record
   whether per-user settings remain and restore the snapshot. Repeat on a
   clean snapshot for each format.

This checklist is manual. A successful archive smoke test does not establish
an installed-desktop result or successful native signing.
