# Uninstall review

On macOS, choose **Uninstall…** from an application's action menu or search
for **uninstall** followed by its name. Both routes open a review. The first
screen lists the app, estimated sizes and matching support files. Only the app
starts selected. You can uncheck the app to remove selected support files
alone. Choose **Review selection**, read the final list and click **Confirm
uninstall**. Cancel or Escape discards a pending scan or review. A confirmed
operation runs to completion and reports partial results.

## Scope

- The review accepts application bundles in the system or user Applications
  folder, including up to two nested folders. It excludes nested app bundles,
  links, Silex, Apple bundle IDs, system roots and ambiguous targets.
- The scan reads the bundle identifier and asks AppKit about running and
  registered copies. A second registered copy suppresses shared data and
  disables Homebrew zap. A running copy must match the app path. Save work
  before confirming. The worker requests a normal quit and stops on a
  cancellation, timeout or identity change.
- Library candidates use exact bundle IDs and directory-specific suffixes.
  The scan also checks host preference UUIDs and verifies the executable
  path and label of user launch agent plists. The scan excludes group
  containers. Moving a plist does not unload an already running agent.
- Size estimates skip links and stop at a depth, entry or time budget.
  Incomplete estimates display as unknown. A review has at most 128 items.
- The worker compares paths, file identities, bundle metadata, running
  processes and installer receipts before acting. The plan is consumed once.
  Filesystem checks cannot eliminate races with independent concurrent writes.

## Trash and Homebrew

For ordinary applications, the worker asks Foundation to move selected items
to Trash. It stops at the first error. A successful app removal triggers a
catalog refresh. No elevated helper runs.

For casks, the scan looks for staged links in the standard Intel and Apple
silicon Homebrew prefixes. Matching requires an official cask receipt,
consistent version and application directory, and a single matching app
artifact. Ambiguous matching installations block removal. A failed Homebrew
command stops the operation without falling back to Trash.

Homebrew handles its own uninstall steps. Those steps can permanently delete
files. **Use Homebrew --zap** appears only when the receipt declares zap
support and no second registered copy shares the ID. Enabling it selects
only the cask. Homebrew may remove additional unlisted data permanently.

## Verification

Tests use disposable files and synthetic receipt data. They check protected
paths, ID rules, replacements, redirects, bounded size estimates, an empty
selection, cask scope, command arguments, demo isolation and cancellation.
No test invokes Trash, quits an app, starts Homebrew or changes a device.
Interactive macOS verification still requires a disposable application
and a separate test account.
