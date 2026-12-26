using System.Collections.ObjectModel;
using System.Diagnostics;
using System.IO;
using System.Runtime.InteropServices;
using System.Text;
using System.Windows;
using System.Windows.Controls;
using System.Windows.Controls.Primitives;
using System.Windows.Input;
using System.Windows.Interop;
using System.Windows.Media;

namespace CustomDock;

/// The dock's own Start menu: search, pinned apps, recent files, all apps and power.
public partial class StartPanel : Window
{
    private const double PanelWidth = 560, PanelHeight = 600, Gap = 10, Corner = 14;
    private const int RecentFiles = 6;

    private readonly DockSettings _settings;
    private readonly Apps _apps;
    private readonly StartSearch _search;
    private readonly GlassWindow _glass = new("Custom Dock Start glass");
    private readonly SceneWindow _scenery = new("Custom Dock Start scenery");
    private readonly Slide _slide = new();
    private readonly ObservableCollection<StartItem> _results = [];
    private IReadOnlyList<(string Key, string Name)> _shownApps = [];
    private nint _handle, _previous;
    private int _searchNumber;

    public StartPanel(DockSettings settings, Apps apps)
    {
        (_settings, _apps, _search) = (settings, apps, new StartSearch(apps));
        InitializeComponent();
        UserLabel.Text = DisplayName();
        Results.ItemsSource = _results;
        SourceInitialized += OnSourceInitialized;
        Deactivated += (_, _) => Dismiss(restoreFocus: false);
        PreviewTextInput += OnTextInput;
        (Left, Top) = (-20000, -20000); // It has to be shown once to exist, and shouldn't be seen doing so.
        Show();
        SetVisible(false);
    }

    public bool IsOpen { get; private set; }
    public nint Handle => _handle;

    /// It opened, or has finished closing.
    public event Action<bool>? OpenChanged;
    public event Action<string, bool>? DockPinRequested;

    private void OnSourceInitialized(object? sender, EventArgs e)
    {
        var source = (HwndSource)PresentationSource.FromVisual(this);
        _handle = source.Handle;
        source.CompositionTarget.BackgroundColor = Colors.Transparent;
        Native.MakeTransparent(_handle);
        _scenery.Show();
        new WindowInteropHelper(this).Owner = _glass.Handle;
        new WindowInteropHelper(_scenery).Owner = _handle;
        _slide.QuietMoves(HwndSource.FromHwnd(_scenery.Handle)!);
        _slide.Finished += shown => Dispatcher.BeginInvoke(() => OnSlideFinished(shown));
    }

    /// Fills in what takes time, so the panel opens at once.
    public async Task PrepareAsync()
    {
        if (_settings.StartPinned is null && _apps.StartMenu.Count > 0)
        {
            var pins = await Task.Run(() => WindowsPins.Read(_apps.StartMenu));
            _settings.StartPinned = pins.Count > 0 ? pins : [.. _settings.Pinned];
            _settings.Save();
        }
        ShowPinned();
        if (_shownApps != _apps.StartMenu)
        {
            _shownApps = _apps.StartMenu;
            var all = _shownApps.Select(a => StartSearch.App(a.Key, a.Name)).ToList();
            AllList.ItemsSource = all;
            LoadIcons(all);
        }
        await ShowRecentAsync();
    }

    public void Open(DockPlace dock)
    {
        if (IsOpen) return;
        IsOpen = true;
        _previous = Native.GetForegroundWindow();
        SearchBox.Clear();
        Home.ScrollToTop();
        Place(dock);
        _scenery.Regrow();
        SetVisible(true);
        OpenChanged?.Invoke(true);
        Native.TakeFocus(_handle);
        SearchBox.Focus();
        // Behind the dock, so it rises from behind it. Taking focus had brought it to the front.
        Native.PlaceBehind(dock.Glass, _scenery.Handle, _handle, _glass.Handle);
        _slide.Start(true);
        _ = PrepareAsync();
    }

    public void Dismiss(bool restoreFocus)
    {
        if (!IsOpen) return;
        IsOpen = false;
        _scenery.IsMoving = false;
        if (restoreFocus) Native.SetForegroundWindow(_previous);
        _slide.Start(false);
    }

