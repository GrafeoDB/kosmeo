"""Inline the wasm-bindgen output's .wasm into its JS module as base64.

The package then needs no separate .wasm asset: `init()` with no argument instantiates the inlined bytes, so a
consuming app's bundler (Vite library mode, webpack, Next.js) has nothing to resolve. Run by build-wasm.sh and .ps1.

Usage: python scripts/inline_wasm.py <pkg-dir>
"""

import base64
import sys
from pathlib import Path

pkg = Path(sys.argv[1])
js = pkg / "kosmeo.js"
wasm = pkg / "kosmeo_bg.wasm"
source = js.read_text(encoding="utf-8")
default = "new URL('kosmeo_bg.wasm', import.meta.url)"
if default not in source:
    sys.exit(f"{js}: wasm-bindgen's default module URL not found; check the wasm-bindgen version")
inlined = base64.b64encode(wasm.read_bytes()).decode("ascii")
# Decoded by Uint8Array.fromBase64 where the platform has it, else by a plain loop: Uint8Array.from with a callback
# per byte took 27 ms of init() for the 478 KB module (Node 22), the loop 3.5 ms
decode = (
    "((s) => { if (Uint8Array.fromBase64) return Uint8Array.fromBase64(s); const t = atob(s); "
    "const b = new Uint8Array(t.length); for (let i = 0; i < t.length; i++) b[i] = t.charCodeAt(i); return b; })"
)
bytes_expr = f"{decode}('{inlined}')"
js.write_text(source.replace(default, bytes_expr), encoding="utf-8")
wasm.unlink()
print(f"  inlined {len(inlined)} base64 characters into {js.name}")
