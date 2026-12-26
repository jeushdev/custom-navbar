# Builds the installer from the dock as it is now. It needs nothing but Rust, and installs nothing.
$ErrorActionPreference = 'Stop'
$root = Split-Path $PSScriptRoot
$out = Join-Path $PSScriptRoot 'out'
function Invoke-Step { & $args[0] $args[1..($args.Count - 1)]; if ($LASTEXITCODE) { throw "$args failed" } }
New-Item -ItemType Directory -Force $out | Out-Null
$version = (Select-String '^version = "(.+)"' (Join-Path $root 'Cargo.toml')).Matches[0].Groups[1].Value
Push-Location $root
try { Invoke-Step cargo build --release --bin dockcraft } finally { Pop-Location }
Push-Location $PSScriptRoot
try {
    Invoke-Step cargo build --release --bin pack
    Invoke-Step target/release/pack.exe "$root/target/release/dockcraft.exe" "$out/dockcraft.exe" 'Dockcraft'
    $env:DOCKCRAFT_PROGRAM = "$out/dockcraft.exe"
    Invoke-Step cargo build --release --bin dockcraft-installer
    Invoke-Step target/release/pack.exe target/release/dockcraft-installer.exe "$out/Dockcraft-Setup-$version.exe" 'Installs Dockcraft'
} finally { Pop-Location; Remove-Item Env:DOCKCRAFT_PROGRAM -ErrorAction SilentlyContinue }
