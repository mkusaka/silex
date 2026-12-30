// PowerShell 5.1 Add-Type. Only ordinary, visible, unowned top-level windows.
using System;
using System.Collections.Generic;
using System.Runtime.InteropServices;
using System.Text;

namespace Silex {
    public sealed class AppWindow {
        public long Window;
        public uint OwnerPid;
        public uint Thread;
        public bool Minimized;

        private delegate bool Visitor(IntPtr hwnd, IntPtr state);
        [DllImport("user32.dll")] private static extern bool EnumWindows(Visitor callback, IntPtr state);
        [DllImport("user32.dll")] private static extern bool IsIconic(IntPtr hwnd);
        [DllImport("user32.dll")] private static extern bool IsWindowVisible(IntPtr hwnd);
        [DllImport("user32.dll")] private static extern uint GetWindowThreadProcessId(IntPtr hwnd, out uint pid);
        [DllImport("user32.dll")] private static extern IntPtr GetWindow(IntPtr hwnd, uint command);
        [DllImport("user32.dll")] private static extern int GetWindowLongW(IntPtr hwnd, int index);
        [DllImport("user32.dll")] private static extern int GetWindowTextLengthW(IntPtr hwnd);
        [DllImport("user32.dll", CharSet=CharSet.Unicode)] private static extern int GetClassName(IntPtr hwnd, StringBuilder text, int capacity);
        [DllImport("dwmapi.dll")] private static extern int DwmGetWindowAttribute(IntPtr hwnd, uint key, out uint value, uint size);
        [DllImport("user32.dll")] private static extern bool ShowWindowAsync(IntPtr hwnd, int mode);

        public static bool Allowed(string name, int style, int extended, uint cloak) {
            // WS_CHILD, WS_EX_TOOLWINDOW, WS_EX_NOACTIVATE. Reject cloaked
            // windows, including other virtual desktops, to avoid surfacing them.
            if (String.IsNullOrEmpty(name) || style == 0 || (style & 0x40000000) != 0 ||
                (extended & 0x08000080) != 0 || cloak != 0) return false;
            switch (name.ToLowerInvariant()) {
                case "progman": case "workerw": case "shell_traywnd":
                case "shell_secondarytraywnd": case "notifyiconoverflowwindow":
                case "toplevelwindowforoverflowxamlisland": case "#32770":
                case "ime": case "msctfime ui": return false;
                default: return true;
            }
        }

        private static AppWindow Observe(IntPtr hwnd) {
            uint pid, cloak;
            uint thread = GetWindowThreadProcessId(hwnd, out pid);
            if (thread == 0 || pid == 0 || !IsWindowVisible(hwnd) ||
                GetWindow(hwnd, 4) != IntPtr.Zero || GetWindowTextLengthW(hwnd) <= 0 ||
                DwmGetWindowAttribute(hwnd, 14, out cloak, 4) != 0) return null;
            StringBuilder name = new StringBuilder(256);
            if (GetClassName(hwnd, name, name.Capacity) == 0 ||
                !Allowed(name.ToString(), GetWindowLongW(hwnd, -16), GetWindowLongW(hwnd, -20), cloak)) return null;
            return new AppWindow { Window = hwnd.ToInt64(), OwnerPid = pid,
                Thread = thread, Minimized = IsIconic(hwnd) };
        }

        public static AppWindow[] Snapshot() {
            List<AppWindow> rows = new List<AppWindow>();
            if (!EnumWindows(delegate(IntPtr hwnd, IntPtr state) {
                AppWindow row = Observe(hwnd);
                if (row != null) rows.Add(row);
                return rows.Count <= 4096;
            }, IntPtr.Zero)) throw new InvalidOperationException("Invalid window inventory");
            return rows.ToArray();
        }

        public bool Matches(AppWindow other) {
            return other != null && Window == other.Window && OwnerPid == other.OwnerPid &&
                Thread == other.Thread && Minimized == other.Minimized;
        }

        public bool Apply(bool restore) {
            IntPtr hwnd = new IntPtr(Window);
            // SW_SHOWNOACTIVATE or SW_MINIMIZE. Retain taskbar access if
            // Silex exits or loses the reply.
            return restore == Minimized && Matches(Observe(hwnd)) &&
                ShowWindowAsync(hwnd, restore ? 4 : 6);
        }
    }
}
