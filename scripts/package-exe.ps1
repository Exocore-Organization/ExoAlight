# Run in an x64 Visual Studio Developer PowerShell with the Windows SDK.
$ErrorActionPreference = 'Stop'
Push-Location (Join-Path $PSScriptRoot '..')
try {
    Get-Command rc.exe -ErrorAction Stop | Out-Null
    cargo build --locked --release --target x86_64-pc-windows-msvc -p exoalight-app --bin exoalight
    if ($LASTEXITCODE -ne 0) { throw 'Windows build failed' }
    $target = if ($env:CARGO_TARGET_DIR) { $env:CARGO_TARGET_DIR } else { 'target' }
    $dist = New-Item -ItemType Directory -Force -Path (Join-Path $target 'dist')
    $exe = Join-Path $dist.FullName 'ExoAlight.exe'
    Copy-Item (Join-Path $target 'x86_64-pc-windows-msvc/release/exoalight.exe') $exe
    Add-Type -AssemblyName System.Drawing
    $icon = [System.Drawing.Icon]::ExtractAssociatedIcon($exe)
    if (!$icon) { throw 'Missing ExoAlight icon' }
    $icon.Dispose()
    & $exe --help
    if ($LASTEXITCODE -ne 0) { throw 'Windows startup check failed' }
    Get-FileHash $exe -Algorithm SHA256
} finally {
    Pop-Location
}
