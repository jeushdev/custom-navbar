# Runs every check that shows nothing on the screen. The real docks run beyond the left edge of all screens.
# -Quick leaves those out, as GitHub does.
param([switch]$Quick)
$ErrorActionPreference = 'Stop'
$root = Split-Path $PSScriptRoot
$rust = Join-Path $root 'rust'
function Invoke-Step {
    $command, $rest = $args | ForEach-Object { $_ } # Lists among the words are taken apart.
    "> $command $rest"
    & $command $rest
    if ($LASTEXITCODE) { throw "failed: $command $rest" }
}

# Of the trial, only the measuring tool is still in use.
foreach ($part in @($rust, '--all-targets'), @("$rust/installer", '--all-targets'), @("$rust/trial", '--bin', 'measure')) {
    Push-Location $part[0]
    try {
        Invoke-Step cargo fmt --check
        Invoke-Step cargo clippy --quiet $part[1..($part.Count - 1)] '--' -D warnings
    } finally { Pop-Location }
}
Invoke-Step cargo test --quiet --manifest-path "$rust/Cargo.toml"
if (-not $Quick) {
    $before = $env:DOCKCRAFT_TESTS_UNSEEN
    $env:DOCKCRAFT_TESTS_UNSEEN = 1
    try {
        foreach ($name in 'behaviour', 'widgets') {
            Invoke-Step cargo test --quiet --manifest-path "$rust/Cargo.toml" --test $name '--' --ignored
        }
    } finally { $env:DOCKCRAFT_TESTS_UNSEEN = $before }
}
Invoke-Step python -I "$PSScriptRoot/links.py"
Invoke-Step python -I "$PSScriptRoot/map.py"
'All checks passed.'
