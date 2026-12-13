$ErrorActionPreference = "Stop"

Write-Host "==> Building SYNKRO for Windows (x86_64-pc-windows-msvc)..."
cargo build --release -p synkro-windows -p synkro-node

$outDir = Join-Path $PSScriptRoot "dist"
New-Item -ItemType Directory -Force -Path $outDir | Out-Null

Copy-Item "..\..\target\release\synkro-windows.exe" (Join-Path $outDir "synkro-windows.exe") -Force
Copy-Item "..\..\target\release\synkro-node.exe" (Join-Path $outDir "synkro-node.exe") -Force

Write-Host "==> Done! Binaries in $outDir"
