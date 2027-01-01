# Build the kosmeo package: cargo with the `wasm` profile, wasm-bindgen-cli, a size gate, and the
# .wasm inlined as base64 so consuming apps resolve no extra asset (design section 13). Then the
# plain-JavaScript build for pages that refuse WebAssembly (wasm2js, into pkg\js) and the main
# entry that switches between them. Each entry is built so: every engine in the package root (`kosmeo`), and one
# engine set each in energy\, force\ and layered\ (`kosmeo/energy` and so on), so an app loads only what it draws.
#
# Usage:
#   .\scripts\build-wasm.ps1                      # every entry, into crates\bindings\wasm\pkg
#   .\scripts\build-wasm.ps1 -OutDir path         # another output directory
#   .\scripts\build-wasm.ps1 -NoSizeGate          # report the sizes, apply no limit
#
# Requirements: rustup target wasm32-unknown-unknown, wasm-bindgen-cli 0.2.130 (the version Cargo.toml pins),
# Node.js 22.18 or newer with npx (binaryen's wasm2js, pinned below; Node strips the TypeScript sources)

param(
    [string]$OutDir = "crates\bindings\wasm\pkg",
    [switch]$NoSizeGate
)

$ErrorActionPreference = "Stop"
# A trailing separator would put .building and .old inside the package instead of beside it
if ($OutDir -notmatch '^[A-Za-z]:[\\/]$') { $OutDir = $OutDir.TrimEnd('\', '/') }
# The entries: folder in the package (empty for the root), kosmeo-wasm's features, and the gzipped bytes its module
# may take. 320 KiB per engine entry; `kosmeo/energy` holds the force engine too (the energy crate uses it) and is
# gated at 408 KiB since 0.4.2 keeps the small parts of `stress` near the largest one (401 KiB then) and for room, from
# 400 KiB since 0.4.0 measures in less time (388 KiB then), from 380 KiB for the GPU's levels and descent
# and 370 KiB for its opt-level 3
# The all-engines entry is gated at 488 KiB on its own, raised in 0.4.2 for the faster rows of `tree` (480.2 KiB then)
# and for room, to 480 KiB in 0.4.0 for opt-level 3 (454 KiB then; 404 KiB at
# opt-level "s") and for the GPU's levels (471 KiB then), and to 420 KiB in 0.3.0 for headroom when step splitting
# took it past 400 KiB, the final gate of 0.2.0 (397 KiB before the review fixes
# and refusals of release prep, 390 KiB before tuning and restarts, 384 KiB before live drag,
# 380 KiB before focus and grouped from 1,000 nodes, 376 KiB before the review fixes and hide in 3D, 360 KiB before
# the 3D energy engine)
$Entries = @(
    @{ Dir = ""; Features = "energy,multilevel,layered"; MaxGzip = 499712 },
    @{ Dir = "energy"; Features = "energy,multilevel"; MaxGzip = 417792 },
    @{ Dir = "force"; Features = "multilevel"; MaxGzip = 327680 },
    @{ Dir = "layered"; Features = "layered"; MaxGzip = 327680 }
)
# binaryen for wasm2js, from npm so it runs the same on every platform
$Binaryen = "binaryen@132.0.0"
$JsFeatures = @("--enable-bulk-memory", "--enable-nontrapping-float-to-int", "--enable-sign-ext", "--enable-mutable-globals")

# Built in a sibling folder and swapped in at the end, so a consumer never sees a half-built package and a failed
# build leaves the last good one in place
$FinalDir = $OutDir
$OutDir = "$FinalDir.building"
if (Test-Path $OutDir) { Remove-Item -Recurse -Force $OutDir }

$Target = if ($env:CARGO_TARGET_DIR) { $env:CARGO_TARGET_DIR } else { "target" }
$WasmFile = Join-Path $Target "wasm32-unknown-unknown\wasm\kosmeo_wasm.wasm"
$JsTarget = Join-Path $Target "js"

# One entry into its folder: the WASM build (inlined, and as a file in asset\), the plain-JS build in js\, and the
# entry files over them
function Build-Entry([string]$Dest, [string]$Features, [int]$MaxGzip, [string]$Name) {
    Write-Host "Building WASM: $Name (features $Features, profile wasm)"
    cargo build --target wasm32-unknown-unknown --profile wasm -p kosmeo-wasm --no-default-features --features $Features
    if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }

    Write-Host "  wasm-bindgen..."
    New-Item -ItemType Directory -Force $Dest | Out-Null
    wasm-bindgen --target web --out-dir $Dest --out-name kosmeo $WasmFile
    if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
    # -Os after wasm-bindgen: 18 KB less gzipped and 45 % less raw (most of the inlined text); it keeps IEEE semantics,
    # and the identical check proves the bytes. Features come from the module's own target_features section
    Write-Host "  wasm-opt -Os..."
    $Wasm = Join-Path $Dest "kosmeo_bg.wasm"
    npx -y -p $Binaryen wasm-opt $Wasm -Os -o $Wasm
    if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }

    # .NET resolves relative paths against the process folder, not PowerShell's current location
    $Raw = [System.IO.File]::ReadAllBytes((Resolve-Path $Wasm).Path)
    $Buffer = New-Object System.IO.MemoryStream
    # Windows PowerShell 5.1 lacks SmallestSize, so there it reads slightly above gzip -9: the gate is stricter, not looser
    $Level = if ([Enum]::GetNames([System.IO.Compression.CompressionLevel]) -contains "SmallestSize") { "SmallestSize" } else { "Optimal" }
    $Gzip = New-Object System.IO.Compression.GZipStream($Buffer, [System.IO.Compression.CompressionLevel]$Level)
    $Gzip.Write($Raw, 0, $Raw.Length); $Gzip.Close()
    $Bytes = $Buffer.ToArray().Length
    Write-Host "  size: $($Raw.Length) bytes, $Bytes gzipped (limit $MaxGzip)"
    if (-not $NoSizeGate -and $Bytes -gt $MaxGzip) {
        Write-Host "Error: ${Wasm}: $Bytes gzipped bytes is over the $MaxGzip limit"
        exit 1
    }

    # The glue as wasm-bindgen wrote it, beside the module, for the asset form (a fetched .wasm instead of the inlined one)
    $AssetDir = Join-Path $Dest "asset"
    New-Item -ItemType Directory -Force $AssetDir | Out-Null
    Copy-Item (Join-Path $Dest "kosmeo.js"), (Join-Path $Dest "kosmeo.d.ts"), $Wasm $AssetDir

    Write-Host "  inlining the module..."
    python scripts/inline_wasm.py $Dest
    if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
    Write-Host "  the plain-JS build (wasm2js)..."
    # No SIMD (wasm2js has none) and no later features: RUSTFLAGS replaces the +simd128 of .cargo/config.toml
    $SavedTarget = $env:CARGO_TARGET_DIR
    $SavedFlags = $env:RUSTFLAGS
    $env:RUSTFLAGS = "-C target-cpu=mvp"
    $env:CARGO_TARGET_DIR = $JsTarget
    cargo build --target wasm32-unknown-unknown --profile wasm -p kosmeo-wasm --no-default-features --features $Features
    $Status = $LASTEXITCODE
    $env:RUSTFLAGS = $SavedFlags
    $env:CARGO_TARGET_DIR = $SavedTarget
    if ($Status -ne 0) { exit $Status }
    $JsDir = Join-Path $Dest "js"
    New-Item -ItemType Directory -Force $JsDir | Out-Null
    # The precompiled standard library marks reference types in the feature section, which would make wasm-bindgen
    # expect an externref table the MVP build doesn't have (and wasm2js takes only one table): drop the section
    npx -y -p $Binaryen wasm-opt (Join-Path $JsTarget "wasm32-unknown-unknown\wasm\kosmeo_wasm.wasm") @JsFeatures --strip-target-features -o (Join-Path $JsDir "stripped.wasm")
    if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
    wasm-bindgen --target bundler --out-dir $JsDir --out-name kosmeo (Join-Path $JsDir "stripped.wasm")
    if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
    # The precompiled standard library uses these post-MVP features; wasm2js lowers them
    npx -y -p $Binaryen wasm2js (Join-Path $JsDir "kosmeo_bg.wasm") -O2 @JsFeatures -o (Join-Path $JsDir "kosmeo_bg.wasm.js")
    if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
    python scripts/build_js.py $Dest
    if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
    # Types for the raw module, which is inlined and not shipped
    Remove-Item -Force -ErrorAction SilentlyContinue (Join-Path $Dest "kosmeo_bg.wasm.d.ts")
}

