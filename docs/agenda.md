# Calendar and contacts

Schedule and Contacts default to local exports. The desktop can also read a one-time snapshot on request. Silex saves new events separately by default. Place a UTF-8 calendar at `config/calendar.ics` and a vCard collection at `config/contacts.vcf` under the profile. Use the CLI's `--file` option to read a different regular file without copying it. Files are limited to 8 MiB and 100,000 unfolded lines. The demo data is synthetic and ignores profile files.

```sh
silex schedule upcoming
silex schedule today meetings
silex schedule tomorrow design --file sample.ics
silex schedule 2027-01-01
silex contacts example --file sample.vcf
```

## Browse contacts

Use Up and Down to select a card. A new search selects the first match.
The list shows the job title and organization, falling back to an email or
phone when that line duplicates the display name. The detail pane preserves
multiple values and their labels. A birthday without a year stays yearless.
Only visible rows are painted.

Outside demo mode, **Copy** lists individual values. Command-C (Ctrl-C
on Windows and Linux) copies the first email or, if absent, the first
phone. When both are present, add Shift for the phone. Selected search
text takes precedence. **Actions** offers
Compose Email (Command-E on macOS, Ctrl-E elsewhere) for the first email
address. On macOS it also offers Messages (Command-M) and FaceTime calls,
preferring the first phone number. These commands pass the selected
recipient to the system handler. No account or external program is needed
for the link construction tests. Command-R or Ctrl-R refreshes the view of
the current source. Use the snapshot controls to read native changes.

The desktop demo follows the six synthetic records in Switchblade v0.1.3
and preserves their original order. Two dates follow the demo clock. The
CLI keeps its two fixed demo records. Real snapshots are sorted by name.
For a native Contacts snapshot, **Open**, Enter or Command-O (Ctrl-O
on Windows) requests the selected card. Duplicate matches are rejected.
macOS reads Contacts again and requires a unique match on the display name,
company, job, email addresses and phones before selecting it. No record ID
leaves the script. On Windows the snapshot holds a file name in memory,
outside the result data. The handler checks the local Contacts folder again
and opens the corresponding regular .contact or .vcf file. The file may
have changed since the read. Demo, export and profile cards cannot request
this action. The synthetic checks do not verify native permissions or file
associations.

## Read a snapshot in the desktop

Open Contacts, Schedule or Join Next Meeting. Use **Choose export…**, enter
an absolute path to a local UTF-8 .vcf or .ics file, then click **Read file**.
The file is read once, without copying it into the profile. Choose **Use
profile** to discard the snapshot. A snapshot replaces the current view
while active. It does not merge profile appointments or modify the source.

The following buttons also request a single read. They appear only in live
desktop sessions on supported systems. Opening a view, typing, changing
filters and pressing Refresh never initiate a native account read. Refresh
recalculates the current results. Use the read button again for a new
snapshot. An unsuccessful read leaves the previous selection visible.

| Platform | Button | Source |
| --- | --- | --- |
| macOS | Read Contacts app | Contacts via JavaScript for Automation |
| macOS | Read Calendar app | Calendar via JavaScript for Automation |
| Windows | Read Windows Contacts | Local Contacts folder, regular .vcf and .contact XML cards |
| Windows | Read open Outlook | Default calendar of an already running classic Outlook session |
| Linux | Choose export… | Local .ics or .vcf file |

The macOS Contacts snapshot keeps localized display names where usable.
It drops placeholder names and whole generated identifiers, recovers email
addresses stored in name fields and ignores duplicate addresses regardless
of case. Human-readable plus aliases remain distinct. Matched field labels
appear in the **Copy** menu. Copying an item uses its value alone.
Record IDs stay inside the script. Labels with control characters or more
than 128 UTF-8 bytes are discarded. This cleanup applies to the macOS app
reader and leaves local vCards untouched.

The macOS Calendar reader excludes canceled events and invalid intervals.
It retains the first event per combination of start, end, all-day flag
and case-insensitive title across calendars. Two independent events with
identical values for those fields will also collapse to one. The snapshot
only retains recognized meeting links from notes.

Exercise both scripts with `node src/agenda/mock_import.cjs`. The Node
fixtures simulate app responses and verify field filtering, calendar
boundaries, label alignment and duplicate handling. They cannot verify
Apple Events permissions or live account behavior.

