using System.Collections.ObjectModel;
using System.Windows;
using System.Windows.Controls;
using System.Windows.Controls.Primitives;
using System.Windows.Input;
using System.Windows.Interop;
using System.Windows.Media;
using System.Windows.Threading;

namespace CustomDock;

public partial class DockWindow : Window
{
    private const double DockThickness = 44, GapToEdge = 8, CornerRadius = 14;

    private readonly DockSettings _settings = DockSettings.Load();
    private readonly Taskbar _taskbar;
    private readonly Apps _apps = new();
    private readonly MediaControls _media = new();
    private readonly ObservableCollection<DockItem> _items = [];
    private readonly GlassWindow _glass = new("Custom Dock glass");
    private readonly SceneWindow _scenery = new("Custom Dock scenery");
    private readonly Slide _slide = new();
    private readonly DispatcherTimer _timer = new() { Interval = TimeSpan.FromSeconds(1) };
    private Dictionary<string, List<OpenWindow>> _windows = [];
    private TrayIcons? _tray;
    private StartPanel? _panel;
    private StartKey? _startKey;
    private ScreenWatch? _screen;
    private AutoHide? _autoHide;
    private DockDrag? _drag;
    private Scene? _scene;
    private bool _placeAfterSlide, _sceneryAway, _isAway;
    private ContextMenu? _menu;
    private NativeRect _place; // Where the dock is when it is showing.
    private nint _handle, _lastActive;
    private bool _refreshing;

    public DockWindow()
    {
        InitializeComponent();
        _taskbar = new Taskbar(_settings);
        Application.Current.SessionEnding += (_, _) => _taskbar.Show(keepSetting: true);
        AppList.ItemsSource = _items;
        SourceInitialized += OnSourceInitialized;
        Deactivated += (_, _) => TrayPopup.IsOpen = false;
        _timer.Tick += async (_, _) => await RefreshAsync();
    }

    private double Scale => VisualTreeHelper.GetDpi(this).DpiScaleY;
    private int Cell => (int)Math.Round(3 * Scale);

    private async void OnSourceInitialized(object? sender, EventArgs e)
    {
        var source = (HwndSource)PresentationSource.FromVisual(this);
        _handle = source.Handle;
        source.CompositionTarget.BackgroundColor = Colors.Transparent;
        Native.MakeTransparent(_handle);
        Native.MakeOverlay(_handle, clickThrough: false);
        _scenery.Show();
        new WindowInteropHelper(this).Owner = _glass.Handle; // Keeps the dock above its glass, and the scenery above both.
        new WindowInteropHelper(_scenery).Owner = _handle;

        _screen = new ScreenWatch(source);
        _screen.Changed += PlaceDock;
        ArrangeForEdge();
        PlaceDock();
        SetVisible(true);
        _scenery.IsMoving = true;

        _autoHide = new AutoHide(() => _settings.Edge, () => _place, SceneryPlace, () => _drag?.IsActive == true || TrayPopup.IsOpen || _menu?.IsOpen == true || _panel?.IsOpen == true);
        _screen.FullScreenChanged += fullScreen => _autoHide.FullScreen = fullScreen;
        _autoHide.Changed += StartSlide;
        _autoHide.OverAppChanged += overApp => _scenery.IsCalm = overApp;
        _slide.Finished += shown => Dispatcher.BeginInvoke(() => OnSlideFinished(shown));
        _slide.QuietMoves(HwndSource.FromHwnd(_scenery.Handle)!);

        _drag = new DockDrag(Dock, _slide, () => _settings.Edge, MoveToEdge);
        _drag.Started += () =>
        {
            _panel?.Dismiss(restoreFocus: false);
            TrayPopup.IsOpen = false;
            _scenery.IsMoving = false;
        };

        _tray = new TrayIcons();
        _tray.Changed += () => TrayList.ItemsSource = _tray.Visible;
        if (_settings.HideTaskbar) _taskbar.Hide();
        await RefreshAsync();
        _timer.Start();
        await _apps.LoadStartMenuAsync();
        _panel = new StartPanel(_settings, _apps);
        _panel.OpenChanged += open => // Its own scenery takes over.
        {
            if (open) _scenery.Clear();
            else _scenery.Regrow();
            _scenery.IsMoving = !open && !_slide.IsMoving;
            Native.SetVisible(_scenery.Handle, !open && _autoHide.IsShown);
        };
        _panel.DockPinRequested += SetPin;
        await _panel.PrepareAsync();
        var switcher = new Switcher(new RecentWindows().List, _apps.IconFor, () => _settings.Scene);
        var switchKeys = new SwitchKeys(
            () => _settings.AltTabOpensSwitcher && _autoHide.IsResponding && !_autoHide.FullScreen,
            opening: () => Native.PressKey(Native.UnusedKey), // Else the app takes Alt for a press on its own, and opens its menu.
            step: by => Dispatcher.BeginInvoke(() => switcher.Step(by)),
            finish: switchTo => Dispatcher.BeginInvoke(() => switcher.Finish(switchTo)));
        _startKey = new StartKey(() => _settings.WindowsKeyOpensPanel && _autoHide.IsResponding, () => Dispatcher.BeginInvoke(TogglePanel), switchKeys);
    }

