# Credits

The gallery draws kosmeo's layouts on public datasets. Each one is listed here with its source, its makers and its licence, and the notices and citations its licence or its makers ask for. The graphs are in [`docs/assets/graphs`](https://github.com/GrafeoDB/kosmeo/tree/main/docs/assets/graphs), converted to the gallery's format: nodes, labels, types and edges. kosmeo's code is under Apache-2.0; a dataset keeps its own licence. The datasets in [`examples/`](https://github.com/GrafeoDB/kosmeo/tree/main/examples) carry their source, licence and credit in each folder's README.

## Datasets

| Dataset | File | Source | Made by | Licence |
| --- | --- | --- | --- | --- |
| Pied Piper sample | `sample.json` | kosmeo | kosmeo's own | Apache-2.0 |
| Dolphins of Doubtful Sound | `dolphins.json` | [SuiteSparse Newman/dolphins](https://sparse.tamu.edu/Newman/dolphins) | D. Lusseau; M. Newman's network collection | CC BY 4.0 |
| Comanche helicopter | `commanche.json` | [SuiteSparse Pothen/commanche_dual](https://sparse.tamu.edu/Pothen/commanche_dual) | NASA; G. Kumfert and A. Pothen | CC BY 4.0 |
| jagmesh1 mesh | `jagmesh1.json` | [SuiteSparse HB/jagmesh1](https://sparse.tamu.edu/HB/jagmesh1) | A. George; the Harwell-Boeing collection | CC BY 4.0 |
| US county adjacency | `counties.json` | [US Census Bureau, county adjacency file](https://www.census.gov/geographies/reference-files/time-series/geo/county-adjacency.html) | US Census Bureau | US government work (public domain in the US) |
| Les Misérables | `lesmis.json` | [Stanford GraphBase `jean.dat`](https://cs.stanford.edu/pub/sgb/jean.dat) | D. E. Knuth, Stanford GraphBase | Stanford GraphBase terms ([notice](https://github.com/GrafeoDB/kosmeo/blob/main/docs/assets/graphs/lesmis.NOTICE.md)) |
| Zachary's karate club | `karate.json` | [SuiteSparse Newman/karate](https://sparse.tamu.edu/Newman/karate) | W. W. Zachary; M. Newman's network collection | CC BY 4.0 |
| Programming-language influence | `languages.json` | [Wikidata](https://www.wikidata.org/) (P737, influenced by) | Wikidata contributors | CC0 1.0 |
| Human pathways (Reactome) | `reactome.json` | [Reactome](https://reactome.org/) | Reactome | CC0 1.0 |
| Sicilian Defence openings | `sicilian.json` | [lichess chess-openings](https://github.com/lichess-org/chess-openings) | Lichess contributors | CC0 1.0 |
| Pied Piper | `pied-piper.json` | [Grafeo's Silicon Valley dataset](https://github.com/GrafeoDB/grafeo/tree/main/datasets/silicon-valley) | Grafeo | Apache-2.0 |
| Flights from Amsterdam | `ams.json` | [OpenFlights](https://openflights.org/data) | OpenFlights | ODbL 1.0 and DbCL 1.0 ([notice](https://github.com/GrafeoDB/kosmeo/blob/main/docs/assets/graphs/ams.NOTICE.md)) |
| Languages of the world's territories | `cldr.json` | [Unicode CLDR](https://cldr.unicode.org/) | Unicode, Inc. | Unicode License v3 |
| Folder tree | `folders.json` | [GrafeoDB/grafeo](https://github.com/GrafeoDB/grafeo)'s folder layout | Grafeo | Apache-2.0 |
| Ingredients and compounds | `flavor-bi.json` | [Zenodo 10.5281/zenodo.11449658](https://doi.org/10.5281/zenodo.11449658) | Y.-Y. Ahn, S. E. Ahnert, J. P. Bagrow, A.-L. Barabási | CC BY 4.0 |
| Texas synthetic power grid | `grid2000.json` | [MATPOWER `case_ACTIVSg2000.m`](https://github.com/MATPOWER/matpower/blob/master/data/case_ACTIVSg2000.m) | A. B. Birchfield, T. Xu, K. M. Gegner, K. S. Shetye and T. J. Overbye (Texas A&M) | CC BY 4.0 |
| Political blogs 2004 | `polblogs.json` | [SuiteSparse Newman/polblogs](https://sparse.tamu.edu/Newman/polblogs) | L. Adamic and N. Glance; M. Newman's network collection | CC BY 4.0 |
| Primates, to genus | `primates.json` | [Open Tree of Life](https://tree.opentreeoflife.org/) | OpenTree et al. | CC0 1.0 |
| Network science coauthors | `netscience.json` | [SuiteSparse Newman/netscience](https://sparse.tamu.edu/Newman/netscience) | M. E. J. Newman | CC BY 4.0 |
| Flare class hierarchy | `flare.json` | [Flare](https://github.com/prefuse/Flare), as D3's examples ship it | UC Berkeley Visualization Lab | BSD-3-Clause |

## Notices

### Flights from Amsterdam (OpenFlights)

Contains information from [OpenFlights](https://openflights.org/data), which is made available here under the [Open Database License (ODbL)](https://opendatacommons.org/licenses/odbl/1-0/). Any rights in individual contents of the database are licensed under the [Database Contents License (DbCL)](https://opendatacommons.org/licenses/dbcl/1-0/). `ams.json` is a derived database under the same ODbL 1.0, kept as a separately licensed file with its own [notice](https://github.com/GrafeoDB/kosmeo/blob/main/docs/assets/graphs/ams.NOTICE.md); the gallery tile drawn from it is a produced work.

### Les Misérables (Stanford GraphBase)

`lesmis.json` is derived from the Stanford GraphBase file `jean.dat`; it is not part of the Stanford GraphBase. The original file ships unchanged beside it, as the Stanford GraphBase's terms ask: "These files may be freely copied and distributed, provided that no changes whatsoever are made." The Stanford GraphBase is copyright 1993 by Stanford University.

### Languages of the world's territories (Unicode CLDR)

```text
UNICODE LICENSE V3

COPYRIGHT AND PERMISSION NOTICE

Copyright © 1991-2026 Unicode, Inc.

NOTICE TO USER: Carefully read the following legal agreement. BY
DOWNLOADING, INSTALLING, COPYING OR OTHERWISE USING DATA FILES, AND/OR
SOFTWARE, YOU UNEQUIVOCALLY ACCEPT, AND AGREE TO BE BOUND BY, ALL OF THE
TERMS AND CONDITIONS OF THIS AGREEMENT. IF YOU DO NOT AGREE, DO NOT
DOWNLOAD, INSTALL, COPY, DISTRIBUTE OR USE THE DATA FILES OR SOFTWARE.

Permission is hereby granted, free of charge, to any person obtaining a
copy of data files and any associated documentation (the "Data Files") or
software and any associated documentation (the "Software") to deal in the
Data Files or Software without restriction, including without limitation
the rights to use, copy, modify, merge, publish, distribute, and/or sell
copies of the Data Files or Software, and to permit persons to whom the
Data Files or Software are furnished to do so, provided that either (a)
this copyright and permission notice appear with all copies of the Data
Files or Software, or (b) this copyright and permission notice appear in
associated Documentation.

THE DATA FILES AND SOFTWARE ARE PROVIDED "AS IS", WITHOUT WARRANTY OF ANY
KIND, EXPRESS OR IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF
MERCHANTABILITY, FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT OF
THIRD PARTY RIGHTS.

IN NO EVENT SHALL THE COPYRIGHT HOLDER OR HOLDERS INCLUDED IN THIS NOTICE
BE LIABLE FOR ANY CLAIM, OR ANY SPECIAL INDIRECT OR CONSEQUENTIAL DAMAGES,
OR ANY DAMAGES WHATSOEVER RESULTING FROM LOSS OF USE, DATA OR PROFITS,
WHETHER IN AN ACTION OF CONTRACT, NEGLIGENCE OR OTHER TORTIOUS ACTION,
ARISING OUT OF OR IN CONNECTION WITH THE USE OR PERFORMANCE OF THE DATA
FILES OR SOFTWARE.

Except as contained in this notice, the name of a copyright holder shall
not be used in advertising or otherwise to promote the sale, use or other
dealings in these Data Files or Software without prior written
authorization of the copyright holder.
```

### Flare class hierarchy

```text
Copyright (c) 2007-2009 Regents of the University of California.
All rights reserved.

Redistribution and use in source and binary forms, with or without
modification, are permitted provided that the following conditions
are met:

1. Redistributions of source code must retain the above copyright
notice, this list of conditions and the following disclaimer.

2. Redistributions in binary form must reproduce the above copyright
notice, this list of conditions and the following disclaimer in the
documentation and/or other materials provided with the distribution.

3.  Neither the name of the University nor the names of its contributors
may be used to endorse or promote products derived from this software
without specific prior written permission.

THIS SOFTWARE IS PROVIDED BY THE REGENTS AND CONTRIBUTORS ``AS IS'' AND
ANY EXPRESS OR IMPLIED WARRANTIES, INCLUDING, BUT NOT LIMITED TO, THE
IMPLIED WARRANTIES OF MERCHANTABILITY AND FITNESS FOR A PARTICULAR PURPOSE
ARE DISCLAIMED.  IN NO EVENT SHALL THE REGENTS OR CONTRIBUTORS BE LIABLE
FOR ANY DIRECT, INDIRECT, INCIDENTAL, SPECIAL, EXEMPLARY, OR CONSEQUENTIAL
DAMAGES (INCLUDING, BUT NOT LIMITED TO, PROCUREMENT OF SUBSTITUTE GOODS
OR SERVICES; LOSS OF USE, DATA, OR PROFITS; OR BUSINESS INTERRUPTION)
HOWEVER CAUSED AND ON ANY THEORY OF LIABILITY, WHETHER IN CONTRACT, STRICT
LIABILITY, OR TORT (INCLUDING NEGLIGENCE OR OTHERWISE) ARISING IN ANY WAY
OUT OF THE USE OF THIS SOFTWARE, EVEN IF ADVISED OF THE POSSIBILITY OF
SUCH DAMAGE.
```

### Creative Commons Attribution 4.0

The SuiteSparse graphs (dolphins, jagmesh1, karate, commanche, polblogs, netscience), the Texas synthetic power grid and the ingredients and compounds network are under [CC BY 4.0](https://creativecommons.org/licenses/by/4.0/). Changes: each was converted to the gallery's graph format (nodes, labels, types and edges); the ingredients and compounds network is cut to 216 ingredients over the 100 compounds they share most.

## Citations

- **SuiteSparse Matrix Collection:** Timothy A. Davis and Yifan Hu. 2011. The University of Florida Sparse Matrix Collection. ACM Transactions on Mathematical Software 38, 1, Article 1 (December 2011), 25 pages. [doi:10.1145/2049662.2049663](https://doi.org/10.1145/2049662.2049663). Kolodziej et al. (2019). The SuiteSparse Matrix Collection Website Interface. Journal of Open Source Software, 4(35), 1244. [doi:10.21105/joss.01244](https://doi.org/10.21105/joss.01244).
- **Dolphins:** D. Lusseau, K. Schneider, O. J. Boisseau, P. Haase, E. Slooten and S. M. Dawson, The bottlenose dolphin community of Doubtful Sound features a large proportion of long-lasting associations, Behavioral Ecology and Sociobiology 54, 396-405 (2003).
- **Karate club:** W. W. Zachary, An information flow model for conflict and fission in small groups, Journal of Anthropological Research 33, 452-473 (1977).
- **Political blogs:** Lada A. Adamic and Natalie Glance, "The political blogosphere and the 2004 U.S. election: divided they blog", in Proceedings of the WWW-2005 Workshop on the Weblogging Ecosystem (2005).
- **Network science coauthors:** M. E. J. Newman, Finding community structure in networks using the eigenvectors of matrices, Preprint physics/0605087 (2006).
- **Texas synthetic power grid:** A. B. Birchfield, T. Xu, K. M. Gegner, K. S. Shetye and T. J. Overbye, "Grid Structural Characteristics as Validation Criteria for Synthetic Networks", IEEE Transactions on Power Systems, vol. 32, no. 4, pp. 3258-3265, July 2017. [doi:10.1109/TPWRS.2016.2616385](https://doi.org/10.1109/TPWRS.2016.2616385).
- **Ingredients and compounds:** Ahn, Y. Y., Ahnert, S. E., Bagrow, J. P. and Barabási, A. L. (2011). Flavor network and the principles of food pairing. Scientific Reports, 1(1), 196. [doi:10.1038/srep00196](https://doi.org/10.1038/srep00196); data: [doi:10.5281/zenodo.11449658](https://doi.org/10.5281/zenodo.11449658).
- **Reactome:** The Reactome Knowledgebase 2026. Nucleic Acids Research, 2025. [doi:10.1093/nar/gkaf1223](https://doi.org/10.1093/nar/gkaf1223).
- **Sicilian Defence openings:** Lichess contributors, Chess openings. [doi:10.5281/zenodo.19608774](https://doi.org/10.5281/zenodo.19608774).
- **Primates:** OpenTree et al., Open Tree of Life Synthetic Tree. [doi:10.5281/zenodo.3937741](https://doi.org/10.5281/zenodo.3937741).
- **US county adjacency:** US Census Bureau, County Adjacency File.
