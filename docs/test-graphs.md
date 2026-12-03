# Test graphs

kosmeo and grafeo-ui measure speed and quality on the same graphs: two families, generated from a fixed seed at every size of one ladder. Anyone can rebuild them from this page and check the result against the vectors at the end.

| Implementation | Where |
| --- | --- |
| Rust | `crates/kosmeo-test-graphs` (for tests and benchmarks; not published) |
| Python | `lab/fixtures.py` (`gnm`, `clustered`, `edge_hash`), checked by `lab/test_graphs.py` |
| TypeScript | grafeo-ui, `demo/sample.ts` (`largeResult`, the clustered family) |

## Ladder

| Nodes | Edges | Seed |
| ---: | ---: | ---: |
| 1,000 | 4,000 | 35,000 |
| 3,000 | 12,000 | 105,000 |
| 5,000 | 20,000 | 175,000 |
| 9,001 | 36,004 | 315,035 |
| 20,000 | 80,000 | 700,000 |
| 1,000 | 25,000 (dense) | 56,000 |

About 4 edges per node, as in grafeo-ui's 5,000 / 20,000 target, plus one dense case. Both families take the seed from the size: `seed = nodes * 31 + edges`, as an unsigned 32-bit integer.

## gnm

A uniform random graph with exactly `edges` distinct edges and no loops.

**Generator**: SplitMix64, 64-bit state, all arithmetic mod 2^64, state starting at `seed`:

```text
next():
  state = state + 0x9E3779B97F4A7C15
  z = state
  z = (z ^ (z >> 30)) * 0xBF58476D1CE4E5B9
  z = (z ^ (z >> 27)) * 0x94D049BB133111EB
  return z ^ (z >> 31)

below(n) = (next() * n) >> 64        (the 128-bit product's high word: an integer in 0..n)
```

**Edges**, repeated until there are `edges` of them:

1. Draw `a = below(nodes)`, then `b = below(nodes)`.
2. Skip the pair if `a == b` (a loop), or if `{a, b}` was drawn before in either direction.
3. Otherwise append `a, b`, in that orientation.

Edges stay in drawing order. Node `i` is node `i`; the family has no labels or types. It needs `edges <= nodes * (nodes - 1) / 2`.

## Clustered

grafeo-ui's `largeResult`, generated exactly as grafeo-ui does it, so its budgets stay comparable. 80 % of edges go to one of the 20 nodes after their source, which gives local clusters; the rest go anywhere.