    protected override void OnClosed(EventArgs e)
    {
        _timer.Stop();
        _tray?.Dispose();
        _taskbar.Show(keepSetting: true);
        _screen?.Dispose();
        base.OnClosed(e);
        Application.Current.Shutdown();
    }

    private void OnDockSizeChanged(object sender, SizeChangedEventArgs e) => PlaceDock();

    private bool IsUpright => _settings.Edge is DockEdge.Left or DockEdge.Right;

    private void MoveToEdge(DockEdge edge)
    {
        var (x, y) = ((_place.Left + _place.Right) / 2, (_place.Top + _place.Bottom) / 2);
        _settings.Edge = edge;
        _settings.Save();
        _sceneryAway = true; // It grows back when the dock has settled in its new place.
        Native.SetVisible(_scenery.Handle, false);
        _scenery.Clear();
        ArrangeForEdge();
        UpdateLayout();
        PlaceDock(x, y);
    }

    /// Lays out the dock's parts in a row, or below each other on an upright dock, where long texts don't fit.
    private void ArrangeForEdge()
    {
        var upright = IsUpright;
        var along = upright ? Orientation.Vertical : Orientation.Horizontal;
        var wideOnly = upright ? Visibility.Collapsed : Visibility.Visible;
        (Dock.Width, Dock.Height) = upright ? (DockThickness, double.NaN) : (double.NaN, DockThickness);
        Dock.Padding = upright ? new(0, 6, 0, 6) : new(8, 2, 8, 0);
        foreach (var row in (StackPanel[])[Row, Music, StatusRow]) row.Orientation = along;
        foreach (var line in (System.Windows.Shapes.Rectangle[])[FirstLine, SecondLine])
        {
            (line.Width, line.Height) = upright ? (22.0, 1.5) : (1.5, 22.0);
            line.Margin = upright ? new(0, 7, 0, 7) : new(8, 0, 8, 0);
        }
        MusicGlyph.Visibility = Track.Visibility = wideOnly;
        Music.Margin = upright ? new(0, 0, 0, 6) : new(0, 0, 10, 0);
        BatteryPart.Margin = upright ? new(0, 6, 0, 0) : new(10, 0, 0, 0);
        BatteryGlyph.Margin = upright ? new() : new(0, 0, 5, 0);
        BatteryPart.Orientation = along;
        UsageTitle.Visibility = upright ? Visibility.Visible : Visibility.Collapsed;
        Usage.Width = upright ? 36 : 92;
        Usage.Margin = upright ? new(0) : new(4, 0, 4, 0);
        UsageText.HorizontalAlignment = upright ? HorizontalAlignment.Center : HorizontalAlignment.Left;
        Time.HorizontalAlignment = Date.HorizontalAlignment = UsageText.HorizontalAlignment;
        UsageText.FontSize = BatteryText.FontSize = Date.FontSize = upright ? 10 : 12;
        Status.Padding = Clock.Padding = upright ? new(2, 4, 2, 4) : new(6, 3, 6, 3);
        TrayPopup.Placement = MenuSide;
        const double pastDock = 14;
        (TrayPopup.HorizontalOffset, TrayPopup.VerticalOffset) = _settings.Edge switch
        {
            DockEdge.Top => (0.0, pastDock),
            DockEdge.Left => (pastDock, 0.0),
            DockEdge.Right => (-pastDock, 0.0),
            _ => (0.0, -pastDock),
        };
        ShowClockAndStatus();
        ShowUsage(ClaudeUsage.Read());
    }

    /// The side of the dock where there is room for menus.
    private PlacementMode MenuSide => _settings.Edge switch
    {
        DockEdge.Top => PlacementMode.Bottom,
        DockEdge.Left => PlacementMode.Right,
        DockEdge.Right => PlacementMode.Left,
        _ => PlacementMode.Top,
    };

    private void PlaceDock() => PlaceDock(null, null);

