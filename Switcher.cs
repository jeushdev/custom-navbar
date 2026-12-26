using System.Runtime.InteropServices;
using System.Windows;
using System.Windows.Input;
using System.Windows.Interop;
using System.Windows.Media;
using System.Windows.Threading;

namespace CustomDock;

/// The dock's own Alt+Tab. Switching never waits for what is on the screen, and a quick tap shows nothing at all.
public sealed class Switcher : Window
{
    private static readonly TimeSpan QuickTap = TimeSpan.FromMilliseconds(120);
    /// Windows moves the live pictures at once, but shows what WPF draws up to this many frames later.
    private const int MostLag = 4;

    private readonly Func<IEnumerable<nint>> _windows;
    private readonly Func<nint, ImageSource?> _iconOf;
    private readonly Func<SceneKind> _kind;
    private readonly DispatcherTimer _reveal = new(DispatcherPriority.Send) { Interval = QuickTap };
    private readonly DispatcherTimer _altWatch = new() { Interval = TimeSpan.FromMilliseconds(100) };
    private readonly Dictionary<Sign, LivePicture> _pictures = [];
    private readonly Dictionary<Sign, int> _framesWithStill = [];
    private readonly Queue<Dictionary<Sign, Rect>> _places = [];
    private SwitchScene _scene = new Trail();
    private List<Sign> _signs = [];
    private int _chosen;
    private int _stillFrames;
    private bool _drawing;
    private Point? _mouse;
    private TimeSpan _lastFrame;

    /// The windows come with the last used one first. The scene is the one the dock shows.
    public Switcher(Func<IEnumerable<nint>> windows, Func<nint, ImageSource?> iconOf, Func<SceneKind> kind)
    {
        (_windows, _iconOf, _kind) = (windows, iconOf, kind);
        Title = "Custom Dock window switcher";
        WindowStyle = WindowStyle.None;
        ResizeMode = ResizeMode.NoResize;
        Background = Brushes.Transparent;
        ShowInTaskbar = false;
        ShowActivated = false;
        Topmost = true;
        Left = Top = -32000; // Out of sight while it is made.
        Width = Height = 100;
        Content = _scene;
        SourceInitialized += (_, _) =>
        {
            ((HwndSource)PresentationSource.FromVisual(this)).CompositionTarget.BackgroundColor = Colors.Transparent;
            Native.MakeTransparent(Handle);
            Native.MakeOverlay(Handle, clickThrough: false);
        };
        _reveal.Tick += (_, _) => Reveal();
        _altWatch.Tick += (_, _) => // Windows can swallow the release of Alt, for example when it asks for permission.
        {
            if (!IsAltDown()) Finish(true);
        };
        Show();
        Native.SetVisible(Handle, false);
    }

    private nint Handle => new WindowInteropHelper(this).Handle;
    private bool IsOpen => _signs.Count > 0;
    /// Where the switcher goes, in screen pixels. Tests put it elsewhere.
    public Func<NativeRect> Screen { get; init; } = () => ScreenWatch.Screen;
    public Func<bool> IsAltDown { get; init; } = () => GetAsyncKeyState(0x12) < 0;

    /// Moves the choice on, or back if negative. The first step opens the switcher.
    public void Step(int by)
    {
        if (!IsOpen)
        {
            _signs = [.. _windows().Select(window => new Sign(window, Native.GetTitle(window), _iconOf(window))).Where(s => s.Title.Length > 0)];
            if (!IsOpen) return;
            // From the desktop, the first step goes to the last used window instead of the one before it.
            _chosen = by > 0 && _signs[0].Window != Native.GetForegroundWindow() ? -1 : 0;
            _reveal.Start();
            _altWatch.Start();
        }
        Choose((_chosen + by + _signs.Count) % _signs.Count);
    }

    /// Closes the switcher, and goes to the chosen window unless it was cancelled.
    public void Finish(bool switchTo)
    {
        if (!IsOpen) return;
        var window = _signs[_chosen].Window;
        Dismiss();
        if (!switchTo) return;
        Native.ShowWindow(window);
        Native.TakeFocus(window);
    }

    private void Choose(int index)
    {
        _chosen = index;
        if (_reveal.IsEnabled) return;
        _scene.Choose(index);
        StartDrawing();
    }

