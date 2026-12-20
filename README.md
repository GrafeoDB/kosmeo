<picture>
  <source media="(max-width: 556px) and (prefers-color-scheme: dark), (min-width: 768px) and (max-width: 844px) and (prefers-color-scheme: dark)" srcset="https://raw.githubusercontent.com/GrafeoDB/kosmeo/main/.github/readme/header-narrow-dark.svg">
  <source media="(max-width: 556px), (min-width: 768px) and (max-width: 844px)" srcset="https://raw.githubusercontent.com/GrafeoDB/kosmeo/main/.github/readme/header-narrow-light.svg">
  <source media="(prefers-color-scheme: dark)" srcset="https://raw.githubusercontent.com/GrafeoDB/kosmeo/main/.github/readme/header-dark.svg">
  <img alt="Kosmeo: Graph layout and views, in Rust, WebAssembly, Python and React." src="https://raw.githubusercontent.com/GrafeoDB/kosmeo/main/.github/readme/header-light.svg" width="100%">
</picture>

[![CI](https://github.com/GrafeoDB/kosmeo/actions/workflows/ci.yml/badge.svg?branch=main&event=push)](https://github.com/GrafeoDB/kosmeo/actions/workflows/ci.yml?query=branch%3Amain+event%3Apush)
[![docs](https://github.com/GrafeoDB/kosmeo/actions/workflows/pages.yml/badge.svg?branch=main)](https://kosmeo.dev/)
[![Crates.io](https://img.shields.io/crates/v/kosmeo.svg)](https://crates.io/crates/kosmeo)
[![PyPI](https://img.shields.io/pypi/v/kosmeo.svg)](https://pypi.org/project/kosmeo/)
[![npm](https://img.shields.io/npm/v/kosmeo.svg)](https://www.npmjs.com/package/kosmeo)
[![npm kosmeo-view](https://img.shields.io/npm/v/kosmeo-view.svg?label=kosmeo-view)](https://www.npmjs.com/package/kosmeo-view)
[![License](https://img.shields.io/badge/license-Apache--2.0-blue.svg)](LICENSE)

Kosmeo is a fast, fully customisable, force-directed graph layout for the web, in 2D, 2.5D and 3D, and React views that draw it. Documentation: [kosmeo.dev](https://kosmeo.dev).

<table>
<tr>
<td width="50%" valign="top">
<sub>THE LAYOUT</sub><br>
<b><code>kosmeo</code></b>
<p>Graph in, positions out, in 2D, 2.5D and 3D. One engine in Rust, WebAssembly and Python, with the same positions in each.</p>
</td>
<td width="50%" valign="top">
<sub>THE VIEWER</sub><br>
<b><code>kosmeo-view</code></b>
<p>React components that draw kosmeo's layouts in 2D and 3D, with pan, zoom, drag, a legend and the keyboard.</p>
</td>
</tr>
<tr>
<td width="50%" valign="top">
<code>npm install kosmeo</code><br><br>
<a href="#the-layout">The layout</a>
</td>
<td width="50%" valign="top">
<code>npm install kosmeo-view</code><br><br>
<a href="#the-viewer">The viewer</a>
</td>
</tr>
</table>

## Gallery

Each tile is a preset on a graph it suits, drawn by kosmeo from `scripts/gallery.ts` with its default options plus the few the tile sets (`dimensions: 3`, `hide`, `mainNode`, `subtreeRows`); each tile's exact call is on its card in the [gallery](https://kosmeo.dev/gallery/). They are starting points: the same call with other options set gives a different look ([options](https://kosmeo.dev/api/#options-worth-knowing)). The 3D tiles are seen from one fixed oblique view, nearer nodes brighter ([3D](https://kosmeo.dev/presets/#3d)). Nodes are coloured by type, except on six tiles that colour them along a green-to-blue ramp (hops from the focus or root, distance from the centre, or a sweep across the drawing); that colouring is the gallery's, not part of kosmeo's output. The datasets, their sources and licences: [credits](https://kosmeo.dev/credits/).

<a href="https://kosmeo.dev/presets/#force-directed-and-energy-presets"><picture><source media="(prefers-color-scheme: dark) and (min-width: 1280px)" srcset="https://raw.githubusercontent.com/GrafeoDB/kosmeo/main/docs/assets/gallery/sample-kosmeo-dark.svg" width="264" height="198"><source media="(prefers-color-scheme: dark) and (min-width: 544px) and (max-width: 1279px)" srcset="https://raw.githubusercontent.com/GrafeoDB/kosmeo/main/docs/assets/gallery/sample-kosmeo-dark.svg" width="184" height="138"><source media="(prefers-color-scheme: dark) and (max-width: 543px)" srcset="https://raw.githubusercontent.com/GrafeoDB/kosmeo/main/docs/assets/gallery/sample-kosmeo-dark.svg" width="140" height="105"><source media="(min-width: 544px) and (max-width: 1279px)" srcset="https://raw.githubusercontent.com/GrafeoDB/kosmeo/main/docs/assets/gallery/sample-kosmeo-light.svg" width="184" height="138"><source media="(max-width: 543px)" srcset="https://raw.githubusercontent.com/GrafeoDB/kosmeo/main/docs/assets/gallery/sample-kosmeo-light.svg" width="140" height="105"><img alt="kosmeo · 2D · Pied Piper sample" src="https://raw.githubusercontent.com/GrafeoDB/kosmeo/main/docs/assets/gallery/sample-kosmeo-light.svg" width="264" height="198"></picture></a>
<a href="https://kosmeo.dev/presets/#3d"><picture><source media="(prefers-color-scheme: dark) and (min-width: 1280px)" srcset="https://raw.githubusercontent.com/GrafeoDB/kosmeo/main/docs/assets/gallery/dolphins-kosmeo-3d-dark.svg" width="264" height="198"><source media="(prefers-color-scheme: dark) and (min-width: 544px) and (max-width: 1279px)" srcset="https://raw.githubusercontent.com/GrafeoDB/kosmeo/main/docs/assets/gallery/dolphins-kosmeo-3d-dark.svg" width="184" height="138"><source media="(prefers-color-scheme: dark) and (max-width: 543px)" srcset="https://raw.githubusercontent.com/GrafeoDB/kosmeo/main/docs/assets/gallery/dolphins-kosmeo-3d-dark.svg" width="140" height="105"><source media="(min-width: 544px) and (max-width: 1279px)" srcset="https://raw.githubusercontent.com/GrafeoDB/kosmeo/main/docs/assets/gallery/dolphins-kosmeo-3d-light.svg" width="184" height="138"><source media="(max-width: 543px)" srcset="https://raw.githubusercontent.com/GrafeoDB/kosmeo/main/docs/assets/gallery/dolphins-kosmeo-3d-light.svg" width="140" height="105"><img alt="kosmeo · 3D · Dolphins of Doubtful Sound" src="https://raw.githubusercontent.com/GrafeoDB/kosmeo/main/docs/assets/gallery/dolphins-kosmeo-3d-light.svg" width="264" height="198"></picture></a>
<a href="https://kosmeo.dev/presets/#3d"><picture><source media="(prefers-color-scheme: dark) and (min-width: 1280px)" srcset="https://raw.githubusercontent.com/GrafeoDB/kosmeo/main/docs/assets/gallery/commanche-multilevel-3d-spectrum-dark.svg" width="264" height="198"><source media="(prefers-color-scheme: dark) and (min-width: 544px) and (max-width: 1279px)" srcset="https://raw.githubusercontent.com/GrafeoDB/kosmeo/main/docs/assets/gallery/commanche-multilevel-3d-spectrum-dark.svg" width="184" height="138"><source media="(prefers-color-scheme: dark) and (max-width: 543px)" srcset="https://raw.githubusercontent.com/GrafeoDB/kosmeo/main/docs/assets/gallery/commanche-multilevel-3d-spectrum-dark.svg" width="140" height="105"><source media="(min-width: 544px) and (max-width: 1279px)" srcset="https://raw.githubusercontent.com/GrafeoDB/kosmeo/main/docs/assets/gallery/commanche-multilevel-3d-spectrum-light.svg" width="184" height="138"><source media="(max-width: 543px)" srcset="https://raw.githubusercontent.com/GrafeoDB/kosmeo/main/docs/assets/gallery/commanche-multilevel-3d-spectrum-light.svg" width="140" height="105"><img alt="multilevel · 3D · Comanche helicopter" src="https://raw.githubusercontent.com/GrafeoDB/kosmeo/main/docs/assets/gallery/commanche-multilevel-3d-spectrum-light.svg" width="264" height="198"></picture></a>
<a href="https://kosmeo.dev/presets/#3d"><picture><source media="(prefers-color-scheme: dark) and (min-width: 1280px)" srcset="https://raw.githubusercontent.com/GrafeoDB/kosmeo/main/docs/assets/gallery/jagmesh1-stress-3d-spectrum-dark.svg" width="264" height="198"><source media="(prefers-color-scheme: dark) and (min-width: 544px) and (max-width: 1279px)" srcset="https://raw.githubusercontent.com/GrafeoDB/kosmeo/main/docs/assets/gallery/jagmesh1-stress-3d-spectrum-dark.svg" width="184" height="138"><source media="(prefers-color-scheme: dark) and (max-width: 543px)" srcset="https://raw.githubusercontent.com/GrafeoDB/kosmeo/main/docs/assets/gallery/jagmesh1-stress-3d-spectrum-dark.svg" width="140" height="105"><source media="(min-width: 544px) and (max-width: 1279px)" srcset="https://raw.githubusercontent.com/GrafeoDB/kosmeo/main/docs/assets/gallery/jagmesh1-stress-3d-spectrum-light.svg" width="184" height="138"><source media="(max-width: 543px)" srcset="https://raw.githubusercontent.com/GrafeoDB/kosmeo/main/docs/assets/gallery/jagmesh1-stress-3d-spectrum-light.svg" width="140" height="105"><img alt="stress · 3D · jagmesh1 mesh" src="https://raw.githubusercontent.com/GrafeoDB/kosmeo/main/docs/assets/gallery/jagmesh1-stress-3d-spectrum-light.svg" width="264" height="198"></picture></a>
<a href="https://kosmeo.dev/presets/#force-directed-and-energy-presets"><picture><source media="(prefers-color-scheme: dark) and (min-width: 1280px)" srcset="https://raw.githubusercontent.com/GrafeoDB/kosmeo/main/docs/assets/gallery/counties-multilevel-spectrum-dark.svg" width="264" height="198"><source media="(prefers-color-scheme: dark) and (min-width: 544px) and (max-width: 1279px)" srcset="https://raw.githubusercontent.com/GrafeoDB/kosmeo/main/docs/assets/gallery/counties-multilevel-spectrum-dark.svg" width="184" height="138"><source media="(prefers-color-scheme: dark) and (max-width: 543px)" srcset="https://raw.githubusercontent.com/GrafeoDB/kosmeo/main/docs/assets/gallery/counties-multilevel-spectrum-dark.svg" width="140" height="105"><source media="(min-width: 544px) and (max-width: 1279px)" srcset="https://raw.githubusercontent.com/GrafeoDB/kosmeo/main/docs/assets/gallery/counties-multilevel-spectrum-light.svg" width="184" height="138"><source media="(max-width: 543px)" srcset="https://raw.githubusercontent.com/GrafeoDB/kosmeo/main/docs/assets/gallery/counties-multilevel-spectrum-light.svg" width="140" height="105"><img alt="multilevel · 2D · US county adjacency" src="https://raw.githubusercontent.com/GrafeoDB/kosmeo/main/docs/assets/gallery/counties-multilevel-spectrum-light.svg" width="264" height="198"></picture></a>
<a href="https://kosmeo.dev/presets/#structured-layouts"><picture><source media="(prefers-color-scheme: dark) and (min-width: 1280px)" srcset="https://raw.githubusercontent.com/GrafeoDB/kosmeo/main/docs/assets/gallery/counties-grouped-dark.svg" width="264" height="198"><source media="(prefers-color-scheme: dark) and (min-width: 544px) and (max-width: 1279px)" srcset="https://raw.githubusercontent.com/GrafeoDB/kosmeo/main/docs/assets/gallery/counties-grouped-dark.svg" width="184" height="138"><source media="(prefers-color-scheme: dark) and (max-width: 543px)" srcset="https://raw.githubusercontent.com/GrafeoDB/kosmeo/main/docs/assets/gallery/counties-grouped-dark.svg" width="140" height="105"><source media="(min-width: 544px) and (max-width: 1279px)" srcset="https://raw.githubusercontent.com/GrafeoDB/kosmeo/main/docs/assets/gallery/counties-grouped-light.svg" width="184" height="138"><source media="(max-width: 543px)" srcset="https://raw.githubusercontent.com/GrafeoDB/kosmeo/main/docs/assets/gallery/counties-grouped-light.svg" width="140" height="105"><img alt="grouped · 2D · US county adjacency" src="https://raw.githubusercontent.com/GrafeoDB/kosmeo/main/docs/assets/gallery/counties-grouped-light.svg" width="264" height="198"></picture></a>
<a href="https://kosmeo.dev/presets/#structured-layouts"><picture><source media="(prefers-color-scheme: dark) and (min-width: 1280px)" srcset="https://raw.githubusercontent.com/GrafeoDB/kosmeo/main/docs/assets/gallery/lesmis-circle-dark.svg" width="264" height="198"><source media="(prefers-color-scheme: dark) and (min-width: 544px) and (max-width: 1279px)" srcset="https://raw.githubusercontent.com/GrafeoDB/kosmeo/main/docs/assets/gallery/lesmis-circle-dark.svg" width="184" height="138"><source media="(prefers-color-scheme: dark) and (max-width: 543px)" srcset="https://raw.githubusercontent.com/GrafeoDB/kosmeo/main/docs/assets/gallery/lesmis-circle-dark.svg" width="140" height="105"><source media="(min-width: 544px) and (max-width: 1279px)" srcset="https://raw.githubusercontent.com/GrafeoDB/kosmeo/main/docs/assets/gallery/lesmis-circle-light.svg" width="184" height="138"><source media="(max-width: 543px)" srcset="https://raw.githubusercontent.com/GrafeoDB/kosmeo/main/docs/assets/gallery/lesmis-circle-light.svg" width="140" height="105"><img alt="circle · 2D · Les Misérables" src="https://raw.githubusercontent.com/GrafeoDB/kosmeo/main/docs/assets/gallery/lesmis-circle-light.svg" width="264" height="198"></picture></a>
<a href="https://kosmeo.dev/presets/#3d"><picture><source media="(prefers-color-scheme: dark) and (min-width: 1280px)" srcset="https://raw.githubusercontent.com/GrafeoDB/kosmeo/main/docs/assets/gallery/lesmis-circle-3d-dark.svg" width="264" height="198"><source media="(prefers-color-scheme: dark) and (min-width: 544px) and (max-width: 1279px)" srcset="https://raw.githubusercontent.com/GrafeoDB/kosmeo/main/docs/assets/gallery/lesmis-circle-3d-dark.svg" width="184" height="138"><source media="(prefers-color-scheme: dark) and (max-width: 543px)" srcset="https://raw.githubusercontent.com/GrafeoDB/kosmeo/main/docs/assets/gallery/lesmis-circle-3d-dark.svg" width="140" height="105"><source media="(min-width: 544px) and (max-width: 1279px)" srcset="https://raw.githubusercontent.com/GrafeoDB/kosmeo/main/docs/assets/gallery/lesmis-circle-3d-light.svg" width="184" height="138"><source media="(max-width: 543px)" srcset="https://raw.githubusercontent.com/GrafeoDB/kosmeo/main/docs/assets/gallery/lesmis-circle-3d-light.svg" width="140" height="105"><img alt="circle (ball) · 3D · Les Misérables" src="https://raw.githubusercontent.com/GrafeoDB/kosmeo/main/docs/assets/gallery/lesmis-circle-3d-light.svg" width="264" height="198"></picture></a>
<a href="https://kosmeo.dev/presets/#force-directed-and-energy-presets"><picture><source media="(prefers-color-scheme: dark) and (min-width: 1280px)" srcset="https://raw.githubusercontent.com/GrafeoDB/kosmeo/main/docs/assets/gallery/karate-classic-dark.svg" width="264" height="198"><source media="(prefers-color-scheme: dark) and (min-width: 544px) and (max-width: 1279px)" srcset="https://raw.githubusercontent.com/GrafeoDB/kosmeo/main/docs/assets/gallery/karate-classic-dark.svg" width="184" height="138"><source media="(prefers-color-scheme: dark) and (max-width: 543px)" srcset="https://raw.githubusercontent.com/GrafeoDB/kosmeo/main/docs/assets/gallery/karate-classic-dark.svg" width="140" height="105"><source media="(min-width: 544px) and (max-width: 1279px)" srcset="https://raw.githubusercontent.com/GrafeoDB/kosmeo/main/docs/assets/gallery/karate-classic-light.svg" width="184" height="138"><source media="(max-width: 543px)" srcset="https://raw.githubusercontent.com/GrafeoDB/kosmeo/main/docs/assets/gallery/karate-classic-light.svg" width="140" height="105"><img alt="classic · 2D · Zachary's karate club" src="https://raw.githubusercontent.com/GrafeoDB/kosmeo/main/docs/assets/gallery/karate-classic-light.svg" width="264" height="198"></picture></a>
<a href="https://kosmeo.dev/presets/#structured-layouts"><picture><source media="(prefers-color-scheme: dark) and (min-width: 1280px)" srcset="https://raw.githubusercontent.com/GrafeoDB/kosmeo/main/docs/assets/gallery/languages-layered-dark.svg" width="264" height="198"><source media="(prefers-color-scheme: dark) and (min-width: 544px) and (max-width: 1279px)" srcset="https://raw.githubusercontent.com/GrafeoDB/kosmeo/main/docs/assets/gallery/languages-layered-dark.svg" width="184" height="138"><source media="(prefers-color-scheme: dark) and (max-width: 543px)" srcset="https://raw.githubusercontent.com/GrafeoDB/kosmeo/main/docs/assets/gallery/languages-layered-dark.svg" width="140" height="105"><source media="(min-width: 544px) and (max-width: 1279px)" srcset="https://raw.githubusercontent.com/GrafeoDB/kosmeo/main/docs/assets/gallery/languages-layered-light.svg" width="184" height="138"><source media="(max-width: 543px)" srcset="https://raw.githubusercontent.com/GrafeoDB/kosmeo/main/docs/assets/gallery/languages-layered-light.svg" width="140" height="105"><img alt="layered · 2D · Programming-language influence" src="https://raw.githubusercontent.com/GrafeoDB/kosmeo/main/docs/assets/gallery/languages-layered-light.svg" width="264" height="198"></picture></a>
<a href="https://kosmeo.dev/presets/#structured-layouts"><picture><source media="(prefers-color-scheme: dark) and (min-width: 1280px)" srcset="https://raw.githubusercontent.com/GrafeoDB/kosmeo/main/docs/assets/gallery/reactome-balloon-dark.svg" width="264" height="198"><source media="(prefers-color-scheme: dark) and (min-width: 544px) and (max-width: 1279px)" srcset="https://raw.githubusercontent.com/GrafeoDB/kosmeo/main/docs/assets/gallery/reactome-balloon-dark.svg" width="184" height="138"><source media="(prefers-color-scheme: dark) and (max-width: 543px)" srcset="https://raw.githubusercontent.com/GrafeoDB/kosmeo/main/docs/assets/gallery/reactome-balloon-dark.svg" width="140" height="105"><source media="(min-width: 544px) and (max-width: 1279px)" srcset="https://raw.githubusercontent.com/GrafeoDB/kosmeo/main/docs/assets/gallery/reactome-balloon-light.svg" width="184" height="138"><source media="(max-width: 543px)" srcset="https://raw.githubusercontent.com/GrafeoDB/kosmeo/main/docs/assets/gallery/reactome-balloon-light.svg" width="140" height="105"><img alt="balloon · 2D · Human pathways (Reactome)" src="https://raw.githubusercontent.com/GrafeoDB/kosmeo/main/docs/assets/gallery/reactome-balloon-light.svg" width="264" height="198"></picture></a>
<a href="https://kosmeo.dev/presets/#3d"><picture><source media="(prefers-color-scheme: dark) and (min-width: 1280px)" srcset="https://raw.githubusercontent.com/GrafeoDB/kosmeo/main/docs/assets/gallery/reactome-radial-3d-dark.svg" width="264" height="198"><source media="(prefers-color-scheme: dark) and (min-width: 544px) and (max-width: 1279px)" srcset="https://raw.githubusercontent.com/GrafeoDB/kosmeo/main/docs/assets/gallery/reactome-radial-3d-dark.svg" width="184" height="138"><source media="(prefers-color-scheme: dark) and (max-width: 543px)" srcset="https://raw.githubusercontent.com/GrafeoDB/kosmeo/main/docs/assets/gallery/reactome-radial-3d-dark.svg" width="140" height="105"><source media="(min-width: 544px) and (max-width: 1279px)" srcset="https://raw.githubusercontent.com/GrafeoDB/kosmeo/main/docs/assets/gallery/reactome-radial-3d-light.svg" width="184" height="138"><source media="(max-width: 543px)" srcset="https://raw.githubusercontent.com/GrafeoDB/kosmeo/main/docs/assets/gallery/reactome-radial-3d-light.svg" width="140" height="105"><img alt="radial (onion) · 3D · Human pathways (Reactome)" src="https://raw.githubusercontent.com/GrafeoDB/kosmeo/main/docs/assets/gallery/reactome-radial-3d-light.svg" width="264" height="198"></picture></a>
<a href="https://kosmeo.dev/presets/#structured-layouts"><picture><source media="(prefers-color-scheme: dark) and (min-width: 1280px)" srcset="https://raw.githubusercontent.com/GrafeoDB/kosmeo/main/docs/assets/gallery/sicilian-tree-dark.svg" width="264" height="198"><source media="(prefers-color-scheme: dark) and (min-width: 544px) and (max-width: 1279px)" srcset="https://raw.githubusercontent.com/GrafeoDB/kosmeo/main/docs/assets/gallery/sicilian-tree-dark.svg" width="184" height="138"><source media="(prefers-color-scheme: dark) and (max-width: 543px)" srcset="https://raw.githubusercontent.com/GrafeoDB/kosmeo/main/docs/assets/gallery/sicilian-tree-dark.svg" width="140" height="105"><source media="(min-width: 544px) and (max-width: 1279px)" srcset="https://raw.githubusercontent.com/GrafeoDB/kosmeo/main/docs/assets/gallery/sicilian-tree-light.svg" width="184" height="138"><source media="(max-width: 543px)" srcset="https://raw.githubusercontent.com/GrafeoDB/kosmeo/main/docs/assets/gallery/sicilian-tree-light.svg" width="140" height="105"><img alt="tree · 2D · Sicilian Defence openings" src="https://raw.githubusercontent.com/GrafeoDB/kosmeo/main/docs/assets/gallery/sicilian-tree-light.svg" width="264" height="198"></picture></a>
<a href="https://kosmeo.dev/presets/#structured-layouts"><picture><source media="(prefers-color-scheme: dark) and (min-width: 1280px)" srcset="https://raw.githubusercontent.com/GrafeoDB/kosmeo/main/docs/assets/gallery/pied-piper-focus-spectrum-dark.svg" width="264" height="198"><source media="(prefers-color-scheme: dark) and (min-width: 544px) and (max-width: 1279px)" srcset="https://raw.githubusercontent.com/GrafeoDB/kosmeo/main/docs/assets/gallery/pied-piper-focus-spectrum-dark.svg" width="184" height="138"><source media="(prefers-color-scheme: dark) and (max-width: 543px)" srcset="https://raw.githubusercontent.com/GrafeoDB/kosmeo/main/docs/assets/gallery/pied-piper-focus-spectrum-dark.svg" width="140" height="105"><source media="(min-width: 544px) and (max-width: 1279px)" srcset="https://raw.githubusercontent.com/GrafeoDB/kosmeo/main/docs/assets/gallery/pied-piper-focus-spectrum-light.svg" width="184" height="138"><source media="(max-width: 543px)" srcset="https://raw.githubusercontent.com/GrafeoDB/kosmeo/main/docs/assets/gallery/pied-piper-focus-spectrum-light.svg" width="140" height="105"><img alt="focus · 2D · Pied Piper" src="https://raw.githubusercontent.com/GrafeoDB/kosmeo/main/docs/assets/gallery/pied-piper-focus-spectrum-light.svg" width="264" height="198"></picture></a>
<a href="https://kosmeo.dev/presets/#3d"><picture><source media="(prefers-color-scheme: dark) and (min-width: 1280px)" srcset="https://raw.githubusercontent.com/GrafeoDB/kosmeo/main/docs/assets/gallery/ams-focus-3d-dark.svg" width="264" height="198"><source media="(prefers-color-scheme: dark) and (min-width: 544px) and (max-width: 1279px)" srcset="https://raw.githubusercontent.com/GrafeoDB/kosmeo/main/docs/assets/gallery/ams-focus-3d-dark.svg" width="184" height="138"><source media="(prefers-color-scheme: dark) and (max-width: 543px)" srcset="https://raw.githubusercontent.com/GrafeoDB/kosmeo/main/docs/assets/gallery/ams-focus-3d-dark.svg" width="140" height="105"><source media="(min-width: 544px) and (max-width: 1279px)" srcset="https://raw.githubusercontent.com/GrafeoDB/kosmeo/main/docs/assets/gallery/ams-focus-3d-light.svg" width="184" height="138"><source media="(max-width: 543px)" srcset="https://raw.githubusercontent.com/GrafeoDB/kosmeo/main/docs/assets/gallery/ams-focus-3d-light.svg" width="140" height="105"><img alt="focus (orbit) · 3D · Flights from Amsterdam" src="https://raw.githubusercontent.com/GrafeoDB/kosmeo/main/docs/assets/gallery/ams-focus-3d-light.svg" width="264" height="198"></picture></a>
<a href="https://kosmeo.dev/presets/#3d"><picture><source media="(prefers-color-scheme: dark) and (min-width: 1280px)" srcset="https://raw.githubusercontent.com/GrafeoDB/kosmeo/main/docs/assets/gallery/cldr-kosmeo-hide-3d-dark.svg" width="264" height="198"><source media="(prefers-color-scheme: dark) and (min-width: 544px) and (max-width: 1279px)" srcset="https://raw.githubusercontent.com/GrafeoDB/kosmeo/main/docs/assets/gallery/cldr-kosmeo-hide-3d-dark.svg" width="184" height="138"><source media="(prefers-color-scheme: dark) and (max-width: 543px)" srcset="https://raw.githubusercontent.com/GrafeoDB/kosmeo/main/docs/assets/gallery/cldr-kosmeo-hide-3d-dark.svg" width="140" height="105"><source media="(min-width: 544px) and (max-width: 1279px)" srcset="https://raw.githubusercontent.com/GrafeoDB/kosmeo/main/docs/assets/gallery/cldr-kosmeo-hide-3d-light.svg" width="184" height="138"><source media="(max-width: 543px)" srcset="https://raw.githubusercontent.com/GrafeoDB/kosmeo/main/docs/assets/gallery/cldr-kosmeo-hide-3d-light.svg" width="140" height="105"><img alt="kosmeo (hide) · 3D · Languages of the world's territories" src="https://raw.githubusercontent.com/GrafeoDB/kosmeo/main/docs/assets/gallery/cldr-kosmeo-hide-3d-light.svg" width="264" height="198"></picture></a>
<a href="https://kosmeo.dev/presets/#3d"><picture><source media="(prefers-color-scheme: dark) and (min-width: 1280px)" srcset="https://raw.githubusercontent.com/GrafeoDB/kosmeo/main/docs/assets/gallery/folders-cone-dark.svg" width="264" height="198"><source media="(prefers-color-scheme: dark) and (min-width: 544px) and (max-width: 1279px)" srcset="https://raw.githubusercontent.com/GrafeoDB/kosmeo/main/docs/assets/gallery/folders-cone-dark.svg" width="184" height="138"><source media="(prefers-color-scheme: dark) and (max-width: 543px)" srcset="https://raw.githubusercontent.com/GrafeoDB/kosmeo/main/docs/assets/gallery/folders-cone-dark.svg" width="140" height="105"><source media="(min-width: 544px) and (max-width: 1279px)" srcset="https://raw.githubusercontent.com/GrafeoDB/kosmeo/main/docs/assets/gallery/folders-cone-light.svg" width="184" height="138"><source media="(max-width: 543px)" srcset="https://raw.githubusercontent.com/GrafeoDB/kosmeo/main/docs/assets/gallery/folders-cone-light.svg" width="140" height="105"><img alt="tree (cone) · 3D · Folder tree" src="https://raw.githubusercontent.com/GrafeoDB/kosmeo/main/docs/assets/gallery/folders-cone-light.svg" width="264" height="198"></picture></a>
<a href="https://kosmeo.dev/presets/#3d"><picture><source media="(prefers-color-scheme: dark) and (min-width: 1280px)" srcset="https://raw.githubusercontent.com/GrafeoDB/kosmeo/main/docs/assets/gallery/folders-stack-dark.svg" width="264" height="198"><source media="(prefers-color-scheme: dark) and (min-width: 544px) and (max-width: 1279px)" srcset="https://raw.githubusercontent.com/GrafeoDB/kosmeo/main/docs/assets/gallery/folders-stack-dark.svg" width="184" height="138"><source media="(prefers-color-scheme: dark) and (max-width: 543px)" srcset="https://raw.githubusercontent.com/GrafeoDB/kosmeo/main/docs/assets/gallery/folders-stack-dark.svg" width="140" height="105"><source media="(min-width: 544px) and (max-width: 1279px)" srcset="https://raw.githubusercontent.com/GrafeoDB/kosmeo/main/docs/assets/gallery/folders-stack-light.svg" width="184" height="138"><source media="(max-width: 543px)" srcset="https://raw.githubusercontent.com/GrafeoDB/kosmeo/main/docs/assets/gallery/folders-stack-light.svg" width="140" height="105"><img alt="layered (stack) · 3D · Folder tree" src="https://raw.githubusercontent.com/GrafeoDB/kosmeo/main/docs/assets/gallery/folders-stack-light.svg" width="264" height="198"></picture></a>
<a href="https://kosmeo.dev/api/#options-worth-knowing"><picture><source media="(prefers-color-scheme: dark) and (min-width: 1280px)" srcset="https://raw.githubusercontent.com/GrafeoDB/kosmeo/main/docs/assets/gallery/flavor-bi-kosmeo-hide-dark.svg" width="264" height="198"><source media="(prefers-color-scheme: dark) and (min-width: 544px) and (max-width: 1279px)" srcset="https://raw.githubusercontent.com/GrafeoDB/kosmeo/main/docs/assets/gallery/flavor-bi-kosmeo-hide-dark.svg" width="184" height="138"><source media="(prefers-color-scheme: dark) and (max-width: 543px)" srcset="https://raw.githubusercontent.com/GrafeoDB/kosmeo/main/docs/assets/gallery/flavor-bi-kosmeo-hide-dark.svg" width="140" height="105"><source media="(min-width: 544px) and (max-width: 1279px)" srcset="https://raw.githubusercontent.com/GrafeoDB/kosmeo/main/docs/assets/gallery/flavor-bi-kosmeo-hide-light.svg" width="184" height="138"><source media="(max-width: 543px)" srcset="https://raw.githubusercontent.com/GrafeoDB/kosmeo/main/docs/assets/gallery/flavor-bi-kosmeo-hide-light.svg" width="140" height="105"><img alt="kosmeo (hide) · 2.5D · Ingredients and compounds" src="https://raw.githubusercontent.com/GrafeoDB/kosmeo/main/docs/assets/gallery/flavor-bi-kosmeo-hide-light.svg" width="264" height="198"></picture></a>
<a href="https://kosmeo.dev/presets/#force-directed-and-energy-presets"><picture><source media="(prefers-color-scheme: dark) and (min-width: 1280px)" srcset="https://raw.githubusercontent.com/GrafeoDB/kosmeo/main/docs/assets/gallery/grid2000-multilevel-spectrum-dark.svg" width="264" height="198"><source media="(prefers-color-scheme: dark) and (min-width: 544px) and (max-width: 1279px)" srcset="https://raw.githubusercontent.com/GrafeoDB/kosmeo/main/docs/assets/gallery/grid2000-multilevel-spectrum-dark.svg" width="184" height="138"><source media="(prefers-color-scheme: dark) and (max-width: 543px)" srcset="https://raw.githubusercontent.com/GrafeoDB/kosmeo/main/docs/assets/gallery/grid2000-multilevel-spectrum-dark.svg" width="140" height="105"><source media="(min-width: 544px) and (max-width: 1279px)" srcset="https://raw.githubusercontent.com/GrafeoDB/kosmeo/main/docs/assets/gallery/grid2000-multilevel-spectrum-light.svg" width="184" height="138"><source media="(max-width: 543px)" srcset="https://raw.githubusercontent.com/GrafeoDB/kosmeo/main/docs/assets/gallery/grid2000-multilevel-spectrum-light.svg" width="140" height="105"><img alt="multilevel · 2D · Texas synthetic power grid" src="https://raw.githubusercontent.com/GrafeoDB/kosmeo/main/docs/assets/gallery/grid2000-multilevel-spectrum-light.svg" width="264" height="198"></picture></a>
<a href="https://kosmeo.dev/presets/#3d"><picture><source media="(prefers-color-scheme: dark) and (min-width: 1280px)" srcset="https://raw.githubusercontent.com/GrafeoDB/kosmeo/main/docs/assets/gallery/polblogs-grouped-3d-dark.svg" width="264" height="198"><source media="(prefers-color-scheme: dark) and (min-width: 544px) and (max-width: 1279px)" srcset="https://raw.githubusercontent.com/GrafeoDB/kosmeo/main/docs/assets/gallery/polblogs-grouped-3d-dark.svg" width="184" height="138"><source media="(prefers-color-scheme: dark) and (max-width: 543px)" srcset="https://raw.githubusercontent.com/GrafeoDB/kosmeo/main/docs/assets/gallery/polblogs-grouped-3d-dark.svg" width="140" height="105"><source media="(min-width: 544px) and (max-width: 1279px)" srcset="https://raw.githubusercontent.com/GrafeoDB/kosmeo/main/docs/assets/gallery/polblogs-grouped-3d-light.svg" width="184" height="138"><source media="(max-width: 543px)" srcset="https://raw.githubusercontent.com/GrafeoDB/kosmeo/main/docs/assets/gallery/polblogs-grouped-3d-light.svg" width="140" height="105"><img alt="grouped (islands) · 3D · Political blogs 2004" src="https://raw.githubusercontent.com/GrafeoDB/kosmeo/main/docs/assets/gallery/polblogs-grouped-3d-light.svg" width="264" height="198"></picture></a>
<a href="https://kosmeo.dev/presets/#structured-layouts"><picture><source media="(prefers-color-scheme: dark) and (min-width: 1280px)" srcset="https://raw.githubusercontent.com/GrafeoDB/kosmeo/main/docs/assets/gallery/primates-radial-dark.svg" width="264" height="198"><source media="(prefers-color-scheme: dark) and (min-width: 544px) and (max-width: 1279px)" srcset="https://raw.githubusercontent.com/GrafeoDB/kosmeo/main/docs/assets/gallery/primates-radial-dark.svg" width="184" height="138"><source media="(prefers-color-scheme: dark) and (max-width: 543px)" srcset="https://raw.githubusercontent.com/GrafeoDB/kosmeo/main/docs/assets/gallery/primates-radial-dark.svg" width="140" height="105"><source media="(min-width: 544px) and (max-width: 1279px)" srcset="https://raw.githubusercontent.com/GrafeoDB/kosmeo/main/docs/assets/gallery/primates-radial-light.svg" width="184" height="138"><source media="(max-width: 543px)" srcset="https://raw.githubusercontent.com/GrafeoDB/kosmeo/main/docs/assets/gallery/primates-radial-light.svg" width="140" height="105"><img alt="radial · 2D · Primates, to genus" src="https://raw.githubusercontent.com/GrafeoDB/kosmeo/main/docs/assets/gallery/primates-radial-light.svg" width="264" height="198"></picture></a>
<a href="https://kosmeo.dev/presets/#force-directed-and-energy-presets"><picture><source media="(prefers-color-scheme: dark) and (min-width: 1280px)" srcset="https://raw.githubusercontent.com/GrafeoDB/kosmeo/main/docs/assets/gallery/netscience-springs-dark.svg" width="264" height="198"><source media="(prefers-color-scheme: dark) and (min-width: 544px) and (max-width: 1279px)" srcset="https://raw.githubusercontent.com/GrafeoDB/kosmeo/main/docs/assets/gallery/netscience-springs-dark.svg" width="184" height="138"><source media="(prefers-color-scheme: dark) and (max-width: 543px)" srcset="https://raw.githubusercontent.com/GrafeoDB/kosmeo/main/docs/assets/gallery/netscience-springs-dark.svg" width="140" height="105"><source media="(min-width: 544px) and (max-width: 1279px)" srcset="https://raw.githubusercontent.com/GrafeoDB/kosmeo/main/docs/assets/gallery/netscience-springs-light.svg" width="184" height="138"><source media="(max-width: 543px)" srcset="https://raw.githubusercontent.com/GrafeoDB/kosmeo/main/docs/assets/gallery/netscience-springs-light.svg" width="140" height="105"><img alt="springs · 2D · Network science coauthors" src="https://raw.githubusercontent.com/GrafeoDB/kosmeo/main/docs/assets/gallery/netscience-springs-light.svg" width="264" height="198"></picture></a>
<a href="https://kosmeo.dev/presets/#3d"><picture><source media="(prefers-color-scheme: dark) and (min-width: 1280px)" srcset="https://raw.githubusercontent.com/GrafeoDB/kosmeo/main/docs/assets/gallery/flare-balloon-3d-spectrum-dark.svg" width="264" height="198"><source media="(prefers-color-scheme: dark) and (min-width: 544px) and (max-width: 1279px)" srcset="https://raw.githubusercontent.com/GrafeoDB/kosmeo/main/docs/assets/gallery/flare-balloon-3d-spectrum-dark.svg" width="184" height="138"><source media="(prefers-color-scheme: dark) and (max-width: 543px)" srcset="https://raw.githubusercontent.com/GrafeoDB/kosmeo/main/docs/assets/gallery/flare-balloon-3d-spectrum-dark.svg" width="140" height="105"><source media="(min-width: 544px) and (max-width: 1279px)" srcset="https://raw.githubusercontent.com/GrafeoDB/kosmeo/main/docs/assets/gallery/flare-balloon-3d-spectrum-light.svg" width="184" height="138"><source media="(max-width: 543px)" srcset="https://raw.githubusercontent.com/GrafeoDB/kosmeo/main/docs/assets/gallery/flare-balloon-3d-spectrum-light.svg" width="140" height="105"><img alt="balloon (bubble) · 3D · Flare class hierarchy" src="https://raw.githubusercontent.com/GrafeoDB/kosmeo/main/docs/assets/gallery/flare-balloon-3d-spectrum-light.svg" width="264" height="198"></picture></a>

## The layout

One call takes the graph as flat arrays, a named preset and any options that override it, and returns positions in 2D or 3D. The same engine runs in Rust, in the browser (WebAssembly, or plain JavaScript where WebAssembly is refused) and in Python, and gives the same positions in each. Every layout in the gallery is a preset: a named set of predefined options on that same call, not a separate API. Start from the closest one and override any of its options to tune the exact look.

### Install

```bash
uv add kosmeo             # Python
cargo add kosmeo          # Rust
npm install kosmeo        # browser and Node, WebAssembly
```

On JSR (`@kosmeo/kosmeo`) the engine comes without its plain-JavaScript fallback; a page whose Content Security Policy refuses WebAssembly uses `npm:kosmeo`.

### Example

Python:

```python
import kosmeo

result = kosmeo.layout(3, [[0, 1], [1, 2]], preset="kosmeo")
```

Positions are `x, y` pairs (`x, y, z` in 3D) in layout units, with y pointing up, as in maths; on a canvas or in SVG, where y points down, draw node `i` at `(x, -y)`.

Rust:

```rust
use kosmeo::{GraphInput, LayoutOptions, Preset};

let graph = GraphInput::new(3, vec![[0, 1], [1, 2]]);
let result = kosmeo::layout(&graph, &LayoutOptions::preset(Preset::Kosmeo))?;
let [x, y] = [result.positions[0], result.positions[1]];
```

JavaScript: `runLayout` lays out in slices without blocking the page, with a frame to draw while it runs:

```js
import init, { Options, runLayout } from "kosmeo";

await init();
const options = new Options();
options.preset = "classic";
const result = await runLayout(3, new Uint32Array([0, 1, 1, 2]), options, {
  onFrame: ({ positions }) => draw(positions),
});
draw(result.positions);
result.free();
options.free();
```

A graphology graph goes in and gets its positions back through `kosmeo/graphology`:

```js
import { fromGraphology, assignPositions } from "kosmeo/graphology";

const { ids, nodeCount, edges } = fromGraphology(graph);
const result = await runLayout(nodeCount, edges, options);
assignPositions(graph, ids, result.positions); // x and y on every node
result.free();
```

### Features

- **Presets:** 12 standard layouts. Force-directed and energy: `kosmeo`, `classic` (the classic force-directed look), `stress` (drawn distances follow hop distances), `springs` (spring forces from a spectral start) and `multilevel` (spring-electrical forces on a coarsened hierarchy).
- **Recipes:** a preset plus a few options, as JSON files to copy or load, checked with every release: one per standard layout, and looks such as `spectral`, `compact`, `smooth` and the tidy tree. See [recipes](recipes/README.md).
- **Structured layouts:** `layered`, `tree`, `radial`, `balloon` and `circle`; `focus` (rings around a focus node) and `grouped` (a region per group), annealed below 1,000 nodes (slow above a few hundred) and built from 1,000 up to 1,000,000.
- **GPU:** with WebGPU, `runLayout` hands the large levels of `classic`, `multilevel` and `kosmeo` and the descent of `stress` to the GPU, with the same positions as on the CPU; `device` picks `"auto"` (the default), `"cpu"` or `"gpu"`.
- **Edge lengths:** `edgeLengths` gives each edge a target length relative to the others, on `stress`, `kosmeo` and `springs`.
- **Clearing overlaps:** `clearOverlaps: true` pushes apart the nodes that overlap, on every preset; off by default, except on `kosmeo`'s coarse path above 300 nodes.
- **Runs without blocking:** `runLayout` steps a layout in slices on the main thread, in a Worker or in Node, with frames, abort and resume, and gives the same result bytes as a direct run.
- **A work budget:** `budget` ("auto", or a number of work units: force evaluations on the force presets, annealing moves on the energy ones) bounds the work the same way on every machine; large force layouts stop at it, coarse levels first.
- **Adding nodes:** `place: "new"` adds nodes to a drawn layout without moving the others; each new node lands within 2 edge lengths of its anchor.
- **Live drag:** `drag(node, x, y)` holds a node at the pointer while `classic` runs, and after it is done relaxes only the nodes up to 3 hops away; `release` keeps the pin or frees it.
- **Modes:** 2D; 3D, with `kosmeo`, `stress`, `springs`, `classic` and `multilevel` in space and seven 3D forms (`ball`, `orbit`, `stack`, `cone`, `onion`, `bubble`, `islands`); a node or edge type hidden on a lower layer (2.5D, and in 3D one band behind).
- **Three engines:** energy (weighted terms: crossings, clearances, angles, siblings, centre, shape), multilevel force (Barnes-Hut) and layered; each a Cargo feature.
- **Deterministic:** the same input and seed give the same positions, in every binding.
- **Steppable:** `step(n)` for animated layouts, and `finish()` to end a run early with a clean result on the caller's own time limit; no engine reads a clock.

<details>
<summary>Sizes</summary>

Above 300 nodes `kosmeo` takes a coarse path under the default `detail: "auto"`: the energy engine lays out a coarse graph of about 300 nodes and `classic`'s forces refine it to every node (on a dense graph `classic`'s forces lay out the coarse graph too); `detail: "full"` keeps the exact energy engine, which from 50 nodes starts from `classic`'s result and removes crossings from it. `stress` stays on the energy engine at every size, up to 1,000,000 nodes (exact mode below 1,000, edge and pivot pairs from there). `springs` goes to the force engine with `classic`'s forces from 1,000 nodes, and `detail: "fast"` sends `stress` there too; it draws `kosmeo` as `classic` above 300 nodes. From about a thousand nodes an annealed run takes a minute or more, up to a cap on its work (`stress` doesn't anneal and stays quick): set a numeric `budget`, pass `stop` to `runLayout`, or use `detail: "fast"`.

</details>

<details>
<summary>Loading</summary>

`kosmeo` and `kosmeo/wasm` inline the module, so a bundler has nothing to resolve; `kosmeo/asset` ships it as a file, compiled while it downloads; `kosmeo/js` is the plain-JavaScript build for pages that refuse WebAssembly. `kosmeo/energy`, `kosmeo/force` and `kosmeo/layered` are entries per engine (`kosmeo/energy` also holds the force engine, for `classic` and `multilevel`), in the same forms: 401, 237 and 226 KB gzipped, against 483 KB for every engine.

</details>

<details>
<summary>Tuning</summary>

`tuning` sets any of 33 engine constants (clearances, the anneal schedule, coarsening, the measures' gaps) and `restarts` keeps the best of several energy runs; unset, both leave the layout as it was.

</details>

## The viewer

`kosmeo-view` draws kosmeo's layouts in React: the graph is laid out by the kosmeo engine and drawn by these views, in 2D, 2.5D and 3D.

```sh
npm install kosmeo-view
```

It needs React 19 (`react` and `react-dom`); npm installs the kosmeo engine with it.

```tsx
import { GraphView } from "kosmeo-view";
import "kosmeo-view/style.css";

// Outside the component: the view lays out again whenever it gets new node or edge arrays
const nodes = [{ id: "a" }, { id: "b" }, { id: "c" }];
const edges = [
  { source: "a", target: "b" },
  { source: "b", target: "c" },
];

export function App() {
  // The view fills its container, which needs a height
  return (
    <div style={{ height: 480 }}>
      <GraphView nodes={nodes} edges={edges} />
    </div>
  );
}
```

Labels colour nodes by type and properties caption them: `{ id: "a", labels: ["Person"], properties: { name: "Ada" } }`.

On JSR (`@kosmeo/view`) the stylesheet is a module: `injectStyles()` from `@kosmeo/view/styles` adds it to the page.

More in [view/README.md](view/README.md).

## Packages

| Package | Where | Contents |
| --- | --- | --- |
| `kosmeo` | [crates.io](https://crates.io/crates/kosmeo) | The Rust facade: `layout`, `create_layout`, presets |
| `kosmeo-core` | [crates.io](https://crates.io/crates/kosmeo-core) | Input, options, output, graph, shapes, the `Engine` trait |
| `kosmeo-fixed` | [crates.io](https://crates.io/crates/kosmeo-fixed) | The integer math the CPU and the GPU share |
| `kosmeo-energy` | [crates.io](https://crates.io/crates/kosmeo-energy) | The energy engine |
| `kosmeo-multilevel` | [crates.io](https://crates.io/crates/kosmeo-multilevel) | The multilevel force engine |
| `kosmeo-layered` | [crates.io](https://crates.io/crates/kosmeo-layered) | The layered engine |
| `kosmeo` | [npm](https://www.npmjs.com/package/kosmeo), [JSR](https://jsr.io/@kosmeo/kosmeo) (`@kosmeo/kosmeo`) | The engine for the browser and Node, WebAssembly |
| `kosmeo` | [PyPI](https://pypi.org/project/kosmeo/) | The engine for Python |
| `kosmeo-view` | [npm](https://www.npmjs.com/package/kosmeo-view), [JSR](https://jsr.io/@kosmeo/view) (`@kosmeo/view`) | The React views |

kosmeo and kosmeo-view share a version: kosmeo-view 0.4 draws what kosmeo 0.4 returns.

## Licence

Apache-2.0
