# Native Windows build. Run from a checkout with Node, npm and Rust in PATH.
param([switch]$Offline)
$ErrorActionPreference = 'Stop'
Push-Location $PSScriptRoot
try {
    $npmArgs = @('ci','--ignore-scripts','--no-audit')
    $flags = @('--locked','--release')
    if ($Offline) { $flags += '--offline'; $npmArgs += '--offline' }
    npm.cmd @npmArgs
    if ($LASTEXITCODE) { throw 'Dependency installation failed' }
    npm.cmd run build
    if ($LASTEXITCODE) { throw 'UI build failed' }
    cargo test @flags
    if ($LASTEXITCODE) { throw 'Tests failed' }
    cargo build @flags
    if ($LASTEXITCODE) { throw 'Build failed' }
} finally {
    Pop-Location
}
