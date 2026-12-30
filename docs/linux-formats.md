# Linux x86-64 RPM and AppImage previews

Use a trusted, path-remapped native release build in `target/release/silex`.
The packaging script runs the built executable in a disposable profile.
It never runs an installer, mounts a filesystem or writes to the system
package database. It requires Python 3.11 or newer.

## RPM

Install the distribution tools providing `rpmbuild`, `rpm`, `rpm2cpio` and
`cpio`. Use a simple temporary directory path without spaces or RPM macro
characters. From the checkout root run

```sh
python3 -B tools/linux_formats.py
```

The RPM shares the [Debian payload](deb.md), including a desktop entry
that offers to open `silex://` navigation links. It has no installation
scriptlets. ELF dependency discovery remains enabled. Runtime-loaded
desktop helpers may require additional distribution packages. The
builder uses a fixed build host name and disables automatic stripping and
build-ID links to preserve the input bytes and exact file list.

Validation queries the name, version, release, architecture, license,
build host, file owners and versioned glibc requirements. It extracts the
payload in scratch space and checks each file's type, content and mode.
The extracted program must report the expected version and evaluate a
calculator query in demo mode.

## AppImage

Provide `mksquashfs` from squashfs-tools and the upstream
[Type 2 runtime for x86-64](https://github.com/AppImage/type2-runtime/releases/download/20251108/runtime-x86_64).
The script accepts a local regular file. It validates the runtime bytes
against the pinned SHA-256 digest before incorporating them into the
image. Verify the origin and distribution terms of the runtime separately.

```sh
python3 -B tools/linux_formats.py --runtime runtime-x86_64
```

This builds both formats in one invocation. Add `--appimage-only` to
omit RPM. The AppDir has relative links for `AppRun`, the desktop file
and both `.DirIcon` and `silex.png`. The two icon links resolve to the
same packaged 1024-pixel Silex tile. A relocatable desktop entry and
the original SVG accompany the executable, license and installation guide.
Extracted RPM and AppImage payloads both undergo the same hicolor PNG
checks as the Debian package. The image uses root
ownership and gzip compression. Validation extracts the complete image,
checks its tree including link destinations and runs the version and demo
checks through the bundled runtime in extract-and-run mode.

## Output and test boundaries

Successful builds create `target/linux-formats` with artifacts and SHA-256
sidecars. Move prior output before building again. For local detached
signatures use `--sign` and the [Linux signing configuration](packaging.md).
The signatures are external to the packages. These previews do not
include a repository signing or distribution service.

A local test used RPM 4.20.1, squashfs-tools 4.6.1 and the 20251108
runtime. Both formats passed the extraction and execution checks with
a real launcher binary. A substituted runtime failed the pin check.
The tests cover the build host only. Clean Fedora or openSUSE dependency
resolution, system installation and removal, FUSE mounting and graphical
desktop integration require separate checks.
