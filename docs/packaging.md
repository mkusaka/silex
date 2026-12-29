# Preview packages

The manual **Unsigned preview packages** workflow runs `tools/package.py` from
the project root after a native release build. It uploads artifacts for review
without publishing a release. SHA-256 sidecars detect changes to the files.
They do not authenticate the publisher.

| Host | Outputs | Local verification |
| --- | --- | --- |
| Linux | tar.gz and Debian package | Isolated extraction and CLI smoke test |
| macOS | ZIP and DMG with Silex.app | Requires a macOS runner, untested locally |
| Windows | ZIP with silex.exe | Requires a Windows runner, untested locally |

Linux packaging uses the host architecture from `dpkg --print-architecture`.
Supply a native executable. The Debian package places the launcher at
`/usr/bin/silex` and its license under `/usr/share/doc/silex`. It currently
declares no shared-library dependencies. Verify runtime libraries on the target
distribution before distributing the preview.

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

The test checks both checksum sidecars, the archive file list, README and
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
