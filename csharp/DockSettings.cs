using System.IO;
using System.Text.Json;

namespace CustomDock;

public enum SceneKind { Snow, Grass, CherryBlossom }
public enum DockEdge { Bottom, Top, Left, Right }

public sealed class DockSettings
{
    public static readonly string Folder =
        Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.UserProfile), ".custom-dock");
    private static readonly string FilePath = Path.Combine(Folder, "settings.json");

    public DockEdge Edge { get; set; } = DockEdge.Bottom;
    public SceneKind Scene { get; set; } = SceneKind.Snow;
    public List<string> Pinned { get; set; } = ["Microsoft.Windows.Explorer", "Brave", "Claude_pzs8sxrjxfjjc!Claude"];

    /// The apps pinned in the Start panel. Empty until the panel first opens and copies the ones from Windows.
    public List<string>? StartPinned { get; set; }
    public bool WindowsKeyOpensPanel { get; set; } = true;
    public bool AltTabOpensSwitcher { get; set; } = true;

    public bool HideTaskbar { get; set; }
    /// The taskbar's own auto-hide setting, kept only while the dock is hiding it.
    public int? TaskbarStateBefore { get; set; }

    public static DockSettings Load()
    {
        try
        {
            return JsonSerializer.Deserialize<DockSettings>(File.ReadAllText(FilePath)) ?? new();
        }
        catch (Exception e) when (e is IOException or JsonException)
        {
            return new();
        }
    }

    public void Save()
    {
        Directory.CreateDirectory(Folder);
        File.WriteAllText(FilePath, JsonSerializer.Serialize(this));
    }
}
