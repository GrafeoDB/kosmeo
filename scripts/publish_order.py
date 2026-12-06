"""The workspace's crates.io crates in publish order: each after the workspace crates it depends on.

Prints one name per line from `cargo metadata`; release.yml publishes in that order. Dev-dependencies don't count:
cargo strips path-only dev-dependencies on publish, and `kosmeo-test-graphs` (a dev-dependency) isn't published.
"""

import json
import subprocess
import sys


def published(package):
    # `publish = false` gives [], no `publish` key gives None (any registry)
    return package["publish"] is None or "crates-io" in package["publish"]


def needs(package, names):
    """The workspace crates a package needs at publish time: its normal and build dependencies among `names`."""
    return {dep["name"] for dep in package["dependencies"] if dep["kind"] != "dev" and dep["name"] in names}


def order(packages):
    """The published crates, each after its dependencies; ties keep the metadata order, so the list is stable."""
    names = {p["name"] for p in packages if published(p)}
    left = [p for p in packages if p["name"] in names]
    done = []
    while left:
        ready = [p for p in left if needs(p, names) <= set(done)]
        if not ready:
            sys.exit(f"publish_order: a dependency cycle among {[p['name'] for p in left]}")
        done += [p["name"] for p in ready]
        left = [p for p in left if p not in ready]
    return done


def valid(listed, packages):
    """Why `listed` can't publish the workspace, or None: every published crate once, after its dependencies."""
    names = {p["name"] for p in packages if published(p)}
    if sorted(listed) != sorted(names):
        return f"lists {sorted(listed)}, the workspace publishes {sorted(names)}"
    for i, name in enumerate(listed):
        package = next(p for p in packages if p["name"] == name)
        late = needs(package, names) - set(listed[:i])
        if late:
            return f"{name} comes before {sorted(late)}, which it depends on"
    return None


def workspace():
    out = subprocess.run(
        ["cargo", "metadata", "--no-deps", "--format-version", "1"], capture_output=True, text=True, check=True
    )
    return json.loads(out.stdout)["packages"]


if __name__ == "__main__":
    packages = workspace()
    listed = order(packages)
    problem = valid(listed, packages)
    if problem:
        sys.exit(f"publish_order: {problem}")
    print("\n".join(listed))
