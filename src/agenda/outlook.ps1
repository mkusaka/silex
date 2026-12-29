# Read the default calendar from a running instance of classic Outlook.
$ErrorActionPreference = 'Stop'
[Console]::OutputEncoding = [Text.UTF8Encoding]::new($false)
$outlook = [Runtime.InteropServices.Marshal]::GetActiveObject('Outlook.Application')
$items = $outlook.GetNamespace('MAPI').GetDefaultFolder(9).Items
$items.Sort('[Start]')
$items.IncludeRecurrences = $true
$day = [DateTime]::Today
$from = $day.ToString('g')
$until = $day.AddDays(90).ToString('g')
$events = $items.Restrict("[End] > '$from' AND [Start] < '$until'")
$rows = @(
    $count = 0
    foreach ($event in $events) {
        $count += 1
        if ($count -gt 4096) { throw 'Too many events' }
        if ($event.MeetingStatus -in 5,7) { continue }
        $format = if ($event.AllDayEvent) { 'yyyyMMdd' } else { 'yyyyMMddTHHmmss' }
        $urls = [regex]::Matches([string]$event.Body, 'https://[^\s<>"]+', 'IgnoreCase')
        @{
            SUMMARY = $event.Subject
            DTSTART = $event.Start.ToString($format, [Globalization.CultureInfo]::InvariantCulture)
            DTEND = $event.End.ToString($format, [Globalization.CultureInfo]::InvariantCulture)
            CATEGORIES = $event.Categories
            LOCATION = $event.Location
            DESCRIPTION = ($urls.Value -join ' ')
        }
    }
)
ConvertTo-Json -InputObject $rows -Depth 4 -Compress
