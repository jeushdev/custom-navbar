using System.Runtime.InteropServices;

namespace CustomDock;

/// Opens the dock's Start panel when the Windows key is pressed on its own, and passes keys on to the window switcher.
/// Shortcuts such as Win+E keep working. Windows offers no other way than to be asked about every key, so this only
/// compares each one with the few it needs and stores nothing. If the dock isn't running or hangs, the keys do what
/// Windows does with them.
public sealed class StartKey
{
    private const int KeyboardHook = 13, LeftWindows = 0x5B, RightWindows = 0x5C, Shift = 0x10, Control = 0x11, Alt = 0x12;
    private const uint AltHeld = 0x20, Released = 0x80;

    private readonly HookCallback _callback; // Windows calls this, so it must not be garbage collected.
    private readonly Func<bool> _canOpen;
    private readonly Action _open;
    private readonly SwitchKeys _switchKeys;
    private bool _down, _alone;

    /// All are called on a thread of their own.
    public StartKey(Func<bool> canOpen, Action open, SwitchKeys switchKeys)
    {
        (_canOpen, _open, _switchKeys, _callback) = (canOpen, open, switchKeys, OnKey);
        new Thread(Run) { IsBackground = true, Priority = ThreadPriority.Highest }.Start(); // Every key press waits for it.
    }

    private void Run()
    {
        SetWindowsHookEx(KeyboardHook, _callback, GetModuleHandle(null), 0);
        while (GetMessage(out _, 0, 0, 0) > 0) { }
    }

    private nint OnKey(int code, nint message, ref KeyInfo key)
    {
        if (code == 0 && key.Extra != Native.OwnInput)
        {
            if (_switchKeys.Keeps(key.Key, (key.Flags & Released) != 0, (key.Flags & AltHeld) != 0, IsDown(Shift), IsDown(Control)))
            {
                _alone = false;
                return 1;
            }
            var isWindowsKey = key.Key is LeftWindows or RightWindows;
            if ((key.Flags & Released) == 0)
            {
                if (!isWindowsKey) _alone = false;
                else if (!_down) (_down, _alone) = (true, !IsModifierDown());
            }
            else if (isWindowsKey)
            {
                _down = false;
                if (_alone && _canOpen())
                {
                    Native.PressKey(Native.UnusedKey); // Windows then takes it for a shortcut, and leaves its own Start menu closed.
                    _open();
                }
            }
        }
        return CallNextHookEx(0, code, message, ref key);
    }

    private static bool IsModifierDown() => IsDown(Shift) || IsDown(Control) || IsDown(Alt);
    private static bool IsDown(int key) => GetAsyncKeyState(key) < 0;

    private delegate nint HookCallback(int code, nint message, ref KeyInfo key);

    [StructLayout(LayoutKind.Sequential)] private struct KeyInfo { public int Key, Scan; public uint Flags, Time; public nuint Extra; }
    [StructLayout(LayoutKind.Sequential)] private struct Message { public nint Window; public uint Kind; public nint W, L; public uint Time; public int X, Y; }

    [DllImport("user32.dll")] private static extern nint SetWindowsHookEx(int kind, HookCallback callback, nint module, uint thread);
    [DllImport("user32.dll")] private static extern nint CallNextHookEx(nint hook, int code, nint message, ref KeyInfo key);
    [DllImport("user32.dll")] private static extern int GetMessage(out Message message, nint hwnd, uint first, uint last);
    [DllImport("user32.dll")] private static extern short GetAsyncKeyState(int key);
    [DllImport("kernel32.dll", CharSet = CharSet.Unicode)] private static extern nint GetModuleHandle(string? name);
}
