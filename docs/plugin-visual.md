# Plugin list comparison

Switchblade v0.1.3 opens a synthetic news list in demo mode. Comparing the
previous disabled message with that frame produced 43.81% changed pixels at
a per-channel tolerance of 8. The largest missing region was the detail card.

Silex now renders both fixture stories, a filter, comment counts, a selected
row and the corresponding detail. Type `testing` or `wasm` to match a keyword.
Use the arrow keys to select a story and Ctrl+K to inspect its actions.
Enter previews the selected action locally. Demo mode starts no guest and
does not copy a link or open a browser. Installed commands keep their own
permission and request review controls.

Compare both executables in isolated profiles with
`python3 tools/live_visual.py --reference "$REFERENCE" --binary "$SILEX" --scene plugin --tolerance 8 --report-only`.
The comparison includes text rasterization and window borders.
