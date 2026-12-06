# reef's value facts, priced at `2587252147492104715aa8e86efcf74c02d453b2`

519 Rust files, 0 not lined up with reef's facts. Times are the median of 5 rounds, with the least and the most, on one thread of this machine.

## Size

| | |
|---|---:|
| reef's facts, bincode | 17.76 MiB |
| The value facts, bincode | 19.33 MiB (109% of reef's) |
| The value facts as C210 would keep them, bincode | 5.29 MiB (30% of reef's) |
| Steps: call, maybe | 44761, 5276 |
| The steps, bincode | 1.15 MiB |

## The whole repo

| | ms |
|---|---:|
| Parse and reef's facts walk | 881.2 (880.5 to 882.9) |
| Parse alone | 597.9 (597.0 to 601.5) |
| The value walk, parsed already | 387.0 (385.1 to 387.9) |
| Every binding's uses, every fn's params given back, every step | 132.0 (125.6 to 137.6) |

## A commit

| Commit | Rust blobs changed | Parse and facts, ms | Parse, ms | Value walk, ms | Cache, ms |
|---|---:|---:|---:|---:|---:|
| `2587252147` | 20 | 89.11 | 61.90 | 37.56 | 3.567 |
| `03194cea8f` | 14 | 73.69 | 51.73 | 33.10 | 2.919 |
| `ec81ddd43b` | 18 | 63.07 | 43.95 | 26.51 | 2.552 |
| `20b9ad00b4` | 42 | 146.61 | 100.46 | 62.93 | 5.904 |
| `9d27784515` | 0 | 0.00 | 0.00 | 0.00 | 0.000 |
| `b2cf648313` | 14 | 9.01 | 5.98 | 3.25 | 0.389 |
| `bd96cd5a8a` | 11 | 26.34 | 18.16 | 10.68 | 1.142 |
| `f12fb765d2` | 10 | 56.13 | 39.57 | 22.21 | 2.139 |
| `08952d7cf1` | 12 | 32.13 | 22.14 | 13.49 | 1.336 |
| `a5ac1f0236` | 0 | 0.00 | 0.00 | 0.00 | 0.000 |

A commit's value walk and cache: 24.35 (0.00 to 68.83) ms. With every step built again over the whole repo, at most 137.6 ms more.

## Reach

From each of 54265 starts, every param and every binder's name, at most 8 calls deep:

| | p50 | p99 | max |
|---|---:|---:|---:|
| Fns reached, call steps | 0 | 63 | 435 |
| Fns reached, maybe steps too | 0 | 127 | 443 |
| A chain's walk, maybe steps too, ms | 0.000 | 0.125 | 0.8 |
