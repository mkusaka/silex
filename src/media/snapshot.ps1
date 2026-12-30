if (!$session) { throw 'No media session' }
$properties = [Windows.Media.Control.GlobalSystemMediaTransportControlsSessionMediaProperties,Windows.Media.Control,ContentType=WindowsRuntime]
$track = Wait-SilexResult ($session.TryGetMediaPropertiesAsync()) $properties
$timeline = $session.GetTimelineProperties()
@{
    state = [string]$session.GetPlaybackInfo().PlaybackStatus
    app = $session.SourceAppUserModelId
    bundle = $session.SourceAppUserModelId
    title = $track.Title
    artist = $track.Artist
    album = $track.AlbumTitle
    position = [long]($timeline.Position.TotalMilliseconds - $timeline.StartTime.TotalMilliseconds)
    duration = [long]($timeline.EndTime.TotalMilliseconds - $timeline.StartTime.TotalMilliseconds)
} | ConvertTo-Json -Compress
