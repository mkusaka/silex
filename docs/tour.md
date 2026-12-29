# Welcome tour

A normal interactive launch opens Welcome when both
`config/overrides.tsv` and `share/usage.tsv` are missing or empty. Any
explicit CLI argument bypasses automatic onboarding, as do demo and
test launches. Completing, skipping or pressing Escape in a live tour
records the upstream `W` completion marker in the overrides file.
An interrupted tour can start again on the next fresh launch.

Run `silex --onboarding` or choose Welcome Tour. Use Enter, Tab,
the step dots, or Continue to advance. Shift+Tab and Back move to the
previous page. Left and Right also work outside the editable example.
Skip and Escape return to the launcher. The demo keeps changes in memory.

The first page explains how to bind `silex --show` on Linux. On macOS
and Windows it offers two summon shortcuts. A change is saved for the next
launch and does not reassign another application's shortcuts.

The second page evaluates a short query with the local answer, developer
and emoji engines. Examples cover calendar intervals, percentages,
multi-word emoji search and hexadecimal conversion. Typing replaces a
selected example. Evaluating a query never runs a matching command.
The latency label measures just the answer lookup for the current frame.

The macOS-only third page offers a link to Accessibility settings in a
live session. It never grants access automatically. The last page edits
the accent, size and default panel with the same validated settings as
Preferences. Windows and macOS also offer the icon finish. The size
change updates the live window. Other effects depend on the selected
view, compositor and platform integration.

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
