using System.ComponentModel;
using System.Windows.Media;

namespace CustomDock;

/// One thing to open from the Start panel: an app, a file, a settings page or a web search.
public sealed class StartItem(string name, string detail, Action run) : INotifyPropertyChanged
{
    private ImageSource? _icon;

    public event PropertyChangedEventHandler? PropertyChanged;

    public string Name { get; } = name;
    public string Detail { get; } = detail;
    public bool HasDetail => Detail.Length > 0;
    public Action Run { get; } = run;
    public string? Glyph { get; init; }
    /// The app's key in the app list, if this is an app.
    public string? AppKey { get; init; }
    public string? FilePath { get; init; }
    /// Heading of the group this result starts, if it is the first one.
    public string? Heading { get; set; }

    /// Loaded in the background, as Windows can take a while.
    public ImageSource? Icon
    {
        get => _icon;
        set
        {
            _icon = value;
            PropertyChanged?.Invoke(this, new(nameof(Icon)));
        }
    }

    public override string ToString() => Name; // Screen readers announce this.
}
