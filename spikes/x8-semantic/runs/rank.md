# X8: 60 queries, ranked

Each query wants one document. X7's twenty were written from answers picked by hand; X8's forty from answers drawn at random (`runs/drawn.md`), before any engine ran. Recall@5 is the share of a group's queries whose answer is in the engine's top 5. Written by `x8-semantic rank`.

| Recall@5 | all (60) | X7's 20 (20) | X8's 40 (40) | questions (40) | phrases (20) | reef (30) | shoal (30) |
|---|---:|---:|---:|---:|---:|---:|---:|
| BM25 | 0.650 | 0.550 | 0.700 | 0.600 | 0.750 | 0.533 | 0.767 |
| potion | 0.567 | 0.450 | 0.625 | 0.575 | 0.550 | 0.633 | 0.500 |
| bge-small | 0.833 | 0.750 | 0.875 | 0.825 | 0.850 | 0.900 | 0.767 |
| bge-base | 0.867 | 0.800 | 0.900 | 0.850 | 0.900 | 0.900 | 0.833 |
| BM25 + potion | 0.717 | 0.650 | 0.750 | 0.700 | 0.750 | 0.633 | 0.800 |
| BM25 + bge-small | 0.850 | 0.900 | 0.825 | 0.875 | 0.800 | 0.733 | 0.967 |
| BM25 + bge-base | 0.783 | 0.750 | 0.800 | 0.775 | 0.800 | 0.700 | 0.867 |

| MRR@10 | all (60) | X7's 20 (20) | X8's 40 (40) | questions (40) | phrases (20) | reef (30) | shoal (30) |
|---|---:|---:|---:|---:|---:|---:|---:|
| BM25 | 0.528 | 0.419 | 0.582 | 0.483 | 0.618 | 0.428 | 0.628 |
| potion | 0.437 | 0.308 | 0.501 | 0.450 | 0.409 | 0.523 | 0.350 |
| bge-small | 0.713 | 0.637 | 0.750 | 0.709 | 0.721 | 0.732 | 0.694 |
| bge-base | 0.682 | 0.635 | 0.706 | 0.678 | 0.692 | 0.740 | 0.625 |
| BM25 + potion | 0.588 | 0.543 | 0.611 | 0.575 | 0.615 | 0.507 | 0.670 |
| BM25 + bge-small | 0.639 | 0.638 | 0.640 | 0.637 | 0.642 | 0.544 | 0.733 |
| BM25 + bge-base | 0.654 | 0.643 | 0.660 | 0.652 | 0.660 | 0.558 | 0.751 |

