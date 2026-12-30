# Debian preview

Build a Linux release using the project toolchain in a clean checkout.
The native Debian path uses `dpkg`, `dpkg-deb`, `dpkg-shlibdeps` from
`dpkg-dev`, binutils and Python 3.11 or later. The optional
`desktop-file-utils` package adds a desktop entry validator.

```sh
python3 tools/package.py
python3 tools/native_archive.py
python3 -B tools/deb_smoke.py
```

The command starts with the release binary for the build host's
architecture. Cross-packaging is unsupported. The archive uses root
ownership, directories and an executable with mode 0755, and data
files with mode 0644. The payload contains exactly seven regular files.

| Package path | Content |
| --- | --- |
| `usr/bin/silex` | Original local build, byte for byte |
| `usr/share/applications/io.github.mkusaka.silex.desktop` | Freedesktop launcher using the installed executable |
| `usr/share/doc/silex/copyright` | Repository license |
| `usr/share/doc/silex/INSTALL.md` | Installation and recovery guide |
| `usr/share/icons/hicolor/512x512/apps/silex.png` | 512-pixel Vamp tile |
| `usr/share/icons/hicolor/512x512@2/apps/silex.png` | 1024-pixel tile for a high-density display |
| `usr/share/icons/hicolor/1024x1024/apps/silex.png` | 1024-pixel compatibility entry |

The launcher entry uses the Silex icon name and disables startup
notification. The installed desktop file stem and window class are
`io.github.mkusaka.silex`. The package contains no maintainer scripts.
Icon cache updates depend on the distribution's desktop integration.

## Runtime dependencies

A Debian builder with its package database resolves ELF dependencies
with `dpkg-shlibdeps`. Failure to resolve a library stops packaging.
The Ubuntu native package job exercises this path. Graphics libraries
loaded at runtime and an emoji font are separately recommended.
The graphics driver, compositor and session are supplied by the host.

The isolated development host had Debian tools but no package database.
The first `dpkg-shlibdeps` run therefore could not identify even libc.
On such a host the packaging script reads the ELF dynamic table and
version references with `readelf`. It accepts only a small allowlist
of glibc and libgcc dependencies and uses the highest referenced
GLIBC and GCC symbol versions as minimums. A build with any additional
direct library requires the normal Debian metadata path. No binary is
executed to discover link requirements.

## Repeatable package timestamps

The Debian builder uses the Unix epoch by default. Set `SOURCE_DATE_EPOCH`
to an unsigned 32-bit integer to select a release timestamp. The builder
normalizes the staged files and directories as well as the outer archive
without changing the source executable. This matters when the requested
timestamp is newer than the staged files because dpkg only caps their modification times.

The packaging smoke test rebuilds a tiny synthetic payload in separate
directories, compares the complete bytes, and checks the outer archive
and both tar streams for the default and a future timestamp. Reproducing
a real package also requires identical input bytes, architecture, resolved
dependencies, dpkg version and compression settings.

## What the smoke test verifies

The validator checks both checksum sidecars in the clean local `dist`
directory. It inspects `dpkg-deb --info`, checks control fields and
a versioned libc dependency, then checks both tar streams before
extraction. Unexpected entries, duplicates, links, maintainer scripts,
incorrect owners and incorrect permissions fail the test. A disposable
prefix with a space in its name receives the extracted files. The test
compares the binary and documentation to their sources, validates the
desktop entry, decodes the three PNG icons, and launches the extracted binary with an empty home.
The version must match and the demo discount must return 120 without
creating profile data.

The Linux package and CLI smoke tests passed in the isolated environment
with a locally built executable and the ELF fallback. No package was
installed and no system directories or package database were changed.
The test does not exercise dependency installation on a fresh system,
graphical startup, upgrades through APT or system package removal.
