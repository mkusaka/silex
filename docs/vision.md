# Screen OCR and Search Screenshots

Open **Screen OCR**, enter an absolute PNG or JPEG path and press **Read image**. Tesseract must be on PATH. Select an installed language ID such as `eng`, `jpn` or `eng+jpn`. The app reads text from the local process and only copies it when **Copy text** is pressed. No image or OCR text is sent to a service.

**Select screen region** launches an interactive picker. Opening the OCR
view never starts a capture. Linux chooses the first installed option for
the current session. The following order follows the v0.1.3 selector list.

| Session | Interactive tools in preference order |
| --- | --- |
| KDE Wayland | Spectacle, Flameshot, slurp with grim, GNOME Screenshot |
| GNOME, Unity, Pantheon or Budgie Wayland | GNOME Screenshot, Flameshot, Spectacle, slurp with grim |
| Other Wayland | slurp with grim, Spectacle, GNOME Screenshot, Flameshot |
| X11 | maim, scrot, Flameshot, Spectacle, GNOME Screenshot, Xfce Screenshooter, ImageMagick import |

On X11, dragging in ImageMagick import selects a region and clicking selects
a window. If a helper is missing, the launcher skips it. A failed or
cancelled selection ends the request because some pickers report both
outcomes identically. If a tool does not work on the current compositor,
select a saved image instead. No fallback takes a full-screen image.

macOS uses screencapture and may request Screen Recording access.
Spectacle, GNOME Screenshot, scrot, Xfce Screenshooter and screencapture
write the selection to a temporary PNG in a private directory. The launcher
attempts to remove that file and directory immediately after reading,
including on errors and cancellation. An interrupted process may leave
the temporary folder behind. The remaining Linux providers send image
bytes to the worker through standard output.

On Windows, a visible Windows Forms overlay lets you drag a rectangle.
Review the dimensions and press **Enter** to capture only that area.
Drag again to change it or press **Esc** to cancel. Choose an unobstructed
region and keep it visible until the overlay closes. The picker reads the
selected area once after confirmation. It sends PNG bytes directly to the
OCR worker in memory. It does not request clipboard access or write an
image file. The selector times out after 60 seconds.

The Windows picker requires Windows PowerShell with local C# compilation,
Windows Forms, desktop composition and per-monitor DPI awareness support.
If local policy or a protected window prevents capture, use Snipping Tool
to save an image and enter its path instead. The [selection helper](../src/vision/region.cs)
is embedded in the executable. No external script files are required.

**Search Screenshots** lists up to 4,096 directory entries from a folder you explicitly scan. It considers visible PNG and JPEG files without descending into subfolders or following final symlinks. Rows sort by most recent modification and include file size. All query words must match the file name. On macOS, **Search Spotlight** uses the system's screen capture flag and optional filename or indexed-text search. Press **Read text** on a result for on-demand recognition, or **Copy path** to copy its location.

Inputs have a 32 MiB limit. The application checks PNG or JPEG header dimensions against a 32-megapixel ceiling before calling Tesseract. These header checks cannot guarantee decoder resource use. Only select trusted images. Recognition has a 30-second timeout and a 512 KiB output limit. Clear or leave the panel to discard text. The app does not maintain a screen capture history.

Tests cover synthetic folder contents, JPEG and PNG bounds, language codes, Wayland rectangles, demo isolation and cancellation. The Windows test compiles the helper and calls only its geometry functions with synthetic rectangles. They never capture a live desktop. Verify the native selector and permissions separately in a real desktop session.

The ignored `vision::tests::synthetic_ocr` test uses FFmpeg drawtext to generate an in-memory PNG and checks the exact text from the real Tesseract engine with English data.
