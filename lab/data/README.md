# Folder trees

Real hierarchies for the layout ladder: folder trees of the public repository [GrafeoDB/grafeo](https://github.com/GrafeoDB/grafeo) at commit `c74db4e656ed69f455238165383310e0f52144ab`, read from `git ls-files` (tracked files only).

| Files | Tree | Nodes | Edges |
| --- | --- | ---: | ---: |
| `folders-grafeo.*` | every folder that holds a tracked file, with the folders above it; no files | 380 | 379 |
| `folders-grafeo-crates.*` | everything under `crates/`, folders and files | 2,094 | 2,093 |

- `*.edges.txt`: one edge per line, `source target`, node indices from 0, from a folder to what it holds.
- `*.names.txt`: line `i` is node `i`'s path, relative to the repository's root. A tree with several top-level entries gets one more node, `grafeo` (the repository itself), holding them, so each file is one tree.

The same trees serve grafeo-ui's layout comparison page; these files are those trees written as indices and names.
