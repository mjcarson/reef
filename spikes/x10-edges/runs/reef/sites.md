# reef's call sites at 163dcb38d4

368 files (0 with a parse error), 10052 items, 85311 sites, 73 more outside any fn.

The parse from nothing: 657 ms parsing, 6 ms naming, 665 ms with the resolver's maps.

Resolving every site: names-unique 29 ms, names-all 14 ms, typed-unique 52 ms, typed-all 38 ms, rustdoc both modes 531 ms.

SCIP: 367 documents (0 not in UTF-8 columns). rustdoc: 14 crates, 6829 items tied to the index's, 331 files.

## path sites: 24454

| Way | Sites with an edge | Edges | Ctor | External | Local | None |
|---|---:|---:|---:|---:|---:|---:|
| names-unique | 10779 | 10779 | 722 | 10877 | 1228 | 848 |
| names-all | 10886 | 11408 | 722 | 10877 | 1228 | 741 |
| typed-unique | 10779 | 10779 | 722 | 10877 | 1228 | 848 |
| typed-all | 10886 | 11408 | 722 | 10877 | 1228 | 741 |
| rustdoc-unique | 10857 | 10857 | 772 | 11417 | 1228 | 180 |
| rustdoc-all | 10944 | 11446 | 772 | 11417 | 1228 | 93 |
| scip | 10969 | 10969 | 783 | 11330 | 1117 | 255 |

| Way | Of scip's edges, found | Of its edges, scip's | Of its edges, where scip found none |
|---|---:|---:|---:|
| names-unique | 97% | 98% | 2% |
| names-all | 97% | 93% | 5% |
| typed-unique | 97% | 98% | 2% |
| typed-all | 97% | 93% | 5% |
| rustdoc-unique | 97% | 98% | 2% |
| rustdoc-all | 98% | 94% | 5% |

## method sites: 42618

| Way | Sites with an edge | Edges | Ctor | External | Local | None |
|---|---:|---:|---:|---:|---:|---:|
| names-unique | 9041 | 9041 | 0 | 21208 | 0 | 12369 |
| names-all | 21410 | 74682 | 0 | 21208 | 0 | 0 |
| typed-unique | 9324 | 9324 | 0 | 32507 | 0 | 787 |
| typed-all | 10111 | 12710 | 0 | 32507 | 0 | 0 |
| rustdoc-unique | 9362 | 9362 | 0 | 32496 | 0 | 760 |
| rustdoc-all | 10122 | 12686 | 0 | 32496 | 0 | 0 |
| scip | 9884 | 9884 | 0 | 32254 | 0 | 480 |

| Way | Of scip's edges, found | Of its edges, scip's | Of its edges, where scip found none |
|---|---:|---:|---:|
| names-unique | 40% | 44% | 56% |
| names-all | 100% | 13% | 55% |
| typed-unique | 89% | 94% | 5% |
| typed-all | 95% | 74% | 7% |
| rustdoc-unique | 89% | 94% | 5% |
| rustdoc-all | 95% | 74% | 7% |

## macro sites: 18239

| Way | Sites with an edge | Edges | Ctor | External | Local | None |
|---|---:|---:|---:|---:|---:|---:|
| names-unique | 5986 | 5986 | 272 | 7632 | 916 | 3433 |
| names-all | 9187 | 26352 | 272 | 7632 | 916 | 232 |
| typed-unique | 5237 | 5237 | 272 | 11197 | 916 | 617 |
| typed-all | 5622 | 8616 | 272 | 11197 | 916 | 232 |
| rustdoc-unique | 5363 | 5363 | 312 | 11196 | 916 | 452 |
| rustdoc-all | 5749 | 8744 | 312 | 11196 | 916 | 66 |
| scip | 5840 | 5840 | 312 | 11130 | 912 | 45 |

| Way | Of scip's edges, found | Of its edges, scip's | Of its edges, where scip found none |
|---|---:|---:|---:|
| names-unique | 73% | 71% | 29% |
| names-all | 98% | 22% | 46% |
| typed-unique | 88% | 98% | 1% |
| typed-all | 94% | 64% | 6% |
| rustdoc-unique | 90% | 98% | 1% |
| rustdoc-all | 96% | 64% | 6% |

Reading the tools' output: SCIP's indexes 113 ms, rustdoc's JSON with its items tied to the index's 525 ms.
