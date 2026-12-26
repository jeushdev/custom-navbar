# Switches this PC from the C# dock to the Rust one, or back. It keeps both programs and the settings of both.
#   switch.ps1          to the Rust dock that build.ps1 made
#   switch.ps1 -Back    to the C# dock again
#   switch.ps1 -Check   only tells what is there now
# Run it in a normal terminal: from inside the Claude app, changes to the registry and to AppData stay private to that app.
param([switch]$Back, [switch]$Check)
$ErrorActionPreference = 'Stop'
$run = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Run'
$built = Join-Path $PSScriptRoot 'out\dockcraft.exe'
$new = Join-Path $env:LOCALAPPDATA 'Programs\Dockcraft\dockcraft.exe'
$old = [IO.Path]::GetFullPath((Join-Path $PSScriptRoot '..\..\..\..\bin\Release\net10.0-windows10.0.19041.0\CustomDock.exe'))
Add-Type -Namespace Dock -Name Windows -MemberDefinition @'
[DllImport("user32.dll")] static extern bool EnumWindows(Visit visit, IntPtr l);
[DllImport("user32.dll")] static extern uint GetWindowThreadProcessId(IntPtr window, out uint process);
[DllImport("user32.dll")] static extern bool PostMessageW(IntPtr window, uint message, IntPtr w, IntPtr l);
[DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern int GetWindowTextW(IntPtr window, System.Text.StringBuilder text, int length);
delegate bool Visit(IntPtr window, IntPtr l);
public static int Close(uint process, string title) {
    int count = 0;
    EnumWindows((window, l) => {
        uint of; GetWindowThreadProcessId(window, out of);
        var text = new System.Text.StringBuilder(100); GetWindowTextW(window, text, 100);
        if (of == process && text.ToString() == title) { PostMessageW(window, 0x10, IntPtr.Zero, IntPtr.Zero); count++; }
        return true;
    }, IntPtr.Zero);
    return count;
}
'@

function Find-Dock($path) {
    @(Get-CimInstance Win32_Process -Filter "Name='$(Split-Path $path -Leaf)'" | Where-Object { $_.ExecutablePath -eq $path -and $_.CommandLine -notmatch ' --(guard|claude-statusline|area|uninstall)' })
}
# It ends by itself, so that it gives the taskbar back. Nothing is ever killed.
function Close-Dock($path, $title) {
    foreach ($dock in Find-Dock $path) { [void][Dock.Windows]::Close($dock.ProcessId, $title) }
    foreach ($i in 1..40) { if (-not (Find-Dock $path)) { return }; Start-Sleep -Milliseconds 250 }
    throw "The dock did not close: $path"
}
# Explorer starts it, so that it does not belong to this terminal.
function Open-Dock($path) {
    explorer.exe $path
    foreach ($i in 1..40) { Start-Sleep -Milliseconds 250; if (Find-Dock $path) { break } }
    Start-Sleep 6 # One that fails does so right away.
    [bool](Find-Dock $path)
}
function Use-Old {
    Remove-ItemProperty $run Dockcraft -ErrorAction SilentlyContinue
    Set-ItemProperty $run CustomDock "`"$old`""
    if (-not (Find-Dock $old)) { if (-not (Open-Dock $old)) { throw 'The C# dock did not start.' } }
}
function Show-State {
    "Rust dock runs: $([bool](Find-Dock $new)), C# dock runs: $([bool](Find-Dock $old))"
    $now = Get-ItemProperty $run
    "Starts with Windows: $($now.Dockcraft) $($now.CustomDock)"
}

if (-not (Test-Path $old)) { throw "The C# dock is not there: $old" }
if ($Check) { Show-State; "Built: $(Test-Path $built)"; return }
if ($Back) {
    Close-Dock $new 'Dockcraft'
    Use-Old
    Show-State
    return
}
if (-not (Test-Path $built)) { throw 'Build it first with build.ps1.' }
Close-Dock $new 'Dockcraft'
Close-Dock $old 'Custom Dock'
try {
    New-Item -ItemType Directory -Force (Split-Path $new) | Out-Null
    Copy-Item $built $new -Force
    if (-not (Open-Dock $new)) { throw 'The Rust dock did not stay open.' }
    Set-ItemProperty $run Dockcraft "`"$new`""
    Remove-ItemProperty $run CustomDock -ErrorAction SilentlyContinue
} catch {
    "Going back to the C# dock: $_"
    Close-Dock $new 'Dockcraft'
    Use-Old
}
Show-State
