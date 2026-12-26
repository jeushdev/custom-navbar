using System.Runtime.InteropServices;
using System.Windows.Interop;
using System.Windows.Threading;

namespace CustomDock;

/// Watches the main screen: when its size or free area changes, and when an app goes full screen.
public sealed class ScreenWatch : IDisposable
{
    private const uint New = 0, Remove = 1;
    private const int PositionChanged = 1, FullScreenApp = 2;
    private const int DisplayChange = 0x007E, DpiChanged = 0x02E0;

    private readonly HwndSource _source;
    private readonly int _callback = Native.RegisterWindowMessage("CustomDock.ScreenWatch");
    private readonly int _taskbarCreated = Native.RegisterWindowMessage("TaskbarCreated");

    public ScreenWatch(HwndSource source)
    {
        _source = source;
        source.AddHook(OnMessage);
        Register();
    }

    public event Action? Changed;
    public event Action<bool>? FullScreenChanged;

    /// The main screen without a visible Windows taskbar.
    public static NativeRect FreeArea()
    {
        const uint getWorkArea = 0x30;
        var area = new NativeRect();
        SystemParametersInfo(getWorkArea, 0, ref area, 0);
        return area;
    }

    public static NativeRect Screen => new() { Right = ScreenRight, Bottom = ScreenBottom };
    public static int ScreenRight => GetSystemMetrics(0);
    public static int ScreenBottom => GetSystemMetrics(1);

    public void Dispose()
    {
        var data = NewData();
        Native.SHAppBarMessage(Remove, ref data);
    }

    // Windows only reports full screen apps to registered screen bars. No space is reserved.
    private void Register()
    {
        var data = NewData();
        data.Callback = (uint)_callback;
        Native.SHAppBarMessage(New, ref data);
    }

    private nint OnMessage(nint hwnd, int message, nint wParam, nint lParam, ref bool handled)
    {
        if (message == _callback && wParam == FullScreenApp) FullScreenChanged?.Invoke(lParam != 0);
        else if (message == _taskbarCreated) _source.Dispatcher.BeginInvoke(Register, DispatcherPriority.Background);
        else if ((message == _callback && wParam == PositionChanged) || message is DisplayChange or DpiChanged)
            _source.Dispatcher.BeginInvoke(() => Changed?.Invoke(), DispatcherPriority.Background);
        return 0;
    }

    private EdgeData NewData() => new() { Size = (uint)Marshal.SizeOf<EdgeData>(), Window = _source.Handle };

    [DllImport("user32.dll")] private static extern int GetSystemMetrics(int index);
    [DllImport("user32.dll", EntryPoint = "SystemParametersInfoW")] private static extern bool SystemParametersInfo(uint action, uint parameter, ref NativeRect area, uint flags);
}
