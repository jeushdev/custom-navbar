using System.Collections.Concurrent;
using System.Diagnostics;
using System.IO;
using System.Windows.Media;

namespace CustomDock;

/// What the dock draws for one app. Key is the app's ID in the Start menu, or its exe path if it has none.
public sealed record DockItem(string Key, string Name, ImageSource? Icon, bool IsOpen, bool IsActive)
{
    public string Letter => Name.Length > 0 ? Name[..1].ToUpperInvariant() : "?";
    public override string ToString() => Name; // Screen readers announce this.
}

public sealed record OpenWindow(nint Handle, string Title);

public sealed class Apps
{
    private readonly ConcurrentDictionary<nint, string> _keys = [];
    private readonly ConcurrentDictionary<string, ImageSource?> _icons = new(StringComparer.OrdinalIgnoreCase);
    private volatile bool _namesChanged;
    private Dictionary<string, string> _names = new(StringComparer.OrdinalIgnoreCase);
    private Dictionary<string, string> _idsByPath = new(StringComparer.OrdinalIgnoreCase);

    /// The Start menu's apps by key, without its web links, manuals and uninstallers.
    public IReadOnlyList<(string Key, string Name)> StartMenu { get; private set; } = [];

    /// Reads the Start menu's app list. Slow, and the shell needs a thread of its own type.
    public Task LoadStartMenuAsync()
    {
        var done = new TaskCompletionSource();
        var thread = new Thread(() =>
        {
            try
            {
                LoadStartMenu();
                done.SetResult();
            }
            catch (Exception e)
            {
                done.SetException(e);
            }
        });
        thread.SetApartmentState(ApartmentState.STA);
        thread.IsBackground = true;
        thread.Start();
        return done.Task;
    }

    private void LoadStartMenu()
    {
        var names = new Dictionary<string, string>(StringComparer.OrdinalIgnoreCase);
        var ids = new Dictionary<string, string>(StringComparer.OrdinalIgnoreCase);
        dynamic shell = Activator.CreateInstance(Type.GetTypeFromProgID("Shell.Application")!)!;
        foreach (var item in shell.NameSpace("shell:AppsFolder").Items())
        {
            string id = item.Path;
            names[id] = item.Name;
            if (item.ExtendedProperty("System.Link.TargetParsingPath") is string { Length: > 0 } path) ids.TryAdd(path, id);
        }
        (_names, _idsByPath) = (names, ids);
        _namesChanged = true;
        StartMenu = [.. names.Where(app => IsApp(app.Key, app.Value)).OrderBy(app => app.Value, StringComparer.CurrentCultureIgnoreCase)
            .Select(app => (app.Key, app.Value))];
    }

    private static bool IsApp(string key, string name) =>
        !key.StartsWith("http", StringComparison.OrdinalIgnoreCase)
        && !name.StartsWith("Uninstall", StringComparison.OrdinalIgnoreCase)
        && Path.GetExtension(key).ToLowerInvariant() is not (".html" or ".htm" or ".txt" or ".url" or ".chm" or ".pdf");

    /// Lists the pinned apps first, then the other open ones, with each app's windows.
    public (List<DockItem> Items, Dictionary<string, List<OpenWindow>> Windows) List(IReadOnlyList<string> pinned, nint active)
    {
        var handles = Native.TaskbarWindows();
        if (_namesChanged)
        {
            _namesChanged = false;
            _keys.Clear(); // Windows seen before the app list loaded were filed under their exe path.
        }
        foreach (var closed in _keys.Keys.Except(handles).ToList()) _keys.TryRemove(closed, out _);

        var windows = new Dictionary<string, List<OpenWindow>>(StringComparer.OrdinalIgnoreCase);
        var activeKey = "";
        foreach (var handle in handles)
        {
            var title = Native.GetTitle(handle);
            if (title.Length == 0) continue;
            if (!_keys.TryGetValue(handle, out var key)) _keys[handle] = key = FindKey(handle);
            if (handle == active) activeKey = key;
            if (!windows.TryGetValue(key, out var list)) windows[key] = list = [];
            list.Add(new OpenWindow(handle, title));
        }
        foreach (var list in windows.Values) list.Sort((a, b) => a.Handle.CompareTo(b.Handle)); // Stable menu order.

        var keys = pinned.Concat(windows.Keys.Except(pinned, StringComparer.OrdinalIgnoreCase));
        var items = keys.Select(key => new DockItem(key, NameOf(key, windows), IconOf(key, windows),
            windows.ContainsKey(key), key.Equals(activeKey, StringComparison.OrdinalIgnoreCase))).ToList();
        return (items, windows);
    }

    public static void Launch(string key, bool asAdministrator = false) => Open(ShellPath(key), asAdministrator);

    /// Opens an app, file, folder or address, as if it was double-clicked.
    public static void Open(string target, bool asAdministrator = false)
    {
        try
        {
            Process.Start(new ProcessStartInfo(target) { UseShellExecute = true, Verb = asAdministrator ? "runas" : "" });
        }
        catch (System.ComponentModel.Win32Exception)
        {
            // It is gone, or the person declined the administrator prompt.
        }
    }

    private static string ShellPath(string key) => key.Contains(":\\") ? key : $"shell:AppsFolder\\{key}";

    public ImageSource? Icon(string key) => IconOf(key, []);

    public ImageSource? IconFor(nint window) =>
        IconOf(_keys.TryGetValue(window, out var key) ? key : FindKey(window), []) ?? Native.GetWindowIcon(window);

    private string FindKey(nint handle)
    {
        var path = Native.GetProcessPath(handle) ?? "";
        if (Native.GetAppId(handle) is { } id && (_names.ContainsKey(id) || path.Length == 0)) return id;
        return _idsByPath.TryGetValue(path, out var fromPath) ? fromPath : path;
    }

    private string NameOf(string key, Dictionary<string, List<OpenWindow>> windows)
    {
        if (_names.TryGetValue(key, out var name)) return name;
        return windows.TryGetValue(key, out var list) ? list[0].Title : Path.GetFileNameWithoutExtension(key);
    }

    private ImageSource? IconOf(string key, Dictionary<string, List<OpenWindow>> windows)
    {
        if (_icons.TryGetValue(key, out var icon)) return icon;
        icon = ShellIcon.Load(ShellPath(key));
        if (icon == null && windows.TryGetValue(key, out var list)) icon = Native.GetWindowIcon(list[0].Handle);
        if (icon != null || windows.ContainsKey(key)) _icons[key] = icon; // Without one, its window may still offer one later.
        return icon;
    }
}
