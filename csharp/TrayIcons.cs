using System.Runtime.InteropServices;
using System.Windows.Interop;
using System.Windows.Media;

namespace CustomDock;

public sealed record TrayIcon(string Key, nint Window, uint Id, uint Callback, uint Version, string Tip, ImageSource? Image, bool Hidden);

/// Windows has no official way to list tray icons. Apps send them to the first "Shell_TrayWnd" window they find,
/// so this puts a hidden one in front, reads each message, and passes it on to the real taskbar unchanged.
public sealed class TrayIcons : IDisposable
{
    private const string TaskbarClass = "Shell_TrayWnd";
    private const int CopyData = 0x4A, Command = 0x111, User = 0x400;
    private const uint Signature = 0x34753423;
    private const uint Add = 0, Modify = 1, Delete = 2, SetVersion = 4;
    private const uint HasCallback = 0x1, HasIcon = 0x2, HasTip = 0x4, HasState = 0x8, HasGuid = 0x20;

    private readonly Dictionary<string, TrayIcon> _icons = [];
    private readonly WindowProcedure _procedure;
    private readonly nint _window;

    public TrayIcons()
    {
        _procedure = OnMessage;
        var windowClass = new WindowClass
        {
            Procedure = Marshal.GetFunctionPointerForDelegate(_procedure),
            Instance = GetModuleHandle(null),
            Name = TaskbarClass,
        };
        if (RegisterClass(ref windowClass) == 0) throw new InvalidOperationException($"RegisterClass failed: {Marshal.GetLastPInvokeError()}");
        const uint popup = 0x80000000, topmostToolNoActivate = 0x8 | 0x80 | 0x08000000;
        _window = CreateWindowEx(topmostToolNoActivate, TaskbarClass, "", popup, 0, 0, 0, 0, 0, 0, windowClass.Instance, 0);
        if (_window == 0) throw new InvalidOperationException($"CreateWindow failed: {Marshal.GetLastPInvokeError()}");
        StayInFront();
        // Asks running apps to send their icons again.
        SendNotifyMessage(0xFFFF, (uint)Native.RegisterWindowMessage("TaskbarCreated"), 0, 0);
    }

    public event Action? Changed;

    public IReadOnlyList<TrayIcon> Visible => [.. _icons.Values.Where(i => !i.Hidden && i.Image != null)];

    public void Dispose() => DestroyWindow(_window);

    /// The real taskbar sometimes raises itself, and apps would then stop finding this window.
    public void StayInFront()
    {
        if (FindWindowEx(0, 0, TaskbarClass, null) != _window)
            Native.SetWindowPos(_window, Native.Topmost, 0, 0, 0, 0, Native.NoActivate | Native.NoMove | Native.NoSize);
        var closed = _icons.Values.Where(i => !IsWindow(i.Window)).Select(i => i.Key).ToList();
        foreach (var key in closed) _icons.Remove(key);
        if (closed.Count > 0) Changed?.Invoke();
    }

    public static void Click(TrayIcon icon, bool right, bool twice, int x, int y)
    {
        GetWindowThreadProcessId(icon.Window, out var process);
        AllowSetForegroundWindow(process);
        if (right)
        {
            Send(0x204); // Right button down, up, then the newer "open menu" message.
            Send(0x205);
            if (icon.Version >= 3) Send(0x7B);
        }
        else
        {
            Send(twice ? 0x203u : 0x201u); // Double click or left button down, up, then the newer "selected" message.
            Send(0x202);
            if (icon.Version >= 3 && !twice) Send(0x400);
        }

        void Send(uint mouseMessage)
        {
            var (w, l) = icon.Version >= 4
                ? ((nint)(((y & 0xFFFF) << 16) | (x & 0xFFFF)), (nint)((icon.Id << 16) | mouseMessage))
                : ((nint)icon.Id, (nint)mouseMessage);
            SendNotifyMessage(icon.Window, icon.Callback, w, l);
        }
    }

    private nint OnMessage(nint hwnd, uint message, nint wParam, nint lParam)
    {
        if (message is not (CopyData or Command or >= User)) return DefWindowProc(hwnd, message, wParam, lParam);
        if (message == CopyData)
        {
            var copy = Marshal.PtrToStructure<CopyDataMessage>(lParam);
            if (copy.Kind == 0 && copy.Size == Marshal.SizeOf<EdgeMessage>())
                return PassOnEdgeRequest(Marshal.PtrToStructure<EdgeMessage>(copy.Data));
            ReadIcon(copy);
        }
        var real = RealTaskbar();
        return real == 0 ? 0 : SendMessage(real, message, wParam, lParam);
    }

    /// Requests to reserve a screen edge arrive here too. The answer goes back through memory shared with this
    /// process only, so the request is made again to the real taskbar and its answer copied back.
    private nint PassOnEdgeRequest(EdgeMessage request)
    {
        var asked = request.Data;
        var data = new EdgeData
        {
            Size = (uint)Marshal.SizeOf<EdgeData>(),
            Window = (nint)asked.Window,
            Callback = asked.Callback,
            Edge = asked.Edge,
            Bounds = asked.Bounds,
            Param = (nint)asked.Param,
        };
        Native.SetWindowPos(_window, Native.Bottom, 0, 0, 0, 0, Native.NoActivate | Native.NoMove | Native.NoSize);
        var result = Native.SHAppBarMessage(request.Message, ref data);
        StayInFront();
        if (request.Shared == 0) return result;
        var answer = SHLockShared(request.Shared, request.Process);
        if (answer == 0) return result;
        Marshal.StructureToPtr(data.Bounds, answer + (int)Marshal.OffsetOf<PackedEdgeData>(nameof(PackedEdgeData.Bounds)), false);
        SHUnlockShared(answer);
        return result;
    }

