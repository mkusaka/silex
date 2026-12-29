# Calendar and contacts

Both panels use explicit, read-only local exports. Place a UTF-8 calendar at `config/calendar.ics` and a vCard collection at `config/contacts.vcf` under the profile. Use the CLI's `--file` option to read a different regular file without copying it. Files are limited to 8 MiB and 100,000 unfolded lines. The demo data is synthetic and ignores profile files.

```sh
silex schedule upcoming
silex schedule today meetings
silex schedule tomorrow design --file sample.ics
silex schedule 2027-01-01
silex contacts example --file sample.vcf
```

## Schedule

The default view includes current and future events. An explicit day includes past events on that day and events overlapping it. End times are exclusive. All-day records without an end span one day. UTC timestamps are converted to local time and floating timestamps are taken as local wall time. The reader skips cancelled records, invalid intervals, recurrence rules, durations and unsupported named time zones, reporting the skipped count. It ignores nested alarms. No background reminders or provider synchronization are started.

Search matches all terms across the title, location and recognized provider. The reader recognizes HTTPS meeting links for Google Meet, Teams, Zoom and FaceTime. Opening a link requires activating the Join button in a live profile. Demo buttons never launch a browser. URLs and locations can contain private meeting details. Avoid sharing command output.

## Contacts

Search includes formatted and structured names, nicknames, organization, title, email and telephone. Phone searches also match normalized digits. The reader unfolds continuation lines, handles grouped vCard fields and standard text escapes, and skips images and encoded fields. It does not connect to a native address book. Select Refresh after changing an export.

The tests use synthetic records to cover midnight boundaries, all-day and ongoing events, date filters, rejected provider lookalikes, line folding, nested alarms and formatted phone numbers.
