"""Finish the plain-JavaScript build and the switching entry of the kosmeo package (design section 13).

build-wasm.sh and .ps1 compile the engine for WASM without SIMD (wasm2js has none), bind it with wasm-bindgen's
bundler target into <pkg>/js and turn the module into JavaScript with binaryen's wasm2js. This script then:

- points the glue at the JavaScript module (`kosmeo_bg.wasm.js`) instead of the `.wasm`;
- makes the glue's memory views follow wasm2js's memory: a WASM memory that grows detaches its old buffer, which
  wasm-bindgen's view caches watch for; wasm2js's grows into a new buffer and leaves the old one attached, so the
  caches would keep writing into the old one;
- writes `js/index.js` (the WASM build's API: `init()` resolves at once) and the package's main entry `index.js`,
  which loads the WASM build and switches to the JS build when the page refuses WebAssembly.

Every patch must find its pattern, so a wasm-bindgen upgrade that changes the glue fails here, not in a browser.

Usage: python scripts/build_js.py <pkg-dir>
"""

import re
import sys
from pathlib import Path

pkg = Path(sys.argv[1])
js = pkg / "js"


def patch(path: Path, pattern: str, replacement: str, at_least: int = 1) -> None:
    source = path.read_text(encoding="utf-8")
    patched, count = re.subn(pattern, replacement, source)
    if count < at_least:
        sys.exit(f"{path}: pattern {pattern!r} found {count} times, expected {at_least}; check the wasm-bindgen version")
    path.write_text(patched, encoding="utf-8")


patch(js / "kosmeo.js", r'"\./kosmeo_bg\.wasm"', '"./kosmeo_bg.wasm.js"')
# The typed-array views: renew when the memory's buffer is another one, not only when it was detached
patch(js / "kosmeo_bg.js", r"(cached\w+Memory0)\.byteLength === 0", r"\1.buffer !== wasm.memory.buffer", at_least=3)
patch(
    js / "kosmeo_bg.js",
    r"cachedDataViewMemory0\.buffer\.detached === true \|\| \(cachedDataViewMemory0\.buffer\.detached === undefined && "
    r"cachedDataViewMemory0\.buffer !== wasm\.memory\.buffer\)",
    "cachedDataViewMemory0.buffer !== wasm.memory.buffer",
)
for leftover in ["kosmeo_bg.wasm", "kosmeo_bg.wasm.d.ts", "stripped.wasm"]:
    (js / leftover).unlink(missing_ok=True)

(js / "index.js").write_text(
    """// The plain-JavaScript build of kosmeo (wasm2js), for pages that refuse WebAssembly: the same API and the same
// bytes as the WASM build, about 1.8 times slower. init() resolves at once; there is no module to instantiate.
export { Layout, LayoutResult, Options } from "./kosmeo.js";

export default async function init() {}
""",
    encoding="utf-8",
)
(js / "index.d.ts").write_text(
    """export { Layout, LayoutResult, Options } from "./kosmeo.js";
/** Resolves at once: the JavaScript build has no module to instantiate. */
export default function init(): Promise<void>;
""",
    encoding="utf-8",
)
(pkg / "index.js").write_text(
    """// The kosmeo entry. init() loads the WASM build; where the page refuses WebAssembly (a Content-Security-Policy
// without 'wasm-unsafe-eval', or no WebAssembly at all) it loads the plain-JavaScript build of the same engine
// instead, which gives the same bytes, about 1.8 times slower. The classes are bound once init() resolves.
export let Layout, LayoutResult, Options;
let loaded = null;
let loading = null;

/** Which build init() loaded: "wasm" or "js"; null before it resolves. */
export function backend() {
  return loaded;
}

async function load(input) {
  // Probe with the smallest module so only a refusal picks the JS build; a real load error still throws
  let wasm = true;
  try {
    await WebAssembly.instantiate(new Uint8Array([0, 97, 115, 109, 1, 0, 0, 0]));
  } catch {
    wasm = false;
  }
  // Two literal imports, so bundlers see both builds
  const build = wasm ? await import("./kosmeo.js") : await import("./js/index.js");
  await build.default(input);
  loaded = wasm ? "wasm" : "js";
  ({ Layout, LayoutResult, Options } = build);
}

/** Loads the engine once; later calls return the same promise. */
export default function init(input) {
  loading ??= load(input);
  return loading;
}
""",
    encoding="utf-8",
)
(pkg / "index.d.ts").write_text(
    """export { Layout, LayoutResult, Options } from "./kosmeo.js";
/**
 * Loads the engine: the WASM build, or where the page refuses WebAssembly, the plain-JavaScript build of the same
 * engine. Call it once before using the classes; later calls return the same promise.
 */
export default function init(module_or_path?: unknown): Promise<void>;
/** Which build init() loaded: "wasm" or "js"; null before it resolves. */
export function backend(): "wasm" | "js" | null;
""",
    encoding="utf-8",
)
size = sum((js / name).stat().st_size for name in ["kosmeo.js", "kosmeo_bg.js", "kosmeo_bg.wasm.js"])
print(f"  plain-JS build: {size} bytes")