    private nint RealTaskbar()
    {
        nint found = 0;
        do found = FindWindowEx(0, found, TaskbarClass, null);
        while (found == _window);
        return found;
    }

    private void ReadIcon(CopyDataMessage message)
    {
        if (message.Kind != 1 || message.Size < Marshal.SizeOf<TrayMessage>()) return;
        var data = Marshal.PtrToStructure<TrayMessage>(message.Data);
        if (data.Signature != Signature) return;
        var key = (data.Flags & HasGuid) != 0 ? data.Guid.ToString() : $"{data.Window}:{data.Id}";
        // Windows' own volume, network and battery icons are already in the dock.
        if (key.StartsWith("7820ae7", StringComparison.OrdinalIgnoreCase)) return;

        if (data.Message == Delete)
        {
            if (_icons.Remove(key)) Changed?.Invoke();
            return;
        }
        if (data.Message is not (Add or Modify or SetVersion)) return;
        if (!_icons.TryGetValue(key, out var icon))
        {
            if (data.Message == SetVersion) return;
            icon = new TrayIcon(key, (nint)data.Window, data.Id, 0, 0, "", null, false);
        }
        if (data.Message == SetVersion) icon = icon with { Version = data.Version };
        else
        {
            icon = icon with { Window = (nint)data.Window, Id = data.Id };
            if ((data.Flags & HasCallback) != 0) icon = icon with { Callback = data.Callback };
            if ((data.Flags & HasIcon) != 0) icon = icon with { Image = Native.CopyIcon((nint)data.Icon) ?? icon.Image };
            if ((data.Flags & HasTip) != 0) icon = icon with { Tip = data.Tip };
            if ((data.Flags & HasState) != 0 && (data.StateMask & 1) != 0) icon = icon with { Hidden = (data.State & 1) != 0 };
        }
        _icons[key] = icon;
        Changed?.Invoke();
    }

    private delegate nint WindowProcedure(nint hwnd, uint message, nint wParam, nint lParam);

    [StructLayout(LayoutKind.Sequential)]
    private struct CopyDataMessage { public nint Kind; public int Size; public nint Data; }

    // The same layout for 32-bit and 64-bit apps, so the window handle is always 32 bits.
    [StructLayout(LayoutKind.Sequential)]
    private struct PackedEdgeData { public uint Size, Window, Callback, Edge; public NativeRect Bounds; public long Param; }

    [StructLayout(LayoutKind.Sequential)]
    private struct EdgeMessage { public PackedEdgeData Data; public uint Message; public nint Shared; public uint Process; }

    [StructLayout(LayoutKind.Sequential, CharSet = CharSet.Unicode)]
    private struct TrayMessage
    {
        public uint Signature, Message, Size, Window, Id, Flags, Callback, Icon;
        [MarshalAs(UnmanagedType.ByValTStr, SizeConst = 128)] public string Tip;
        public uint State, StateMask;
        [MarshalAs(UnmanagedType.ByValTStr, SizeConst = 256)] public string Info;
        public uint Version;
        [MarshalAs(UnmanagedType.ByValTStr, SizeConst = 64)] public string InfoTitle;
        public uint InfoFlags;
        public Guid Guid;
    }

    [StructLayout(LayoutKind.Sequential, CharSet = CharSet.Unicode)]
    private struct WindowClass
    {
        public uint Style;
        public nint Procedure;
        public int ClassExtra, WindowExtra;
        public nint Instance, Icon, Cursor, Background;
        public string? Menu;
        public string Name;
    }

    [DllImport("user32.dll", CharSet = CharSet.Unicode, SetLastError = true)] private static extern ushort RegisterClass(ref WindowClass windowClass);
    [DllImport("user32.dll", CharSet = CharSet.Unicode, SetLastError = true)] private static extern nint CreateWindowEx(uint exStyle, string className, string title, uint style, int x, int y, int width, int height, nint parent, nint menu, nint instance, nint param);
    [DllImport("user32.dll", EntryPoint = "DefWindowProcW")] private static extern nint DefWindowProc(nint hwnd, uint message, nint wParam, nint lParam);
    [DllImport("shlwapi.dll", EntryPoint = "#8")] private static extern nint SHLockShared(nint handle, uint process);
    [DllImport("shlwapi.dll", EntryPoint = "#9")] private static extern bool SHUnlockShared(nint data);
    [DllImport("user32.dll")] private static extern bool DestroyWindow(nint hwnd);
    [DllImport("user32.dll")] private static extern bool IsWindow(nint hwnd);
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] private static extern nint FindWindowEx(nint parent, nint after, string className, string? title);
    [DllImport("user32.dll", EntryPoint = "SendMessageW")] private static extern nint SendMessage(nint hwnd, uint message, nint wParam, nint lParam);
    [DllImport("user32.dll", EntryPoint = "SendNotifyMessageW")] private static extern bool SendNotifyMessage(nint hwnd, uint message, nint wParam, nint lParam);
    [DllImport("user32.dll")] private static extern uint GetWindowThreadProcessId(nint hwnd, out uint process);
    [DllImport("user32.dll")] private static extern bool AllowSetForegroundWindow(uint process);
    [DllImport("kernel32.dll", CharSet = CharSet.Unicode)] private static extern nint GetModuleHandle(string? name);
}