**Generator**: mulberry32, 32-bit state, all arithmetic mod 2^32, state starting at `seed`. `>>` is a logical shift, and `*` is a wrapping 32-bit multiply (JavaScript's `Math.imul`):

```text
next():
  state = state + 0x6D2B79F5
  t = state
  t = (t ^ (t >> 15)) * (t | 1)
  t = t ^ (t + (t ^ (t >> 7)) * (t | 61))
  return (t ^ (t >> 14)) / 2^32          (a double in [0, 1), exact)
```

**Nodes**, `i` from 0 to `nodes - 1`, one draw each:

```text
label = LABELS[min(9, floor(-ln(1 - next()) * 2.2))]
LABELS = Person, Company, City, Product, Event, Topic, Team, Paper, Venue, Tag
```

The node is named `"{label} {i}"`. Only `ln` can differ between platforms, and no 32-bit draw lies closer than 5.8e-11 (relative) to a label boundary, so any `ln` accurate to a few ulp gives the same labels.

**Edges**, `i` from 0 to `edges - 1` (none when `nodes` is 0), three draws each:

```text
source = floor(next() * nodes)
if next() < 0.8:  target = (source + 1 + floor(next() * 20)) mod nodes,  type LINKS
else:             target = floor(next() * nodes),                         type SEES
```

Edges are directed, in generation order, and nothing is filtered: repeated pairs and loops stay. The family is drawn in exactly this order (all node draws, then all edge draws), from one generator per graph.

## Hashes

FNV-1a with 64 bits (offset basis `0xcbf29ce484222325`, prime `0x100000001b3`) over the UTF-8 text of the edge list, written as 16 lowercase hex digits.

| Family | One line per edge, each ended by `\n` |
| --- | --- |
| gnm | `source,target` |
| Clustered | `source,target,TYPE` (`LINKS` or `SEES`) |

## Vectors

The first ten edges and the hash of the whole list, per family and size. The Rust and Python implementations both reproduce every value below, hashes included. grafeo-ui's `largeResult` gives the same first ten clustered edges, loops and repeats at 1,000 / 4,000, 3,000 / 12,000, 5,000 / 20,000, 9,001 / 36,004 and the dense 1,000 / 25,000 (checked by `lab/test_graphs.py`); its hashes, and the 20,000 / 80,000 row (added 2026-12-01), are still to be confirmed.

### gnm

| Size | First ten edges | Hash |
| --- | --- | --- |
| 1,000 / 4,000 | 435-668, 552-276, 107-639, 376-985, 445-703, 315-671, 170-39, 875-154, 609-633, 672-38 | `7a7f965fbf68d05b` |
| 3,000 / 12,000 | 780-19, 2756-2187, 631-509, 1181-751, 148-506, 1255-2991, 1526-2002, 59-2148, 9-2225, 1254-1172 | `4ec6cd0e77510208` |
| 5,000 / 20,000 | 708-4695, 2325-2083, 4844-1807, 1314-1059, 116-1903, 3193-2142, 3157-2119, 198-1598, 3705-1267, 1392-1912 | `9740dea2284515a7` |
| 9,001 / 36,004 | 5793-3699, 3546-7891, 8599-2725, 3727-5768, 7329-4927, 6743-1612, 8895-3263, 1864-1953, 1343-7249, 1623-1251 | `89253b3df025b685` |
| 20,000 / 80,000 | 14835-15867, 7884-16094, 12895-19351, 13662-412, 19402-4037, 6426-12045, 10686-449, 16709-5987, 344-18855, 3748-18601 | `c6e1d521741bdf01` |
| 1,000 / 25,000 | 471-30, 750-949, 334-323, 908-950, 372-379, 452-903, 0-922, 191-413, 8-53, 459-654 | `1a0177b06faae555` |

### Clustered

`L` is `LINKS`, `S` is `SEES`. Loops and repeated pairs (edges beyond the first on the same directed pair) are counted over the whole list.

| Size | First ten edges | Loops | Repeats | Hash |
| --- | --- | ---: | ---: | --- |
| 1,000 / 4,000 | 848>799 S, 860>863 L, 624>636 L, 105>440 S, 450>452 L, 286>292 L, 752>754 L, 371>264 S, 216>701 S, 88>107 L | 1 | 248 | `f88ad827966d51da` |
| 3,000 / 12,000 | 2245>2264 L, 2558>2560 L, 1984>1990 L, 410>430 L, 2856>2865 L, 2446>2450 L, 2056>2071 L, 2852>2860 L, 439>2146 S, 2349>2621 S | 1 | 732 | `7d695617992cfba8` |
| 5,000 / 20,000 | 1365>2864 S, 864>872 L, 2569>2574 L, 1075>1088 L, 3475>3476 L, 3036>3053 L, 3995>2503 S, 70>2917 S, 1890>1906 L, 3355>3363 L | 0 | 1,190 | `705fd5758b97af51` |
| 9,001 / 36,004 | 2454>7701 S, 943>948 L, 3589>3605 L, 4140>4145 L, 7728>7748 L, 4523>4525 L, 5964>1297 S, 5424>3707 S, 5683>5701 L, 2530>474 S | 1 | 2,206 | `db46c7ee0fc845d5` |
| 20,000 / 80,000 | 12737>12741 L, 239>9173 S, 16211>3694 S, 15774>15780 L, 7168>559 S, 8464>8483 L, 16356>14880 S, 15907>8873 S, 13309>13326 L, 16396>16399 L | 0 | 4,811 | `02130cec8026be49` |
| 1,000 / 25,000 | 278>295 L, 593>600 L, 729>748 L, 54>74 L, 371>384 L, 224>241 L, 165>222 S, 590>602 L, 467>486 L, 356>358 L | 6 | 7,398 | `8f1f62471975379d` |

Label counts (Person to Tag) and the first ten labels per size are checked in the Rust crate's tests.
