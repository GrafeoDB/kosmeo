"""Self-checks for self_types.py: run with `python scripts/test_self_types.py`."""

import json
import tempfile
from pathlib import Path

from self_types import add_self_types


def package(exports, files):
    root = Path(tempfile.mkdtemp())
    (root / "package.json").write_text(json.dumps({"exports": exports}), encoding="utf-8")
    for name in files:
        (root / name).parent.mkdir(parents=True, exist_ok=True)
        (root / name).write_text("export {};\n", encoding="utf-8")
    return root


EXPORTS = {
    ".": {"types": "./index.d.ts", "default": "./index.js"},
    "./asset": {"types": "./asset/index.d.ts", "default": "./asset/index.js"},
}

# Each exported JS file names its declarations, relative to itself
pkg = package(EXPORTS, ["index.js", "index.d.ts", "asset/index.js", "asset/index.d.ts"])
add_self_types(pkg)
assert (pkg / "index.js").read_text(encoding="utf-8") == '// @ts-self-types="./index.d.ts"\nexport {};\n'
assert (pkg / "asset/index.js").read_text(encoding="utf-8").startswith('// @ts-self-types="./index.d.ts"\n')

# A second run changes nothing
add_self_types(pkg)
assert (pkg / "index.js").read_text(encoding="utf-8").count("@ts-self-types") == 1

# Types in another folder than the JS
pkg = package(
    {".": {"types": "./types/index.d.ts", "default": "./index.js"}},
    ["index.js", "types/index.d.ts"],
)
add_self_types(pkg)
assert (pkg / "index.js").read_text(encoding="utf-8").startswith('// @ts-self-types="./types/index.d.ts"\n')

# An export without its declarations, or without types at all, is refused before anything is written
for exports, files, says in [
    (EXPORTS, ["index.js", "index.d.ts", "asset/index.js"], "lacks ./asset/index.d.ts"),
    ({".": "./index.js"}, ["index.js"], "has no types file"),
]:
    pkg = package(exports, files)
    try:
        add_self_types(pkg)
    except SystemExit as e:
        assert says in str(e), e
    else:
        raise AssertionError(f"{exports} was not refused")
    assert "@ts-self-types" not in (pkg / "index.js").read_text(encoding="utf-8")

print("self_types: all checks pass")
