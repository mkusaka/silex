# macOS preview disk image validation

On a clean macOS runner, after the unsigned release build, run the
following in the checkout root with Python 3.11 or later.

```sh
python3 tools/package.py
python3 tools/native_archive.py
python3 -B tools/dmg_smoke.py
```

The last command accepts only the host ZIP and DMG and their exact
SHA-256 sidecars in `dist`. It runs the system image verifier and
independently checks the ZIP payload, application metadata, privacy
descriptions and executable against the local release build. Use this
only on a trusted local build. The checksums alone cannot authenticate
a downloaded disk image.

The script attaches the image read-only under a fresh private temporary
directory, with Finder browsing and automatic opening disabled. It requires
one mount at the requested location and checks the filesystem read-only
flag. It compares the entire payload with the ZIP entry by entry, including
file hashes, directory structure and executable bits for both the launcher
and its login helper. Links and extra files fail the test. The only
volume-level exceptions are the macOS metadata directories `.fseventsd`,
`.Spotlight-V100`, `.Trashes` and `.TemporaryItems`. These must be real
directories and are never copied.

The test copies only `Silex.app` into a directory with a space in its
name, detaches the image and checks the copied bundle again. The copied
binary must report the expected version and calculate the demo discount
in an isolated home. This catches dependencies on the original mount.
The test never opens the app through Launch Services and never writes
to the Applications directory.

Cleanup runs even after a failed attachment, invalid metadata or a
payload mismatch. It retries a busy detach at the exact temporary mount
point. If the volume remains mounted, the test fails and skips recursive
cleanup. No forced detach or volume-name lookup is used.

Run `python3 -B tools/dmg_smoke.py --self-test` for synthetic payload
checks and mocked attachment failures without a disk image. This covers
missing files, extra directories, content and mode changes, symlinks,
writable volumes, malformed responses and interrupted attachments.
Only the native macOS run exercises the actual filesystem and disk
image tools. Neither test establishes Developer ID signing,
notarization or Gatekeeper acceptance.
