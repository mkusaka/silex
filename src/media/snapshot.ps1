function Get-SilexThumbnail($reference) {
    if (!$reference) { return }
    try {
        $streamType = [Windows.Storage.Streams.IRandomAccessStreamWithContentType,Windows.Storage.Streams,ContentType=WindowsRuntime]
        $source = Wait-SilexResult ($reference.OpenReadAsync()) $streamType
        if ($source.Size -gt 4194304 -or $source.Size -lt 8) { return }
        $reader = [Windows.Storage.Streams.DataReader,Windows.Storage.Streams,ContentType=WindowsRuntime]::new($source.GetInputStreamAt(0))
        $count = Wait-SilexResult ($reader.LoadAsync([uint32]$source.Size)) ([uint32])
        if ($count -ne $source.Size) { return }
        $data = [byte[]]::new($count)
        $reader.ReadBytes($data)
        if (!(($data[0] -eq 137 -and $data[1] -eq 80) -or
              ($data[0] -eq 255 -and $data[1] -eq 216))) { return }
        Add-Type -AssemblyName PresentationCore
        $inputStream = [IO.MemoryStream]::new($data, $false)
        $frame = [Windows.Media.Imaging.BitmapFrame]::Create($inputStream, 'DelayCreation', 'None')
        if ($frame.PixelWidth -gt 4096 -or $frame.PixelHeight -gt 4096) { return }
        $inputStream.Position = 0
        $image = [Windows.Media.Imaging.BitmapImage]::new()
        $image.BeginInit()
        $image.CacheOption = 'OnLoad'
        $image.StreamSource = $inputStream
        if ($frame.PixelWidth -ge $frame.PixelHeight) { $image.DecodePixelWidth = 64 }
        else { $image.DecodePixelHeight = 64 }
        $image.EndInit()
        $encoder = [Windows.Media.Imaging.PngBitmapEncoder]::new()
        $encoder.Frames.Add([Windows.Media.Imaging.BitmapFrame]::Create($image))
        $outputStream = [IO.MemoryStream]::new()
        $encoder.Save($outputStream)
        if ($outputStream.Length -le 32768) { return [Convert]::ToBase64String($outputStream.ToArray()) }
    } catch { return }
}
if (!$session) { throw 'No media session' }
$properties = [Windows.Media.Control.GlobalSystemMediaTransportControlsSessionMediaProperties,Windows.Media.Control,ContentType=WindowsRuntime]
$track = Wait-SilexResult ($session.TryGetMediaPropertiesAsync()) $properties
$timeline = $session.GetTimelineProperties()
@{
    state = [string]$session.GetPlaybackInfo().PlaybackStatus
    app = $session.SourceAppUserModelId
    bundle = $session.SourceAppUserModelId
    artwork = Get-SilexThumbnail $track.Thumbnail
    title = $track.Title
    artist = $track.Artist
    album = $track.AlbumTitle
    position = [long]($timeline.Position.TotalMilliseconds - $timeline.StartTime.TotalMilliseconds)
    duration = [long]($timeline.EndTime.TotalMilliseconds - $timeline.StartTime.TotalMilliseconds)
} | ConvertTo-Json -Compress
