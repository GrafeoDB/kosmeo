"""Checks a built package against what JSR gets (jsr.json beside package.json, as in the engine's built package and the kit's folder).

- JSR's exports are npm's without the plain-JavaScript fallback (`./js` and each `<entry>/js`), and an entry that has
  a fallback (`.`, `./energy`, ...) points at its WASM build (`./wasm`, `./energy/wasm`, ...) instead. That build's
  declarations export every name the entry's do, so the two APIs can't drift apart. A stylesheet (`./style.css`)
  is npm's only: JSR exports modules, so it ships the file without an export.
- Every export is a file JSR publishes (`publish.include`) and exists.
- The published files stay under JSR's limits (jsr.io/docs/quotas-and-limits): under 20 MB in all, none over 4 MB
  (the troubleshooting page's per-file limit, the lower of the two it states).

Usage: python scripts/check_jsr.py <package-dir>
"""

import json
import re
import sys
from pathlib import Path

MAX_TOTAL = 20_000_000
MAX_FILE = 4_000_000

DECLARED = re.compile(
    r"^export\s+(?:declare\s+)?(default\s+)?(?:async\s+)?(?:function|class|interface|type|const|let|var|enum)\s+(\w+)",
    re.MULTILINE,
)
LISTED = re.compile(r"^export\s+(?:type\s+)?\{([^}]*)\}", re.MULTILINE)
STAR = re.compile(r'^export\s+\*\s+from\s+"([^"]+)"', re.MULTILINE)


def names(dts: Path) -> set[str]:
    """The names a declaration file exports, `export * from` followed (without their default)."""
    text = dts.read_text(encoding="utf-8")
    out = {"default" if m.group(1) else m.group(2) for m in DECLARED.finditer(text)}
    for m in LISTED.finditer(text):
        # An inline `type` modifier (`export { type Foo }`) is no part of the name
        items = [re.sub(r"^type\s+", "", item.strip()) for item in m.group(1).split(",")]
        out |= {item.split(" as ")[-1].strip() for item in items if item}
    for m in STAR.finditer(text):
        out |= names(dts.parent / re.sub(r"\.js$", ".d.ts", m.group(1))) - {"default"}
    return out


def target(entry) -> str:
    return entry if isinstance(entry, str) else entry.get("default") or entry.get("import")


def fallback_and_wasm(key: str) -> tuple[str, str]:
    return ("./js", "./wasm") if key == "." else (f"{key}/js", f"{key}/wasm")


def published(pkg: Path, include: list[str]) -> list[Path]:
    files = []
    for entry in include:
        # an entry may be a glob, as JSR's include allows (`src/**/*.ts`)
        for path in sorted(pkg.glob(entry)):
            files += [path] if path.is_file() else sorted(p for p in path.rglob("*") if p.is_file())
    return files


def problems(pkg: Path) -> list[str]:
    npm = json.loads((pkg / "package.json").read_text(encoding="utf-8"))["exports"]
    jsr = json.loads((pkg / "jsr.json").read_text(encoding="utf-8"))
    found = []

    expected = {}
    for key, entry in npm.items():
        if key == "./js" or key.endswith("/js") or key.endswith(".css"):
            continue
        fallback, wasm = fallback_and_wasm(key)
        if fallback in npm and wasm in npm:
            expected[key] = target(npm[wasm])
            missing = names(pkg / entry["types"]) - names(pkg / npm[wasm]["types"])
            if missing:
                found.append(
                    f"{npm[wasm]['types']} lacks {', '.join(sorted(missing))}, which {entry['types']} exports"
                )
        else:
            if fallback in npm:
                found.append(f'"{key}" has the fallback "{fallback}" but no "{wasm}" for JSR to point at')
            expected[key] = target(entry)
    exports = jsr.get("exports", {})
    for key in sorted(set(expected) | set(exports)):
        if exports.get(key) != expected.get(key):
            found.append(f'jsr.json export "{key}" is {exports.get(key)}, expected {expected.get(key)}')

    files = published(pkg, jsr.get("publish", {}).get("include", []))
    shipped = {p.resolve() for p in files}
    for key, path in exports.items():
        if (pkg / path).resolve() not in shipped:
            found.append(f'jsr.json export "{key}" ({path}) is not a published file')
    total = sum(p.stat().st_size for p in files)
    if total >= MAX_TOTAL:
        found.append(f"JSR's files are {total} bytes in all, over {MAX_TOTAL}")
    for p in files:
        if p.stat().st_size > MAX_FILE:
            found.append(f"{p.relative_to(pkg).as_posix()} is {p.stat().st_size} bytes, over JSR's {MAX_FILE} per file")
    return found


if __name__ == "__main__":
    pkg = Path(sys.argv[1])
    found = problems(pkg)
    for problem in found:
        print(f"::error::{pkg}: {problem}", file=sys.stderr)
    if found:
        sys.exit(1)
    files = published(
        pkg, json.loads((pkg / "jsr.json").read_text(encoding="utf-8")).get("publish", {}).get("include", [])
    )
    print(
        f"{pkg}: JSR's {len(files)} files, {sum(p.stat().st_size for p in files)} bytes in all, the largest {max(p.stat().st_size for p in files)}"
    )
