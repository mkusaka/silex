# Native packages

The **Unsigned preview packages** workflow runs `tools/package.py` from
the project root after a native release build. Packaging changes run a native smoke test. Only manual runs upload artifacts for review
without publishing a release. SHA-256 sidecars detect changes to the files.
They do not authenticate the publisher.

| Host | Outputs | Local verification |
| --- | --- | --- |
| Linux | tar.gz, Debian, [RPM and AppImage](linux-formats.md) | Isolated extraction and CLI smoke test |
| macOS | ZIP and DMG with Silex.app | Synthetic ZIP, plist and icon checks, mounted DMG on macOS |
| Windows | ZIP with silex.exe and optional [setup](windows-setup.md) | Setup smoke requires a hosted Windows runner |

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
`/usr/bin/silex` and its license and [installation guide](INSTALL.md) under
`/usr/share/doc/silex`. It resolves [runtime dependencies](deb.md) and
includes a desktop entry offering navigation for `silex://` links.
The optional [Linux formats](linux-formats.md) use a separate output directory.

macOS packaging requires the macOS 15 SDK or newer and a Swift compiler
available through `xcrun`. Both the ZIP-only and disk image paths build
`packaging/macos/login.swift` for the host architecture and include the
result as `Silex.app/Contents/MacOS/silex-login`. End users need no
compiler. Keep the helper with its matching launcher.

The login helper checks the running image and the enclosing application
before accessing Service Management. Foundation can report the helper
path as the running executable. The helper accepts only that path or the
sibling launcher in the same bundle. The on-disk application plist must
declare `silex` as the launch target. The login service is
`SMAppService.mainApp`. Native package validation reads the registration
status without enrolling or removing an application.

The macOS bundle includes a Finder icon generated from the default Vamp
tile geometry in `src/shell_prefs.rs`. The ICNS contains standard and Retina
representations from 16 through 1024 pixels. Packaging tests decode each
embedded PNG and verify its dimensions, checksums, transparency and tile
color. The installer includes the icon in its receipt and accepts upgrades
from verified older bundles without an icon. The running app can override
the Dock tile without modifying the signed bundle.

## macOS link receiver

The macOS ZIP and DMG include a separate, optional Launch Services
receiver built from `packaging/macos/links.swift`. The main app keeps
its existing launch target and login item identity. Only the receiver
declares the `silex` scheme. It never claims `switchblade`.

To offer the handler to macOS, install a verified copy of **Silex.app**
at its intended location first. In Finder, select **Show Package Contents**,
open **Contents → Helpers** and open **Silex Links.app** once.
An ordinary launch exits without starting the launcher. The installer
never sets the default URL handler. Launch Services determines which
handler is selected and may prompt for confirmation. Test with
`silex://mode/emoji?q=cat`. Keep the receiver inside the bundle.

The receiver accepts a single URL and passes it as one argument directly
to the enclosing bundle's launcher after checking both identities and
the executable paths. The Rust [navigation parser](links.md) validates
routes and parameters. Each handoff starts a separate process. It does
not pass URLs through a shell, write them to a file or send them to a
running session. Avoid sensitive input in links because another process
may be able to inspect command-line arguments.

## Workflow scheduling

Package jobs share a concurrency group only when the workflow, ref,
event and host match. Active jobs finish, with the newest pending push
retained per platform. A slow macOS queue cannot hold the other two
platforms in a workflow-wide group. Manual uploads have a separate
group from push validation. All three platforms still build from source
and run their native checks.

The following completed runs provide a baseline in seconds. Each cell
shows the interval from the build step start to the first Silex compiler
line, then the total time from that same start to Cargo's release finish.
These rounded intervals include dependency work and exclude runner waits.

