# Texas synthetic power grid

2,000 buses and their lines (ACTIVSg2000). 2,000 nodes, 2,667 edges.

- **Source:** [MATPOWER `case_ACTIVSg2000.m`](https://github.com/MATPOWER/matpower/blob/master/data/case_ACTIVSg2000.m)
- **Made by:** A. B. Birchfield, T. Xu, K. M. Gegner, K. S. Shetye and T. J. Overbye (Texas A&M)
- **Licence:** [CC BY 4.0](https://github.com/MATPOWER/matpower/blob/master/data/case_ACTIVSg2000.m)
- **Changes:** converted to kosmeo's graph format (nodes, labels, types and edges); buses and the lines between them, parallel lines merged; types are the case's areas.

Please cite:

- A. B. Birchfield, T. Xu, K. M. Gegner, K. S. Shetye and T. J. Overbye, Grid Structural Characteristics as Validation Criteria for Synthetic Networks, IEEE Transactions on Power Systems 32, 4, 3258-3265 (2017). [doi:10.1109/TPWRS.2016.2616385](https://doi.org/10.1109/TPWRS.2016.2616385).

Each image below is drawn from the recipe beside it: the preset, the options (option names are the JavaScript ones, as in [recipes/](../../recipes/README.md)) and, where the colours show a value instead of the types, the `spectrum`.

### grouped · 2D · Texas synthetic power grid

<picture><source media="(prefers-color-scheme: dark)" srcset="grid2000-grouped-dark.svg"><img src="grid2000-grouped-light.svg" alt="grouped · 2D · Texas synthetic power grid" width="480" height="360"></picture>

Recipe: [`grid2000-grouped.json`](grid2000-grouped.json)

### multilevel · 2D · Texas synthetic power grid

<picture><source media="(prefers-color-scheme: dark)" srcset="grid2000-multilevel-dark.svg"><img src="grid2000-multilevel-light.svg" alt="multilevel · 2D · Texas synthetic power grid" width="480" height="360"></picture>

Recipe: [`grid2000-multilevel.json`](grid2000-multilevel.json)

### multilevel · 2D · Texas synthetic power grid, coloured by radius

<picture><source media="(prefers-color-scheme: dark)" srcset="grid2000-multilevel-spectrum-dark.svg"><img src="grid2000-multilevel-spectrum-light.svg" alt="multilevel · 2D · Texas synthetic power grid, coloured by radius" width="480" height="360"></picture>

Recipe: [`grid2000-multilevel-spectrum.json`](grid2000-multilevel-spectrum.json)