macOS may open the app and ask for Automation permission. The Apple adapter
uses the app's scripting interface. Its recurring event coverage may differ
from EventKit. Windows uses Windows PowerShell and classic Outlook COM
automation. New Outlook is unsupported. Outlook sorts appointments, enables
recurring instances and restricts the result to the requested interval.
Calendar requests cover 90 local days beginning at midnight today. Remote
account synchronization, if enabled in the external app, remains under its
control.

The worker limits provider output to 8 MiB and waits up to 60 seconds.
Snapshots accept at most 4,096 records. The app does not save a native
snapshot, copy it to the clipboard, or write back to an account. Filters
operate on in-memory records. Changing views clears the selection.
The desktop can retain a native Contacts snapshot for Root search as
described below. A requested read can finish after leaving a view. Windows XML reads
reject DTDs, disable external resolution and skip file reparse points.
Demo sessions disable personal source reads.

## Schedule

The default view includes current and future events. An explicit day includes past events on that day and events overlapping it. End times are exclusive. All-day records without an end span one day. UTC timestamps are converted to local time and floating timestamps are taken as local wall time. The reader skips cancelled records, invalid intervals, recurrence rules, durations and unsupported named time zones, reporting the skipped count. It ignores nested alarms. No background reminders or provider synchronization are started.

The desktop groups results by local date. Use the Upcoming menu for day and video filters. Categories are read from CATEGORIES and shown beside the time. The CLI demo uses a fixed 7:50 PM clock and six synthetic events, including a birthday. The desktop demo starts at the local time when the view opens. Its first two meetings start 15 and 90 minutes later, even across midnight. Relative labels round up to the next minute, show remaining time on ongoing events and disappear beyond four hours.

Search matches all terms across the title, location, category and recognized provider. The reader recognizes HTTPS meeting links for Google Meet, Teams, Zoom and FaceTime. Only an explicit Join or Return action can open a link in a live profile. Demo buttons never launch a browser. URLs and locations can contain private meeting details. Avoid sharing command output.

## Contacts

### Root search and privacy

After an explicit **Read Contacts app** or **Read Windows Contacts**, the
desktop keeps that snapshot in memory for Root search. A typed query of
at least two UTF-8 bytes after trimming can display up to three contacts.
Names and subtitles can expose private information on screen, including
an email address or phone number when no organization or title is available.
Profile files and manually chosen exports do not populate Root. Searching
Root never asks the operating system for contacts.

Select a match to inspect its card in Contacts. Opening the system app
requires another action. Each row refers to one snapshot generation and
position. Replacing a snapshot invalidates its previous rows. Choose
**Use profile** in Contacts to clear the snapshot. Starting a new read,
switching to an export, returning to the profile view or ending the
desktop session also clears the Root index. A failed read can leave the
old card visible in Contacts while removing its Root matches.

Exact display, given and family names rank ahead of prefixes and
substrings. The desktop uses separate sanitized name components from
macOS, Windows XML or a native vCard's structured name. It preserves the
formatted display name and keeps the components out of the card JSON.
Synthetic tests cover localized name order, omitted identifiers, stale
selection and matches beyond the first thousand records.

### Contacts panel

Search includes formatted and structured names, nicknames, organization, title, email and telephone. Phone searches also match normalized digits. The reader unfolds continuation lines, handles grouped vCard fields and standard text escapes, and skips images and encoded fields. Postal addresses and birthdays appear in the contact's Copy menu when available. Select one item to copy only that value. For profile exports, select Refresh after changing the file.

The tests use synthetic records to cover midnight boundaries, all-day and ongoing events, date filters, rejected provider lookalikes, line folding, nested alarms and formatted phone numbers. Additional fixtures exercise structured provider responses, explicit file selection, type mismatches, embedded newlines, demo refusal and post-read filtering after the source file has been removed. The provider commands themselves require testing with dedicated native test accounts.

## Join Next Meeting

Silex displays ongoing meetings first, prioritizing the latest start and
the earliest end on ties. If none is running, the first upcoming start
time wins. Different rooms active now or starting at the same upcoming
time stay visible so you can choose. Multiple invitations to the same
room collapse into one choice. Expired, all-day and zero-duration items
are excluded. Check the title and provider before clicking **Join**.
Refresh to recalculate after a calendar or clock change.

