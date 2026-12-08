# Comanche helicopter

The dual of a surface mesh of a helicopter, 7,920 faces (SuiteSparse, Pothen). 7,920 nodes, 11,880 edges.

- **Source:** [SuiteSparse Pothen/commanche_dual](https://sparse.tamu.edu/Pothen/commanche_dual)
- **Made by:** NASA; G. Kumfert and A. Pothen
- **Licence:** [CC BY 4.0](https://sparse.tamu.edu/about)
- **Changes:** converted to kosmeo's graph format (nodes, labels, types and edges); the mesh as an undirected graph; types are Louvain communities, coarsened to at most 8.

Please cite:

- Timothy A. Davis and Yifan Hu. 2011. The University of Florida Sparse Matrix Collection. ACM Transactions on Mathematical Software 38, 1, Article 1. [doi:10.1145/2049662.2049663](https://doi.org/10.1145/2049662.2049663).

Each image below is drawn from the recipe beside it: the preset, the options (option names are the JavaScript ones, as in [recipes/](../../recipes/README.md)) and, where the colours show a value instead of the types, the `spectrum`.

### multilevel · 3D · Comanche helicopter, coloured by hops

<picture><source media="(prefers-color-scheme: dark)" srcset="commanche-multilevel-3d-hops-dark.svg"><img src="commanche-multilevel-3d-hops-light.svg" alt="multilevel · 3D · Comanche helicopter, coloured by hops" width="480" height="360"></picture>

Recipe: [`commanche-multilevel-3d-hops.json`](commanche-multilevel-3d-hops.json)

### multilevel · 3D · Comanche helicopter, coloured by sweep

<picture><source media="(prefers-color-scheme: dark)" srcset="commanche-multilevel-3d-spectrum-dark.svg"><img src="commanche-multilevel-3d-spectrum-light.svg" alt="multilevel · 3D · Comanche helicopter, coloured by sweep" width="480" height="360"></picture>

Recipe: [`commanche-multilevel-3d-spectrum.json`](commanche-multilevel-3d-spectrum.json)

### stress · 3D · Comanche helicopter, coloured by sweep

<picture><source media="(prefers-color-scheme: dark)" srcset="commanche-stress-3d-spectrum-dark.svg"><img src="commanche-stress-3d-spectrum-light.svg" alt="stress · 3D · Comanche helicopter, coloured by sweep" width="480" height="360"></picture>

Recipe: [`commanche-stress-3d-spectrum.json`](commanche-stress-3d-spectrum.json)
