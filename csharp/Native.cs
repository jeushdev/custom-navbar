using System.Runtime.InteropServices;
using System.Text;
using System.Windows;
using System.Windows.Interop;
using System.Windows.Media;
using System.Windows.Media.Imaging;

namespace CustomDock;

[StructLayout(LayoutKind.Sequential)]
public struct NativeRect { public int Left, Top, Right, Bottom; }

/// What Windows calls APPBARDATA: one request to reserve part of a screen edge.
[StructLayout(LayoutKind.Sequential)]
public struct EdgeData
{
    public uint Size;
    public nint Window;
    public uint Callback, Edge;
    public NativeRect Bounds;
    public nint Param;
}

internal static class Native
{
    [DllImport("shell32.dll")] public static extern nint SHAppBarMessage(uint message, ref EdgeData data);

    public const nint Topmost = -1, Bottom = 1;
    public const uint KeepOrder = 0x4;
    public const uint NoSize = 0x1, NoMove = 0x2, NoActivate = 0x10;
    public const byte WindowsKey = 0x5B, ControlKey = 0x11, EscapeKey = 0x1B, UnusedKey = 0xE8;
    /// Marks key presses made by the dock itself.
    public const nuint OwnInput = 0x444F434B;

    private const int ExStyle = -20;
    private const long ToolWindow = 0x80, AppWindowStyle = 0x40000, NoActivateStyle = 0x08000000, ClickThroughStyle = 0x20;
    private const int Cloaked = 14, Owner = 4, Minimize = 6, Restore = 9;
    private const uint GetIconMessage = 0x7F, CloseMessage = 0x10, AbortIfHung = 0x2;
    private const int ClassIcon = -14, ClassIconSmall = -34;

    public static void MakeOverlay(nint hwnd, bool clickThrough) => SetWindowLongPtr(hwnd, ExStyle,
        GetWindowLongPtr(hwnd, ExStyle) | (nint)(ToolWindow | NoActivateStyle | (clickThrough ? ClickThroughStyle : 0)));

    /// Lets what is behind the window show through wherever it draws nothing.
    public static void MakeTransparent(nint hwnd)
    {
        SetWindowLongPtr(hwnd, ExStyle, GetWindowLongPtr(hwnd, ExStyle) | (nint)ToolWindow);
        const int enable = 1, blurRegion = 2;
        var nowhere = CreateRectRgn(0, 0, -1, -1);
        var blur = new BlurBehind { Flags = enable | blurRegion, Enable = 1, Region = nowhere };
        DwmEnableBlurBehindWindow(hwnd, ref blur);
        DeleteObject(nowhere);
    }

    /// Puts windows behind another one, the first one in front.
    public static void PlaceBehind(nint front, params nint[] windows)
    {
        foreach (var window in windows)
        {
            SetWindowPos(window, front, 0, 0, 0, 0, NoActivate | NoMove | NoSize);
            front = window;
        }
    }

    public static void PressWith(byte modifier, byte? key = null)
    {
        const uint up = 2;
        keybd_event(modifier, 0, 0, OwnInput);
        if (key is { } k) PressKey(k);
        keybd_event(modifier, 0, up, OwnInput);
    }

    public static void PressKey(byte key)
    {
        const uint up = 2;
        keybd_event(key, 0, 0, OwnInput);
        keybd_event(key, 0, up, OwnInput);
    }

    public static List<nint> TaskbarWindows()
    {
        var found = new List<nint>();
        EnumWindows((hwnd, _) =>
        {
            if (IsTaskbarWindow(hwnd)) found.Add(hwnd);
            return true;
        }, 0);
        return found;
    }

    public static bool IsTaskbarWindow(nint hwnd)
    {
        if (!IsWindowVisible(hwnd)) return false;
        var style = (long)GetWindowLongPtr(hwnd, ExStyle);
        if ((style & AppWindowStyle) == 0 && ((style & (ToolWindow | NoActivateStyle)) != 0 || GetWindow(hwnd, Owner) != 0))
            return false;
        // Suspended Store apps and windows on other desktops stay "visible" but are cloaked.
        return DwmGetWindowAttribute(hwnd, Cloaked, out int cloaked, sizeof(int)) != 0 || cloaked == 0;
    }

