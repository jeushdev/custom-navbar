using System.Windows;

namespace CustomDock;

public static class Program
{
    [STAThread]
    public static void Main(string[] args)
    {
        if (args is ["--claude-statusline", .. var next]) ClaudeUsage.SaveFromStatusLine(next.FirstOrDefault());
        else if (args is ["--guard", var dockId]) Taskbar.Guard(int.Parse(dockId));
        else RunDock();
    }

    private static void RunDock()
    {
        using var instance = new Mutex(true, "CustomDock.SingleInstance", out var isFirst);
        if (!isFirst) return;
        new Application().Run(new DockWindow());
    }
}
