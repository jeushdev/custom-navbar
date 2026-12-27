using System.Runtime.InteropServices;
using Windows.Networking.Connectivity;

namespace CustomDock;

public sealed record Battery(int Percent, bool PluggedIn);
public sealed record Network(string Name, int Bars, bool IsWifi);

public static class DeviceStatus
{
    public static Battery? ReadBattery() =>
        GetSystemPowerStatus(out var power) && power.Percent <= 100 ? new(power.Percent, power.AcLine == 1) : null;

    public static Network? ReadNetwork()
    {
        try
        {
            if (NetworkInformation.GetInternetConnectionProfile() is not { } profile) return null;
            return new(profile.ProfileName, profile.GetSignalBars() ?? 5, profile.IsWlanConnectionProfile);
        }
        catch (COMException)
        {
            return null; // The network service is restarting, for example after sleep.
        }
    }

    [StructLayout(LayoutKind.Sequential)]
    private struct PowerStatus
    {
        public byte AcLine, BatteryFlag, Percent, SaverOn;
        public int SecondsLeft, SecondsFull;
    }

    [DllImport("kernel32.dll")]
    private static extern bool GetSystemPowerStatus(out PowerStatus status);
}
