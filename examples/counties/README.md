# US county adjacency

3,109 counties linked when they share a border; the map is drawn from adjacency alone. 3,109 nodes, 9,231 edges.

- **Source:** [US Census Bureau, county adjacency file 2024](https://www.census.gov/geographies/reference-files/time-series/geo/county-adjacency.html)
- **Made by:** US Census Bureau
- **Licence:** [US government work, public domain in the US](https://www.usa.gov/government-works)
- **Changes:** converted to kosmeo's graph format (nodes, labels, types and edges); the contiguous US; types are Census divisions, with New England and Middle Atlantic merged.

Each image below is drawn from the recipe beside it: the preset, the options (option names are the JavaScript ones, as in [recipes/](../../recipes/README.md)) and, where the colours show a value instead of the types, the `spectrum`.

### grouped · 2D · US county adjacency

<picture><source media="(prefers-color-scheme: dark)" srcset="counties-grouped-dark.svg"><img src="counties-grouped-light.svg" alt="grouped · 2D · US county adjacency" width="480" height="360"></picture>

Recipe: [`counties-grouped.json`](counties-grouped.json)

### multilevel · 3D · US county adjacency

<picture><source media="(prefers-color-scheme: dark)" srcset="counties-multilevel-3d-dark.svg"><img src="counties-multilevel-3d-light.svg" alt="multilevel · 3D · US county adjacency" width="480" height="360"></picture>

Recipe: [`counties-multilevel-3d.json`](counties-multilevel-3d.json)

### multilevel · 3D · US county adjacency, coloured by sweep

<picture><source media="(prefers-color-scheme: dark)" srcset="counties-multilevel-3d-spectrum-dark.svg"><img src="counties-multilevel-3d-spectrum-light.svg" alt="multilevel · 3D · US county adjacency, coloured by sweep" width="480" height="360"></picture>

Recipe: [`counties-multilevel-3d-spectrum.json`](counties-multilevel-3d-spectrum.json)

### multilevel · 2D · US county adjacency, coloured by sweep

<picture><source media="(prefers-color-scheme: dark)" srcset="counties-multilevel-spectrum-dark.svg"><img src="counties-multilevel-spectrum-light.svg" alt="multilevel · 2D · US county adjacency, coloured by sweep" width="480" height="360"></picture>

Recipe: [`counties-multilevel-spectrum.json`](counties-multilevel-spectrum.json)

### stress · 3D · US county adjacency, coloured by sweep

<picture><source media="(prefers-color-scheme: dark)" srcset="counties-stress-3d-spectrum-dark.svg"><img src="counties-stress-3d-spectrum-light.svg" alt="stress · 3D · US county adjacency, coloured by sweep" width="480" height="360"></picture>

Recipe: [`counties-stress-3d-spectrum.json`](counties-stress-3d-spectrum.json)
