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
| Command or Ctrl + K | Filter the current camera actions. Escape closes the menu first. |
| S | Select the next discovered camera. Switching stops any existing preview. Use **Start preview** to start the selected device. |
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

## Barcode scanning

The camera looks for QR, EAN-13, EAN-8, UPC-E, Code 128, Code 39, PDF417,
Data Matrix and Aztec. QR uses the existing quircs decoder. A restricted
rxing reader handles the remaining formats, replacing the horizontal
EAN-13-only implementation. If no result is found, the linear reader
retries on 15 columns for vertical labels. Turn the code toward the camera
and hold it near the center. Motion, tilt, shadows and tiny labels can
still cause missed detections.

An independent local worker samples at most once every 350 ms. The preview
skips a sample when the decoder is busy. No images accumulate in a scan
queue. A live result expires 1.5 seconds after the sampled frame, including
time spent decoding. The preview collapses whitespace and truncates long
text at a UTF-8 boundary. Copy preserves the decoded text.

The Actions menu puts **Open Scanned URL** and **Copy Scanned URL** above
the photo controls for a valid web URL. For other codes the first item is
**Copy Scanned** followed by the format. A changed or expired detection
dismisses the menu so a pending Return cannot act on a new payload.

Previewing a code never opens a URL automatically. Inspect the target
before pressing Enter. Only explicit HTTP or HTTPS URLs with a host and
without credentials, backslashes or embedded whitespace can be opened.

## Verification

In Demo Camera, select **Barcode** or **QR scan**, then use **Sample code**
to test any of the nine formats. The demo disables hardware access, copying,
opening and saving. Tests render the primer and demo without a camera,
decode independent fixtures (including module rows from Zint 2.15),
check mirrored and rotated coordinates, inspect video-only command
arguments and round-trip a PNG in a temporary directory.

The headless mode names are `camera`, `cam` and `mirror`. The QR sample
encodes the reference repository URL so that both URL actions are visible.
The aliases `barcode`, `ean13` and `ean-13` use the same EAN-13 fixture.

```sh
silex --demo screenshot camera.png --headless-mode mirror --headless-camera-scan qr --headless-actions-query scanned
silex --demo screenshot ean.png --headless-mode cam --headless-camera-scan ean-13
```

For scanner overlay tests, the same flag accepts a single argument with
six tab-separated fields in order of kind, escaped payload, x, y, width
and height. The kind must be a supported code type. Payload escapes include
`\t`, `\n`, `\r` and `\\`. Use synthetic values only. The record is limited
to 8,192 bytes and the decoded payload to 4,096 bytes. Finite coordinates
are clipped to the unit frame and the visible rectangle must be nonempty.
These records draw a neutral frame without encoding an image. Live sessions
ignore the fixture.

Native permission dialogs, real video devices and clipboard support require
interactive verification on each operating system.
