# Native catalog and activation

The live catalog reads application folders when the launcher starts. Demo data is supplied by the caller.

| Platform | Discovery | Open |
|---|---|---|
| Linux | XDG user and system applications directories, including nested entries | gio launch for desktop entries, xdg-open for documents and web links |
| macOS | User, local and system application directories | System open utility |
| Windows | User and common Start Menu program shortcuts | Explorer |

Linux desktop entries use their unlocalized Name. The first desktop ID wins across XDG roots, including when a user entry hides a system entry. Entries with Hidden or NoDisplay set are omitted. Exec values are never interpolated into a shell command. macOS currently derives display names from bundle paths. Windows discovery currently covers Start Menu shortcut files.

## File discovery

In the active configuration directory create roots.txt with one absolute directory per line. Blank lines, comments starting with # and relative paths are ignored. Restart to rebuild the catalog. The scanner queues subdirectories through depth six, beginning at depth zero, with a combined cap of 10,000 returned entries. Dot files, symlinks and common dependency, build and worktree directories are skipped. Hidden file attributes and reparse points are excluded on Windows. Choose only locations whose contents you want to expose in local search results. Application launchers found in these roots can start programs.

## Checks

Headless tests use synthetic desktop entries and temporary file trees. Command-construction checks assert a single literal URL argument and reject control characters, unsupported schemes and relative paths. The API returns once the OS utility starts, so a later failure in the associated application is not reported. Native activation, localized metadata, platform-specific default handlers, directory watchers and continuous indexing still need real-session checks.
