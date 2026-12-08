# US airline flights 2008

Direct flights between US airports, by Census region and US territory. 305 nodes, 2,834 edges.

- **Source:** [US airline flights 2008 (BTS), as vega-datasets ships them](https://github.com/vega/vega-datasets)
- **Made by:** US Bureau of Transportation Statistics
- **Licence:** [US government work, public domain in the US](https://www.usa.gov/government-works)
- **Changes:** converted to kosmeo's graph format (nodes, labels, types and edges); airports and the routes flown between them, the largest connected part; types are the four US Census regions and a fifth, Territories, for the airports of Puerto Rico and the US Virgin Islands; HHH, SCE, CLD and MQT, first grouped there, are in their states' regions.

Each image below is drawn from the recipe beside it: the preset, the options (option names are the JavaScript ones, as in [recipes/](../../recipes/README.md)) and, where the colours show a value instead of the types, the `spectrum`.

### stress · 2D · US airline flights 2008

<picture><source media="(prefers-color-scheme: dark)" srcset="usair-stress-dark.svg"><img src="usair-stress-light.svg" alt="stress · 2D · US airline flights 2008" width="480" height="360"></picture>

Recipe: [`usair-stress.json`](usair-stress.json)