    /// Puts the dock in the middle of its edge. If it was centered elsewhere before, it springs over from there.
    private void PlaceDock(int? fromX, int? fromY)
    {
        if (_handle == 0 || Dock.ActualWidth == 0) return;
        _placeAfterSlide = _slide.IsMoving && fromX is null;
        if (_placeAfterSlide) return;
        var area = ScreenWatch.FreeArea();
        var (width, height, gap) = ((int)Math.Round(Dock.ActualWidth * Scale), (int)Math.Round(Dock.ActualHeight * Scale), (int)Math.Round(GapToEdge * Scale));
        var (left, top) = (area.Left + (area.Right - area.Left - width) / 2, area.Top + (area.Bottom - area.Top - height) / 2);
        (left, top) = _settings.Edge switch
        {
            DockEdge.Top => (left, area.Top + gap),
            DockEdge.Left => (area.Left + gap, top),
            DockEdge.Right => (area.Right - gap - width, top),
            _ => (left, area.Bottom - gap - height),
        };
        _place = new() { Left = left, Top = top, Right = left + width, Bottom = top + height };

        Native.SetWindowPos(_handle, 0, 0, 0, width, height, Native.NoActivate | Native.KeepOrder | Native.NoMove);
        _glass.SetSize(width, height, (int)Math.Round(CornerRadius * Scale));
        _scene = new Scene(_settings.Scene, _settings.Edge, (int)Math.Round((double)width / Cell), (int)Math.Round((double)height / Cell));
        _scenery.SetScene(_scene, Cell);
        var scenery = SceneryPlace();
        var (awayX, awayY) = _settings.Edge switch
        {
            DockEdge.Top => (0, area.Top - scenery.Bottom),
            DockEdge.Left => (area.Left - scenery.Right, 0),
            DockEdge.Right => (area.Right - scenery.Left, 0),
            _ => (0, area.Bottom - scenery.Top),
        };
        _slide.SetPlace([new(_glass.Handle, left, top), new(_handle, left, top), new(_scenery.Handle, scenery.Left, scenery.Top)], awayX, awayY,
            fromX - (left + _place.Right) / 2 ?? 0, fromY - (top + _place.Bottom) / 2 ?? 0);
    }

    private NativeRect SceneryPlace()
    {
        var (left, top) = (_place.Left - _scene!.DockX * Cell, _place.Top - _scene.DockY * Cell);
        return new() { Left = left, Top = top, Right = left + _scene.Width * Cell, Bottom = top + _scene.Height * Cell };
    }

    private void StartSlide(bool show)
    {
        _scenery.IsMoving = false;
        if (show && _isAway) _scenery.Regrow();
        if (show) SetVisible(true);
        _slide.Start(show);
    }

    private void OnSlideFinished(bool shown)
    {
        if (shown != _autoHide!.IsShown) return; // It has already turned around.
        _slide.Settle();
        if (_placeAfterSlide) PlaceDock();
        if (!shown)
        {
            SetVisible(false);
            _scenery.FinishGrowing(); // Ready to come up over an app, where nothing should move.
        }
        else
        {
            if (_sceneryAway) _autoHide.LingerLonger(); // To see it grow, which it does here even over an app.
            _scenery.IsMoving = _panel?.IsOpen != true;
            if (_sceneryAway) Native.SetVisible(_scenery.Handle, _panel?.IsOpen != true);
            _sceneryAway = false;
        }
    }

    private void SetVisible(bool visible)
    {
        _isAway = !visible;
        foreach (var window in (nint[])[_glass.Handle, _handle, _scenery.Handle])
            Native.SetVisible(window, visible && !(window == _scenery.Handle && (_sceneryAway || _panel?.IsOpen == true)));
    }

    private async Task RefreshAsync()
    {
        if (_refreshing || _slide.IsMoving) return;
        _refreshing = true;
        try
        {
            var active = Native.GetForegroundWindow();
            if (active != _handle && active != _panel?.Handle) _lastActive = active;
            _tray?.StayInFront();
            if (_settings.HideTaskbar) Taskbar.KeepHidden();
            ShowClockAndStatus();
            ShowUsage(ClaudeUsage.Read());
            var pinned = _settings.Pinned.ToList();
            (var items, _windows) = await Task.Run(() => _apps.List(pinned, _lastActive));
            ShowApps(items);
            ShowTrack(await _media.ReadAsync());
        }
        finally
        {
            _refreshing = false;
        }
    }

