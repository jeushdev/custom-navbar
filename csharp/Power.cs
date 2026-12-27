using System.Diagnostics;
using System.Runtime.InteropServices;

namespace CustomDock;

/// Windows still asks about unsaved work before it signs out, restarts or shuts down.
public static class Power
{
    public static void Lock() => LockWorkStation();
    public static void Sleep() => Task.Run(() => SetSuspendState(false, false, false));
    public static void SignOut() => Run("/l");
    public static void Restart() => Run("/r", "/t", "0");
    public static void ShutDown() => Run("/s", "/hybrid", "/t", "0");

    private static void Run(params string[] arguments) =>
        Process.Start(new ProcessStartInfo("shutdown.exe", arguments) { CreateNoWindow = true, UseShellExecute = false });

    [DllImport("user32.dll")] private static extern bool LockWorkStation();
    [DllImport("powrprof.dll")] private static extern bool SetSuspendState(bool hibernate, bool force, bool disableWakeEvents);
}
