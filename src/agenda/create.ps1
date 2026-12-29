# Use only the default calendar in the existing classic Outlook session.
$ErrorActionPreference = 'Stop'
[Console]::InputEncoding = [Text.UTF8Encoding]::new($false)
$item = [Console]::In.ReadToEnd() | ConvertFrom-Json
$outlook = [Runtime.InteropServices.Marshal]::GetActiveObject('Outlook.Application')
$folder = $outlook.GetNamespace('MAPI').GetDefaultFolder(9)
$event = $folder.Items.Add('IPM.Appointment')
$event.MeetingStatus = 0
$event.Subject = [string]$item.title
$event.Location = [string]$item.location
$event.AllDayEvent = [bool]$item.all_day
$event.Start = [DateTimeOffset]::FromUnixTimeMilliseconds([long]$item.start_ms).LocalDateTime
$event.End = [DateTimeOffset]::FromUnixTimeMilliseconds([long]$item.end_ms).LocalDateTime
if ($event.Recipients.Count -ne 0 -or $event.MeetingStatus -ne 0) {
    throw 'Expected an appointment without attendees'
}
$event.Save()
[Console]::WriteLine('saved')
