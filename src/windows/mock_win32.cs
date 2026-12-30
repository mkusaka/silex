// In-memory geometry only. No platform calls or actual window handles.
public sealed class MockScreens {
    public struct Area {
        public int X, Y, Width, Height;
        public int Right { get { return X+Width; } }
        public int Bottom { get { return Y+Height; } }
    }
    public Area WorkingArea, Bounds;
    public MockScreens(int x, int y) {
        WorkingArea = new Area {X=x, Y=y, Width=1280, Height=800};
        Bounds = new Area {X=x, Y=0, Width=1280, Height=820};
    }
    public static bool Secondary;
    public static MockScreens FromHandle(System.IntPtr window) {
        return Secondary ? AllScreens[1] : PrimaryScreen;
    }
    public static MockScreens PrimaryScreen = new MockScreens(0,20);
    public static MockScreens[] AllScreens = new [] {PrimaryScreen, new MockScreens(-1280,0)};
}
public static class MockActiveWindow {
    // SHARED_PLACEMENT
    public static bool Zoomed, Iconic, FixedSize, Cloaked;
    public static int LastShow, Moves;
    public static uint Flags;
    public static System.IntPtr SetThreadDpiAwarenessContext(System.IntPtr c) {return c;}
    public static System.IntPtr GetForegroundWindow() {return new System.IntPtr(123);}
    public static System.IntPtr MonitorFromRect(ref Rect r, uint flags) {return new System.IntPtr(r.x);}
    public static int GetDpiForMonitor(System.IntPtr m, int kind,out uint dx,out uint dy) {
        dx=dy=m.ToInt32()<0?144u:96u;return 0;
    }
    public static uint GetWindowThreadProcessId(System.IntPtr window, out uint owner) {owner=42;return 77;}
    public static bool GetWindowRect(System.IntPtr window, out Rect r) {
        r=new Rect{x=23,y=50,right=571,bottom=508};return true;
    }
    public static int DwmGetWindowAttribute(System.IntPtr window, uint attr, out Rect r,uint length) {
        r=new Rect{x=30,y=50,right=564,bottom=501};return attr==9?0:-1;
    }
    public static int ReadCloak(System.IntPtr window, uint attr,out uint result,uint length){result=Cloaked?1u:0u;return 0;}
    public static bool GetWindowPlacement(System.IntPtr window,ref Placement p) {
        if (p.length != 44) return false;
        int left = MockScreens.Secondary ? -1100 : 100;
        p.normal=new Rect{x=left,y=100,right=left+600,bottom=500};return true;
    }
    public static bool IsIconic(System.IntPtr window){return Iconic;}
    public static bool IsZoomed(System.IntPtr window){return Zoomed;}
    public static bool IsHungAppWindow(System.IntPtr window){return false;}
    public static bool IsWindowVisible(System.IntPtr window){return true;}
    public static int GetWindowLongW(System.IntPtr window,int index){return FixedSize?1:0x40000;}
    public static bool ShowWindowAsync(System.IntPtr window,int show) {
        LastShow=show;
        Iconic=false;
        Zoomed=show==3;
        return true;
    }
    public static bool SetWindowPos(System.IntPtr window,System.IntPtr after,int x,int y,int width,int height,uint flags) {
        Flags=flags;
        Moves++;
        return x==-7 && y==20 && width==1294 && height==807;
    }
}