    private void ShowClockAndStatus()
    {
        var now = DateTime.Now;
        Time.Text = IsUpright ? $"{now:h:mm}" : $"{now:t}";
        Date.Text = IsUpright ? $"{now:d MMM}" : $"{now:ddd d MMM}";
        Clock.ToolTip = $"{now:dddd d MMMM}, {now:t}\nNotifications and calendar";

        var network = DeviceStatus.ReadNetwork();
        NetworkGlyph.Text = network switch
        {
            null => "\uF384",
            { IsWifi: false } => "\uE839",
            { Bars: <= 1 } => "\uE872",
            { Bars: 2 } => "\uE873",
            { Bars: 3 } => "\uE874",
            _ => "\uE701",
        };
        var battery = DeviceStatus.ReadBattery();
        BatteryPart.Visibility = battery is null ? Visibility.Collapsed : Visibility.Visible;
        if (battery != null)
        {
            var level = battery.Percent / 10;
            BatteryGlyph.Text = battery.PluggedIn
                ? level == 10 ? "\uEA93" : ((char)(0xE85A + level)).ToString()
                : level == 10 ? "\uE83F" : ((char)(0xE850 + level)).ToString();
            BatteryText.Text = $"{battery.Percent}%";
        }
        Status.ToolTip = $"{network?.Name ?? "No internet"}{(battery?.PluggedIn == true ? ", charging" : "")}";
    }

    private void ShowUsage(UsageWindow? usage)
    {
        if (usage is null)
        {
            UsageText.Text = IsUpright ? "–" : "Claude –";
            UsageBar.Width = 0;
            Usage.ToolTip = "No current Claude Code usage reading";
            return;
        }
        var left = usage.ResetsAt - DateTimeOffset.Now;
        var time = left.TotalHours >= 1 ? $"{(int)left.TotalHours}h {left.Minutes}m" : $"{left.Minutes}m";
        UsageText.Text = IsUpright ? time : $"Claude {time}";
        UsageBar.Width = Usage.Width * Math.Clamp(usage.UsedPercent, 0, 100) / 100;
        Usage.ToolTip = $"{usage.UsedPercent:0}% of the 5-hour limit used, resets at {usage.ResetsAt.LocalDateTime:t}";
    }

    private void ShowApps(List<DockItem> items)
    {
        // Open apps keep the order they appeared in, so icons do not jump when focus changes.
        var known = _items.Select(i => i.Key).ToList();
        var ordered = items.Take(_settings.Pinned.Count)
            .Concat(items.Skip(_settings.Pinned.Count).OrderBy(i => known.IndexOf(i.Key) is var n && n < 0 ? int.MaxValue : n)).ToList();
        for (var i = 0; i < ordered.Count; i++)
        {
            if (i >= _items.Count) _items.Add(ordered[i]);
            else if (_items[i] != ordered[i]) _items[i] = ordered[i];
        }
        while (_items.Count > ordered.Count) _items.RemoveAt(_items.Count - 1);
    }

    private void ShowTrack(TrackInfo? track)
    {
        Music.Visibility = track is null ? Visibility.Collapsed : Visibility.Visible;
        if (track is null) return;
        Track.Text = track.Label;
        Track.ToolTip = track.Label;
        PlayPause.ToolTip = track.Label;
        PlayPause.Content = track.IsPlaying ? "\uE769" : "\uE768";
    }

    private void OnStart(object sender, RoutedEventArgs e) => TogglePanel();
    private void OnSearch(object sender, RoutedEventArgs e) => TogglePanel();

    private void TogglePanel()
    {
        if (_panel is null) Native.PressWith(Native.ControlKey, Native.EscapeKey); // Until the app list has loaded, use the Windows one.
        else if (_panel.IsOpen) _panel.Dismiss(restoreFocus: true);
        else _panel.Open(new(_place, _settings.Edge, _glass.Handle));
    }

    private void OnQuickSettings(object sender, RoutedEventArgs e) => Native.PressWith(Native.WindowsKey, (byte)'A');
    private void OnNotifications(object sender, RoutedEventArgs e) => Native.PressWith(Native.WindowsKey, (byte)'N');
    private async void OnPrevious(object sender, RoutedEventArgs e) => await _media.PreviousAsync();
    private async void OnPlayPause(object sender, RoutedEventArgs e) => await _media.PlayPauseAsync();
    private async void OnNext(object sender, RoutedEventArgs e) => await _media.NextAsync();

