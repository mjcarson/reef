# shoal's call sites at dbfb82e25b

874 files (2 with a parse error), 26858 items, 213011 sites, 975 more outside any fn.

The parse from nothing: 2392 ms parsing, 28 ms naming, 2430 ms with the resolver's maps.

Resolving every site: names-unique 139 ms, names-all 72 ms, typed-unique 211 ms, typed-all 161 ms, rustdoc both modes 1260 ms.

SCIP: 837 documents (0 not in UTF-8 columns). rustdoc: 42 crates, 18621 items tied to the index's, 738 files.

## path sites: 70768

| Way | Sites with an edge | Edges | Ctor | External | Local | None |
|---|---:|---:|---:|---:|---:|---:|
| names-unique | 26828 | 26828 | 3881 | 34642 | 2869 | 2548 |
| names-all | 26959 | 27741 | 3881 | 34642 | 2869 | 2417 |
| typed-unique | 26828 | 26828 | 3881 | 34642 | 2869 | 2548 |
| typed-all | 26959 | 27741 | 3881 | 34642 | 2869 | 2417 |
| rustdoc-unique | 27710 | 27710 | 4346 | 35374 | 2869 | 469 |
| rustdoc-all | 27817 | 28587 | 4346 | 35374 | 2869 | 362 |
| scip | 28384 | 28384 | 4342 | 34203 | 2507 | 1332 |

| Way | Of scip's edges, found | Of its edges, scip's | Of its edges, where scip found none |
|---|---:|---:|---:|
| names-unique | 93% | 98% | 2% |
| names-all | 93% | 95% | 4% |
| typed-unique | 93% | 98% | 2% |
| typed-all | 93% | 95% | 4% |
| rustdoc-unique | 96% | 98% | 2% |
| rustdoc-all | 96% | 95% | 4% |

## method sites: 110919

| Way | Sites with an edge | Edges | Ctor | External | Local | None |
|---|---:|---:|---:|---:|---:|---:|
| names-unique | 13924 | 13924 | 0 | 35664 | 0 | 61331 |
| names-all | 75255 | 880112 | 0 | 35664 | 0 | 0 |
| typed-unique | 20932 | 20932 | 0 | 85383 | 0 | 4604 |
| typed-all | 25536 | 57481 | 0 | 85383 | 0 | 0 |
| rustdoc-unique | 21662 | 21662 | 0 | 85055 | 0 | 4202 |
| rustdoc-all | 25864 | 54481 | 0 | 85055 | 0 | 0 |
| scip | 26825 | 26825 | 0 | 81261 | 0 | 2833 |

| Way | Of scip's edges, found | Of its edges, scip's | Of its edges, where scip found none |
|---|---:|---:|---:|
| names-unique | 38% | 73% | 27% |
| names-all | 99% | 3% | 78% |
| typed-unique | 74% | 95% | 5% |
| typed-all | 89% | 41% | 9% |
| rustdoc-unique | 77% | 95% | 5% |
| rustdoc-all | 90% | 44% | 10% |

## macro sites: 31324

| Way | Sites with an edge | Edges | Ctor | External | Local | None |
|---|---:|---:|---:|---:|---:|---:|
| names-unique | 7866 | 7866 | 741 | 8542 | 1348 | 12827 |
| names-all | 20497 | 271974 | 741 | 8542 | 1348 | 196 |
| typed-unique | 9214 | 9214 | 741 | 17511 | 1348 | 2510 |
| typed-all | 11528 | 34685 | 741 | 17511 | 1348 | 196 |
| rustdoc-unique | 9404 | 9404 | 880 | 17359 | 1348 | 2333 |
| rustdoc-all | 11694 | 34765 | 880 | 17359 | 1348 | 43 |
| scip | 11592 | 11592 | 815 | 16219 | 1322 | 1376 |

| Way | Of scip's edges, found | Of its edges, scip's | Of its edges, where scip found none |
|---|---:|---:|---:|
| names-unique | 61% | 91% | 9% |
| names-all | 99% | 4% | 74% |
| typed-unique | 77% | 97% | 3% |
| typed-all | 91% | 30% | 36% |
| rustdoc-unique | 78% | 96% | 4% |
| rustdoc-all | 91% | 30% | 36% |

Reading the tools' output: SCIP's indexes 432 ms, rustdoc's JSON with its items tied to the index's 1419 ms.