    private void Reveal()
    {
        _reveal.Stop();
        var screen = Screen();
        // A window as large as the screen makes Windows think that an app went full screen, so it is one pixel short.
        Native.SetWindowPos(Handle, Native.Topmost, screen.Left, screen.Top, screen.Right - screen.Left, screen.Bottom - screen.Top - 1, Native.NoActivate);
        foreach (var sign in _signs)
        {
            _pictures[sign] = new LivePicture(Handle, sign.Window);
            sign.HasPicture = _pictures[sign].IsUsable && !Native.IsMinimized(sign.Window);
            if (sign.HasPicture) TakeStill(sign);
        }
        _mouse = null;
        _places.Clear();
        _scene = _kind() switch
        {
            SceneKind.CherryBlossom => _scene as Branch ?? new Branch(),
            SceneKind.Grass => _scene as Train ?? new Train(),
            _ => _scene as Trail ?? new Trail(),
        };
        Content = _scene;
        UpdateLayout(); // The signs need the new size for their places.
        _scene.Reset(_signs, _chosen);
        Native.SetVisible(Handle, true);
        StartDrawing();
    }

    private async void TakeStill(Sign sign)
    {
        var toPixels = _scene.Zoom * VisualTreeHelper.GetDpi(this).DpiScaleX;
        var still = await Snapshot.TakeAsync(sign.Window, new(SwitchScene.LargestPicture.Width * toPixels, SwitchScene.LargestPicture.Height * toPixels));
        if (still == null || !_pictures.ContainsKey(sign)) return; // It may have closed by now.
        sign.Still = still;
        _framesWithStill[sign] = 0;
        StartDrawing();
    }

    private void Dismiss()
    {
        _reveal.Stop();
        _altWatch.Stop();
        _signs = [];
        foreach (var picture in _pictures.Values) picture.Dispose();
        _pictures.Clear();
        _framesWithStill.Clear();
        _scene.Reset([], 0);
        Native.SetVisible(Handle, false);
    }

    private void StartDrawing()
    {
        _stillFrames = 0;
        if (_drawing) return;
        _drawing = true;
        _lastFrame = TimeSpan.Zero;
        CompositionTarget.Rendering += OnFrame;
    }

    private void OnFrame(object? sender, EventArgs e)
    {
        var now = ((RenderingEventArgs)e).RenderingTime;
        if (now == _lastFrame) return; // WPF sometimes asks twice for the same frame.
        var seconds = _lastFrame == TimeSpan.Zero ? 1 / 60.0 : (now - _lastFrame).TotalSeconds;
        _lastFrame = now;
        var toPixels = Matrix.Identity;
        toPixels.Scale(_scene.Zoom * VisualTreeHelper.GetDpi(this).DpiScaleX, _scene.Zoom * VisualTreeHelper.GetDpi(this).DpiScaleX);
        var isMoving = IsOpen && _scene.Advance(seconds, SystemParameters.ClientAreaAnimation);
        _places.Enqueue(_signs.ToDictionary(s => s, s => s.Picture));
        if (_places.Count > MostLag) _places.Dequeue();
        foreach (var (sign, picture) in _pictures)
        {
            if (!sign.HasPicture) continue;
            if (_framesWithStill.TryGetValue(sign, out var frames)) _framesWithStill[sign] = ++frames;
            if (frames > MostLag)
            {
                // The still picture moves exactly with the sign. The live one takes over where nothing moves or is dimmed.
                var rests = _places.Count == MostLag && _places.All(places => places[sign] == sign.Picture);
                if (rests && sign.Light == 1) picture.Show(Rect.Transform(sign.Picture, toPixels), Rect.Transform(sign.Picture, toPixels), _scene.Presence);
                else picture.Hide();
                continue;
            }
            // Until there is a still picture: only where the sign was in all of these frames, so it never sticks out.
            var visible = _places.Select(places => places[sign]).Aggregate(Rect.Intersect);
            picture.Show(Rect.Transform(sign.Picture, toPixels), Rect.Transform(visible, toPixels), _scene.Presence * sign.Light);
        }
        _stillFrames = isMoving ? 0 : _stillFrames + 1;
        if (IsOpen && _stillFrames <= MostLag) return; // The pictures still have to catch up.
        _drawing = false;
        CompositionTarget.Rendering -= OnFrame;
    }

    protected override void OnMouseMove(MouseEventArgs e)
    {
        var position = e.GetPosition(_scene);
        var moved = _mouse is { } before && before != position; // It also reports the mouse when the window appears under it.
        _mouse = position;
        if (moved && _scene.PointingChooses && _scene.SignAt(position) is { } index) Choose(index);
    }

    protected override void OnMouseDown(MouseButtonEventArgs e)
    {
        var index = _scene.SignAt(e.GetPosition(_scene));
        if (index is { } i) _chosen = i;
        Finish(index != null);
    }

    [DllImport("user32.dll")] private static extern short GetAsyncKeyState(int key);
}
