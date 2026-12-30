# Open In…

Choose a file or folder result, open the actions menu with Command+K on
macOS or Ctrl+K on Windows, and select **Open In…**. Filter by name,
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
