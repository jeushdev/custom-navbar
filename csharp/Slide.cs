using System.Diagnostics;
using System.Runtime.InteropServices;
using System.Windows;
using System.Windows.Interop;

namespace CustomDock;

public readonly record struct MovingPart(nint Window, int X, int Y);

/// Moves a group of windows together: off the screen and back, and pulled away from their place by the mouse as if on a
/// rubber band. It runs on its own thread, one step for each screen refresh, so work in the dock cannot make it stutter.
public sealed class Slide
{
    private static readonly TimeSpan ShowTime = TimeSpan.FromMilliseconds(420), HideTime = TimeSpan.FromMilliseconds(300);
    // How hard the band pulls and how soon it stops swinging: while held, crossing to another edge, and after letting go.
    private const double HeldPull = 400, HeldBrake = 38, FreePull = 260, FreeBrake = 15;

    private readonly object _lock = new();
    private readonly AutoResetEvent _wake = new(false);
    private MovingPart[] _parts = [];
    private int _distanceX, _distanceY;
    private double _hidden, _from; // 0 is in place, 1 is off the screen.
    private bool _show = true;
    private long _start;
    private Func<(double X, double Y)>? _hold;
    private double _springX, _springY, _speedX, _speedY; // Swings back to 0.
    private double _pullSpeedX, _pullSpeedY;
    private double _pullX, _pullY; // Pixels away from its place: where it is held, plus the spring.
    private double _heldX, _heldY, _heldSpeedX, _heldSpeedY; // Where it is held, evened out.
    private int _changes;
    private volatile bool _moving;

    public Slide() => new Thread(Run) { IsBackground = true, Priority = ThreadPriority.AboveNormal }.Start();

    /// Raised on the slide's own thread once nothing moves anymore, with whether the windows are showing.
    public event Action<bool>? Finished;

    public bool IsMoving => _moving;

    /// Sets where the windows belong when showing, and how far they go to hide. If this is a new place for them, the
    /// jump says how far they came from, and they spring across.
    public void SetPlace(MovingPart[] parts, int distanceX, int distanceY, double jumpX = 0, double jumpY = 0)
    {
        lock (_lock)
        {
            _changes++;
            (_parts, _distanceX, _distanceY) = (parts, distanceX, distanceY);
            (_springX, _springY, _pullX, _pullY) = (_springX + jumpX, _springY + jumpY, _pullX + jumpX, _pullY + jumpY);
            Place(Positions());
        }
    }

    public void Start(bool show)
    {
        lock (_lock)
        {
            (_show, _from, _start) = (show, _hidden, Stopwatch.GetTimestamp());
            Wake();
        }
    }

    /// Holds the windows as far from their place as the given function says. It is asked on the slide's own thread right
    /// before each step, so the windows follow the mouse directly, however busy the dock is. From wherever they are now,
    /// they spring to there.
    public void Hold(Func<(double X, double Y)> where)
    {
        lock (_lock)
        {
            var (x, y) = where();
            (_hold, _heldX, _heldY, _springX, _springY) = (where, x, y, _pullX - x, _pullY - y);
            Wake();
        }
    }

    /// Lets the windows spring back, starting at the speed they have.
    public void LetGo()
    {
        lock (_lock)
        {
            (_hold, _springX, _springY, _speedX, _speedY) = (null, _pullX, _pullY, _pullSpeedX, _pullSpeedY);
            Wake();
        }
    }

    private void Wake()
    {
        _changes++;
        _moving = true;
        _wake.Set();
    }

    /// Tells WPF where the slide left its windows. Otherwise its next redraw puts them back where it last knew them.
    /// Windows only reports real moves, hence the step of one pixel. Call it on the windows' own thread.
    public void Settle()
    {
        lock (_lock)
        {
            if (_moving) return;
            Place(Positions(extra: 1));
            Place(Positions());
        }
    }

    /// WPF redraws a layered window each time it moves, which is too slow for every frame, so it only hears of new sizes.
    public void QuietMoves(HwndSource source) => source.AddHook((nint _, int message, nint _, nint details, ref bool handled) =>
    {
        const int positionChanging = 0x46, positionChanged = 0x47;
        if (_moving && message is (positionChanging or positionChanged)
            && (Marshal.PtrToStructure<PositionChange>(details).Flags & Native.NoSize) != 0) handled = true;
        return 0;
    });

