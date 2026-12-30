# Headless card regression matrix

The Switchblade v0.1.3 help block for `--headless-card` lists 49 names.
[The matrix](../tools/fixture_matrix.py) checks this inventory against a
supplied copy of [cli_args.blood](https://github.com/anomalyco/switchblade/blob/v0.1.3/src/cli_args.blood).
It also runs independently with the built-in list. The command below uses
an existing Silex binary with capture support.

```sh
python3 -B tools/fixture_matrix.py --source "$REFERENCE_SOURCE/src/cli_args.blood" --list
python3 -B tools/fixture_matrix.py --binary "$SILEX_BINARY"
python3 -B tools/fixture_matrix.py --binary "$SILEX_BINARY" --card quicklink-apps --card quicklink-apps-hover
```

Each invocation is a demo in its own temporary directory. The runner
uses a minimal environment and a shared temporary driver cache. It sets
the software rasterizer and Rayon pools to two threads, runs one process
at a time and enforces a 180 second timeout. Each PNG is checked with the
same dimensions, checksums and scanline validation as the desktop smoke
test and is deleted immediately. The runner rejects profile creation.
No screenshot, profile path or executable output goes into the JSON report.

| Parent view or query | Card names |
|---|---|
| Root | ax, ax-windows, open-with |
| Root | uninstall, uninstall-running, uninstall-cask, uninstall-zap, uninstall-empty |
| Root | hotkey, hotkey-hyper, hotkey-error |
| Root | alias, alias-new, alias-hover, alias-error, alias-deleted |
| Emoji | combo, combo-new, combo-offer |
| Clipboard | save-snippet, ask-clip |
| Root | create-event, create-event-hover |
| Snippets | create-snippet, edit-snippet, snippets-empty |
| Quicklinks | new-quicklink, edit-quicklink, quicklink-apps, quicklink-apps-hover |
| Translate | languages, translate-empty, translate-edit, translate-long, translate-hover, translate-fallback |
| Speedtest | speedtest-idle, speedtest-start, speedtest-running, speedtest-partial, speedtest-ookla, speedtest-failed |
| GIF | gif-empty, gif-long, gif-converting, gif-failed |
| Root, `$BTC` | quote-mixed, quote-loading, quote-unavailable |

The Silex parser accepts a lowercase hyphenated card name up to 64 bytes.
That syntax also accepts undocumented names. The matrix compares each
documented card with its ordinary parent frame, then checks whether a
different card produced identical scanlines. Identical frames fail by
default. `--report-only` permits those matches for inventory work and
still fails on rendering errors. A distinct image alone cannot establish
visual accuracy, interaction behavior or native platform integration.

## Findings

The first complete Linux software-rendered run produced 43 distinct card
images and no renderer errors. Both Accessibility primers, Open In and
both calendar cards matched the empty Root scene. The Quicklinks app
picker's hover case matched its idle case. Existing parser acceptance
had hidden all six differences from simple command success checks.

The added accessibility and file picker captures display synthetic,
non-interactive panels. They never request permission, open a file or
enumerate installed handlers. The event cards use the Silex calendar
editor, including an optional `--headless-query` sentence. Demo saving is
disabled. This is a cross-platform preview. The upstream Linux calendar
handler can return a platform availability message. The Quicklinks
fixture highlights the fourth application and exposes its Enter hint.

The complete follow-up run checked the source vocabulary and rendered
all 49 card names plus ten baseline views on the same Linux software
backend. All 49 card images were distinct, all differed from their parent
views, and all processes exited successfully without creating a profile.
The PNGs were removed after validation. This run compares Silex against
its own baselines. See [live comparisons](visual.md) for separately
measured differences from the pinned upstream executable.

## Other capture options

On the pinned Linux binary the combination `--headless-render panel.png
--png-main main.png --sheet` returned success and wrote only `panel.png`.
The [Linux shell](https://github.com/anomalyco/switchblade/blob/v0.1.3/libs/gui2/linux/shell_linux_daemon.c)
recognizes these extra switches when bypassing the daemon and consumes
the argument after `--png-main`. Silex accepts both for compatibility.
Use `--headless-render` for the actual output. No extra image or contact
sheet is generated.

`--perf` enables frame CPU timing in desktop runs and aggregate preparation,
GPU readback and PNG timing in offscreen runs. Output goes to standard
error and excludes search terms and profile paths. `--lab-gif` turns on
the GIF lab for the current demo session. Opening GIF directly in a demo
also turns it on. The GIF command remains available in Silex by default.

## View aliases

Desktop startup accepts the aliases in the upstream
[view parser](https://github.com/anomalyco/switchblade/blob/v0.1.3/src/control/control.blood)
for `--mode`, `--headless-mode` and the `screenshot` command's trailing
`--mode`. Names are trimmed and case-insensitive. For example, `sysmon`
opens Monitor, `volume` opens Audio over Root and `etym` selects Etymology
in Dictionary. For demo captures, an unknown nonblank `--headless-mode`
falls back to Root as in the reference. Blank view names and unknown
`--mode` values fail. Remote control access checks remain separate. The card runner compares the decoded output for
`screenshot … --mode QL` with the Quicklinks baseline.

The Silex renderer
cannot hot-reload Switchblade's Metal include files via `--shader-dir`.
Daemon owners may enable saved clipboard inspection with `--allow-private`.
Screen captures remain restricted to synthetic scenes.

## Linux input limits

The pinned `libs/gui2/linux/shell_linux_internal.h` reserves 256 bytes
including the terminator for each query. See [capture timing](motion.md)
for Unicode handling and key order. As in `src/cli_args.blood`,
`--headless-confetti` caps the frozen time at 60,000 milliseconds. An
invalid number selects time zero and an invalid `--confetti-seed` uses
the demo seed. A missing argument is still a usage error.

## Developer shader preview

Launch `silex --demo --shader-dir examples/shaders` with a trusted local
directory. The WGSL pipeline concatenates the type declarations in
`ui_types.wgsl`, the panel function in `shaders.wgsl` and a fullscreen
entry point. The function receives normalized coordinates and returns
premultiplied RGBA. The included example draws a narrow top stripe.
This pass overlays the launcher. It does not replace the built-in egui
text or material shaders.

The desktop checks the file pair every 100 ms. A background worker builds
the replacement. A failed load keeps the last successful pipeline.
`ctl --socket PATH reload-shaders` requests a fresh compilation even when
the files have unchanged timestamps. The socket cannot select another
directory. Status reports the number of successful compilations in
`shader_reload_gen`. Each regular UTF-8 file must be nonempty and at most
512 KiB. Use `--demo --shader-dir examples/shaders screenshot OUTPUT.png`
to compile once for a capture. Invalid sources fail the capture.
