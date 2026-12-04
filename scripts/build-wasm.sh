#!/usr/bin/env bash
# Build the kosmeo package: cargo with the `wasm` profile, wasm-bindgen-cli, a size gate, and the
# .wasm inlined as base64 so consuming apps resolve no extra asset (design section 13). Then the
# plain-JavaScript build for pages that refuse WebAssembly (wasm2js, into pkg/js) and the main
# entry that switches between them.
#
# Usage:
#   ./scripts/build-wasm.sh                      # all engines, into crates/bindings/wasm/pkg
#   ./scripts/build-wasm.sh --out-dir path       # another output directory
#   ./scripts/build-wasm.sh --no-size-gate       # report the size, apply no limit
#   ./scripts/build-wasm.sh --size-only          # gate the package already built, build nothing
#
# Requirements: rustup target wasm32-unknown-unknown, wasm-bindgen-cli 0.2.130 (the version Cargo.toml pins),
# Node.js with npx (binaryen's wasm2js, pinned below)

set -euo pipefail

CRATE_DIR="crates/bindings/wasm"
OUT_DIR="${CRATE_DIR}/pkg"
SIZE_GATE="yes"
# binaryen for wasm2js, from npm so it runs the same on every platform
BINARYEN="binaryen@132.0.0"
JS_FEATURES="--enable-bulk-memory --enable-nontrapping-float-to-int --enable-sign-ext --enable-mutable-globals"
# Gzipped bytes the module may take: every engine in one module (Steven, 2026-12-01). Release prep splits the build
# per engine (energy, multilevel, layered as features), so an app loads only what it uses.
# shortcut: raised from 320 KiB (327680) until the per-engine split; then the gate goes back to 320 KiB per entry
MAX_GZIP=368640
SIZE_ONLY="no"

while [[ $# -gt 0 ]]; do
    case $1 in
        --out-dir)      OUT_DIR="$2"; shift 2 ;;
        --no-size-gate) SIZE_GATE="no"; shift ;;
        --size-only)    SIZE_ONLY="yes"; shift ;;
        *)              echo "Unknown option: $1"; exit 1 ;;
    esac
done
# A trailing slash would put .building and .old inside the package instead of beside it
[ "$OUT_DIR" = "/" ] || OUT_DIR="${OUT_DIR%/}"

# The gate alone, on the built package's module (the one `kosmeo/asset` serves, byte for byte the gated build)
if [[ "$SIZE_ONLY" == "yes" ]]; then
    MODULE="$OUT_DIR/asset/kosmeo_bg.wasm"
    [[ -f "$MODULE" ]] || { echo "Error: no $MODULE; build the package first"; exit 1; }
    BYTES=$(gzip -9 -c "$MODULE" | wc -c)
    echo "  size: $(wc -c < "$MODULE") bytes, ${BYTES} gzipped"
    if [[ "$BYTES" -gt "$MAX_GZIP" ]]; then
        echo "Error: ${BYTES} gzipped bytes is over the ${MAX_GZIP} limit"
        exit 1
    fi
    exit 0
fi

# Built in a sibling folder and swapped in at the end, so a consumer never sees a half-built package and a failed
# build leaves the last good one in place
FINAL_DIR="$OUT_DIR"
OUT_DIR="${FINAL_DIR}.building"
rm -rf "$OUT_DIR"

echo "Building WASM (profile: wasm)"
cargo build --target wasm32-unknown-unknown --profile wasm -p kosmeo-wasm
WASM_FILE="${CARGO_TARGET_DIR:-target}/wasm32-unknown-unknown/wasm/kosmeo_wasm.wasm"

echo "  wasm-bindgen..."
rm -rf "$OUT_DIR"
mkdir -p "$OUT_DIR"
wasm-bindgen --target web --out-dir "$OUT_DIR" --out-name kosmeo "$WASM_FILE"
# -Os after wasm-bindgen: 18 KB less gzipped and 45 % less raw (most of the inlined text); it keeps IEEE semantics,
# and the identical check proves the bytes. Features come from the module's own target_features section
echo "  wasm-opt -Os..."
npx -y -p "$BINARYEN" wasm-opt "$OUT_DIR/kosmeo_bg.wasm" -Os -o "$OUT_DIR/kosmeo_bg.wasm"