    /// Whether any app window reaches into this part of the screen. "Show desktop" lifts the desktop above the apps, so
    /// the search goes from the top down and ends there.
    public static bool IsCovered(NativeRect place)
    {
        const int visibleFrame = 9; // Without the invisible border that Windows adds for resizing.
        var covered = false;
        EnumWindows((hwnd, _) =>
        {
            if (!IsWindowVisible(hwnd) || IsIconic(hwnd)) return true;
            var isApp = IsTaskbarWindow(hwnd);
            if (!isApp && !IsDesktop(hwnd)) return true;
            if (DwmGetWindowAttribute(hwnd, visibleFrame, out NativeRect r, Marshal.SizeOf<NativeRect>()) != 0
                || r.Left >= place.Right || r.Right <= place.Left || r.Top >= place.Bottom || r.Bottom <= place.Top) return true;
            covered = isApp;
            return false;
        }, 0);
        return covered;
    }

    public static (int X, int Y) CursorPosition() => GetCursorPos(out var point) ? (point.X, point.Y) : (0, 0);

    public static bool IsDesktop(nint hwnd)
    {
        var name = new StringBuilder(64);
        GetClassName(hwnd, name, name.Capacity);
        return name.ToString() is "Progman" or "WorkerW";
    }

    public static void SetVisible(nint hwnd, bool visible) => ShowWindowAsync(hwnd, visible ? 8 : 0); // 8 shows it without focus.

    public static string GetTitle(nint hwnd)
    {
        var text = new StringBuilder(256);
        GetWindowText(hwnd, text, text.Capacity);
        return text.ToString().Trim();
    }

    public static string? GetProcessPath(nint hwnd) => WithProcess(hwnd, process =>
    {
        var path = new StringBuilder(1024);
        var length = path.Capacity;
        return QueryFullProcessImageName(process, 0, path, ref length) ? path.ToString() : null;
    });

    /// The ID Windows groups this window by: set on the window itself, or by the app's Store package.
    public static string? GetAppId(nint hwnd)
    {
        var type = typeof(IPropertyStore).GUID;
        if (SHGetPropertyStoreForWindow(hwnd, ref type, out var store) == 0)
        {
            var key = new PropertyKey { Format = new Guid("9F4C2855-9F79-4B39-A8D0-E1D42DE1D5F3"), Id = 5 };
            store.GetValue(ref key, out var value);
            var id = value.Kind == 31 ? Marshal.PtrToStringUni(value.Pointer) : null;
            PropVariantClear(ref value);
            Marshal.ReleaseComObject(store);
            if (!string.IsNullOrEmpty(id)) return id;
        }
        return WithProcess(hwnd, process =>
        {
            var id = new StringBuilder(256);
            var length = (uint)id.Capacity;
            return GetApplicationUserModelId(process, ref length, id) == 0 ? id.ToString() : null;
        });
    }

    private static string? WithProcess(nint hwnd, Func<nint, string?> read)
    {
        GetWindowThreadProcessId(hwnd, out var id);
        const uint queryLimited = 0x1000;
        var process = OpenProcess(queryLimited, false, id);
        if (process == 0) return null;
        try
        {
            return read(process);
        }
        finally
        {
            CloseHandle(process);
        }
    }

    public static ImageSource? GetWindowIcon(nint hwnd)
    {
        nint icon = 0;
        foreach (var size in (nint[])[1, 2, 0]) // Big, small from the window class, small.
            if (icon == 0) SendMessageTimeout(hwnd, GetIconMessage, size, 0, AbortIfHung, 100, out icon);
        if (icon == 0) icon = GetClassLongPtr(hwnd, ClassIcon);
        if (icon == 0) icon = GetClassLongPtr(hwnd, ClassIconSmall);
        return CopyIcon(icon);
    }

    public static ImageSource? CopyIcon(nint icon)
    {
        if (icon == 0) return null;
        try
        {
            var image = Imaging.CreateBitmapSourceFromHIcon(icon, Int32Rect.Empty, BitmapSizeOptions.FromEmptyOptions());
            image.Freeze();
            return image;
        }
        catch (Exception e) when (e is COMException or ArgumentException)
        {
            return null; // The app destroyed its icon while it was being copied.
        }
    }

    public static void ShowWindow(nint hwnd)
    {
        if (IsIconic(hwnd)) ShowWindowAsync(hwnd, Restore);
        SetForegroundWindow(hwnd);
    }

    /// Gives a window of the dock the focus. Windows only allows this to the program that had the latest input, so if it
    /// refuses, an unused key press counts as that.
    public static void TakeFocus(nint hwnd)
    {
        for (var attempt = 0; attempt < 4; attempt++)
        {
            SetForegroundWindow(hwnd);
            if (GetForegroundWindow() == hwnd) return;
            PressKey(UnusedKey);
            Thread.Sleep(10);
        }
    }

    public static void MinimizeWindow(nint hwnd) => ShowWindowAsync(hwnd, Minimize);
    public static bool IsMinimized(nint hwnd) => IsIconic(hwnd);
    public static void CloseWindow(nint hwnd) => PostMessage(hwnd, CloseMessage, 0, 0);

