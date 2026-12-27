using System.Diagnostics;
using System.IO;
using System.Text.Json;

namespace CustomDock;

/// Reads which apps are pinned in the Windows Start menu, through the export that Windows has for administrators.
public static class WindowsPins
{
    /// Leaves out pins of apps that aren't installed, which Windows adds as advertisements.
    public static List<string> Read(IReadOnlyList<(string Key, string Name)> installed)
    {
        var file = Path.Combine(Path.GetTempPath(), $"custom-dock-{Guid.NewGuid():N}.json");
        try
        {
            using var export = Process.Start(new ProcessStartInfo("powershell.exe",
                ["-NoProfile", "-NonInteractive", "-Command", $"Export-StartLayout -Path '{file.Replace("'", "''")}'"]) { CreateNoWindow = true })!;
            if (!export.WaitForExit(15000)) export.Kill();
            using var layout = JsonDocument.Parse(File.ReadAllText(file));
            var pins = new List<string>();
            foreach (var pin in layout.RootElement.GetProperty("pinnedList").EnumerateArray())
            {
                var id = pin.EnumerateObject().First().Value.GetString() ?? "";
                var name = Path.GetFileNameWithoutExtension(id); // Desktop apps are listed by their shortcut.
                var app = installed.FirstOrDefault(a => a.Key.Equals(id, StringComparison.OrdinalIgnoreCase)
                    || (id.EndsWith(".lnk", StringComparison.OrdinalIgnoreCase) && a.Name.Equals(name, StringComparison.OrdinalIgnoreCase)));
                if (app.Key != null && !pins.Contains(app.Key)) pins.Add(app.Key);
            }
            return pins;
        }
        catch (Exception e) when (e is IOException or UnauthorizedAccessException or JsonException or KeyNotFoundException or InvalidOperationException)
        {
            return [];
        }
        finally
        {
            File.Delete(file);
        }
    }
}
