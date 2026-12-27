using System.Diagnostics;
using System.Runtime.InteropServices;

namespace CustomDock;

/// Hides the Windows taskbar and brings it back. A small second process brings it back if the dock crashes or hangs.
public sealed class Taskbar(DockSettings settings)
{
    private const uint GetState = 4, SetState = 10;
    private const int AutoHide = 1, Hidden = 0, ShownWithoutFocus = 8;

    private Process? _guard;

    public void Hide()
    {
        // A value left here means the dock was cut off while the taskbar was hidden, so it still holds the person's own setting.
        settings.TaskbarStateBefore ??= (int)Send(GetState, 0);
        settings.HideTaskbar = true;
        settings.Save();
        if (_guard is null or { HasExited: true })
            _guard = Process.Start(new ProcessStartInfo(Environment.ProcessPath!, ["--guard", $"{Environment.ProcessId}"]) { UseShellExecute = false });
        Send(SetState, AutoHide); // Gives the taskbar's space back to other windows.
        KeepHidden();
    }

    /// Windows shows the taskbar again on its own, for example when Explorer restarts.
    public static void KeepHidden()
    {
        foreach (var window in Windows())
            if (IsWindowVisible(window)) ShowWindow(window, Hidden);
    }

    public void Show(bool keepSetting)
    {
        if (!keepSetting) settings.HideTaskbar = false;
        Restore(settings);
        _guard?.Kill();
        _guard = null;
    }

    /// Waits for the dock to end, or for Ctrl+Alt+B to end it, then brings the taskbar back.
    public static void Guard(int dockId)
    {
        const uint controlAltNoRepeat = 0x4003, hotKeyMessage = 0x312, anyInput = 0x4FF, forever = 0xFFFFFFFF;
        try
        {
            using var dock = Process.GetProcessById(dockId);
            RegisterHotKey(0, 1, controlAltNoRepeat, 'B');
            nint[] handles = [dock.Handle];
            while (MsgWaitForMultipleObjects(1, handles, false, forever, anyInput) != 0)
                while (PeekMessage(out var message, 0, 0, 0, 1))
                    if (message.Kind == hotKeyMessage) dock.Kill();
        }
        catch (ArgumentException)
        {
            // The dock ended before this process started.
        }
        Restore(DockSettings.Load());
    }

    private static void Restore(DockSettings settings)
    {
        if (settings.TaskbarStateBefore is not { } before) return;
        foreach (var window in Windows()) ShowWindow(window, ShownWithoutFocus);
        Send(SetState, before);
        settings.TaskbarStateBefore = null;
        settings.Save();
    }

    private static nint Send(uint message, nint state)
    {
        var data = new EdgeData { Size = (uint)Marshal.SizeOf<EdgeData>(), Window = Windows().FirstOrDefault(), Param = state };
        return Native.SHAppBarMessage(message, ref data);
    }

    private static IEnumerable<nint> Windows()
    {
        foreach (var name in (string[])["Shell_TrayWnd", "Shell_SecondaryTrayWnd"])
            for (var window = FindWindowEx(0, 0, name, null); window != 0; window = FindWindowEx(0, window, name, null))
            {
                GetWindowThreadProcessId(window, out var process);
                if (process != Environment.ProcessId) yield return window; // The dock has a window of this class too.
            }
    }

    [StructLayout(LayoutKind.Sequential)]
    private struct Message { public nint Window; public uint Kind; public nint W, L; public uint Time; public int X, Y; }

    [DllImport("user32.dll")] private static extern bool ShowWindow(nint hwnd, int command);
    [DllImport("user32.dll")] private static extern bool IsWindowVisible(nint hwnd);
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] private static extern nint FindWindowEx(nint parent, nint after, string className, string? title);
    [DllImport("user32.dll")] private static extern uint GetWindowThreadProcessId(nint hwnd, out int process);
    [DllImport("user32.dll")] private static extern bool RegisterHotKey(nint hwnd, int id, uint modifiers, uint key);
    [DllImport("user32.dll")] private static extern uint MsgWaitForMultipleObjects(uint count, nint[] handles, bool all, uint timeout, uint wakeFor);
    [DllImport("user32.dll", EntryPoint = "PeekMessageW")] private static extern bool PeekMessage(out Message message, nint hwnd, uint first, uint last, uint remove);
}
