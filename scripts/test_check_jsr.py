"""Self-checks for check_jsr.py: run with `python scripts/test_check_jsr.py`."""

import json
import tempfile
from pathlib import Path

import check_jsr
from check_jsr import names, problems

NPM = {
    ".": {"types": "./index.d.ts", "default": "./index.js"},
    "./js": {"types": "./js/index.d.ts", "default": "./js/index.js"},
    "./wasm": {"types": "./wasm.d.ts", "default": "./wasm.js"},
    "./energy": {"types": "./energy/index.d.ts", "default": "./energy/index.js"},
    "./energy/js": {"types": "./energy/js/index.d.ts", "default": "./energy/js/index.js"},
    "./energy/wasm": {"types": "./energy/wasm.d.ts", "default": "./energy/wasm.js"},
    "./entries": {"types": "./entries.d.ts", "default": "./entries.js"},
}
MAIN_TYPES = 'export { Layout } from "./kosmeo.js";\nexport default function init(): Promise<void>;\nexport function backend(): "wasm" | "js" | null;\n'
WASM_TYPES = 'export * from "./kosmeo.js";\nexport { default } from "./kosmeo.js";\nexport function backend(): "wasm" | "js" | null;\n'
GLUE_TYPES = (
    "export class Layout {}\nexport function initSync(): void;\nexport default function __wbg_init(): Promise<void>;\n"
)
TYPES = {
    "index.d.ts": MAIN_TYPES,
    "wasm.d.ts": WASM_TYPES,
    "kosmeo.d.ts": GLUE_TYPES,
    "energy/index.d.ts": MAIN_TYPES,
    "energy/wasm.d.ts": WASM_TYPES,
    "energy/kosmeo.d.ts": GLUE_TYPES,
    "entries.d.ts": "export function entryOf(name: string): string;\n",
}
JS = [
    "index.js",
    "js/index.js",
    "wasm.js",
    "kosmeo.js",
    "energy/index.js",
    "energy/js/index.js",
    "energy/wasm.js",
    "energy/kosmeo.js",
    "entries.js",
    "LICENSE",
]
# JSR's set: npm's without the JS fallback, the bare entries on the WASM build
JSR = {
    ".": "./wasm.js",
    "./wasm": "./wasm.js",
    "./energy": "./energy/wasm.js",
    "./energy/wasm": "./energy/wasm.js",
    "./entries": "./entries.js",
}
INCLUDE = [
    "wasm.js",
    "wasm.d.ts",
    "kosmeo.js",
    "kosmeo.d.ts",
    "energy/wasm.js",
    "energy/wasm.d.ts",
    "energy/kosmeo.js",
    "energy/kosmeo.d.ts",
    "entries.js",
    "entries.d.ts",
    "LICENSE",
]


def package(jsr_exports=JSR, include=INCLUDE, drop=(), sizes=None, types=None, npm=NPM):
    root = Path(tempfile.mkdtemp())
    (root / "package.json").write_text(json.dumps({"exports": npm}), encoding="utf-8")
    jsr = {"exports": jsr_exports, "publish": {"include": include, "exclude": ["!" + p for p in include]}}
    (root / "jsr.json").write_text(json.dumps(jsr), encoding="utf-8")
    for name, text in {**{f: "x" * (sizes or {}).get(f, 10) for f in JS}, **TYPES, **(types or {})}.items():
        if name in drop:
            continue
        (root / name).parent.mkdir(parents=True, exist_ok=True)
        (root / name).write_text(text, encoding="utf-8")
    return root


def says(found, text):
    assert any(text in p for p in found), f"expected '{text}' in {found}"


assert problems(package()) == [], problems(package())

# A declaration file's names, re-exports followed
assert names(package() / "wasm.d.ts") == {"Layout", "initSync", "default", "backend"}, names(package() / "wasm.d.ts")
assert names(package() / "index.d.ts") == {"Layout", "default", "backend"}
# An inline type modifier is no part of the name
inline = 'export { type Foo, type Bar as Baz, Qux } from "./kosmeo.js";\n'
assert names(package(types={"entries.d.ts": inline}) / "entries.d.ts") == {"Foo", "Baz", "Qux"}

# The exports: npm's without the JS fallback, "." and each engine on the WASM build
says(problems(package({**JSR, "./js": "./js/index.js"})), "./js")
says(problems(package({**JSR, ".": "./index.js"})), '"."')
says(problems(package({k: v for k, v in JSR.items() if k != "./entries"})), "./entries")
# A stylesheet is npm's only: JSR exports modules
assert problems(package(npm={**NPM, "./style.css": "./style.css"})) == []

# An entry with a fallback has a WASM build for JSR to point at
lone = {k: v for k, v in JSR.items() if k != "./energy/wasm"} | {"./energy": "./energy/index.js"}
found = problems(
    package(lone, [*INCLUDE, "energy/index.js"], npm={k: v for k, v in NPM.items() if k != "./energy/wasm"})
)
assert found == ['"./energy" has the fallback "./energy/js" but no "./energy/wasm" for JSR to point at'], found

# The WASM build exports every name the main entry does
says(
    problems(
        package(types={"energy/wasm.d.ts": 'export * from "./kosmeo.js";\nexport { default } from "./kosmeo.js";\n'})
    ),
    "backend",
)

# Every export is published, and exists
says(problems(package(include=[p for p in INCLUDE if p != "wasm.js"])), "./wasm.js")
says(problems(package(drop=["entries.js"])), "entries.js")

# An include may be a glob
assert problems(package(include=["*.js", "*.d.ts", "energy/*", "LICENSE"])) == []

# JSR's limits, held below: the published set under 20 MB in all, no file over 4 MB (the limits shrunk for the test)
check_jsr.MAX_FILE, check_jsr.MAX_TOTAL = 200, 1000
says(problems(package(sizes={"wasm.js": 201})), "wasm.js")
says(
    problems(
        package(
            sizes={"wasm.js": 190, "kosmeo.js": 190, "energy/wasm.js": 190, "energy/kosmeo.js": 190, "entries.js": 190}
        )
    ),
    "1000",
)
# What isn't published doesn't count
assert problems(package(sizes={"js/index.js": 5000})) == []

print("check_jsr: all checks pass")
