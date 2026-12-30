# Windows per-user setup

After building the x64 release on Windows with Inno Setup 6 installed,
run `python -B tools/windows_setup.py`. The build writes an unsigned
preview installer and a SHA-256 sidecar into `dist`. The Windows ZIP
remains available independently. No certificate is provisioned by this
script.

The default destination is the current user's local application data
directory under `Programs\Silex`. Setup installs the executable, license,
README and its own uninstaller. The Start Menu shortcut is optional.
Silent setup never launches the application. Startup at sign-in, the
`silex://` URL handler and adding the executable directory to the user
PATH are separate opt-in tasks.

## Switching from a managed ZIP installation

The account installer in the ZIP uses the same default folder as Setup.
Before copying files, Setup checks for the ZIP installer's receipt. It
also checks for a pending archive upgrade next to a destination named
`Silex`, even during the interval when that folder has moved aside.

If Setup refuses, keep the receipt and any recovery directory. Follow
the [archive recovery instructions](INSTALL.md#upgrade-recover-or-remove)
with the trusted ZIP used for the upgrade. To switch to Setup at the same
location, uninstall the verified ZIP installation first. To keep both,
select a different directory and avoid conflicting startup registrations.
When switching in the opposite direction, remove Setup through Installed
Apps before applying the ZIP installer. Both leave user profiles intact.

## Registry ownership

The installer only manages current-user values. It leaves an existing
sign-in command or protocol registration alone. On removal it checks
the installation's ownership marker and the current value before
deleting a registration. Empty protocol keys are removed individually.
A protocol command replaced by another application is preserved.

The desktop Login panel shares the setup ownership marker and the same
quoted executable path with `--background`. It checks both current-user
values again on confirmation. It refuses partial ownership, a different
executable or changed arguments. Only the running local `silex.exe` can be
registered. Windows approval is read separately and never modified.
A failed command write attempts to release only the just-created matching
marker. These registry updates are separate operations. If cleanup fails,
the panel reports an error and leaves an incomplete pair for review.
Synthetic tests exercise collisions, approval changes, failed writes and
removal without touching the registry.

The PATH task accepts string and expandable-string values. It keeps
the original registry type, spelling and unexpanded references. It
ignores case, outer quotes and a trailing backslash when checking for
an existing entry. It skips a directory containing a semicolon or a
percent sign. Setup records the added segment, offset and original
value type in its ownership key. It never stores the entire user PATH
there. Reinstalling in place does not append a second entry.

Deselecting an owned task on reinstall also requests its removal. PATH
cleanup requires the exact inserted segment at the recorded offset and
a complete entry boundary. If a user changed or reordered that segment,
cleanup leaves it alone. Manually review the PATH after moving the
installation or editing its entry. Start a new shell to see changes.

## Hosted checks

The `--smoke` option requires a disposable GitHub-hosted Windows runner.
It refuses to start with pre-existing Silex registrations or a Start Menu
shortcut. The test requires Setup to refuse a synthetic managed ZIP and
an interrupted ZIP upgrade without changing their contents or adding
registrations. A fresh installation runs with optional integrations and
shortcuts disabled, then twice with the three integrations selected. Checks cover
the version in Apps and Features, payload hashes, quoted executable
arguments, URL handler, raw PATH and its registry type, plus a demo
search in a disposable profile. Uninstall must remove owned files and
registrations, restore the prior PATH, and keep an unrelated file.

The checks never open a protocol link or start a login session. They do
not establish application signing, SmartScreen reputation or behavior
on a managed enterprise desktop.
