// Windows PowerShell compiles this fixed helper locally. The geometry entry
// points have no form or display dependency and can run in a headless test.
using System;
using System.Drawing;
using System.Drawing.Imaging;
using System.IO;
using System.Runtime.InteropServices;
using System.Windows.Forms;

public static class SilexSelection {
    public static Rectangle Fit(int x0, int y0, int x1, int y1, int width, int height) {
        int left = Math.Max(0, Math.Min(x0, x1));
        int top = Math.Max(0, Math.Min(y0, y1));
        int right = Math.Min(width, Math.Max(x0, x1));
        int bottom = Math.Min(height, Math.Max(y0, y1));
        if (left >= right || top >= bottom) return Rectangle.Empty;
        return Rectangle.FromLTRB(left, top, right, bottom);
    }

    public static bool Valid(Rectangle box) {
        return box.Width > 0 && box.Height > 0 && (long)box.Width * box.Height <= 32000000L;
    }
}

internal sealed class SilexSelectionForm : Form {
    private Point start;
    private bool dragging;
    private Rectangle box;
    internal Rectangle Selection;

    internal SilexSelectionForm() {
        Text = "Silex - Select screen region";
        FormBorderStyle = FormBorderStyle.None;
        AutoScaleMode = AutoScaleMode.None;
        StartPosition = FormStartPosition.Manual;
        Bounds = SystemInformation.VirtualScreen;
        Cursor = Cursors.Cross;
        BackColor = Color.Black;
        Opacity = 0.52;
        TopMost = true;
        DoubleBuffered = true;
        KeyPreview = true;
    }

    protected override void OnMouseDown(MouseEventArgs e) {
        if (e.Button != MouseButtons.Left) return;
        start = e.Location;
        dragging = true;
        Capture = true;
        box = Rectangle.Empty;
        Invalidate();
    }

    protected override void OnMouseMove(MouseEventArgs e) {
        if (!dragging) return;
        box = SilexSelection.Fit(start.X, start.Y, e.X, e.Y, ClientSize.Width, ClientSize.Height);
        Invalidate();
    }

    protected override void OnMouseUp(MouseEventArgs e) {
        if (!dragging || e.Button != MouseButtons.Left) return;
        OnMouseMove(e);
        dragging = false;
        Capture = false;
        Invalidate();
    }

    protected override void OnPaint(PaintEventArgs e) {
        if (!box.IsEmpty) {
            e.Graphics.FillRectangle(Brushes.SteelBlue, box);
            e.Graphics.DrawRectangle(Pens.White, box);
        }
        string prompt = "Drag a region for OCR. Esc cancels.";
        if (!dragging && !box.IsEmpty) {
            prompt = SilexSelection.Valid(box)
                ? String.Format("{0} x {1} px - Enter captures this region. Esc cancels.", box.Width, box.Height)
                : "Area exceeds 32 megapixels. Drag a smaller region or press Esc.";
        }
        foreach (Screen screen in Screen.AllScreens) {
            Rectangle bounds = RectangleToClient(screen.WorkingArea);
            bounds.Height = 60;
            TextRenderer.DrawText(e.Graphics, prompt, SystemFonts.MessageBoxFont, bounds,
                Color.White, Color.Black, TextFormatFlags.HorizontalCenter | TextFormatFlags.VerticalCenter);
        }
    }

    protected override void OnKeyDown(KeyEventArgs e) {
        if (e.KeyCode == Keys.Escape) DialogResult = DialogResult.Cancel;
        if (e.KeyCode == Keys.Enter && !dragging && SilexSelection.Valid(box)) {
            Selection = RectangleToScreen(box);
            DialogResult = DialogResult.OK;
        }
    }
}

public static class SilexScreenRegion {
    [DllImport("user32.dll")]
    private static extern IntPtr SetThreadDpiAwarenessContext(IntPtr value);
    [DllImport("dwmapi.dll")]
    private static extern int DwmFlush();

    public static void Choose() {
        IntPtr previous = SetThreadDpiAwarenessContext(new IntPtr(-4));
        if (previous == IntPtr.Zero) throw new InvalidOperationException();
        try {
            Rectangle selection;
            using (SilexSelectionForm form = new SilexSelectionForm()) {
                if (form.ShowDialog() != DialogResult.OK) return;
                selection = form.Selection;
            }
            if (!SilexSelection.Valid(selection) || DwmFlush() != 0) return;
            using (Bitmap image = new Bitmap(selection.Width, selection.Height, PixelFormat.Format24bppRgb)) {
                using (Graphics graphics = Graphics.FromImage(image)) {
                    graphics.CopyFromScreen(selection.Location, Point.Empty, selection.Size);
                }
                using (MemoryStream png = new MemoryStream()) {
                    image.Save(png, ImageFormat.Png);
                    if (png.Length > 33554432) throw new InvalidOperationException();
                    png.WriteTo(Console.OpenStandardOutput());
                }
            }
        } finally {
            SetThreadDpiAwarenessContext(previous);
        }
    }
}
