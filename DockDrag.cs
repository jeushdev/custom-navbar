using System.Windows;
using System.Windows.Controls.Primitives;
using System.Windows.Input;
using System.Windows.Media;

namespace CustomDock;

/// Lets the mouse pull the dock around. It follows with more and more resistance, and springs back when let go. Near
/// another side of the screen, that side becomes its place.
public sealed class DockDrag
{
    // Longer on a button, so an unsteady click still counts as a click.
    private const double DistanceToStart = 6, DistanceToStartOnButton = 18, SideZone = 90;

    private readonly FrameworkElement _dock;
    private readonly Slide _slide;
    private readonly Func<DockEdge> _edge;
    private readonly Action<DockEdge> _changeEdge;
    private readonly HashSet<DockEdge> _reachable = [];
    private (int X, int Y)? _pressed;
    private double _distanceToStart;

    public DockDrag(FrameworkElement dock, Slide slide, Func<DockEdge> edge, Action<DockEdge> changeEdge)
    {
        (_dock, _slide, _edge, _changeEdge) = (dock, slide, edge, changeEdge);
        dock.PreviewMouseLeftButtonDown += OnPress;
        dock.PreviewMouseMove += OnMove;
        dock.PreviewMouseLeftButtonUp += OnRelease;
        dock.LostMouseCapture += (_, _) => End();
    }

    public bool IsActive { get; private set; }

    public event Action? Started;

    private double Scale => VisualTreeHelper.GetDpi(_dock).DpiScaleY;

    private void OnPress(object sender, MouseButtonEventArgs e)
    {
        _pressed = Native.CursorPosition();
        _distanceToStart = DistanceToStart;
        for (var part = e.OriginalSource as DependencyObject; part != null && part != _dock; part = VisualTreeHelper.GetParent(part))
            if (part is ButtonBase) _distanceToStart = DistanceToStartOnButton;
        // A button keeps the mouse to itself while pressed. Elsewhere, a fast mouse would leave the dock unnoticed.
        if (_distanceToStart == DistanceToStart) _dock.CaptureMouse();
    }

    private void OnMove(object sender, MouseEventArgs e)
    {
        if (e.LeftButton != MouseButtonState.Pressed || _pressed is not { } pressed) return;
        var mouse = Native.CursorPosition();
        if (!IsActive)
        {
            if (Distance(mouse, pressed) < _distanceToStart * Scale) return;
            _reachable.Clear();
            Started?.Invoke();
            IsActive = true;
            _dock.CaptureMouse(); // Taken from the button, which then no longer counts as clicked.
            HoldFrom(mouse);
        }
        ChangeEdgeNear(mouse);
        e.Handled = true;
    }

    private void ChangeEdgeNear((int X, int Y) mouse)
    {
        var screen = ScreenWatch.Screen;
        var zone = SideZone * Scale;
        (DockEdge Edge, double Distance)[] sides =
        [
            (DockEdge.Bottom, screen.Bottom - 1 - mouse.Y), (DockEdge.Top, mouse.Y),
            (DockEdge.Left, mouse.X), (DockEdge.Right, screen.Right - 1 - mouse.X),
        ];
        foreach (var side in sides)
            if (side.Distance > zone) _reachable.Add(side.Edge); // Only coming near a side counts, not still being there.
        var nearest = sides.Where(s => s.Distance <= zone && s.Edge != _edge() && _reachable.Contains(s.Edge)).OrderBy(s => s.Distance).ToList();
        if (nearest.Count == 0) return;
        _reachable.Remove(_edge());
        _changeEdge(nearest[0].Edge);
        HoldFrom(mouse);
    }

    /// The dock follows the mouse from this point, and less the further it gets.
    private void HoldFrom((int X, int Y) anchor)
    {
        var scale = Scale;
        _slide.Hold(() =>
        {
            var mouse = Native.CursorPosition();
            var follow = 0.75 / (1 + Distance(mouse, anchor) / (1100 * scale));
            return ((mouse.X - anchor.X) * follow, (mouse.Y - anchor.Y) * follow);
        });
    }

    private void OnRelease(object sender, MouseButtonEventArgs e)
    {
        _pressed = null;
        e.Handled = IsActive;
        if (_dock.IsMouseCaptured) _dock.ReleaseMouseCapture();
    }

    private void End()
    {
        if (!IsActive || _dock.IsMouseCaptured) return;
        IsActive = false;
        _pressed = null;
        _slide.LetGo();
    }

    private static double Distance((int X, int Y) a, (int X, int Y) b) => Math.Sqrt(Math.Pow(a.X - b.X, 2) + Math.Pow(a.Y - b.Y, 2));
}