    private async void OnAppClick(object sender, RoutedEventArgs e)
    {
        var item = (DockItem)((FrameworkElement)sender).DataContext;
        var windows = _windows.GetValueOrDefault(item.Key) ?? [];
        if (windows.Count == 0) Apps.Launch(item.Key);
        else if (windows.Count > 1) OpenMenu((UIElement)sender, WindowEntries(windows));
        else if (windows[0].Handle == Native.GetForegroundWindow() && !Native.IsMinimized(windows[0].Handle)) Native.MinimizeWindow(windows[0].Handle);
        else Native.ShowWindow(windows[0].Handle);
        await Task.Delay(250);
        await RefreshAsync();
    }

    private void OnAppRightClick(object sender, MouseButtonEventArgs e)
    {
        e.Handled = true;
        var item = (DockItem)((FrameworkElement)sender).DataContext;
        var windows = _windows.GetValueOrDefault(item.Key) ?? [];
        var entries = WindowEntries(windows);
        if (windows.Count > 0) entries.Add(new Separator());
        entries.Add(Menus.Entry(windows.Count > 0 ? "Open another" : "Open", () => Apps.Launch(item.Key)));
        entries.Add(IsPinned(item.Key)
            ? Menus.Entry("Unpin from dock", () => SetPin(item.Key, false))
            : Menus.Entry("Pin to dock", () => SetPin(item.Key, true)));
        if (windows.Count > 0)
            entries.Add(Menus.Entry(windows.Count > 1 ? "Close all windows" : "Close window", () => windows.ForEach(w => Native.CloseWindow(w.Handle))));
        OpenMenu((UIElement)sender, entries);
    }

    private void OnDockRightClick(object sender, MouseButtonEventArgs e)
    {
        e.Handled = true;
        OpenMenu(Dock,
        [
            SceneEntry("Snow", SceneKind.Snow),
            SceneEntry("Grass", SceneKind.Grass),
            SceneEntry("Cherry blossom", SceneKind.CherryBlossom),
            new Separator(),
            Menus.Entry("Windows key opens this Start", () =>
            {
                _settings.WindowsKeyOpensPanel = !_settings.WindowsKeyOpensPanel;
                _settings.Save();
            }, _settings.WindowsKeyOpensPanel),
            Menus.Entry("Alt+Tab opens the dock's switcher", () =>
            {
                _settings.AltTabOpensSwitcher = !_settings.AltTabOpensSwitcher;
                _settings.Save();
            }, _settings.AltTabOpensSwitcher),
            _settings.HideTaskbar
                ? Menus.Entry("Show Windows taskbar", () => _taskbar.Show(keepSetting: false))
                : Menus.Entry("Hide Windows taskbar", _taskbar.Hide),
            Menus.Entry("Close dock", Close),
        ]);
    }

    private void OnTray(object sender, RoutedEventArgs e)
    {
        Activate(); // Without focus, the popup would not notice a click elsewhere.
        TrayPopup.IsOpen = !TrayPopup.IsOpen;
    }

    private void OnTrayLeftDown(object sender, MouseButtonEventArgs e) => ClickTray(sender, false, e.ClickCount == 2);
    private void OnTrayRightClick(object sender, MouseButtonEventArgs e) => ClickTray(sender, true, false);

    private void ClickTray(object sender, bool right, bool twice)
    {
        var element = (FrameworkElement)sender;
        var point = element.PointToScreen(new Point(element.ActualWidth / 2, 0));
        TrayIcons.Click((TrayIcon)element.DataContext, right, twice, (int)point.X, (int)point.Y);
    }

    private bool IsPinned(string key) => _settings.Pinned.Contains(key, StringComparer.OrdinalIgnoreCase);

    private async void SetPin(string key, bool pinned)
    {
        _settings.Pinned = [.. _settings.Pinned.Where(k => !k.Equals(key, StringComparison.OrdinalIgnoreCase))];
        if (pinned) _settings.Pinned.Add(key);
        _settings.Save();
        await RefreshAsync();
    }

    private static List<Control> WindowEntries(List<OpenWindow> windows) =>
        [.. windows.Select(w => Menus.Entry(w.Title.Length > 60 ? w.Title[..60] + "…" : w.Title, () => Native.ShowWindow(w.Handle)))];

    private MenuItem SceneEntry(string name, SceneKind kind) => Menus.Entry(name, () =>
    {
        _settings.Scene = kind;
        _settings.Save();
        PlaceDock();
        _scenery.Regrow();
    }, _settings.Scene == kind);

    private void OpenMenu(UIElement target, List<Control> entries)
    {
        Activate(); // Without focus, the menu would not notice a click elsewhere.
        _menu = Menus.Open(target, target == Dock ? PlacementMode.MousePoint : MenuSide, entries);
    }
}
