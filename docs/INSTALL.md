# Silex local installation

Use a trusted package built for your operating system and processor. The
macOS bundle requires macOS 15 or later. Check the publisher and artifact
before executing anything. A matching SHA-256 sidecar detects accidental
changes. Keep operating system security checks enabled. Work as your
regular user.

## Run without installing

Extract the archive into a new folder. On macOS you can also open the disk
image. Start the bundled Silex application or run the following commands
from the extracted folder. On Windows replace `./silex` with
`.\silex.exe`. On macOS use `./Silex.app/Contents/MacOS/silex`.

```sh
./silex --version
./silex --demo ctl search "20% off 150"
./silex --demo
```

The calculator result should be 120. The desktop demo uses sample data.
Exit the demo, then launch normally to use your own catalog and settings.
For a Debian or RPM package use your distribution's package manager and
the installed `silex` command. For an x86-64 AppImage, grant execute
permission on the verified file and run it directly. On systems without
FUSE, pass `--appimage-extract-and-run` before any launcher arguments.
The remaining steps apply to the standalone archives and disk image only.

## Install for your account

Use Python 3.11 or later. Run these commands from the archive folder that
contains `install.py`. On Windows use `py -3` in place of `python3`.
Commands that change files show a preview unless you add `--apply`.

```sh
python3 -I -B install.py install
python3 -I -B install.py install --apply
python3 -I -B install.py status
```

| Host | Launch from |
| --- | --- |
| Linux | `~/.local/opt/Silex/silex` |
| macOS | `~/Applications/Silex/Silex.app` |
| Windows | `%LOCALAPPDATA%\Programs\Silex\silex.exe` |

Keep the extracted files until you finish. The archive installer never
enables login startup, edits PATH, registers a service or requests
administrator access. On Windows, Local AppData must be under the current
user profile. The standalone ZIP and Windows Setup share this destination.
Remove the existing installation through its own installer before switching
formats there. Keep the receipt and recovery directory intact.

To start automatically on macOS or Windows, open the installed launcher
and choose **Preferences → General → Login**. Confirm the change there.
On macOS, keep the entire bundle together. Launch `Silex.app` and leave
the bundled `silex-login` helper in place. If approval is required, use
**Open Login Items** to review the request.

## Open launcher links

You can pass a quoted URL directly to the installed executable without
registering a handler. Try `silex 'silex://mode/emoji?q=cat'` with your
executable path. To open `silex://` links from another application, use
the integration supplied by your package.

- On macOS, install the app in its final location. In Finder, choose
  **Show Package Contents** on **Silex.app**, then open
  **Contents → Helpers → Silex Links.app** once. It exits automatically.
  Leave the helper in place. Launch Services chooses the handler.
- On Windows, select the optional URL protocol task in Windows Setup.
  The standalone ZIP installer does not register a protocol.
- On Linux, the Debian and RPM packages install a desktop entry.
  AppImage users need a desktop environment that integrates AppImages.

Open `silex://mode/emoji?q=cat` to verify the association. A link opens
a separate panel. It leaves the resident instance's global shortcuts
alone. The installers do not claim the Switchblade URL scheme.

## Upgrade, recover or remove

Quit Silex and stop any Silex daemon first. To replace an existing managed
installation, run these commands from a **new, independently verified**
archive. The installer accepts the supplied version, including an older
one. Check the version yourself before applying.

```sh
python3 -I -B install.py upgrade
python3 -I -B install.py upgrade --apply
```

The installer checks the current files, prepares the new copy beside them and
switches directories. If interrupted, use the extracted archive to inspect
and finish recovery before retrying. Recovery preserves the previous
installation if activation did not finish. If the new version is already
active, recovery verifies it and cleans up the previous files.

```sh
python3 -I -B install.py recover
python3 -I -B install.py recover --apply
python3 -I -B install.py status
```

If you enabled login startup, remove that entry from Preferences before
uninstalling or moving Silex. Quit Silex, then run these commands from
the extracted archive for the **currently installed version**, outside
the installation directory. Keep the latest archive after an upgrade
because earlier installers may not recognize newer bundle files.

```sh
python3 -I -B install.py uninstall
python3 -I -B install.py uninstall --apply
```

Your profile, settings and history remain separate. The installer refuses
unknown files, modified receipts, links and unexpected directories. If it
stops, close running applications and inspect the installed files manually.
Keep any unexpected data and the original archive until you understand
the conflict. A receipt records file integrity and cannot prove who
published the build.
