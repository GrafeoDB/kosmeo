#!/usr/bin/env bash
# Build the kosmeo package: cargo with the `wasm` profile, wasm-bindgen-cli, a size gate, and the
# .wasm inlined as base64 so consuming apps resolve no extra asset (design section 13). Then the
# plain-JavaScript build for pages that refuse WebAssembly (wasm2js, into pkg/js) and the main
# entry that switches between them. Each entry is built so: every engine in the package root (`kosmeo`), and one
# engine set each in energy/, force/ and layered/ (`kosmeo/energy` and so on), so an app loads only what it draws.
#
# Usage:
#   ./scripts/build-wasm.sh                      # every entry, into crates/bindings/wasm/pkg
#   ./scripts/build-wasm.sh --out-dir path       # another output directory
#   ./scripts/build-wasm.sh --no-size-gate       # report the sizes, apply no limit
#   ./scripts/build-wasm.sh --size-only          # gate the package already built, build nothing
#
# Requirements: rustup target wasm32-unknown-unknown, wasm-bindgen-cli 0.2.130 (the version Cargo.toml pins),
# Node.js 22.18 or newer with npx (binaryen's wasm2js, pinned below; Node strips the TypeScript sources)

set -euo pipefail

CRATE_DIR="crates/bindings/wasm"
OUT_DIR="${CRATE_DIR}/pkg"
SIZE_GATE="yes"
# binaryen for wasm2js, from npm so it runs the same on every platform
BINARYEN="binaryen@132.0.0"
JS_FEATURES="--enable-bulk-memory --enable-nontrapping-float-to-int --enable-sign-ext --enable-mutable-globals"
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
ENTRIES=(
    "|energy,multilevel,layered|499712"
    "energy|energy,multilevel|417792"
    "force|multilevel|327680"
    "layered|layered|327680"
)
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

# Reports a module's size and, with the gate on, fails when its gzipped bytes are over the limit
gate() {
    local module="$1" limit="$2" bytes
    bytes=$(gzip -9 -c "$module" | wc -c)
    echo "  size: $(wc -c < "$module") bytes, ${bytes} gzipped (limit ${limit})"
    if [[ "$SIZE_GATE" == "yes" && "$bytes" -gt "$limit" ]]; then
        echo "Error: ${module}: ${bytes} gzipped bytes is over the ${limit} limit"
        exit 1
    fi
}

# The gate alone, on each built entry's module (the one its `asset` form serves, byte for byte the gated build)
if [[ "$SIZE_ONLY" == "yes" ]]; then
    for entry in "${ENTRIES[@]}"; do
        IFS="|" read -r dir _ limit <<< "$entry"
        MODULE="${OUT_DIR}${dir:+/$dir}/asset/kosmeo_bg.wasm"
        [[ -f "$MODULE" ]] || { echo "Error: no $MODULE; build the package first"; exit 1; }
        echo "kosmeo${dir:+/$dir}"
        gate "$MODULE" "$limit"
    done
    exit 0
fi

# Built in a sibling folder and swapped in at the end, so a consumer never sees a half-built package and a failed
# build leaves the last good one in place
FINAL_DIR="$OUT_DIR"
OUT_DIR="${FINAL_DIR}.building"
rm -rf "$OUT_DIR"

# python3 where it runs (Linux, macOS), python where only that does (Windows)
if python3 -c "" 2>/dev/null; then PY=python3; else PY=python; fi
JS_TARGET="${CARGO_TARGET_DIR:-target}/js"
WASM_FILE="${CARGO_TARGET_DIR:-target}/wasm32-unknown-unknown/wasm/kosmeo_wasm.wasm"

# One entry into its folder: the WASM build (inlined, and as a file in asset/), the plain-JS build in js/, and the
# entry files over them
build_entry() {
    local dest="$1" features="$2" limit="$3"
    echo "Building WASM: $4 (features ${features}, profile wasm)"
    cargo build --target wasm32-unknown-unknown --profile wasm -p kosmeo-wasm --no-default-features --features "$features"

    echo "  wasm-bindgen..."
    mkdir -p "$dest"
    wasm-bindgen --target web --out-dir "$dest" --out-name kosmeo "$WASM_FILE"
    # -Os after wasm-bindgen: 18 KB less gzipped and 45 % less raw (most of the inlined text); it keeps IEEE semantics,
    # and the identical check proves the bytes. Features come from the module's own target_features section
    echo "  wasm-opt -Os..."
    npx -y -p "$BINARYEN" wasm-opt "$dest/kosmeo_bg.wasm" -Os -o "$dest/kosmeo_bg.wasm"
    gate "$dest/kosmeo_bg.wasm" "$limit"

    # The glue as wasm-bindgen wrote it, beside the module, for the asset form (a fetched .wasm instead of the inlined one)
    mkdir -p "$dest/asset"
    cp "$dest/kosmeo.js" "$dest/kosmeo.d.ts" "$dest/kosmeo_bg.wasm" "$dest/asset/"

    echo "  inlining the module..."
    "$PY" scripts/inline_wasm.py "$dest"

    echo "  the plain-JS build (wasm2js)..."
    # No SIMD (wasm2js has none) and no later features: RUSTFLAGS replaces the +simd128 of .cargo/config.toml
    RUSTFLAGS="-C target-cpu=mvp" CARGO_TARGET_DIR="$JS_TARGET" cargo build --target wasm32-unknown-unknown --profile wasm \
        -p kosmeo-wasm --no-default-features --features "$features"
    mkdir -p "$dest/js"
    # The precompiled standard library marks reference types in the feature section, which would make wasm-bindgen
    # expect an externref table the MVP build doesn't have (and wasm2js takes only one table): drop the section
    npx -y -p "$BINARYEN" wasm-opt "$JS_TARGET/wasm32-unknown-unknown/wasm/kosmeo_wasm.wasm" $JS_FEATURES --strip-target-features -o "$dest/js/stripped.wasm"
    wasm-bindgen --target bundler --out-dir "$dest/js" --out-name kosmeo "$dest/js/stripped.wasm"
    # The precompiled standard library uses these post-MVP features; wasm2js lowers them
    npx -y -p "$BINARYEN" wasm2js "$dest/js/kosmeo_bg.wasm" -O2 $JS_FEATURES -o "$dest/js/kosmeo_bg.wasm.js"
    "$PY" scripts/build_js.py "$dest"
    # Types for the raw module, which is inlined and not shipped
    rm -f "$dest/kosmeo_bg.wasm.d.ts"
}

for entry in "${ENTRIES[@]}"; do
    IFS="|" read -r dir features limit <<< "$entry"
    build_entry "${OUT_DIR}${dir:+/$dir}" "$features" "$limit" "kosmeo${dir:+/$dir}"
done
cp "$CRATE_DIR/package.json" "$CRATE_DIR/jsr.json" "$CRATE_DIR/entries.d.ts" "$CRATE_DIR/graphology.d.ts" "$CRATE_DIR/cytoscape.d.ts" "$CRATE_DIR/reactflow.d.ts" LICENSE NOTICE README.md "$OUT_DIR/"
"$PY" scripts/build_js.py --strip "$CRATE_DIR/entries.ts" "$OUT_DIR/entries.js"
for adapter in graphology cytoscape reactflow boxes; do
    "$PY" scripts/build_js.py --strip "$CRATE_DIR/$adapter.ts" "$OUT_DIR/$adapter.js"
done
# Each exported JS file names its declarations, which JSR needs to pair them
"$PY" scripts/self_types.py "$OUT_DIR"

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
