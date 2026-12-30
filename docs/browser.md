# Browser tabs, windows and menus

Choose **Browser Tabs**, **Switch Window**, **Save Current Page as Quicklink** or
**Search Menu Items**. Press **Load** for a live snapshot. Nothing is read while
typing in the launcher. Demo mode uses synthetic rows and disables desktop
actions and writes. **Refresh** discards the existing snapshot before starting
a new read.

Use the arrow keys to move through matches. Enter or double-click switches
to the selected tab or window. Ctrl+K opens Actions. Up and Down wrap
through the available actions without changing the selected result.
Enter chooses an action. Escape returns to the same result. With an
empty tab filter, Ctrl+C copies the selected URL. Ctrl+S opens the
Quicklink review form for that address. Use Command instead of Ctrl
on macOS. The window panel also supports minimizing.
Closing a tab or window and invoking a menu item require separate
confirmation. The adapter re-enumerates items before acting. If the item
changed, reload and select it again. Titles, addresses and tab indices are
not permanent identifiers. Identical items can be ambiguous, and another
application can change state during a request.

Filtering requires all words to match. A title hit contributes 40, a host
hit 12, and a URL hit 4, in that priority order per word. App hits add 6,
matching all words in the title adds 30, and an active tab gets 10.
Equal scores keep enumeration order. Empty filters preserve original order.

## Desktop adapters

| System | Windows | Tabs and active page | Menus |
| --- | --- | --- | --- |
| macOS | System Events | Apple events to running Safari or Chromium-family applications | Menu leaves through System Events |
| Windows | UI Automation windows | Browser tab controls and recognized address fields | Invokable entries exposed by UI Automation |
| Linux | X11 via wmctrl, plus xdotool to minimize | Unavailable | Unavailable |

macOS can request Automation and Accessibility permissions. System Events
selects a visible target using window order when available. Missing
permissions and hidden or custom controls can yield partial or empty
lists. Windows only provides URLs for selected tabs with recognized
address fields showing a full HTTP or HTTPS URL. The tab close action
depends separately on an enabled, invokable Close button. A tab can
support switching even if its URL and Close button are unavailable.
The adapter checks the button again before closing. Browser localization,
multiple profiles, hidden tabs and custom menu rendering may limit results.
The switcher does not install a global app-switching interception hook.
Native requests time out after 12 seconds and cap output at 1 MiB and 512
items. No browser extension, history file, debugging port or network
connection is used.

## Saving a page

Use **Actions** and **Save Quicklink** on a tab row to review that specific address. The
separate active-page command reads the current page instead. Review the
address including its query parameters and fragment before saving. The
editor suggests a short keyword from the hostname or a recognized project
URL, with a numeric suffix for collisions. The title omits common browser
suffixes. URLs containing embedded credentials and non-HTTP schemes are
rejected. Saving persists the complete URL as plain text in the profile.

MCP clients can explicitly request the active tab or save it directly.
The active-tab response contains found, browser, title and url. A save
request accepts optional keyword and name strings. The save tool writes
immediately without displaying the review form. Only connect trusted
clients. Tab data can include private or sensitive content.

## Verification

Synthetic tests cover ranking, keyword collisions, malformed addresses,
X11 parsing, unavailable URLs, demo isolation, confirmation and switching
from demo to an idle live panel. Native permission prompts, foreground
application selection, window handling and menu invocation require
interactive platform testing.


## Selection and keyboard controls

The list keeps the selected title, domain or application, and relevant badges
together. Menu results show the command and its breadcrumb. Demo snapshots
use six browser tabs, five windows and ten Sketchpad commands. The terminal
title omits the reference directory. The macOS and Windows adapters request minimized states and menu shortcut
labels where available. On macOS, menu marks identify checked items.
Missing metadata produces no badge. Disabled menu items cannot be
invoked. Shortcuts are display labels and are never replayed as keystrokes.

Press Ctrl K (Cmd K on macOS) for actions. Ctrl R reloads a loaded list,
Ctrl W opens the close confirmation on tabs and windows, and Ctrl M
minimizes a selected window. Ctrl C copies a tab address with an empty
filter. When editing a nonempty filter, use the Copy URL button to leave
normal text selection behavior intact. Escape first leaves the action
menu, pending confirmation, edit form or filter, then returns to search.
Demo actions never start desktop automation.

## Offline checks

Run `node tools/mock_browser.cjs` to exercise the embedded macOS adapter
with synthetic application, menu, window and tab objects. It checks
disabled commands and rejects stale addresses or attributes before dispatch.
It never opens an application or inspects a desktop. Native system
permissions and UI Automation still require checks on their target hosts.

The Linux software-rendered sample used the pinned v0.1.3 binary, isolated
demo homes, 1500 × 920 frames and a per-channel tolerance of eight.
The first layout pass produced the following changes. The menu sample
preceded the native shortcut and check-mark adapter update.

| View | Earlier changed pixels | First pass | Earlier RGB MAE | First pass RGB MAE |
| --- | ---: | ---: | ---: | ---: |
| Tabs | 324,627 | 102,800 | 16.7691 | 6.5306 |
| Windows | 253,653 | 47,672 | 11.1212 | 2.7460 |
| Menus | 287,748 | 69,785 | 12.2537 | 3.4692 |
| Processes | 207,347 | 77,896 | 9.8075 | 4.6847 |

These samples still differ, especially in glyph rendering, the synthetic
process command labels and the omitted working directory in the terminal
title. Reproduce the comparison with the current build using
`python3 tools/live_visual.py --reference "$SILEX_REFERENCE" --binary target/debug/silex --scene tabs --scene windows --scene menus --scene processes --tolerance 8 --report-only`.
