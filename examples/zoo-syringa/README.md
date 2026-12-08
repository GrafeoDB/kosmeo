# Syringa Networks

An Idaho fibre network: one long ring with spurs. 74 nodes, 74 edges.

- **Source:** [Internet Topology Zoo, Syringa](https://github.com/mroughan/InternetTopologyZoo)
- **Made by:** The Internet Topology Zoo (University of Adelaide)
- **Licence:** [CC BY 4.0](https://github.com/mroughan/InternetTopologyZoo/blob/main/LICENSE)
- **Changes:** converted to kosmeo's graph format (nodes, labels, types and edges); parallel links merged; types are Louvain communities, coarsened to at most 8.

Please cite:

- S. Knight, H. X. Nguyen, N. Falkner, R. Bowden and M. Roughan, The Internet Topology Zoo, IEEE Journal on Selected Areas in Communications 29, 9, 1765-1775 (2011). [doi:10.1109/JSAC.2011.111002](https://doi.org/10.1109/JSAC.2011.111002).

Each image below is drawn from the recipe beside it: the preset, the options (option names are the JavaScript ones, as in [recipes/](../../recipes/README.md)) and, where the colours show a value instead of the types, the `spectrum`.

### classic · 2D · Syringa Networks

<picture><source media="(prefers-color-scheme: dark)" srcset="zoo-syringa-classic-dark.svg"><img src="zoo-syringa-classic-light.svg" alt="classic · 2D · Syringa Networks" width="480" height="360"></picture>

Recipe: [`zoo-syringa-classic.json`](zoo-syringa-classic.json)

### stress · 2D · Syringa Networks

<picture><source media="(prefers-color-scheme: dark)" srcset="zoo-syringa-stress-dark.svg"><img src="zoo-syringa-stress-light.svg" alt="stress · 2D · Syringa Networks" width="480" height="360"></picture>

Recipe: [`zoo-syringa-stress.json`](zoo-syringa-stress.json)
