$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName System.Windows.Forms
Add-Type -AssemblyName System.Drawing
$parent = [Diagnostics.Process]::GetProcessById([int]$env:SILEX_PARENT_PID)
$reader = [IO.StreamReader]::new([Console]::OpenStandardInput(), [Text.Encoding]::UTF8)
$read = $reader.ReadLineAsync()
$icon = New-Object System.Windows.Forms.NotifyIcon
$menu = New-Object System.Windows.Forms.ContextMenuStrip
function Send-SilexTrayCommand([string]$command) {
    [Console]::Out.WriteLine($command)
    [Console]::Out.Flush()
}
try {
    $menu.Items.Add('Open Silex').add_Click({ Send-SilexTrayCommand 'show' })
    $menu.Items.Add('Settings').add_Click({ Send-SilexTrayCommand 'settings' })
    $menu.Items.Add('Hide Tray Icon').add_Click({ Send-SilexTrayCommand 'hide' })
    [void]$menu.Items.Add((New-Object System.Windows.Forms.ToolStripSeparator))
    $menu.Items.Add('Quit Silex').add_Click({ Send-SilexTrayCommand 'quit' })
    $icon.ContextMenuStrip = $menu
    $icon.Icon = [Drawing.SystemIcons]::Application
    $icon.Text = 'Silex'
    $icon.add_MouseClick({
        if ($_.Button -eq [Windows.Forms.MouseButtons]::Left) { Send-SilexTrayCommand 'show' }
    })
    $icon.Visible = $true
    Send-SilexTrayCommand 'ready'
    $deadline = 0L
    $meeting = ''
    while (!$parent.HasExited) {
        if ($read.IsCompleted) {
            $line = $read.GetAwaiter().GetResult()
            if ($null -eq $line) { break }
            $fields = $line -split "`t", 2
            if ($fields.Count -eq 2) {
                $deadline = [long]$fields[0]
                $meeting = $fields[1]
            }
            $read = $reader.ReadLineAsync()
        }
        $left = $deadline - [DateTimeOffset]::UtcNow.ToUnixTimeSeconds()
        $tip = 'Silex'
        if ($left -gt 0) {
            $tip = '{0:00}:{1:00}' -f [Math]::Floor(($left % 3600) / 60), ($left % 60)
            if ($left -ge 3600) { $tip = [string][Math]::Floor($left / 3600) + ':' + $tip }
        }
        if ($meeting.Length -gt 0) { $tip += ' - ' + $meeting }
        if ($tip.Length -gt 63) {
            $count = 63
            if ([char]::IsHighSurrogate($tip[$count - 1])) { $count-- }
            $tip = $tip.Substring(0, $count)
        }
        if ($icon.Text -ne $tip) { $icon.Text = $tip }
        [Windows.Forms.Application]::DoEvents()
        Start-Sleep -Milliseconds 100
    }
} finally {
    $icon.Visible = $false
    $icon.Dispose()
    $menu.Dispose()
    $reader.Dispose()
    $parent.Dispose()
}
