# X7: twenty queries, ranked

Each query asks what an agent would, in its own words rather than the answer's title. The answer was picked from the corpus before either engine ran. Each engine's column is the answer's place in its top 10, or — where it isn't there. Written by `x7-search rank`.

| # | Project | Query | Answer | In-house BM25 | tantivy |
|---|---|---|---|---|---|
| 1 | reef | is it safe to run cargo fmt over the whole workspace | `note:rustfmt-scope` | 1 | 1 |
| 2 | reef | a test that runs a binary it just wrote sometimes fails with text file busy | `note:etxtbsy-scripts` | 1 | 1 |
| 3 | reef | cargo refuses a dependency version that exists on crates.io | `note:stale-cargo-index` | 1 | 1 |
| 4 | reef | when does reef-serve build a project's search index | `design/knowledge.md#design-choices-5:2` | 8 | 9 |
| 5 | reef | how are users' passwords stored | `design/architecture.md#design-choices-4:4` | 2 | 2 |
| 6 | reef | how do I get back in if the only admin's password is lost | `design/architecture.md#design-choices-6:6` | 7 | 8 |
| 7 | reef | will the loop type /clear over text I'm still typing in the prompt | `design/feed-loop.md#design-choices:5` | 6 | 6 |
| 8 | reef | which rule for the base of a node's diff held up in every case | `design/code-and-comments.md#what-x3-found` | — | — |
| 9 | reef | how does the CLI keep up when central reef is upgraded | `node:C118` | — | — |
| 10 | reef | what should the git-lfs filter test do on a machine without git-lfs | `node:C70#decision-1` | 1 | 1 |
| 11 | shoal | does a LIMIT in a SHQL query stop reading once it has enough rows | `api/shql.md#what-actually-happens-to-limit` | — | — |
| 12 | shoal | why does a put across hosts have a long tail after its connection sits idle | `features/slow-start-after-idle.md#context` | — | — |
| 13 | shoal | what types can a table's sort field be besides String | `api/derive-macros.md#sort-key-types` | 2 | 2 |
| 14 | shoal | how do shards agree on which shard owns a partition | `architecture/partitioning.md#why-every-shard-agrees` | 1 | 1 |
| 15 | shoal | how is parity computed for a 2+1 erasure coded pool | `object-storage/erasure-coding.md#one-parity-chunk-is-xor` | 2 | 2 |
| 16 | shoal | a slow client sheds every other client's scans when nobody authenticates | `node:I401` | 2 | 1 |
| 17 | shoal | why does a tenant scanning alone get the whole scan class instead of half | `features/scan-shares.md#design-choices:1` | — | — |
| 18 | shoal | when placing a copy, which matters more, a different zone or less load | `features/rack-and-zone-domains.md#design-choices:4` | 9 | 10 |
| 19 | shoal | the lab run would not start because europa's disk was almost full | `node:O160#decision-2` | 2 | 2 |
| 20 | shoal | what chunk size does a pool on spinning disks cut its stripes into | `features/rotational-devices.md#pools` | 3 | 3 |

| Engine | Queries | MRR@10 | hits@1 | hits@5 |
|---|---|---|---|---|
| In-house BM25 | all | 0.419 | 5/20 | 11/20 |
| In-house BM25 | reef | 0.493 | 4/10 | 5/10 |
| In-house BM25 | shoal | 0.344 | 1/10 | 6/10 |
| tantivy | all | 0.442 | 6/20 | 11/20 |
| tantivy | reef | 0.490 | 4/10 | 5/10 |
| tantivy | shoal | 0.393 | 2/10 | 6/10 |
