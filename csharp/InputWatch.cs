using System.Runtime.InteropServices;

namespace CustomDock;

/// Notices a click, a scroll or typing, without ever learning which key was pressed: Windows only says when the last
/// input was. Input that leaves the mouse where it is wasn't a mouse move.
public sealed class InputWatch
{
    private static readonly int[] MouseButtons = [1, 2, 4];

    private uint _lastInput;
    private (int X, int Y) _lastPosition;

    /// Whether the person clicked, scrolled or typed since the previous call.
    public bool HasActed((int X, int Y) mouse)
    {
        var clicked = false;
        foreach (var button in MouseButtons) clicked |= GetAsyncKeyState(button) != 0; // Held now, or pressed since the last call.

        var info = new LastInput { Size = (uint)Marshal.SizeOf<LastInput>() };
        GetLastInputInfo(ref info);
        // Pushing the mouse against the side of the screen is input too, but doesn't move it.
        var atSide = mouse.X <= 0 || mouse.Y <= 0 || mouse.X >= ScreenWatch.ScreenRight - 1 || mouse.Y >= ScreenWatch.ScreenBottom - 1;
        var withoutMoving = info.Time != _lastInput && mouse == _lastPosition && !atSide;

        (_lastInput, _lastPosition) = (info.Time, mouse);
        return clicked || withoutMoving;
    }

    [StructLayout(LayoutKind.Sequential)] private struct LastInput { public uint Size, Time; }
    [DllImport("user32.dll")] private static extern bool GetLastInputInfo(ref LastInput info);
    [DllImport("user32.dll")] private static extern short GetAsyncKeyState(int key);
}