    private void OnSlideFinished(bool shown)
    {
        if (shown != IsOpen) return; // It has already turned around.
        _slide.Settle();
        if (shown) _scenery.IsMoving = true;
        else
        {
            SetVisible(false);
            OpenChanged?.Invoke(false);
        }
    }

    private void Place(DockPlace dock)
    {
        var scale = VisualTreeHelper.GetDpi(this).DpiScaleY;
        int Pixels(double size) => (int)Math.Round(size * scale);
        var cell = Pixels(3);
        var screen = ScreenWatch.Screen;
        var place = dock.Bounds;
        var (width, gap, sceneryRoom) = (Pixels(PanelWidth), Pixels(Gap), Pixels(60));
        var beside = dock.Edge is DockEdge.Left or DockEdge.Right;
        var height = Math.Min(Pixels(PanelHeight), dock.Edge switch
        {
            DockEdge.Top => screen.Bottom - place.Bottom,
            DockEdge.Bottom => place.Top,
            _ => screen.Bottom,
        } - gap - sceneryRoom);
        var left = Math.Clamp((place.Left + place.Right - width) / 2, screen.Left + gap, screen.Right - width - gap);
        var top = Math.Clamp((place.Top + place.Bottom - height) / 2, screen.Top + sceneryRoom, screen.Bottom - height - gap);
        (left, top) = dock.Edge switch
        {
            DockEdge.Top => (left, place.Bottom + gap),
            DockEdge.Left => (place.Right + gap, top),
            DockEdge.Right => (place.Left - gap - width, top),
            _ => (left, place.Top - gap - height),
        };

        Native.SetWindowPos(_handle, 0, 0, 0, width, height, Native.NoActivate | Native.KeepOrder | Native.NoMove);
        _glass.SetSize(width, height, Pixels(Corner));
        var scene = new Scene(_settings.Scene, beside ? DockEdge.Bottom : dock.Edge, (int)Math.Round((double)width / cell), (int)Math.Round((double)height / cell));
        _scenery.SetScene(scene, cell);
        var (sceneLeft, sceneTop) = (left - scene.DockX * cell, top - scene.DockY * cell);
        var (sceneRight, sceneBottom) = (sceneLeft + scene.Width * cell, sceneTop + scene.Height * cell);
        _scenery.IsCalm = Native.IsCovered(new() { Left = sceneLeft, Top = sceneTop, Right = sceneRight, Bottom = sceneBottom });
        var (awayX, awayY) = dock.Edge switch
        {
            DockEdge.Top => (0, -Math.Max(sceneBottom, top + height)),
            DockEdge.Left => (-sceneRight, 0),
            DockEdge.Right => (screen.Right - sceneLeft, 0),
            _ => (0, screen.Bottom - sceneTop),
        };
        _slide.SetPlace([new(_glass.Handle, left, top), new(_handle, left, top), new(_scenery.Handle, sceneLeft, sceneTop)], awayX, awayY);
    }

    private void SetVisible(bool visible)
    {
        foreach (var window in (nint[])[_glass.Handle, _handle, _scenery.Handle]) Native.SetVisible(window, visible);
    }

    private void ShowPinned()
    {
        var names = _apps.StartMenu.ToDictionary(a => a.Key, a => a.Name, StringComparer.OrdinalIgnoreCase);
        var pinned = (_settings.StartPinned ?? []).Where(names.ContainsKey).ToList();
        if (PinnedList.ItemsSource is List<StartItem> shown && shown.Select(i => i.AppKey).SequenceEqual(pinned)) return;
        var items = pinned.Select(key => StartSearch.App(key, names[key])).ToList();
        PinnedList.ItemsSource = items;
        LoadIcons(items);
    }

    private async Task ShowRecentAsync()
    {
        var files = await Task.Run(() => Files.Recent(RecentFiles));
        RecentPart.Visibility = files.Count > 0 ? Visibility.Visible : Visibility.Collapsed;
        var items = files.Select(f => StartSearch.File(f.Path, Ago(f.Used))).ToList();
        if (RecentList.ItemsSource is List<StartItem> shown
            && shown.Select(i => (i.FilePath, i.Detail)).SequenceEqual(items.Select(i => (i.FilePath, i.Detail)))) return;
        RecentList.ItemsSource = items;
        LoadIcons(items);
    }