    private void Run()
    {
        while (_wake.WaitOne())
        {
            var show = false;
            var last = Stopwatch.GetTimestamp();
            for (var atRest = false; !atRest;)
            {
                DwmFlush(); // Waits for the next screen refresh.
                var now = Stopwatch.GetTimestamp();
                var seconds = Math.Min(0.05, Stopwatch.GetElapsedTime(last, now).TotalSeconds);
                last = now;
                MovingPart[] positions;
                int changes;
                lock (_lock)
                {
                    (show, changes) = (_show, _changes);
                    var animate = SystemParameters.ClientAreaAnimation;
                    var done = animate ? Math.Min(1, Stopwatch.GetElapsedTime(_start) / (show ? ShowTime : HideTime)) : 1;
                    _hidden = show ? _from * (1 - PopUp(done)) : _from + (1 - _from) * done * done * done;
                    var springs = animate && Spring(seconds);
                    if (!springs) (_springX, _springY, _speedX, _speedY) = (0, 0, 0, 0);
                    Pull(seconds);
                    positions = Positions();
                    atRest = done >= 1 && !springs && _hold is null;
                }
                Place(positions); // Waits for the windows' own thread, which may itself be waiting for the lock.
                lock (_lock)
                {
                    atRest &= changes == _changes;
                    if (atRest) _moving = false;
                }
            }
            Finished?.Invoke(show);
        }
    }

    /// Moves the spring a little further. Returns whether it still moves.
    private bool Spring(double seconds)
    {
        const int steps = 8; // Small steps keep it from shaking itself apart after a slow frame.
        var (pull, brake) = _hold is null ? (FreePull, FreeBrake) : (HeldPull, HeldBrake);
        for (var i = 0; i < steps; i++)
        {
            _speedX -= (pull * _springX + brake * _speedX) * seconds / steps;
            _speedY -= (pull * _springY + brake * _speedY) * seconds / steps;
            _springX += _speedX * seconds / steps;
            _springY += _speedY * seconds / steps;
        }
        const double still = 1, slow = 20;
        return Math.Abs(_springX) > still || Math.Abs(_springY) > still || Math.Abs(_speedX) > slow || Math.Abs(_speedY) > slow;
    }

    private void Pull(double seconds)
    {
        var (x, y) = _hold?.Invoke() ?? (0, 0);
        if (_hold is null) (_heldX, _heldY, _heldSpeedX, _heldSpeedY) = (0, 0, 0, 0);
        else if (seconds > 0)
        {
            Follow(ref _heldX, ref _heldSpeedX, x, seconds);
            Follow(ref _heldY, ref _heldSpeedY, y, seconds);
        }
        (x, y) = (_heldX + _springX, _heldY + _springY);
        if (seconds > 0)
        {
            _pullSpeedX += ((x - _pullX) / seconds - _pullSpeedX) * 0.4;
            _pullSpeedY += ((y - _pullY) / seconds - _pullSpeedY) * 0.4;
        }
        (_pullX, _pullY) = (x, y);
    }

    /// The mouse reports unevenly. Expecting it to go on at its speed, and correcting that a little at each step, evens
    /// it out without falling behind.
    private static void Follow(ref double held, ref double speed, double mouse, double seconds)
    {
        const double correctPlace = 0.5, correctSpeed = 0.15;
        var off = mouse - (held + speed * seconds);
        held = mouse - off * (1 - correctPlace);
        speed += off / seconds * correctSpeed;
    }

    private MovingPart[] Positions(int extra = 0)
    {
        var x = (int)Math.Round(_hidden * _distanceX + _pullX);
        var y = (int)Math.Round(_hidden * _distanceY + _pullY) + extra;
        return [.. _parts.Select(part => new MovingPart(part.Window, part.X + x, part.Y + y))];
    }

    /// Moves all windows at once, so they are never seen apart.
    private static void Place(MovingPart[] positions)
    {
        var batch = BeginDeferWindowPos(positions.Length);
        foreach (var part in positions)
            batch = DeferWindowPos(batch, part.Window, 0, part.X, part.Y, 0, 0, Native.NoActivate | Native.KeepOrder | Native.NoSize);
        EndDeferWindowPos(batch);
    }

    /// Rises quickly, goes slightly past its place, and settles back.
    private static double PopUp(double t)
    {
        const double overshoot = 0.9;
        return 1 + (overshoot + 1) * Math.Pow(t - 1, 3) + overshoot * Math.Pow(t - 1, 2);
    }

    [StructLayout(LayoutKind.Sequential)] private struct PositionChange { public nint Window, After; public int X, Y, Width, Height; public uint Flags; }

    [DllImport("dwmapi.dll")] private static extern int DwmFlush();
    [DllImport("user32.dll")] private static extern nint BeginDeferWindowPos(int count);
    [DllImport("user32.dll")] private static extern nint DeferWindowPos(nint batch, nint hwnd, nint after, int x, int y, int width, int height, uint flags);
    [DllImport("user32.dll")] private static extern bool EndDeferWindowPos(nint batch);
}
