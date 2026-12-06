# shoal's value facts, priced at `dbfb82e25b8143aa8a6e3e8748022c5194990e5f`

872 Rust files, 0 not lined up with reef's facts. Times are the median of 5 rounds, with the least and the most, on one thread of this machine.

## Size

| | |
|---|---:|
| reef's facts, bincode | 34.56 MiB |
| The value facts, bincode | 36.17 MiB (105% of reef's) |
| The value facts as C210 would keep them, bincode | 9.59 MiB (28% of reef's) |
| Steps: call, maybe | 64933, 28107 |
| The steps, bincode | 2.13 MiB |

## The whole repo

| | ms |
|---|---:|
| Parse and reef's facts walk | 1631.2 (1625.8 to 1633.3) |
| Parse alone | 1084.2 (1082.6 to 1086.7) |
| The value walk, parsed already | 728.2 (726.4 to 731.7) |
| Every binding's uses, every fn's params given back, every step | 245.7 (238.6 to 248.7) |

## A commit

| Commit | Rust blobs changed | Parse and facts, ms | Parse, ms | Value walk, ms | Cache, ms |
|---|---:|---:|---:|---:|---:|
| `dbfb82e25b` | 0 | 0.00 | 0.00 | 0.00 | 0.000 |
| `99be7cd528` | 9 | 46.61 | 30.83 | 15.67 | 1.562 |
| `090c3192c1` | 6 | 21.91 | 14.08 | 8.07 | 0.855 |
| `0f97f3c92e` | 15 | 92.87 | 61.21 | 39.25 | 4.064 |
| `12f7eaafb3` | 1 | 1.65 | 1.06 | 0.64 | 0.062 |
| `cde32061e9` | 26 | 198.33 | 132.94 | 98.70 | 9.645 |
| `510271181e` | 5 | 35.09 | 22.79 | 13.86 | 1.516 |
| `b50abf9088` | 0 | 0.00 | 0.00 | 0.00 | 0.000 |
| `2e4f6414f2` | 5 | 26.14 | 17.14 | 10.32 | 1.138 |
| `57a77b9500` | 5 | 26.50 | 17.71 | 10.29 | 1.121 |

A commit's value walk and cache: 11.46 (0.00 to 108.35) ms. With every step built again over the whole repo, at most 248.7 ms more.

## Reach

From each of 95678 starts, every param and every binder's name, at most 8 calls deep:

| | p50 | p99 | max |
|---|---:|---:|---:|
| Fns reached, call steps | 0 | 47 | 313 |
| Fns reached, maybe steps too | 0 | 113 | 543 |
| A chain's walk, maybe steps too, ms | 0.000 | 0.145 | 0.9 |
