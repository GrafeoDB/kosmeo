"""Self-checks for check_sdist.py: run with `python scripts/test_check_sdist.py`."""

from check_sdist import problems

CLEAN = ["kosmeo-0.3.0/pyproject.toml", "kosmeo-0.3.0/crates/bindings/python/src/lib.rs", "kosmeo-0.3.0/LICENSE"]

assert problems(CLEAN) == []
assert problems([*CLEAN, "kosmeo-0.3.0/crates/bindings/python/dist/kosmeo-0.2.1-cp313-abi3-win_amd64.whl"]) == [
    "kosmeo-0.3.0/crates/bindings/python/dist/kosmeo-0.2.1-cp313-abi3-win_amd64.whl"
]
assert problems([*CLEAN, "kosmeo-0.3.0/crates/bindings/python/dist/notes.txt"]) == [
    "kosmeo-0.3.0/crates/bindings/python/dist/notes.txt"
]
assert problems([*CLEAN, "kosmeo-0.3.0/stray.whl"]) == ["kosmeo-0.3.0/stray.whl"]
# A file or folder merely named like it is no build output
assert problems([*CLEAN, "kosmeo-0.3.0/python/kosmeo/distance.py", "kosmeo-0.3.0/docs/dist.md"]) == []

print("check_sdist: all checks pass")