    private delegate bool EnumWindowsCallback(nint hwnd, nint param);

    [StructLayout(LayoutKind.Sequential)] private struct PropertyKey { public Guid Format; public uint Id; }
    [StructLayout(LayoutKind.Sequential)] private struct PropertyValue { public ushort Kind, Reserved1, Reserved2, Reserved3; public nint Pointer, Extra; }

    [ComImport, Guid("886d8eeb-8cf2-4446-8d02-cdba1dbdcf99"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
    private interface IPropertyStore
    {
        void GetCount(out uint count);
        void GetAt(uint index, out PropertyKey key);
        [PreserveSig] int GetValue(ref PropertyKey key, out PropertyValue value);
    }

    [DllImport("shell32.dll")] private static extern int SHGetPropertyStoreForWindow(nint hwnd, ref Guid type, [MarshalAs(UnmanagedType.Interface)] out IPropertyStore store);
    [DllImport("ole32.dll")] private static extern int PropVariantClear(ref PropertyValue value);
    [DllImport("kernel32.dll")] private static extern nint OpenProcess(uint access, bool inherit, uint id);
    [DllImport("kernel32.dll")] private static extern bool CloseHandle(nint handle);
    [DllImport("kernel32.dll", CharSet = CharSet.Unicode)] private static extern bool QueryFullProcessImageName(nint process, uint flags, StringBuilder path, ref int length);
    [DllImport("kernel32.dll", CharSet = CharSet.Unicode)] private static extern int GetApplicationUserModelId(nint process, ref uint length, StringBuilder id);
    [DllImport("user32.dll")] private static extern void keybd_event(byte key, byte scan, uint flags, nuint extra);
    [DllImport("user32.dll")] private static extern bool EnumWindows(EnumWindowsCallback callback, nint param);
    [DllImport("user32.dll")] private static extern bool IsWindowVisible(nint hwnd);
    [DllImport("user32.dll")] private static extern bool IsIconic(nint hwnd);
    [DllImport("user32.dll")] private static extern nint GetWindow(nint hwnd, int command);
    [DllImport("user32.dll")] private static extern uint GetWindowThreadProcessId(nint hwnd, out uint process);
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] private static extern int GetClassName(nint hwnd, StringBuilder name, int max);
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] private static extern int GetWindowText(nint hwnd, StringBuilder text, int max);
    [DllImport("user32.dll", EntryPoint = "GetWindowLongPtrW")] private static extern nint GetWindowLongPtr(nint hwnd, int index);
    [DllImport("user32.dll", EntryPoint = "SetWindowLongPtrW")] private static extern nint SetWindowLongPtr(nint hwnd, int index, nint value);
    [DllImport("user32.dll", EntryPoint = "GetClassLongPtrW")] private static extern nint GetClassLongPtr(nint hwnd, int index);
    [DllImport("user32.dll", EntryPoint = "SendMessageTimeoutW")] private static extern nint SendMessageTimeout(nint hwnd, uint message, nint wParam, nint lParam, uint flags, uint timeout, out nint result);
    [DllImport("user32.dll", EntryPoint = "PostMessageW")] private static extern bool PostMessage(nint hwnd, uint message, nint wParam, nint lParam);
    [DllImport("user32.dll")] private static extern bool ShowWindowAsync(nint hwnd, int command);
    [DllImport("user32.dll")] public static extern bool SetForegroundWindow(nint hwnd);
    [DllImport("user32.dll")] public static extern nint GetForegroundWindow();
    [DllImport("user32.dll")] public static extern bool SetWindowPos(nint hwnd, nint after, int x, int y, int width, int height, uint flags);
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] public static extern int RegisterWindowMessage(string name);
    [DllImport("dwmapi.dll")] private static extern int DwmGetWindowAttribute(nint hwnd, int attribute, out int value, int size);
    [DllImport("dwmapi.dll")] private static extern int DwmGetWindowAttribute(nint hwnd, int attribute, out NativeRect value, int size);
    [StructLayout(LayoutKind.Sequential)] private struct BlurBehind { public int Flags, Enable; public nint Region; public int OnMaximized; }
    [DllImport("dwmapi.dll")] private static extern int DwmEnableBlurBehindWindow(nint hwnd, ref BlurBehind blur);
    [DllImport("gdi32.dll")] private static extern nint CreateRectRgn(int left, int top, int right, int bottom);
    [DllImport("gdi32.dll")] private static extern bool DeleteObject(nint handle);
    [StructLayout(LayoutKind.Sequential)] private struct CursorPoint { public int X, Y; }
    [DllImport("user32.dll")] private static extern bool GetCursorPos(out CursorPoint point);
}
