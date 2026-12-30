# Welcome tour

A normal interactive launch opens Welcome when both
`config/overrides.tsv` and `share/usage.tsv` are missing or empty. Any
explicit CLI argument bypasses automatic onboarding, as do demo and
test launches. Completing, skipping or pressing Escape in a live tour
records the upstream `W` completion marker in the overrides file.
On a fresh bare launch the application catalog and file index wait until the
first transition out of Welcome. An interrupted tour can start again on
the next fresh launch if the profile is still empty. Existing tray choices
win over startup defaults. A new Mac profile enables the menu bar icon
and Windows enables the tray unless the user has chosen otherwise.

Run `silex --onboarding` or choose Welcome Tour. Use Enter, Tab,
the step dots, or Continue to advance. Shift+Tab and Back move to the
previous page. Left and Right also work outside the editable example.
Command+[ and Command+] navigate in either direction. Skip and Escape
return to the launcher. Completing the last page displays “All set”.
The live tour stays at the normal window level and supports dragging its
background. Leaving it restores the floating launcher and discards the
example editor state. The demo keeps changes in memory.

The first page explains how to bind `silex --show` on Linux. On macOS
and Windows it offers two summon shortcuts. A change is saved for the next
launch and does not reassign another application's shortcuts.

The second page evaluates a short query with the local answer, developer
and emoji engines. Examples cover calendar intervals, percentages,
multi-word emoji search and hexadecimal conversion. Evaluating a query never runs a matching command.
The latency label measures the last lookup. Redrawing the same query
reuses its answer and latency. Pasting or typing replaces a selected
example. Backspace clears it and either arrow collapses the selection
to the end. A chip stays highlighted while its text matches, even after
an arrow releases it for editing. The field keeps up to 64 UTF-8 bytes
without splitting a character. Command+Backspace clears an edited query.
The answer shows up to six emoji in separate slots. Additional facts
are included only when the whole next segment fits the column.

The macOS-only third page offers a link to Accessibility settings in a
live session. It never grants access automatically. The last page edits
the accent, size and default panel with the same validated settings as
Preferences. Windows and macOS also offer the icon finish. The size
change updates the live window. Other effects depend on the selected
view, compositor and platform integration. On macOS the last page can
open the import preview. The user must still choose a local export and
review it before importing. Demo mode disables this link.

## Behavior checked against v0.1.3

The keyboard tests pass actual egui frames through the editor. They
cover Tab, Shift+Tab, Enter, arrow keys, sample replacement, paste,
backspace, cached answers, page bounds and cleanup. A focused Skip
button once handled the same Enter as navigation. Consuming the key
before painting the buttons prevents this double action.

The original macOS tour polls Accessibility trust and acknowledges a
grant. Silex opens the relevant settings pane on request and does not
monitor permission changes. Silex keeps the current shortcut until
restart and does not change Spotlight ownership or trigger haptic
feedback in the tour. Its confirmation omits the shortcut to avoid
advertising a pending choice as active. Native permission prompts,
window stacking and shortcut conflicts need platform testing.

## Reproduce the views

Use `--onboarding-step N`, `--mode welcome-N` or
`--headless-mode onboarding-N` with a number from 1 through 4.
Linux and Windows use three pages and clamp page 4 to Personalize.
Only macOS displays the fourth page separately.

```sh
silex --demo --headless-render welcome.png --headless-mode welcome-1
silex --demo --headless-render answers.png --onboarding-step 2
silex --demo --headless-render preferences.png --onboarding-step 4
```

The original Linux Silex tour had four fixed text lessons. Its first
screenshot differed from the v0.1.3 release in 22.49% of pixels at
tolerance 8. The new tour uses a Silex flint mark and Rust-specific
introduction, so brand artwork, launcher commands and font rendering
still differ. The tour does not request Accessibility access on launch.
