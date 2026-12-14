# The checks of .github/workflows/ci.yml, locally: formatting and clippy (all features and each
# engine alone), tests, the recipes, the lab's self-checks, typos and cargo-deny. With -Full also the WASM
# package build and its checks, and the Python wheel's tests, lint and types (slow). A missing tool
# skips its step with a message instead of failing. Runs from any folder. Usage:
#
#   .\scripts\ci-local.ps1           # quick: everything except the WASM and Python package builds
#   .\scripts\ci-local.ps1 -Full     # everything CI runs

param([switch]$Full)

$ErrorActionPreference = "Stop"
# Every path below is relative to the repository root
Set-Location (Split-Path $PSScriptRoot)

function Invoke-Check([string]$Command) {
    Write-Host "`n== $Command =="
    Invoke-Expression $Command
    if ($LASTEXITCODE -ne 0) { Write-Host "Failed: $Command"; exit $LASTEXITCODE }
}

function Test-Have([string]$Tool) { return $null -ne (Get-Command $Tool -ErrorAction SilentlyContinue) }
# The .ts check scripts need Node's native type stripping: 22.18+ or 23+
function Test-NodeModern {
    if (-not (Test-Have "node")) { return $false }
    $v = (node -e 'process.stdout.write(process.versions.node)').Split(".") | ForEach-Object { [int]$_ }
    return ($v[0] -gt 22) -or (($v[0] -eq 22) -and ($v[1] -ge 18))
}

Invoke-Check "cargo fmt --all -- --check"

Invoke-Check "cargo clippy --workspace --all-targets -- -D warnings"
foreach ($Features in @("", "energy", "multilevel", "layered")) {
    Invoke-Check "cargo clippy -p kosmeo --no-default-features --features '$Features' --all-targets -- -D warnings"
}

Invoke-Check "cargo test --workspace"
foreach ($Features in @("", "energy", "multilevel", "layered")) {
    Invoke-Check "cargo test -p kosmeo --no-default-features --features '$Features'"
}
Invoke-Check "cargo run --release -p kosmeo-test-graphs --example recipes"
if (Test-Have "python") { Invoke-Check "python scripts/test_publish_order.py"; Invoke-Check "python scripts/test_self_types.py"; Invoke-Check "python scripts/test_check_jsr.py" } else { Write-Host "python not found; skipped (CI runs it)" }

Write-Host "`n== lab self-checks =="
if (Test-Have "uv") {
    Push-Location lab
    try {
        Invoke-Check "uv run --with numpy --with networkx --with scipy python test_energy.py"
        Invoke-Check "uv run --with numpy --with networkx --with scipy python test_graphs.py"
    } finally { Pop-Location }
} else {
    Write-Host "uv not found; skipped (CI runs the lab tests through uv)"
}

Write-Host "`n== repo scripts =="
if (Test-Have "bash") {
    foreach ($Script in @("test_ci_changes.sh", "test_check_versions.sh", "check-view-boundary.sh imports")) { Invoke-Check "bash scripts/$Script" }
} else { Write-Host "bash not found; skipped" }

Write-Host "`n== policy: typos =="
if (Test-Have "typos") { Invoke-Check "typos" } else { Write-Host "typos not found; skipped" }

Write-Host "`n== policy: cargo deny =="
if (Test-Have "cargo-deny") { Invoke-Check "cargo deny check" } else { Write-Host "cargo-deny not found; skipped" }

