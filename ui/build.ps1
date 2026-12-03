# Builds the pure-Rust Anthos WebGPU/WebGL dashboard into `site/pkg/`.
param(
    [switch]$Serve,
    [int]$Port = 8091
)

$ErrorActionPreference = "Stop"
$uiRoot = Split-Path -Parent $MyInvocation.MyCommand.Path
$repoRoot = Split-Path -Parent $uiRoot
$cacheTmp = Join-Path $repoRoot ".cache\tmp"
$wasmTarget = Join-Path $repoRoot ".cache\wasm-target"
$outPkg = Join-Path $repoRoot "site\pkg"

New-Item -ItemType Directory -Force $cacheTmp, $wasmTarget, $outPkg | Out-Null
$env:TEMP = $cacheTmp
$env:TMP = $cacheTmp
$env:CARGO_TARGET_DIR = $wasmTarget

Push-Location $uiRoot
try {
    cargo build --release --target wasm32-unknown-unknown --offline -j 2
    if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }

    # Parent workspace `.cargo/config.toml` patches zed crates locally and causes Cargo to omit
    # `source = "git+..."` lines in `ui/Cargo.lock`; restore clean tracked lockfile if Cargo.toml is untouched.
    $tomlChanged = git -C $repoRoot diff --name-only -- ui/Cargo.toml
    $lockChanged = git -C $repoRoot diff --name-only -- ui/Cargo.lock
    if (-not $tomlChanged -and $lockChanged) {
        git -C $repoRoot checkout -- ui/Cargo.lock
    }

    $bindgen = Join-Path $env:USERPROFILE ".cargo\bin\wasm-bindgen.exe"
    if (-not (Test-Path $bindgen)) { $bindgen = "wasm-bindgen" }
    & $bindgen --target web --no-typescript --out-dir $outPkg --out-name relay_bench_ui `
        (Join-Path $wasmTarget "wasm32-unknown-unknown\release\relay_bench_ui.wasm")
    if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }

    $wasmOpt = Get-Command wasm-opt -ErrorAction SilentlyContinue
    if ($wasmOpt) {
        $wasm = Join-Path $outPkg "relay_bench_ui_bg.wasm"
        & $wasmOpt.Source -Os --enable-bulk-memory --enable-nontrapping-float-to-int --enable-sign-ext --enable-mutable-globals $wasm -o $wasm
    }

    Get-ChildItem $outPkg -File | Select-Object Name, Length
}
finally {
    Pop-Location
}

if ($Serve) {
    $siteDir = Join-Path $repoRoot "site"
    Write-Host "Serving $siteDir on http://127.0.0.1:$Port"
    python -m http.server $Port --bind 127.0.0.1 -d $siteDir
}
