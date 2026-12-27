using System.Diagnostics;
using System.Windows;
using System.Windows.Controls;
using System.Windows.Interop;
using System.Windows.Media;
using System.Windows.Media.Imaging;
using System.Windows.Threading;

namespace CustomDock;

/// The scenery on and above the dock. Clicks go through it.
public sealed class SceneWindow : Window
{
    private readonly Image _image = new() { Stretch = Stretch.Fill };
    private static readonly TimeSpan GrowTime = TimeSpan.FromSeconds(1.8), GrowStep = TimeSpan.FromMilliseconds(33), ParticleStep = TimeSpan.FromMilliseconds(80);

    private readonly DispatcherTimer _timer = new(DispatcherPriority.Background);
    private Scene? _scene;
    private WriteableBitmap? _bitmap;
    private bool _isMoving, _isCalm;
    private double _growth; // From 0 for nothing to 1 for all of the scenery.
    private long _lastStep, _lastParticleStep;

    public SceneWindow(string title)
    {
        Title = title;
        WindowStyle = WindowStyle.None;
        ResizeMode = ResizeMode.NoResize;
        AllowsTransparency = true;
        Background = Brushes.Transparent;
        ShowInTaskbar = false;
        ShowActivated = false;
        Topmost = true;
        IsHitTestVisible = false;
        RenderOptions.SetBitmapScalingMode(_image, BitmapScalingMode.NearestNeighbor);
        Content = _image;
        SourceInitialized += (_, _) => Native.MakeOverlay(Handle, clickThrough: true);
        _timer.Tick += (_, _) => Step();
    }

    public nint Handle => new WindowInteropHelper(this).Handle;

    public void SetScene(Scene scene, int cell)
    {
        _scene = scene;
        _bitmap = new WriteableBitmap(scene.Width, scene.Height, 96, 96, PixelFormats.Bgra32, null);
        _image.Source = _bitmap;
        Draw();
        Native.SetWindowPos(Handle, 0, 0, 0, scene.Width * cell, scene.Height * cell, Native.NoActivate | Native.KeepOrder | Native.NoMove);
    }

    /// Lets the scenery grow and the snow or petals fall. Both wait while the dock slides, to keep the slide smooth.
    public bool IsMoving
    {
        set
        {
            _isMoving = value;
            UpdateTimer();
        }
    }

    /// Shows the scenery without snow, fireflies or petals, so nothing moves in front of an app. Scenery that is still
    /// growing does finish.
    public bool IsCalm
    {
        get => _isCalm;
        set
        {
            _isCalm = value;
            Draw();
            UpdateTimer();
        }
    }

    /// Starts over from nothing, unless this is over an app: then all of it is there at once.
    public void Regrow() => SetGrowth(_isCalm ? 1 : 0);

    /// Empties it, to grow once it is known where the dock lands.
    public void Clear() => SetGrowth(0);

    public void FinishGrowing() => SetGrowth(1);

    private void SetGrowth(double growth)
    {
        _growth = SystemParameters.ClientAreaAnimation ? growth : 1;
        Draw();
        UpdateTimer();
    }

    private void Step()
    {
        var now = Stopwatch.GetTimestamp();
        const double firstSeen = 0.1; // Before this there is hardly anything to see.
        _growth = Math.Clamp(_growth + Stopwatch.GetElapsedTime(_lastStep, now) / GrowTime, firstSeen, 1);
        _lastStep = now;
        var moveParticles = Stopwatch.GetElapsedTime(_lastParticleStep, now) >= ParticleStep * 0.9;
        if (moveParticles) _lastParticleStep = now;
        Draw(moveParticles);
        if (_growth == 1) UpdateTimer();
    }

    private void Draw(bool moveParticles = false) => _scene?.Draw(_bitmap!, _growth, withParticles: !_isCalm, moveParticles);

    private void UpdateTimer()
    {
        var moves = _isMoving && (_growth < 1 || !_isCalm) && SystemParameters.ClientAreaAnimation;
        _timer.Interval = _growth < 1 ? GrowStep : ParticleStep;
        if (moves && !_timer.IsEnabled) _lastStep = Stopwatch.GetTimestamp();
        _timer.IsEnabled = moves;
    }
}
