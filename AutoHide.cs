using System.Windows.Threading;

namespace CustomDock;

/// Decides when the dock is needed: on the desktop, while nothing covers its place, or when the mouse asks for it at
/// the edge of the screen it is on.
public sealed class AutoHide
{
    private const int TicksAtBottomToShow = 1, TicksAtOtherEdgeToShow = 3, TicksUnneededToHide = 18, LongerTicks = 12;

    private readonly Func<DockEdge> _edge;
    private readonly Func<NativeRect> _place, _sceneryPlace;
    private readonly Func<bool> _menuOpen;
    private readonly DispatcherTimer _timer = new() { Interval = TimeSpan.FromMilliseconds(100) };
    private readonly InputWatch _input = new();
    private int _ticksAtEdge, _ticksUnneeded, _ticksToIgnoreUse;
    private long _lastUpdate;
    private bool _onDesktop, _sentAway, _isOverApp;

    public AutoHide(Func<DockEdge> edge, Func<NativeRect> place, Func<NativeRect> sceneryPlace, Func<bool> menuOpen)
    {
        _edge = edge;
        _place = place;
        _sceneryPlace = sceneryPlace;
        _menuOpen = menuOpen;
        _timer.Tick += (_, _) => Update();
        _timer.Start();
    }

    public event Action<bool>? Changed;

    /// The dock or its scenery came in front of an app, or no longer is.
    public event Action<bool>? OverAppChanged;

    public bool IsShown { get; private set; } = true;
    public bool FullScreen { get; set; }

    /// Whether the dock is running smoothly enough to answer. May be asked from any thread.
    public bool IsResponding => Environment.TickCount64 - Volatile.Read(ref _lastUpdate) < 1500;

    /// Stays about a second longer than usual, unless the app behind is used.
    public void LingerLonger() => _ticksUnneeded = -LongerTicks;

    private void Update()
    {
        Volatile.Write(ref _lastUpdate, Environment.TickCount64);
        var place = _place();
        var (x, y) = Native.CursorPosition();
        var edge = _edge();
        _ticksAtEdge = IsAtEdge(edge, place, x, y) ? _ticksAtEdge + 1 : 0;
        if (_ticksAtEdge == 0) _sentAway = false;
        var acted = _input.HasActed((x, y));
        var mouseOnDock = IsShown && IsOnDock(edge, place, x, y);
        // Start, search and the dock itself can take focus without the person leaving the desktop.
        var active = Native.GetForegroundWindow();
        if (Native.IsDesktop(active)) _onDesktop = true;
        else if (Native.IsTaskbarWindow(active)) _onDesktop = false;

        var fullScreen = FullScreen && !_onDesktop;
        var menuOpen = _menuOpen();
        var inUse = mouseOnDock || menuOpen;
        // A click on the dock or its menu can end just after the mouse left it or the menu closed.
        _ticksToIgnoreUse = menuOpen ? 3 : Math.Max(mouseOnDock ? 1 : 0, _ticksToIgnoreUse - 1);
        var free = _onDesktop || (!fullScreen && !Native.IsCovered(place));
        // Using the app behind the dock sends it away, until the mouse comes back to the edge.
        var sendAway = IsShown && !free && acted && !inUse && _ticksToIgnoreUse == 0 && Native.IsTaskbarWindow(active);
        if (sendAway) _sentAway = true;

        var needed = free || (!fullScreen && (inUse || (_ticksAtEdge >= (edge == DockEdge.Bottom ? TicksAtBottomToShow : TicksAtOtherEdgeToShow) && !_sentAway)));
        _ticksUnneeded = needed ? 0 : _ticksUnneeded + 1;

        var show = needed || (IsShown && !fullScreen && !sendAway && _ticksUnneeded < TicksUnneededToHide);
        if (show) SetOverApp(Native.IsCovered(_sceneryPlace()));
        if (show == IsShown) return;
        IsShown = show;
        Changed?.Invoke(show);
    }

    /// Apps have tabs, menus and scroll bars at the other edges, so there it takes a short wait right where the dock is.
    private static bool IsAtEdge(DockEdge edge, NativeRect place, int x, int y) => edge switch
    {
        DockEdge.Top => y <= 0 && x >= place.Left && x < place.Right,
        DockEdge.Left => x <= 0 && y >= place.Top && y < place.Bottom,
        DockEdge.Right => x >= ScreenWatch.ScreenRight - 1 && y >= place.Top && y < place.Bottom,
        _ => y >= ScreenWatch.ScreenBottom - 1,
    };

    /// Includes the gap between the dock and the edge.
    private static bool IsOnDock(DockEdge edge, NativeRect place, int x, int y) =>
        (x >= place.Left || edge == DockEdge.Left) && (x < place.Right || edge == DockEdge.Right)
        && (y >= place.Top || edge == DockEdge.Top) && (y < place.Bottom || edge == DockEdge.Bottom);

    private void SetOverApp(bool overApp)
    {
        if (overApp == _isOverApp) return;
        _isOverApp = overApp;
        OverAppChanged?.Invoke(overApp);
    }
}
