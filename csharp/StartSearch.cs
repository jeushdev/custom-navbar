using System.Diagnostics;
using System.IO;

namespace CustomDock;

/// Finds what matches the text typed in the Start panel. Nothing leaves the PC until the person picks the web search.
public sealed class StartSearch(Apps apps)
{
    private const int MaxApps = 5, MaxPages = 3, MaxFiles = 5;

    /// Apps and settings, found at once.
    public (List<StartItem> Apps, List<StartItem> Pages, bool PagesFirst) Find(string text)
    {
        var foundApps = apps.StartMenu.Select(app => (app, Score: Score(app.Name, text))).Where(m => m.Score > 0)
            .OrderByDescending(m => m.Score).ThenBy(m => m.app.Name.Length).Take(MaxApps).ToList();
        var foundPages = SettingsPages.All.Select(page => (page, Score: Math.Max(Score(page.Name, text), Math.Min(1, Score(page.OtherWords, text)))))
            .Where(m => m.Score > 0).OrderByDescending(m => m.Score).ThenBy(m => m.page.Name.Length).Take(MaxPages).ToList();
        var pagesFirst = foundPages.Count > 0 && (foundApps.Count == 0 || foundPages[0].Score > foundApps[0].Score);
        return ([.. foundApps.Select(m => App(m.app.Key, m.app.Name))],
            [.. foundPages.Select(m => new StartItem(m.page.Name, "Settings", () => Apps.Open(m.page.Address)) { Glyph = "\uE713" })], pagesFirst);
    }

    public static List<StartItem> FindFiles(string text) =>
        [.. Files.Search(text, MaxFiles).Select(path => File(path, FolderOf(path)))];

    private static string FolderOf(string path)
    {
        var home = Environment.GetFolderPath(Environment.SpecialFolder.UserProfile) + '\\';
        var folder = Path.GetDirectoryName(path) ?? "";
        return folder.StartsWith(home, StringComparison.OrdinalIgnoreCase) ? folder[home.Length..] : folder;
    }

    public static StartItem Web(string text) => new($"Search the web for “{text}”", "Opens in Brave", () => SearchWeb(text)) { Glyph = "\uE774" };

    public static StartItem App(string key, string name) => new(name, "", () => Apps.Launch(key)) { AppKey = key };

    public static StartItem File(string path, string detail) =>
        new(Path.GetFileName(path) is { Length: > 0 } name ? name : path, detail, () => Apps.Open(path)) { FilePath = path };

    /// 4 for the start of the name, 3 for the start of a word, 2 for the words' first letters, 1 for anywhere else.
    private static int Score(string name, string text)
    {
        const StringComparison ignoreCase = StringComparison.CurrentCultureIgnoreCase;
        if (name.StartsWith(text, ignoreCase)) return 4;
        if (name.Contains(' ' + text, ignoreCase)) return 3;
        var initials = string.Concat(name.Split(' ', StringSplitOptions.RemoveEmptyEntries).Select(word => word[0]));
        if (text.Length > 1 && initials.StartsWith(text, ignoreCase)) return 2;
        return text.Length > 1 && name.Contains(text, ignoreCase) ? 1 : 0;
    }

    private static void SearchWeb(string text)
    {
        try
        {
            // After a question mark, Brave searches with the person's own search engine.
            Process.Start(new ProcessStartInfo("brave.exe", ["? " + text]) { UseShellExecute = true });
        }
        catch (System.ComponentModel.Win32Exception)
        {
            Apps.Open("https://search.brave.com/search?q=" + Uri.EscapeDataString(text)); // Brave is not installed.
        }
    }
}