| Run | Linux | macOS | Windows |
| --- | --- | --- | --- |
| [52592290870](https://github.com/mkusaka/silex/actions/runs/52592290870) | 107 / 207 | 69 / 138 | 168 / 331 |
| [52702933082](https://github.com/mkusaka/silex/actions/runs/52702933082) | 84 / 164 | 68 / 143 | 108 / 210 |
| [52707178327](https://github.com/mkusaka/silex/actions/runs/52707178327) | 113 / 226 | 109 / 202 | 134 / 258 |

In the second run the first macOS log line appeared over 16 minutes
after the first Windows line. Four subsequent package runs, including
[52772999946](https://github.com/mkusaka/silex/actions/runs/52772999946),
were cancelled without recorded build steps. A dependency cache would
only address a portion of the measured build time. Keep clean builds
while evaluating the scheduling change. Runner availability still
determines when a queued job starts.

## Per-user archive installation

The ZIPs, tar archive and macOS disk image include a standalone
`install.py` alongside the executable, license, README and
[INSTALL.md](INSTALL.md). Use a trusted build for your OS and architecture.
Keep the extracted directory intact. The installer uses Python 3.11 or
later and the standard library. You can also launch directly from an
extracted archive without installing.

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

Before removal, disable any login entry in **Preferences → General →
Login** and quit Silex and any resident process. Run these commands from
the extracted archive matching the current installation. After an upgrade,
older installers may reject the updated bundle layout. Existing profile
settings, aliases and user files remain in place.

```sh
python3 -I -B install.py uninstall
python3 -I -B install.py uninstall --apply
```

Installation refuses an existing destination. To upgrade, quit Silex and
run the following commands from the **new** verified archive. Replacing
the current installation with an older release is also possible. Verify
the desired version before continuing.

```sh
python3 -I -B install.py upgrade
python3 -I -B install.py upgrade --apply
```

The installer verifies the managed directory, copies the new payload into
a private sibling staging directory and verifies the copy before moving
the existing directory aside. The next directory rename activates the
replacement. A failed activation restores the previous directory when
its contents still match. The upgrade does not change the separate
[offline update selection](updates.md).

An interruption can leave a pending transaction. In that case run
`python3 -I -B install.py recover` and review the result. Add `--apply`
to restore the previous directory when activation was interrupted or
finish cleanup after successful activation. Recovery checks the recorded
receipt fingerprints and refuses unrecognized files. An incomplete copy
or interrupted cleanup may require manual inspection. Never run two
installer operations at once.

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

For a focused macOS check of a trusted local ZIP, run the following
command on the matching architecture.

```sh
python3 tools/native_archive.py --macos-handlers-only
```

This mode unpacks the ZIP under a temporary account directory and runs
only the two packaged Swift helpers with `--check`. The login helper
tests the production action selector against synthetic registration
states, stale requests and invalid arguments before acquiring any login
service. The receiver builds the same process description it uses for
Apple Events, checks the target, working directory and single argument,
and rejects malformed, foreign and multiple URLs. It never runs the
child process. This mode skips the installer, Launch Services, real
login status, GUI launch and network requests. It does not test real
Apple Event delivery. Use `--signed` with a signed archive to verify
the expected publisher before either helper runs.

The script reads the existing `dist` directory. Use `--dist PATH` to select
another directory. Each tar.gz, ZIP, deb and DMG file must have a matching
SHA-256 sidecar. Missing or orphaned sidecars, checksum mismatches, links,
subdirectories and unexpected file types stop the check before launch.
Archive verification also checks the exact executable and data modes
(`0755` and `0644` respectively), including the Unix metadata on Windows
ZIPs. TAR headers must carry zero IDs and timestamps, empty account
names and no extended headers. ZIP entries use the fixed 1980 timestamp
and carry no comments or extra metadata. Synthetic fixtures vary each
field independently and check that verification rejects the altered file.

The script selects the archive matching the host OS, machine and version.
It unpacks the expected files, checks the macOS metadata when applicable,
and runs the bundled installer with an isolated account and temporary home.
It checks the installer against the current checkout before running it.
Installation, upgrade and removal previews run before applying each change.
The installed script must verify its own receipt. On macOS, the test also
invokes the installed helper with `status` and accepts only `off`, `on` or
`approval`. The normal archive smoke also runs both synthetic handler
checks on the installed copy after installation, upgrade and reinstall.
It changes no login or handler preferences and sends no URLs. The installation
and the test home exercise paths with spaces. Signed runs verify each new
payload before executing it.

The first installation runs the [footprint probe](performance.md), checks
the version, demo calculator, settings, command inventory, emoji search,
extension icon list and MCP tool declarations, and requires an untouched
demo home. The executable runs outside the checkout. The script then
saves a window gap and an alias in a disposable live profile. A same-version
upgrade exercises the directory swap and verifies both preferences. The
script uninstalls the application, retains the profile, installs another
copy of the payload and checks both preferences across restarts. It restores the defaults, removes the second installation
and verifies the profile survives before discarding the entire test tree.

This exercises an extracted installation on the host OS. No system
directories, package databases or real profiles are changed. No disk image
is mounted. Unsigned deb and DMG files receive only a checksum check here.
The Linux smoke test below separately examines the Debian payload.

Run `python3 -B tools/install_smoke.py` for the three synthetic layouts
without a compiled binary. The checks cover preview behavior, ownership
boundaries, conflicting directories, unknown files, modified receipts,
missing assets, links when supported and profile retention. The fixtures
upgrade between distinct payloads, simulate a failed activation, interrupt
each rename separately and exercise recovery. They also test migration from
receipts created before the installation guide, Finder icon, login
helper and link receiver were bundled. These tests use inert bytes and temporary roots. Only
the native archive verification runs the actual launcher.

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
| macOS | Developer ID Application identity in Keychain with its 40-digit certificate fingerprint | Login helper, link receiver, enclosing Silex.app, then the resulting DMG |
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
second command repeats verification before any packaged code runs. It
checks the pinned OpenPGP signer on every Linux artifact, the Developer ID
requirement and pinned leaf on both helpers, the extracted app and any DMG, or
Authenticode validity, thumbprint and timestamp on the extracted
executable. The Windows and macOS ZIP wrappers and their loose README and
license files have checksum coverage only. No tool uploads, notarizes or
publishes a release. The unsigned CI jobs exercise missing-identity
failures without creating credentials.

The macOS bundle declares purposes for camera, Apple events, Bluetooth,
application removal, Downloads, Desktop and Documents access. All three macOS
executables use the hardened runtime when signed. Only the main app
receives camera and Apple events entitlements. The preview uses video only.
Permissions still depend on the OS and any external helper the user
launches. Signing has a separate purpose from [update
verification](updates.md).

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

For Linux, the test checks both checksum sidecars, the archive file list,
README, license and guide contents and the Debian name, version,
architecture and payload.
It extracts the Debian package with `dpkg-deb --extract` into a temporary
prefix. Both extracted executables must match the input byte for byte, have
execute permission, report the manifest version, and return `120` from
`--demo ctl search "20% off 150"` without writing to the test home.
The test removes its temporary tree on success and on Python exceptions.

The smoke test exercises the CLI on the build host. It leaves clean-machine
dependency resolution, system installation and removal, desktop startup,
signing and notarization unverified. The separate Linux formats check
covers RPM metadata and AppImage extract-and-run mode.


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
5. Quit the launcher and any test daemon. Remove the Debian or RPM package with
   the package manager, or remove only the test app or extraction folder.
   Confirm there is no installed executable or running process left. Record
   whether per-user settings remain and restore the snapshot. Repeat on a
   clean snapshot for each format.

This checklist is manual. A successful archive smoke test does not establish
an installed-desktop result or successful native signing.

## Native installation checks

The package workflow exercises the [mounted macOS disk image](dmg.md)
after verifying the archive. On Windows x64, install Inno Setup 6 and
run `python -B tools/windows_setup.py` after the release build. This
produces a per-user Windows 11 setup executable and SHA-256 sidecar
under `dist`. It installs the launcher, license and README. Startup
at sign-in, user PATH integration and registration of the `silex://`
scheme are opt-in. The ZIP remains independently usable.

The [Windows setup checks](windows-setup.md) exercise the default
installation and optional tasks in a disposable runner. The uninstaller
must remove its own files, preserve an unrelated file and restore the
original user PATH. The preview has no publisher signature.
