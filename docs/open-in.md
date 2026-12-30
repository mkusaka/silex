# Open In…

Choose a file or folder result, open the actions menu with Command+K on
macOS or Ctrl+K on Windows, and select **Open In…**. With the file selected, Command+O or Ctrl+O
also opens this picker directly. These shortcuts work with Actions open
or closed. Command+Y or Ctrl+Y shows the existing name and path preview.
Command+Shift+C or Ctrl+Shift+C copies the path. A text selection keeps
its own editing shortcuts. Filter by name,
application filename, word prefixes or initials. Arrow keys wrap through
the results. A click or a fresh Enter opens the selected file once.
Escape cancels before dispatch. The default association stays unchanged.

The picker lives only for this selection. No handler list, path or query
is saved by the picker. Lookup and opening use background workers. A
failed lookup or rejected launch leaves an error with a Back button.
The target must have an existing absolute path without control characters
or parent components. The selected application must still be a handler
when the worker opens the file. A filesystem or OS change can still
occur between validation and invocation. The OS may record recent files.

## Platform choices

- macOS 12 and later use NSWorkspace via JavaScript for Automation.
  A default URL and other application URLs are checked for local bundle
  paths. The selected application path is passed to NSWorkspace as data.
- Windows queries shell associations by folder, extension or the
  extensionless key. The recommended list and current default are eligible.
  If there are no recommendations, the shell's broader list is used.
  The adapter accepts existing local executables and syntactically valid
  packaged identities returned by association handlers. It binds the file
  to an IDataObject and invokes the enumerated handler. Shell IDs and
  executables are never passed to a command interpreter. A missing default
  in the enumerated set cannot be selected. The C# helper runs in a
  short-lived PowerShell process with a bounded response.
- The reference Linux adapter returns no handlers. Live Linux keeps its
  existing actions. Demo mode uses synthetic handlers on every platform
  and never looks up files or starts applications.

## Verification

Rust tests cover malformed rows, duplicate associations, default ordering,
ranking, selection wrap, cancellation and held Enter. On Windows an
additional test compiles the production helper with a mock association
list and calls only the selection logic. Run
`node src/native/open_with/mock.cjs` for the synthetic NSWorkspace test.
It verifies stale-handler rejection and a single recorded open call.
These fixtures do not exercise real associations or installed apps.

## Copy for Open Dialog on macOS

With global hotkeys enabled, summon Silex from an application displaying
a standard Open panel. Select a file and open its actions menu. For a
recognized panel, **Copy for Open Dialog** appears after Open In. Choose
it to request a clipboard copy. Return to the original app with Escape,
press Shift+Command+G, then paste with Command+V. Check the path before
submitting it. Silex never types into, submits or activates the dialog.

A file action menu starts the read-only Accessibility probe only for a
focused, explicitly summoned session. Hiding the launcher, changing the
selected path, a new summon or loss of focus discards a pending result.
The probe runs in a bounded helper. The second probe after selection must
match the summon generation, process, bundle identifier, window number,
panel type and frame. Files must still exist at an absolute path of at
most 4,096 bytes, without ASCII controls or parent components.

The probe can require macOS Accessibility and Automation permissions.
Secure input, known password managers, save dialogs, nested sheets,
ambiguous owners, missing identity data and failed probes suppress the
action. A replacement sheet with identical identifiers and geometry
cannot reliably be distinguished. This is why the action only copies a
path and leaves Go to Folder entry to the user. The generic Copy Path
action is independent of this probe. Clipboard managers may retain paths.

Run `node src/native/open_dialog/mock.cjs` to verify window, attached
sheet, save, permission and secure-input cases with synthetic providers.
Rust tests inject the clipboard sink and compare changed identities.
Real macOS panel recognition still requires interactive validation.