    private void LoadIcons(List<StartItem> items) => Task.Run(() =>
    {
        foreach (var item in items)
            if (item.AppKey != null) item.Icon = _apps.Icon(item.AppKey);
            else if (item.FilePath != null) item.Icon = ShellIcon.Load(item.FilePath);
    });

    private async void OnSearchChanged(object sender, TextChangedEventArgs e)
    {
        var number = ++_searchNumber;
        var text = SearchBox.Text.Trim();
        Hint.Visibility = SearchBox.Text.Length == 0 ? Visibility.Visible : Visibility.Collapsed;
        Home.Visibility = text.Length == 0 ? Visibility.Visible : Visibility.Collapsed;
        Results.Visibility = text.Length == 0 ? Visibility.Collapsed : Visibility.Visible;
        if (text.Length == 0) return;

        var (apps, pages, pagesFirst) = _search.Find(text);
        ShowResults(text, apps, pages, pagesFirst, []);
        await Task.Delay(120); // Files take longer, so they wait until the typing pauses.
        if (number != _searchNumber) return;
        try
        {
            var files = await Task.Run(() => StartSearch.FindFiles(text));
            if (number == _searchNumber && files.Count > 0) ShowResults(text, apps, pages, pagesFirst, files);
        }
        catch (Exception problem) when (problem is COMException or InvalidOperationException)
        {
            // Windows' file index is turned off or busy. Everything else still works.
        }
    }

    private void ShowResults(string text, List<StartItem> apps, List<StartItem> pages, bool pagesFirst, List<StartItem> files)
    {
        var selected = Results.SelectedItem;
        var web = StartSearch.Web(text);
        if (files.Count > 0 && _results.LastOrDefault() is { } shownWeb) web = shownWeb;
        _results.Clear();
        (string Heading, List<StartItem> Items)[] groups = [("Apps", apps), ("Settings", pages), ("Files", files), ("Web", [web])];
        if (pagesFirst) (groups[0], groups[1]) = (groups[1], groups[0]);
        foreach (var (heading, items) in groups)
            for (var i = 0; i < items.Count; i++)
            {
                items[i].Heading = i == 0 ? heading : null;
                _results.Add(items[i]);
            }
        Results.SelectedIndex = files.Count > 0 && selected != null && selected != web && _results.IndexOf((StartItem)selected) is >= 0 and var kept ? kept : 0;
        LoadIcons([.. _results.Where(i => i.Icon is null)]);
    }

    private void OnKeyDown(object sender, KeyEventArgs e)
    {
        var searching = Results.Visibility == Visibility.Visible;
        e.Handled = true;
        if (e.Key == Key.Escape) Dismiss(restoreFocus: true);
        else if (searching && e.Key is Key.Down or Key.Up) Select(Results.SelectedIndex + (e.Key == Key.Down ? 1 : -1));
        else if (searching && e.Key == Key.Enter && Results.SelectedItem is StartItem item) Run(item);
        else if (!searching && e.Key == Key.Down && SearchBox.IsKeyboardFocused) SearchBox.MoveFocus(new TraversalRequest(FocusNavigationDirection.Down));
        else e.Handled = false;
    }

    private void Select(int index)
    {
        Results.SelectedIndex = Math.Clamp(index, 0, _results.Count - 1);
        Results.ScrollIntoView(Results.SelectedItem);
    }

    /// Typing always goes to the search box, even after moving to the apps with the keyboard.
    private void OnTextInput(object sender, TextCompositionEventArgs e)
    {
        if (SearchBox.IsKeyboardFocused || e.Text.Length == 0 || char.IsControl(e.Text[0]) || e.Text == " ") return;
        SearchBox.Focus();
        SearchBox.AppendText(e.Text);
        SearchBox.CaretIndex = SearchBox.Text.Length;
        e.Handled = true;
    }

    private void OnItemClick(object sender, RoutedEventArgs e) => Run((StartItem)((FrameworkElement)sender).DataContext);

