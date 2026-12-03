# reef: the ts ways after each commit

The first row builds from nothing; each after it parses only the blobs the commit changed. Resolving is typed-unique's, every site or only those the commit could have changed.

| Commit | Rust files changed | Blobs parsed | Parse ms | Index ms | Resolver ms | Resolve all ms | Sites | Affected | Resolve affected ms | Update ms, all | Update ms, affected |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| ee4b016ed3 | 366 | 366 | 654 | 6 | 2 | 42 | 84237 | 84237 | 42 | 704 | 704 |
| 6b5f04ce5a | 8 | 8 | 16 | 6 | 2 | 42 | 84340 | 3985 | 6 | 66 | 30 |
| 09fe536c45 | 16 | 16 | 73 | 5 | 2 | 43 | 84679 | 22939 | 18 | 123 | 98 |
| 696f91a06a | 17 | 17 | 67 | 5 | 2 | 43 | 85236 | 20381 | 15 | 116 | 88 |
| 1eff148775 | 7 | 7 | 11 | 6 | 2 | 45 | 85311 | 2066 | 5 | 63 | 24 |
| 163dcb38d4 | 0 | 0 | 0 | 6 | 2 | 43 | 85311 | 0 | 0 | 51 | 8 |
