# Camera

Opening **Camera** displays instructions. It does not query or start a device.
In a live session, choose **Find cameras**, select a device and click **Start
preview**. Grant the operating system camera permission if prompted. Retry
after returning from a permission dialog. Stop the preview to change cameras.
The panel also offers the system camera application as a separate action.

Silex uses FFmpeg from the executable search path. The required video input
is AVFoundation on macOS, DirectShow on Windows and V4L2 on Linux. Use a
trusted installation. A separate worker reads a single video stream, with
audio disabled, at 960 × 540 and up to 15 frames per second. The preview
preserves aspect ratio with padding. Formats and camera names depend on
the FFmpeg build and driver. Some devices may reject the requested mode.

## Actions

| Input | Result |
| --- | --- |
| M | Toggle the mirrored preview. Saved and copied pixels are unmirrored. |
| Space | Copy the current frame as an image. |
| Command or Ctrl + S | Save an unmirrored PNG and copy the frame. |
| Command or Ctrl + C | Copy the detected QR or barcode text. |
| Enter | Open a scanned HTTP or HTTPS URL, copy another payload, or copy the photo if there is no scan. |
| Escape or Back | Close the panel and stop preview. |

Image copying depends on the desktop clipboard backend. The save action
creates a fresh file in Pictures/Silex or in `share/photos` under a custom
profile. **Open last photo** opens it in the system viewer. Preview alone does
not write an image or change the clipboard. Leaving the panel, losing window
focus or hiding the launcher cancels the camera worker. The worker also
stops when the stream stalls.

QR and EAN-13 detection runs locally on sampled frames. The EAN reader looks
for horizontal runs with valid guard patterns, parity and checksum. Tilt,
motion, shadows and small codes can cause missed detections. Detected text
expires after 1.5 seconds without a new hit. Previewing a code never opens a
URL automatically. Inspect the target first. Only HTTP and HTTPS URLs with
a host and no username or password are eligible for opening.

## Verification

Demo mode draws a generated barcode frame and disables hardware access,
copying, opening and saving. Tests render the primer and demo without a camera,
decode synthetic QR and EAN-13 fixtures, check mirrored coordinates, inspect
video-only command arguments and round-trip a PNG in a temporary directory.
Native permission dialogs, real video devices and clipboard support require
interactive verification on each operating system.
