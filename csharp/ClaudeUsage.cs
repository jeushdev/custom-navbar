using System.Diagnostics;
using System.IO;
using System.Text;
using System.Text.Json;

namespace CustomDock;

public sealed record UsageWindow(double UsedPercent, DateTimeOffset ResetsAt);

/// Claude Code sends plan usage to its status line command. The dock is that command, and keeps the last reading.
public static class ClaudeUsage
{
    private static readonly string FilePath = Path.Combine(DockSettings.Folder, "claude-usage.json");

    /// Claude Code allows one status line command, so this also runs the one that was there before, if given.
    public static void SaveFromStatusLine(string? nextCommand)
    {
        using var input = new StreamReader(Console.OpenStandardInput(), Encoding.UTF8);
        var json = input.ReadToEnd();
        if (nextCommand != null) PassOn(nextCommand, json);
        if (Parse(json) is not { } usage) return;
        Directory.CreateDirectory(DockSettings.Folder);
        File.WriteAllText(FilePath, JsonSerializer.Serialize(usage));
        using var output = new StreamWriter(Console.OpenStandardOutput());
        output.Write($"5-hour limit: {usage.UsedPercent:0}% used, resets {usage.ResetsAt.LocalDateTime:t}");
    }

    private static void PassOn(string command, string json)
    {
        using var process = Process.Start(new ProcessStartInfo("cmd.exe", ["/c", command.Replace('/', '\\')])
        {
            RedirectStandardInput = true,
            StandardInputEncoding = new UTF8Encoding(false),
            UseShellExecute = false,
            CreateNoWindow = true,
        })!;
        try
        {
            using var target = process.StandardInput;
            target.Write(json);
        }
        catch (IOException)
        {
            // The command finished without reading its input.
        }
        process.WaitForExit();
    }

    public static UsageWindow? Read()
    {
        try
        {
            var usage = JsonSerializer.Deserialize<UsageWindow>(File.ReadAllText(FilePath));
            return usage?.ResetsAt > DateTimeOffset.Now ? usage : null;
        }
        catch (Exception e) when (e is IOException or JsonException)
        {
            return null;
        }
    }

    private static UsageWindow? Parse(string json)
    {
        try
        {
            using var document = JsonDocument.Parse(json);
            return document.RootElement.TryGetProperty("rate_limits", out var limits)
                && limits.TryGetProperty("five_hour", out var window)
                && window.TryGetProperty("used_percentage", out var used)
                && window.TryGetProperty("resets_at", out var resets)
                ? new UsageWindow(used.GetDouble(), DateTimeOffset.FromUnixTimeSeconds((long)resets.GetDouble()))
                : null;
        }
        catch (JsonException)
        {
            return null;
        }
    }
}
