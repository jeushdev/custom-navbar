using System.Runtime.InteropServices;

namespace CustomDock;

/// Lists the open windows, the last used one first. The order they are stacked in is not enough, because windows that
/// stay on top come first there and minimized ones last. Must be made on a thread with a message loop.
public sealed class RecentWindows
{
    private readonly EventCallback _callback; // Windows calls this, so it must not be garbage collected.
    private readonly List<nint> _used = [];

    public RecentWindows()
    {
        _callback = (_, _, window, _, _, _, _) => Use(window);
        const uint foregroundChanged = 3;
        SetWinEventHook(foregroundChanged, foregroundChanged, 0, _callback, 0, 0, 0);
        Use(Native.GetForegroundWindow());
    }

    public List<nint> List()
    {
        var open = Native.TaskbarWindows();
        _used.RemoveAll(window => !open.Contains(window));
        return [.. _used, .. open.Except(_used)];
    }

    private void Use(nint window)
    {
        _used.Remove(window);
        _used.Insert(0, window);
    }

    private delegate void EventCallback(nint hook, uint kind, nint window, int item, int child, uint thread, uint time);
    [DllImport("user32.dll")] private static extern nint SetWinEventHook(uint first, uint last, nint module, EventCallback callback, uint process, uint thread, uint flags);
}
