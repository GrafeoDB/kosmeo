"""Checks a Python sdist (kosmeo-X.Y.Z.tar.gz) holds no build output: no wheel and nothing under a dist/ folder, which
maturin would pack from crates/bindings/python/dist/ although .gitignore lists it.

Usage: python scripts/check_sdist.py <sdist.tar.gz>
"""

import sys
import tarfile


def problems(names: list[str]) -> list[str]:
    return [name for name in names if name.endswith(".whl") or "dist" in name.split("/")[1:-1]]


if __name__ == "__main__":
    with tarfile.open(sys.argv[1]) as sdist:
        found = problems(sdist.getnames())
    for name in found:
        print(f"::error::{sys.argv[1]}: build output in the sdist: {name}", file=sys.stderr)
    sys.exit(1 if found else 0)
