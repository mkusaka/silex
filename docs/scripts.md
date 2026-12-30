# Local scripts

Use Open Scripts Folder to open the profile's `config/scripts` directory.
Place a trusted executable there, then choose Reload Scripts to scan again.
Discovery is local, nonrecursive and bounded to 8,192 directory entries.
Symlinks and files larger than 256 KiB are excluded. A shebang or supported
interpreter suffix is required. Header metadata is read from the first 64
lines. Both Switchblade and Raycast prefixes are understood.

```sh
# @switchblade.title Print a greeting
# @switchblade.alias greet
# @switchblade.argument1 {"placeholder":"Name"}
printf 'Hello, %s\n' "$1"
```

Save this example as `greeting.sh`. Select the command, review its file name,
enter an argument and click Run script. The program receives a single literal
argument without shell interpolation by Silex. Reload if the file changed.
Running a script is equivalent to executing local code with your own
permissions. The content check helps detect accidental edits but cannot
protect against a malicious writer racing process startup. Use a private
directory. No PATH-wide discovery, implicit clipboard input or script
activation from automation is enabled.

The launcher displays up to 64 KiB of stdout, honors silent mode and stops
waiting for the child after 30 seconds. Child processes spawned by a script
can outlive the direct child. A script may have effects even after timeout.

The desktop **Reload Scripts** action scans scripts, plugins and
extensions on a worker. It updates only those result groups and
retains profile changes made during the scan. Discovery reads script
metadata without running scripts. Reindex Apps & Files uses a separate
scan and leaves installed script entries alone.
