# Synthetic power grid, 500 buses

A smaller grid of buses and lines (ACTIVSg500). 500 nodes, 584 edges.

- **Source:** [MATPOWER `case_ACTIVSg500.m`](https://github.com/MATPOWER/matpower/blob/master/data/case_ACTIVSg500.m)
- **Made by:** A. B. Birchfield, T. Xu, K. M. Gegner, K. S. Shetye and T. J. Overbye (Texas A&M)
- **Licence:** [CC BY 4.0](https://github.com/MATPOWER/matpower/blob/master/data/case_ACTIVSg500.m)
- **Changes:** converted to kosmeo's graph format (nodes, labels, types and edges); buses and the lines between them, parallel lines merged; types are the case's zones.

Please cite:

- A. B. Birchfield, T. Xu, K. M. Gegner, K. S. Shetye and T. J. Overbye, Grid Structural Characteristics as Validation Criteria for Synthetic Networks, IEEE Transactions on Power Systems 32, 4, 3258-3265 (2017). [doi:10.1109/TPWRS.2016.2616385](https://doi.org/10.1109/TPWRS.2016.2616385).

Each image below is drawn from the recipe beside it: the preset, the options (option names are the JavaScript ones, as in [recipes/](../../recipes/README.md)) and, where the colours show a value instead of the types, the `spectrum`.

### kosmeo · 3D · Synthetic power grid, 500 buses

<picture><source media="(prefers-color-scheme: dark)" srcset="grid500-kosmeo-3d-dark.svg"><img src="grid500-kosmeo-3d-light.svg" alt="kosmeo · 3D · Synthetic power grid, 500 buses" width="480" height="360"></picture>

Recipe: [`grid500-kosmeo-3d.json`](grid500-kosmeo-3d.json)

### kosmeo (hide) · 2.5D · Synthetic power grid, 500 buses

<picture><source media="(prefers-color-scheme: dark)" srcset="grid500-kosmeo-hide-dark.svg"><img src="grid500-kosmeo-hide-light.svg" alt="kosmeo (hide) · 2.5D · Synthetic power grid, 500 buses" width="480" height="360"></picture>

Recipe: [`grid500-kosmeo-hide.json`](grid500-kosmeo-hide.json)

### stress · 2D · Synthetic power grid, 500 buses

<picture><source media="(prefers-color-scheme: dark)" srcset="grid500-stress-dark.svg"><img src="grid500-stress-light.svg" alt="stress · 2D · Synthetic power grid, 500 buses" width="480" height="360"></picture>

Recipe: [`grid500-stress.json`](grid500-stress.json)