foreach ($Entry in $Entries) {
    $Dest = if ($Entry.Dir) { Join-Path $OutDir $Entry.Dir } else { $OutDir }
    $Name = if ($Entry.Dir) { "kosmeo/$($Entry.Dir)" } else { "kosmeo" }
    Build-Entry $Dest $Entry.Features $Entry.MaxGzip $Name
}
Copy-Item "crates\bindings\wasm\package.json", "crates\bindings\wasm\jsr.json", "crates\bindings\wasm\entries.d.ts", "crates\bindings\wasm\graphology.d.ts", "crates\bindings\wasm\cytoscape.d.ts", "crates\bindings\wasm\reactflow.d.ts", "LICENSE", "NOTICE", "README.md" $OutDir
python scripts/build_js.py --strip "crates\bindings\wasm\entries.ts" (Join-Path $OutDir "entries.js")
foreach ($Adapter in "graphology", "cytoscape", "reactflow", "boxes") {
    python scripts/build_js.py --strip "crates\bindings\wasm\$Adapter.ts" (Join-Path $OutDir "$Adapter.js")
    if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
}
# Each exported JS file names its declarations, which JSR needs to pair them
python scripts/self_types.py $OutDir
if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }

if (Test-Path "$FinalDir.old") { Remove-Item -Recurse -Force "$FinalDir.old" }
$Swapped = $false
if (-not (Test-Path $FinalDir)) {
    Rename-Item $OutDir (Split-Path $FinalDir -Leaf); $Swapped = $true
} else {
    $Leaf = Split-Path $FinalDir -Leaf
    try { Rename-Item $FinalDir "$Leaf.old" -ErrorAction Stop; $Swapped = $true } catch { }
    if ($Swapped) {
        try { Rename-Item $OutDir $Leaf -ErrorAction Stop }
        catch { Rename-Item "$FinalDir.old" $Leaf; throw }
        Remove-Item -Recurse -Force "$FinalDir.old"
    }
}
if (-not $Swapped) {
    # Windows refuses to rename a folder another process holds open (a dev server watching the linked package):
    # copy the finished build over it, then drop the files it no longer has
    Copy-Item -Recurse -Force (Join-Path $OutDir "*") $FinalDir
    $New = Get-ChildItem -Recurse -File $OutDir | ForEach-Object { $_.FullName.Substring((Resolve-Path $OutDir).Path.Length) }
    Get-ChildItem -Recurse -File $FinalDir | Where-Object { $New -notcontains $_.FullName.Substring((Resolve-Path $FinalDir).Path.Length) } | Remove-Item -Force
    Remove-Item -Recurse -Force $OutDir
}
Write-Host "Done: $FinalDir"
