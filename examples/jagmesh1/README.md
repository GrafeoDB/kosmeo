# jagmesh1 mesh

A finite-element mesh: unfolds into its shape or folds over. 936 nodes, 2,664 edges.

- **Source:** [SuiteSparse HB/jagmesh1](https://sparse.tamu.edu/HB/jagmesh1)
- **Made by:** A. George; the Harwell-Boeing collection
- **Licence:** [CC BY 4.0](https://sparse.tamu.edu/about)
- **Changes:** converted to kosmeo's graph format (nodes, labels, types and edges); the mesh as an undirected graph; types are Louvain communities, coarsened to at most 8.

Please cite:

- Timothy A. Davis and Yifan Hu. 2011. The University of Florida Sparse Matrix Collection. ACM Transactions on Mathematical Software 38, 1, Article 1. [doi:10.1145/2049662.2049663](https://doi.org/10.1145/2049662.2049663).

Each image below is drawn from the recipe beside it: the preset, the options (option names are the JavaScript ones, as in [recipes/](../../recipes/README.md)) and, where the colours show a value instead of the types, the `spectrum`.

### stress · 2D · jagmesh1 mesh

<picture><source media="(prefers-color-scheme: dark)" srcset="jagmesh1-stress-dark.svg"><img src="jagmesh1-stress-light.svg" alt="stress · 2D · jagmesh1 mesh" width="480" height="360"></picture>

Recipe: [`jagmesh1-stress.json`](jagmesh1-stress.json)

### stress · 3D · jagmesh1 mesh, coloured by radius

<picture><source media="(prefers-color-scheme: dark)" srcset="jagmesh1-stress-3d-radius-dark.svg"><img src="jagmesh1-stress-3d-radius-light.svg" alt="stress · 3D · jagmesh1 mesh, coloured by radius" width="480" height="360"></picture>

Recipe: [`jagmesh1-stress-3d-radius.json`](jagmesh1-stress-3d-radius.json)

### stress · 3D · jagmesh1 mesh, coloured by sweep

<picture><source media="(prefers-color-scheme: dark)" srcset="jagmesh1-stress-3d-spectrum-dark.svg"><img src="jagmesh1-stress-3d-spectrum-light.svg" alt="stress · 3D · jagmesh1 mesh, coloured by sweep" width="480" height="360"></picture>

Recipe: [`jagmesh1-stress-3d-spectrum.json`](jagmesh1-stress-3d-spectrum.json)