BYTES=$(gzip -9 -c "$OUT_DIR/kosmeo_bg.wasm" | wc -c)
echo "  size: $(wc -c < "$OUT_DIR/kosmeo_bg.wasm") bytes, ${BYTES} gzipped"
if [[ "$SIZE_GATE" == "yes" && "$BYTES" -gt "$MAX_GZIP" ]]; then
    echo "Error: ${BYTES} gzipped bytes is over the ${MAX_GZIP} limit"
    exit 1
fi

# The glue as wasm-bindgen wrote it, beside the module, for `kosmeo/asset` (a fetched .wasm instead of the inlined one)
mkdir -p "$OUT_DIR/asset"
cp "$OUT_DIR/kosmeo.js" "$OUT_DIR/kosmeo.d.ts" "$OUT_DIR/kosmeo_bg.wasm" "$OUT_DIR/asset/"

echo "  inlining the module..."
# python3 where it runs (Linux, macOS), python where only that does (Windows)
if python3 -c "" 2>/dev/null; then PY=python3; else PY=python; fi
"$PY" scripts/inline_wasm.py "$OUT_DIR"

echo "Building the plain-JS build (wasm2js)"
# No SIMD (wasm2js has none) and no later features: RUSTFLAGS replaces the +simd128 of .cargo/config.toml
JS_TARGET="${CARGO_TARGET_DIR:-target}/js"
RUSTFLAGS="-C target-cpu=mvp" CARGO_TARGET_DIR="$JS_TARGET" cargo build --target wasm32-unknown-unknown --profile wasm -p kosmeo-wasm
mkdir -p "$OUT_DIR/js"
# The precompiled standard library marks reference types in the feature section, which would make wasm-bindgen
# expect an externref table the MVP build doesn't have (and wasm2js takes only one table): drop the section
npx -y -p "$BINARYEN" wasm-opt "$JS_TARGET/wasm32-unknown-unknown/wasm/kosmeo_wasm.wasm" $JS_FEATURES --strip-target-features -o "$OUT_DIR/js/stripped.wasm"
wasm-bindgen --target bundler --out-dir "$OUT_DIR/js" --out-name kosmeo "$OUT_DIR/js/stripped.wasm"
# The precompiled standard library uses these post-MVP features; wasm2js lowers them
npx -y -p "$BINARYEN" wasm2js "$OUT_DIR/js/kosmeo_bg.wasm" -O2 $JS_FEATURES -o "$OUT_DIR/js/kosmeo_bg.wasm.js"
"$PY" scripts/build_js.py "$OUT_DIR"

cp "$CRATE_DIR/package.json" LICENSE NOTICE "$OUT_DIR/"
# Types for the raw module, which is inlined and not shipped
rm -f "$OUT_DIR/kosmeo_bg.wasm.d.ts"

rm -rf "${FINAL_DIR}.old"
if [[ ! -d "$FINAL_DIR" ]]; then
    mv "$OUT_DIR" "$FINAL_DIR"
elif mv "$FINAL_DIR" "${FINAL_DIR}.old" 2>/dev/null; then
    if ! mv "$OUT_DIR" "$FINAL_DIR"; then
        mv "${FINAL_DIR}.old" "$FINAL_DIR"
        exit 1
    fi
    rm -rf "${FINAL_DIR}.old"
else
    # Windows refuses to rename a folder another process holds open (a dev server watching the linked package):
    # copy the finished build over it, then drop the files it no longer has
    cp -rf "$OUT_DIR"/. "$FINAL_DIR"/
    (cd "$OUT_DIR" && find . -type f | sort) > "${FINAL_DIR}.new.list"
    (cd "$FINAL_DIR" && find . -type f | sort) | comm -13 "${FINAL_DIR}.new.list" - |
        while read -r stale; do rm -f "$FINAL_DIR/$stale"; done
    rm -rf "$OUT_DIR" "${FINAL_DIR}.new.list"
fi
echo "Done: $FINAL_DIR"