    private void OnResultClick(object sender, MouseButtonEventArgs e) => Run((StartItem)((FrameworkElement)sender).DataContext);

    private void Run(StartItem item)
    {
        item.Run();
        Dismiss(restoreFocus: false);
    }

    private void OnItemRightClick(object sender, MouseButtonEventArgs e)
    {
        e.Handled = true;
        var item = (StartItem)((FrameworkElement)sender).DataContext;
        List<Control> entries = [Menus.Entry("Open", () => Run(item))];
        if (item.AppKey is { } key)
        {
            if (!key.Contains('!')) // Store apps can't run as administrator.
                entries.Add(Menus.Entry("Run as administrator", () =>
                {
                    Apps.Launch(key, asAdministrator: true);
                    Dismiss(restoreFocus: false);
                }));
            entries.Add(new Separator());
            var pins = _settings.StartPinned ?? [];
            if (Contains(pins, key))
            {
                if (!Same(pins[0], key)) entries.Add(Menus.Entry("Move to front", () => SetPins(pins.Where(k => !Same(k, key)).Prepend(key))));
                entries.Add(Menus.Entry("Unpin from Start", () => SetPins(pins.Where(k => !Same(k, key)))));
            }
            else entries.Add(Menus.Entry("Pin to Start", () => SetPins(pins.Append(key))));
            var inDock = Contains(_settings.Pinned, key);
            entries.Add(Menus.Entry(inDock ? "Unpin from dock" : "Pin to dock", () => DockPinRequested?.Invoke(key, !inDock)));
        }
        else if (item.FilePath is { } path)
            entries.Add(Menus.Entry("Show in folder", () =>
            {
                Process.Start(new ProcessStartInfo("explorer.exe", $"/select,\"{path}\""));
                Dismiss(restoreFocus: false);
            }));
        Menus.Open((UIElement)sender, PlacementMode.MousePoint, entries);
    }

    private void SetPins(IEnumerable<string> pins)
    {
        _settings.StartPinned = [.. pins];
        _settings.Save();
        ShowPinned();
    }

    private static bool Same(string a, string b) => a.Equals(b, StringComparison.OrdinalIgnoreCase);
    private static bool Contains(List<string> pins, string key) => pins.Contains(key, StringComparer.OrdinalIgnoreCase);

    private void OnAllRecent(object sender, RoutedEventArgs e)
    {
        Apps.Open(Files.RecentFolder);
        Dismiss(restoreFocus: false);
    }

    private void OnUser(object sender, RoutedEventArgs e) => Menus.Open(UserButton, PlacementMode.Top,
    [
        Menus.Entry("Account settings", () =>
        {
            Apps.Open("ms-settings:yourinfo");
            Dismiss(restoreFocus: false);
        }),
        Menus.Entry("Lock", Power.Lock),
        Menus.Entry("Sign out", Power.SignOut),
    ]);

    private void OnPower(object sender, RoutedEventArgs e) => Menus.Open(PowerButton, PlacementMode.Top,
    [
        Menus.Entry("Sleep", Power.Sleep),
        Menus.Entry("Restart", Power.Restart),
        Menus.Entry("Shut down", Power.ShutDown),
    ]);

    private static string Ago(DateTime time) => (DateTime.Now - time) switch
    {
        { TotalMinutes: < 1 } => "Just now",
        { TotalHours: < 1 } and var ago => $"{(int)ago.TotalMinutes}m ago",
        { TotalDays: < 1 } and var ago => $"{(int)ago.TotalHours}h ago",
        { TotalDays: < 2 } => "Yesterday",
        _ => $"{time:d MMM}",
    };

    private static string DisplayName()
    {
        const int display = 3;
        var name = new StringBuilder(256);
        var length = name.Capacity;
        return GetUserNameEx(display, name, ref length) && name.Length > 0 ? name.ToString() : Environment.UserName;
    }

    [DllImport("secur32.dll", EntryPoint = "GetUserNameExW", CharSet = CharSet.Unicode)] private static extern bool GetUserNameEx(int format, StringBuilder name, ref int length);
}