## Schedule controls

**Actions → Share next on Root · 30m** places a single imminent event from
the displayed rows on the [Next Meeting widget](widgets.md#next-meeting).
Its title becomes visible on Root. This separate, in-memory card can
outlive the source view. Choose **Remove event from Root** in Actions to
clear the card before it expires.

Use the arrow keys to select a visible event. Return opens the selected
meeting link when available. For other live events, Return opens Calendar
on macOS or the registered Outlook Calendar handler on Windows. Command-O
(Ctrl-O on Windows) opens the same app without sending event fields. Windows
uses the outlookcal: handler and does not require an Outlook COM session.
Other platforms display appointment details instead. Demo actions never
launch a calendar app or browser. Command-R
recalculates the current rows without requesting another account read.
Command-K opens Actions. Type there to search commands without changing
the schedule filter. Escape clears the command search, then closes
Actions. The menu offers Join and Copy Meeting Link for a video meeting.
Command-Shift-C copies that link. Copy Event Details includes the title
and local time range or an All Day label. Copy Running Late Message is
available only for timed events and includes the start time without
the title, location or invitation link. The demo confirms these actions
without writing to the clipboard or opening a browser.

Day and video filters remain available below event actions. Command-N
starts a draft even when no event matches. Outside macOS, use Ctrl
instead of Command.

The desktop demo schedule supplies five synthetic appointments. Creating a demo
event inserts a sorted session-only row. The current demo Schedule and
Create Event views share this list. Leaving them discards it. Canceling
a draft restores the filter and row that were selected before the draft.
An empty demo draft also supports Backspace to return to Schedule.

## Create Event

Review the interpreted appointment and its optional location, then select
**Create event**. No event is created by typing. Examples include

- `Design review tomorrow 10am for 45m`
- `Team lunch next Friday 12:30 to 1:30pm`
- `Offsite 2027-06-01 all day`

A time without a date rolls forward to tomorrow if it has already
passed. The default duration is one hour. One-time appointments use the
local clock, reject ambiguous or nonexistent local times on save, and
store timed boundaries in UTC. Recurrence needs the system calendar.

The default **Create event** button saves one randomly named file under
`config/events`. Files are plain UTF-8 iCalendar records with escaped
text, folded lines, and exclusive end times. Creation requires a local
filesystem supporting hard links. An existing event or calendar export
is never replaced. Default Schedule and Join Next Meeting reads merge
these files with the original export, up to 4,096 local events and 8 MiB
total. A CLI query with an explicit `--file` reads that export alone.
**Open in calendar app** hands one created file to the OS association.
Finish importing in the calendar app if required. No remote invitation
is sent. Demo mode never writes a calendar file or opens an application.

Tests cover conflict selection, duration and time-range parsing,
invalid dates and intervals, Unicode folding, preserving existing
exports, and synthetic meeting and creation panels. Live system calendar
imports and meeting launches require interactive checks.

### Direct calendar save

From Create Event on macOS or Windows, choose **Review calendar save…**
instead of creating a profile file. On macOS enter the exact name of
one writable calendar. A missing, duplicate or read-only calendar stops
the save. Calendar may open and ask for Automation access. On Windows,
open classic Outlook first. Silex uses its default calendar.

Check the destination, title, location and local time, then click
**Confirm calendar save**. Typing, pressing Enter, reviewing and
canceling never start a native save. Changes to the details or effective
time invalidate a pending review. This creates one appointment without
attendees or invitations. The selected account may synchronize it.
The helper receives data through standard input and writes no profile
copy. Read the system calendar again to update the Schedule snapshot.

A confirmed request may complete after the view closes. If confirmation
times out, check the calendar before trying again. There is no automatic
retry. Linux and the CLI retain the local file workflow. Demo sessions
never start the appointment helper.

The native command tests inspect synthetic data and command construction.
Run `node tools/mock_calendar.cjs` to exercise the Calendar script with
in-memory stand-ins. Dedicated macOS and Windows sessions are still
required to verify actual calendar permissions and provider behavior.