| # | Project | Set | Style | Query | Answer | BM25 | potion | bge-small | bge-base | BM25 + potion | BM25 + bge-small | BM25 + bge-base |
|---|---|---|---|---|---|---|---|---|---|---|---|---|
| 1 | reef | X7 | Question | is it safe to run cargo fmt over the whole workspace | `note:rustfmt-scope` | 1 | 2 | 1 | 1 | 1 | 1 | 1 |
| 2 | reef | X7 | Question | a test that runs a binary it just wrote sometimes fails with text file busy | `note:etxtbsy-scripts` | 1 | 1 | 1 | 1 | 1 | 1 | 1 |
| 3 | reef | X7 | Question | cargo refuses a dependency version that exists on crates.io | `note:stale-cargo-index` | 1 | 1 | 1 | 1 | 1 | 1 | 1 |
| 4 | reef | X7 | Question | when does reef-serve build a project's search index | `design/knowledge.md#design-choices-5:2` | 8 | — | — | — | — | — | — |
| 5 | reef | X7 | Question | how are users' passwords stored | `design/architecture.md#design-choices-4:4` | 2 | 1 | 6 | 9 | 1 | 3 | 3 |
| 6 | reef | X7 | Question | how do I get back in if the only admin's password is lost | `design/architecture.md#design-choices-6:6` | 7 | 2 | 1 | 1 | 1 | 1 | 1 |
| 7 | reef | X7 | Question | will the loop type /clear over text I'm still typing in the prompt | `design/feed-loop.md#design-choices:5` | 6 | — | 2 | 1 | 3 | 2 | 2 |
| 8 | reef | X7 | Question | which rule for the base of a node's diff held up in every case | `design/code-and-comments.md#what-x3-found` | — | — | 3 | 2 | — | — | 6 |
| 9 | reef | X7 | Question | how does the CLI keep up when central reef is upgraded | `node:C118` | — | — | 2 | 2 | — | 4 | 6 |
| 10 | reef | X7 | Question | what should the git-lfs filter test do on a machine without git-lfs | `node:C70#decision-1` | 1 | 1 | 1 | 1 | 1 | 1 | 1 |
| 11 | shoal | X7 | Question | does a LIMIT in a SHQL query stop reading once it has enough rows | `api/shql.md#what-actually-happens-to-limit` | — | 6 | 1 | 1 | 6 | 3 | 5 |
| 12 | shoal | X7 | Question | why does a put across hosts have a long tail after its connection sits idle | `features/slow-start-after-idle.md#context` | — | — | 1 | 3 | 6 | 3 | 3 |
| 13 | shoal | X7 | Question | what types can a table's sort field be besides String | `api/derive-macros.md#sort-key-types` | 2 | — | 1 | 2 | — | 1 | 1 |
| 14 | shoal | X7 | Question | how do shards agree on which shard owns a partition | `architecture/partitioning.md#why-every-shard-agrees` | 1 | 3 | 1 | 1 | 1 | 1 | 1 |
| 15 | shoal | X7 | Question | how is parity computed for a 2+1 erasure coded pool | `object-storage/erasure-coding.md#one-parity-chunk-is-xor` | 2 | 3 | 1 | 1 | 2 | 1 | 1 |
| 16 | shoal | X7 | Question | a slow client sheds every other client's scans when nobody authenticates | `node:I401` | 2 | 3 | 4 | 2 | 1 | 3 | 1 |
| 17 | shoal | X7 | Question | why does a tenant scanning alone get the whole scan class instead of half | `features/scan-shares.md#design-choices:1` | — | — | — | — | — | 3 | 6 |
| 18 | shoal | X7 | Question | when placing a copy, which matters more, a different zone or less load | `features/rack-and-zone-domains.md#design-choices:4` | 9 | — | — | — | 2 | 3 | — |
| 19 | shoal | X7 | Question | the lab run would not start because europa's disk was almost full | `node:O160#decision-2` | 2 | — | 1 | 1 | 1 | 1 | 1 |
| 20 | shoal | X7 | Question | what chunk size does a pool on spinning disks cut its stripes into | `features/rotational-devices.md#pools` | 3 | — | — | 4 | 5 | 1 | 1 |
| 21 | reef | X8 | Question | how do I delete a plan that was created by mistake | `node:C164` | — | 1 | 3 | 3 | 1 | 2 | 2 |
| 22 | reef | X8 | Phrase | plan summaries route for the front page | `node:C120` | — | — | 4 | 3 | — | 6 | 6 |
| 23 | reef | X8 | Question | why does reef refuse to start when shoal's data directory is on tmpfs | `node:C10` | 2 | 1 | 1 | 1 | 1 | 1 | 1 |
| 24 | reef | X8 | Phrase | run shoal in process or connect to an external node | `node:C57` | 1 | 2 | 1 | 1 | 1 | 1 | 1 |
| 25 | reef | X8 | Question | why does building the server need nightly rust when the rest of the workspace is stable | `design/architecture.md#shoal-in-the-build` | 5 | — | 3 | 3 | — | 2 | 2 |
| 26 | reef | X8 | Phrase | shoal limitations sort keys secondary indexes transactions | `design/store.md#context` | 5 | 1 | 1 | 1 | 2 | 2 | 2 |
| 27 | reef | X8 | Question | what base does a node start from when two of its needs are done but not merged | `design/code-and-comments.md#open-questions` | — | 1 | 1 | 1 | — | — | — |
| 28 | reef | X8 | Phrase | bang command runs the old installed reef binary instead of the new one | `design/feed-loop.md#what-c84-found` | — | — | — | — | — | — | — |
| 29 | reef | X8 | Question | where does the timeline view sit in the app's plan bar | `design/app.md#design-choices-15:1` | — | 5 | 1 | 1 | 5 | 4 | 5 |
| 30 | reef | X8 | Phrase | explorer shows who works on each node | `design/app.md#design-choices-13:4` | 2 | 1 | 3 | 1 | 1 | 2 | 1 |
| 31 | reef | X8 | Question | how can a group and its members be written if neither is valid alone | `design/architecture.md#design-choices-3:3` | — | 1 | 1 | 1 | — | — | — |
| 32 | reef | X8 | Phrase | merge member branches before taking the next group | `design/feed-loop.md#design-choices-1:7` | 1 | 1 | 1 | 1 | 1 | 1 | 1 |
| 33 | reef | X8 | Question | how were the README demo clips embedded since GitHub can't play asciinema casts | `node:C157#decision-8` | 1 | 1 | 1 | 1 | 1 | 1 | 1 |
| 34 | reef | X8 | Phrase | make sign-in mandatory, first admin created on deploy | `node:C128#decision-2` | — | 6 | 1 | 1 | 7 | 3 | 5 |
| 35 | reef | X8 | Question | why isn't the plan summary route under /plans/summary | `node:C120#decision-2` | — | — | 5 | 4 | — | — | — |
| 36 | reef | X8 | Phrase | confirm before deleting a project, keep who removed it | `node:C79#decision-1` | 1 | 2 | 1 | 3 | 2 | 1 | 1 |
| 37 | reef | X8 | Question | how do I tell whether my change added new clippy warnings in central | `note:clippy-baseline` | 1 | 1 | 1 | 1 | 1 | 1 | 1 |
| 38 | reef | X8 | Phrase | run playwright checks for reef-app | `note:browser-checks` | 1 | — | 1 | 1 | 3 | 1 | 1 |
| 39 | reef | X8 | Question | how do I run the ignored cluster tests for the store | `note:shoal-cluster-checks` | 2 | — | 1 | 2 | 5 | 2 | 2 |
| 40 | reef | X8 | Phrase | add a parameter to a function with a hundred callers | `note:signature-fixer` | — | 3 | 1 | 1 | — | — | — |
| 41 | shoal | X8 | Question | why did the bench's scan driver retry shed pages thousands of times a second | `node:O148` | 9 | 1 | 1 | — | 1 | 2 | — |
| 42 | shoal | X8 | Phrase | M27 exit rerun after fixes, predictions held and missed | `node:m27-exit-again` | 1 | 2 | 1 | 1 | 1 | 1 | 1 |
| 43 | shoal | X8 | Question | why does a read wait over 600 ms on a rotational disk after a run of cheap applies | `node:I456` | 1 | 1 | 10 | 1 | 1 | 2 | 1 |
| 44 | shoal | X8 | Phrase | ordered page of whole rows slow, one walk per partition | `node:O197` | 1 | 7 | — | 3 | 1 | 3 | 2 |
| 45 | shoal | X8 | Question | why is an encode step limited by row count and not only bytes | `node:I347` | 1 | 7 | 1 | — | 3 | 1 | 1 |
| 46 | shoal | X8 | Phrase | paced stream limitations coordinated omission | `features/bench-paced-stream.md#limitations` | 1 | 9 | 1 | 1 | 1 | 1 | 1 |
| 47 | shoal | X8 | Question | which tests cover two volatile voters losing their memory log at once | `appendix/resolved/volatile-majority-loss.md#tests` | 1 | — | 2 | 2 | 4 | 1 | 1 |
| 48 | shoal | X8 | Phrase | volume contract predictions verification | `future-work/volumes/contract.md#how-it-would-be-measured` | — | — | — | — | — | — | — |
| 49 | shoal | X8 | Question | how close is the row memory charge to what a heap profile shows | `cluster-testing/performance.md#memory-in-round-16-what-a-row-is-charged` | 2 | 2 | 1 | 1 | 1 | 2 | 2 |
| 50 | shoal | X8 | Phrase | cold commit reads per replica stripe row | `object-storage/stripe-row-costs.md#3-the-cold-commit` | 1 | 1 | 1 | 1 | 1 | 1 | 1 |
| 51 | shoal | X8 | Question | must every order field in a schema say order explicitly, or is it inferred | `features/declared-order.md#design-choices:2` | 1 | 1 | 1 | 1 | 1 | 1 | 1 |
| 52 | shoal | X8 | Phrase | wizard node group referenced by id not name | `features/inventory-wizard.md#design-choices:6` | 1 | 3 | 1 | 1 | 1 | 1 | 1 |
| 53 | shoal | X8 | Question | how does a cancel avoid breaking older peers that don't understand it | `features/client-cancel.md#design-choices:7` | 9 | — | 8 | 2 | 7 | 2 | 1 |
| 54 | shoal | X8 | Phrase | scrub copies disagree which one to trust | `features/scrub-and-repair.md#design-choices:11` | 1 | — | 3 | 2 | 1 | 1 | 1 |
| 55 | shoal | X8 | Question | what does the space key do in shoaladm stats | `features/stats-tui.md#design-choices:8` | 1 | 2 | 1 | 1 | 1 | 1 | 1 |
| 56 | shoal | X8 | Phrase | item 366 test run scope, pin both heads | `node:I366#decision-1` | 1 | 1 | 1 | 2 | 1 | 1 | 1 |
| 57 | shoal | X8 | Question | was I allowed to use bpftrace on europa to get kernel stacks | `node:I375#decision-1` | 1 | 1 | 1 | 1 | 1 | 1 | 1 |
| 58 | shoal | X8 | Phrase | refuse oversized partition before encoding it, scan budget | `node:O163#decision-2` | 3 | 10 | 2 | 2 | 3 | 2 | 2 |
| 59 | shoal | X8 | Question | where did the detail cut from the oversized CLAUDE.md go | `node:O178#decision-1` | 1 | 2 | 1 | 1 | 1 | 1 | 1 |
| 60 | shoal | X8 | Phrase | large partition get validation holds the shard loop, validate pieces in loader | `node:O165#decision-2` | 3 | 2 | 1 | 3 | 2 | 2 | 3 |
