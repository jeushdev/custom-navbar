using System.IO;

namespace CustomDock;

public sealed record FoundFile(string Path, DateTime Used);

/// Finds files through what Windows already keeps: its list of recent files and its search index.
public static class Files
{
    public static readonly string RecentFolder = Environment.GetFolderPath(Environment.SpecialFolder.Recent);

    public static List<FoundFile> Recent(int count)
    {
        dynamic shell = Activator.CreateInstance(Type.GetTypeFromProgID("WScript.Shell")!)!;
        var found = new List<FoundFile>();
        foreach (var link in new DirectoryInfo(RecentFolder).EnumerateFiles("*.lnk").OrderByDescending(f => f.LastWriteTime).Take(60))
        {
            string path = shell.CreateShortcut(link.FullName).TargetPath;
            // Asking for a file on a network drive can hang for a long time.
            if (path.StartsWith(@"\\") || !File.Exists(path) || found.Any(f => f.Path.Equals(path, StringComparison.OrdinalIgnoreCase))) continue;
            found.Add(new(path, link.LastWriteTime));
            if (found.Count == count) break;
        }
        return found;
    }

    private static readonly string[] ProgramFolders = ["AppData", "node_modules", "site-packages", "venv", "venvs", "bin", "obj", "Windows", "Program Files", "Program Files (x86)", "ProgramData"];

    /// Finds files and folders with words starting with those in the text, the latest first. Skips places full of files that programs made.
    public static List<string> Search(string text, int count)
    {
        var words = new string([.. text.Select(c => char.IsLetterOrDigit(c) ? c : ' ')]).Split(' ', StringSplitOptions.RemoveEmptyEntries);
        if (words.Length == 0) return [];
        var filter = string.Join(" AND ", words.Select(w => $"CONTAINS(System.FileName, '\"{w}*\"')"));
        var found = new List<string>();
        dynamic connection = Activator.CreateInstance(Type.GetTypeFromProgID("ADODB.Connection")!)!;
        connection.Open("Provider=Search.CollatorDSO;Extended Properties='Application=Windows';");
        try
        {
            var rows = connection.Execute($"SELECT TOP 400 System.ItemPathDisplay FROM SystemIndex WHERE SCOPE='file:' AND {filter} ORDER BY System.DateModified DESC");
            for (; !rows.EOF; rows.MoveNext())
                if (rows.Fields[0].Value is string path && !IsMadeByPrograms(path) && !path.EndsWith(".lnk", StringComparison.OrdinalIgnoreCase))
                    found.Add(path);
        }
        finally
        {
            connection.Close();
        }
        var home = Environment.GetFolderPath(Environment.SpecialFolder.UserProfile);
        return [.. found.OrderByDescending(path => path.StartsWith(home, StringComparison.OrdinalIgnoreCase)).Take(count)]; // Their own files first.
    }

    private static bool IsMadeByPrograms(string path) =>
        path.Split('\\').Any(folder => folder.StartsWith('.') || folder.StartsWith('$') || ProgramFolders.Contains(folder, StringComparer.OrdinalIgnoreCase));
}
