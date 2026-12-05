"""Self-checks for publish_order.py: run with `python scripts/test_publish_order.py`."""

from publish_order import order, valid, workspace


def crate(name, *deps, dev=(), publish=None):
    return {
        "name": name,
        "publish": publish,
        "dependencies": [{"name": d, "kind": None} for d in deps] + [{"name": d, "kind": "dev"} for d in dev],
    }


# The workspace as of 0.2.0, in cargo metadata's order: energy depends on multilevel, which comes after it
FIXTURE = [
    crate("kosmeo-core"),
    crate("kosmeo-energy", "kosmeo-core", "kosmeo-multilevel", dev=["kosmeo-test-graphs"]),
    crate("kosmeo-multilevel", "kosmeo-core", dev=["kosmeo-test-graphs"]),
    crate("kosmeo-test-graphs", "kosmeo-core", dev=["kosmeo"], publish=[]),
    crate("kosmeo", "kosmeo-core", "kosmeo-energy", "kosmeo-layered", "kosmeo-multilevel", dev=["kosmeo-test-graphs"]),
    crate("kosmeo-layered", "kosmeo-core", dev=["kosmeo-test-graphs"]),
    crate("kosmeo-wasm", "kosmeo", publish=[]),
]


def test_the_0_2_0_list_is_refused():
    # The order release.yml published 0.2.0 in, which crates.io refused at kosmeo-energy
    problem = valid(["kosmeo-core", "kosmeo-energy", "kosmeo-multilevel", "kosmeo-layered", "kosmeo"], FIXTURE)
    assert problem == "kosmeo-energy comes before ['kosmeo-multilevel'], which it depends on", problem


def test_the_order_puts_each_crate_after_its_dependencies():
    listed = order(FIXTURE)
    assert listed == ["kosmeo-core", "kosmeo-multilevel", "kosmeo-layered", "kosmeo-energy", "kosmeo"], listed
    assert valid(listed, FIXTURE) is None


def test_unpublished_crates_and_dev_dependencies_are_left_out():
    listed = order(FIXTURE)
    assert "kosmeo-test-graphs" not in listed and "kosmeo-wasm" not in listed
    assert valid([*listed, "kosmeo-wasm"], FIXTURE).startswith("lists ")
    assert valid(listed[:-1], FIXTURE).startswith("lists ")


def test_the_workspace_publishes_in_a_valid_order():
    packages = workspace()
    listed = order(packages)
    assert valid(listed, packages) is None, valid(listed, packages)
    assert listed[0] == "kosmeo-core" and listed[-1] == "kosmeo", listed


if __name__ == "__main__":
    for name, test in list(globals().items()):
        if name.startswith("test_"):
            test()
            print(f"ok    {name}")