if ($Full) {
    Write-Host "`n== wasm package =="
    if ((Test-NodeModern) -and (Test-Have "wasm-bindgen") -and ((rustup target list --installed) -match "wasm32-unknown-unknown")) {
        Invoke-Check ".\scripts\build-wasm.ps1"
        Invoke-Check "node scripts/check-wasm.ts"
        # The main entry switches to the plain-JS build where WebAssembly is refused (design section 13)
        Invoke-Check "node scripts/check-fallback.ts"
        # What JSR gets: npm's exports without the JS fallback, within JSR's size limits
        if (Test-Have "python") { Invoke-Check "python scripts/check_jsr.py crates/bindings/wasm/pkg" }
        # The option surface and runLayout, on each of the four entries
        foreach ($Entry in @("crates/bindings/wasm/pkg/wasm.js", "crates/bindings/wasm/pkg/index.js", "crates/bindings/wasm/pkg/js/index.js", "crates/bindings/wasm/pkg/asset/index.js")) {
            Invoke-Check "node scripts/check-options.ts $Entry"
            Invoke-Check "node scripts/check-runner.ts $Entry"
        }
        # Native, WASM and the plain-JS build must give the same bytes (design section 11)
        New-Item -ItemType Directory -Force -Path target/identical | Out-Null
        Invoke-Check "cargo run --release -p kosmeo-test-graphs --example identical -- target/identical"
        Invoke-Check "node scripts/check-identical.ts target/identical"
        Invoke-Check "node scripts/check-identical.ts target/identical crates/bindings/wasm/pkg/js/index.js"
        Invoke-Check "node scripts/check-identical.ts target/identical crates/bindings/wasm/pkg/asset/index.js"
        # Each engine entry on the cases of the presets it draws
        foreach ($Engine in @("energy", "force", "layered")) {
            Invoke-Check "node scripts/check-identical.ts target/identical crates/bindings/wasm/pkg/$Engine/kosmeo.js"
        }
    } else {
        Write-Host "node 22.18+, wasm-bindgen or the wasm32 target is missing; skipped"
    }

    Write-Host "`n== kit (kosmeo-view) =="
    if ((Test-NodeModern) -and (Test-Path "crates/bindings/wasm/pkg/kosmeo.js") -and (Test-Have "bash")) {
        # As CI installs: the lockfile as it is, never updated (a dev server holding node_modules open fails it)
        Invoke-Check "npm ci --no-audit --no-fund"
        # The engine's adapters, which need the workspace's dev dependencies
        Invoke-Check "node scripts/check-graphology.ts"
        Invoke-Check "node scripts/check-adapters.ts"
        Invoke-Check "npx tsc -p scripts/adapter-types"
        # Needs Playwright's Chromium (npx -w kosmeo-view playwright install chromium)
        node -e 'const { chromium } = require(''playwright''); process.exit(require(''fs'').existsSync(chromium.executablePath()) ? 0 : 1)'
        if ($LASTEXITCODE -eq 0) {
            Invoke-Check "node scripts/check-bundlers.ts"
            Invoke-Check 'node scripts/check-gpu.ts --software uniform-1000 "weights 1 to 100" "every option" "half the nodes" "5 nodes" device'
        } else { Write-Host "Playwright's Chromium not installed; bundler and GPU checks skipped (CI runs them)" }
        Invoke-Check "bash scripts/test_check_view_boundary.sh"
        Invoke-Check "bash scripts/check-view-boundary.sh"
        foreach ($Script in @("typecheck", "lint", "test", "build", "size")) { Invoke-Check "npm run view:$Script" }
        if (Test-Have "python") { Invoke-Check "python scripts/check_jsr.py view" }
        # The screenshot baselines are Linux renders: Playwright runs in Docker here
        # Through cmd: under "Stop", PowerShell 5.1 turns docker's stderr into a terminating error
        $DockerUp = $false
        if (Test-Have "docker") { cmd /c "docker info >nul 2>&1"; $DockerUp = ($LASTEXITCODE -eq 0) }
        if ($DockerUp) { Invoke-Check "npm run view:e2e" } else { Write-Host "Docker not running; screenshot tests skipped (CI runs them)" }
    } else {
        Write-Host "node 22.18+, bash or the built engine package is missing; skipped"
    }

    Write-Host "`n== python package =="
    if ((Test-Have "maturin") -and (Test-Have "uv")) {
        # A wheel of an earlier version would be tested instead: build into an emptied folder
        Remove-Item crates/bindings/python/dist/*.whl -ErrorAction SilentlyContinue
        Push-Location crates/bindings/python
        try { Invoke-Check "maturin build --release --out dist" } finally { Pop-Location }
        $Wheel = (Get-ChildItem crates/bindings/python/dist/*.whl | Select-Object -First 1).Name
        Invoke-Check "uv run --no-project --python 3.13 --with crates/bindings/python/dist/$Wheel --with networkx --with igraph --with numpy --with pytest pytest crates/bindings/python/tests"
        # The lab's check of the Rust engine through the same wheel
        Invoke-Check "uv run --no-project --python 3.13 --with crates/bindings/python/dist/$Wheel --with numpy --with networkx --with scipy python lab/test_rust.py"
        # ruff and ty against the built wheel so the native _kosmeo import resolves; versions as ci.yml pins them
        Push-Location crates/bindings/python
        try {
            Invoke-Check "uvx ruff@0.17.6 check"
            Invoke-Check "uvx ruff@0.17.6 format --check"
            Invoke-Check "uvx --with dist/$Wheel --with pytest --with networkx --with igraph 'ty==1.0.0' check python tests"
        } finally { Pop-Location }
        # The sdist holds no build output, with the wheel just built sitting in dist/
        Invoke-Check "uv run --no-project python scripts/test_check_sdist.py"
        Remove-Item -Recurse -Force target/sdist -ErrorAction SilentlyContinue
        Invoke-Check "uvx maturin sdist -m crates/bindings/python/Cargo.toml --out target/sdist"
        $Sdist = (Get-ChildItem target/sdist/*.tar.gz | Select-Object -First 1).FullName
        Invoke-Check "uv run --no-project python scripts/check_sdist.py '$Sdist'"
    } else {
        Write-Host "maturin or uv missing; skipped"
    }
}

Write-Host "All checks passed"
