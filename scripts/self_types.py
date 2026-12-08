"""Points every JavaScript file a package exports at its declarations, for JSR.

JSR doesn't pair `index.js` with the `index.d.ts` beside it on its own: an exported JS file without a
`// @ts-self-types="..."` first line is published without types. This adds that line to each file the package's
`package.json` exports, naming the export's own `types` file, so JSR and npm read the same declarations. An export
without a `types` file, or whose declarations are missing, is refused before anything is written. A second run
changes nothing.

Usage: python scripts/self_types.py <package-dir>
"""

import json
import os
import sys
from pathlib import Path

PREFIX = "// @ts-self-types="


def add_self_types(pkg: Path) -> None:
    exports = json.loads((pkg / "package.json").read_text(encoding="utf-8"))["exports"]
    pairs = []
    for name, target in exports.items():
        types = isinstance(target, dict) and target.get("types")
        if not types:
            sys.exit(f"{pkg}: export {name} has no types file for JSR")
        js, dts = pkg / target["default"], pkg / types
        if not js.is_file() or not dts.is_file():
            sys.exit(f"{pkg}: export {name} lacks {target['default'] if not js.is_file() else types}")
        pairs.append((js, "./" + Path(os.path.relpath(dts, js.parent)).as_posix()))
    for js, dts in pairs:
        text = js.read_text(encoding="utf-8")
        if not text.startswith(PREFIX):
            js.write_text(f'{PREFIX}"{dts}"\n{text}', encoding="utf-8")


if __name__ == "__main__":
    add_self_types(Path(sys.argv[1]))
