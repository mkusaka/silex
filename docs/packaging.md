# Preview packages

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
It extracts only the expected payload into a temporary directory, checks
the macOS bundle metadata where applicable, and runs `--version` and a demo
calculator search with a synthetic home. A successful run reports the number
of verified checksums and the archive name. No package installation or disk
image mount occurs. A deb or DMG in this directory receives only a checksum
check. The Linux smoke test below separately examines the Debian payload.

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
