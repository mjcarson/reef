# X11: 80 queries, ranked

Each query names every item that answers it, written from items drawn at random (`runs/drawn.md`) before any engine ran. A query is found at 5 where any of its answers is in the engine's top 5; recall@5 is the share of a group's queries found at 5, and MRR@10 the mean reciprocal place of each query's first answer. Written by `x11-code rank`.

| Recall@5 | all (80) | reef (40) | shoal (40) | doc (40) | body (40) | reef doc (20) | reef body (20) | shoal doc (20) | shoal body (20) |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| BM25 | 0.750 | 0.700 | 0.800 | 0.800 | 0.700 | 0.750 | 0.650 | 0.850 | 0.750 |
| bge-small | 0.812 | 0.700 | 0.925 | 0.850 | 0.775 | 0.750 | 0.650 | 0.950 | 0.900 |
| coderank | 0.900 | 0.850 | 0.950 | 0.925 | 0.875 | 0.900 | 0.800 | 0.950 | 0.950 |
| jina-code | 0.787 | 0.750 | 0.825 | 0.800 | 0.775 | 0.750 | 0.750 | 0.850 | 0.800 |
| BM25 + bge-small | 0.863 | 0.825 | 0.900 | 0.850 | 0.875 | 0.750 | 0.900 | 0.950 | 0.850 |
| BM25 + coderank | 0.900 | 0.875 | 0.925 | 0.900 | 0.900 | 0.850 | 0.900 | 0.950 | 0.900 |
| BM25 + jina-code | 0.875 | 0.825 | 0.925 | 0.875 | 0.875 | 0.800 | 0.850 | 0.950 | 0.900 |

| MRR@10 | all (80) | reef (40) | shoal (40) | doc (40) | body (40) | reef doc (20) | reef body (20) | shoal doc (20) | shoal body (20) |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| BM25 | 0.636 | 0.585 | 0.688 | 0.681 | 0.591 | 0.612 | 0.558 | 0.751 | 0.625 |
| bge-small | 0.666 | 0.557 | 0.775 | 0.711 | 0.622 | 0.587 | 0.526 | 0.834 | 0.717 |
| coderank | 0.812 | 0.783 | 0.841 | 0.827 | 0.797 | 0.816 | 0.749 | 0.838 | 0.845 |
| jina-code | 0.628 | 0.630 | 0.625 | 0.623 | 0.632 | 0.582 | 0.678 | 0.663 | 0.586 |
| BM25 + bge-small | 0.693 | 0.621 | 0.764 | 0.733 | 0.653 | 0.615 | 0.627 | 0.850 | 0.679 |
| BM25 + coderank | 0.755 | 0.730 | 0.779 | 0.779 | 0.730 | 0.746 | 0.715 | 0.812 | 0.745 |
| BM25 + jina-code | 0.708 | 0.651 | 0.765 | 0.716 | 0.700 | 0.608 | 0.695 | 0.825 | 0.705 |

Against BM25's top 5, over every query:

| Engine | Gains | Losses | p |
|---|---:|---:|---:|
| bge-small | 14 | 9 | 0.4049 |
| coderank | 16 | 4 | 0.0118 |
| jina-code | 14 | 11 | 0.6900 |
| BM25 + bge-small | 11 | 2 | 0.0225 |
| BM25 + coderank | 12 | 0 | 0.0005 |
| BM25 + jina-code | 11 | 1 | 0.0063 |

| # | Project | Style | Query | Answers | BM25 | bge-small | coderank | jina-code | BM25 + bge-small | BM25 + coderank | BM25 + jina-code |
|---|---|---|---|---|---|---|---|---|---|---|---|
| 1 | reef | Doc | the part of a markdown doc that a link's heading anchor names | `crates/reef-render/src/extract.rs::tests::section`<br>`crates/reef-render/src/extract.rs::Section::find` | — | 2 | — | 4 | 6 | — | 6 |
| 2 | reef | Body | look up the backend's user rows by name and skip a row whose name differs because it was read under another key | `central/reef-service/src/store/users.rs::Store::user` | — | — | 1 | 3 | 5 | 5 | 5 |
| 3 | reef | Doc | one day or one hour of a plan's activity heatmap, counting node changes | `crates/reef-api/src/history.rs::ActivityCell` | 9 | 6 | 5 | 2 | 6 | 6 | 5 |
| 4 | reef | Body | bounding box of the svg element, or of the stage when the board isn't shown, width and height at least 1 | `central/reef-app/src/canvas/mod.rs::View::stage_size`<br>`central/reef-app/src/code_graph/mod.rs::CodeView::size` | 1 | 1 | 1 | 1 | 1 | 1 | 1 |
| 5 | reef | Doc | which environment variables a git command was given, ignoring the ones it unsets | `central/reef-service/src/remote.rs::tests::envs` | — | 1 | 1 | 1 | 7 | 6 | 7 |
| 6 | reef | Body | first admin's name, a flag to add no admin, and the path of a password file | `crates/reefadm/src/first_admin.rs::Told`<br>`crates/reefadm/src/cli.rs::DeployArgs`<br>`crates/reefadm/src/cli.rs::UpgradeArgs` | — | 6 | 3 | 8 | 9 | 10 | — |
| 7 | reef | Doc | test that the Stop hook speaks once as each node of a pane's loop ends: the next node, a paused loop, or nothing ready | `central/reef-service/tests/hooks.rs::a_loop_acts_once_on_each_nodes_end` | 1 | 1 | 1 | 3 | 1 | 1 | 2 |
| 8 | reef | Body | serialize the next-work report with serde_json, check an in-progress spike's need names its milestone, and parse it back equal | `crates/reef-model/src/next.rs::tests::next_round_trips_through_json` | 1 | 2 | 1 | 3 | 1 | 1 | 1 |
| 9 | reef | Doc | the Dioxus canvas draws node kind badges on boxes and open group frames exactly as reef-draw's SVG markup does | `central/reef-app/tests/diagram.rs::the_plan_draws_kinds_on_boxes_and_frames` | 1 | — | 1 | 8 | 8 | 1 | 3 |
| 10 | reef | Body | export --replace refused over a folder with no book.toml, no [preprocessor.reef], outside the repo, or a file where a directory must go | `central/reef-service/tests/cli.rs::export_replace_refuses` | 1 | 1 | 1 | 1 | 1 | 1 | 1 |
| 11 | reef | Doc | add up the tie badges of every item a crate or module holds | `central/reef-service/src/code_graph.rs::Index::summed` | 1 | 3 | 1 | 1 | 1 | 1 | 1 |
| 12 | reef | Body | serialize a QueueListing with one done entry ranked a0, compare the exact JSON string, then deserialize it back | `crates/reef-api/src/queue.rs::tests::listing_reads_back_as_it_was` | 2 | 1 | 1 | 1 | 1 | 1 | 1 |
| 13 | reef | Doc | a comment thread on a node's work: its number, the line it's on, whether it's open or resolved, and its comments | `crates/reef-api/src/comment.rs::Thread` | 8 | 8 | 1 | — | 6 | 3 | — |
| 14 | reef | Body | collect a revision's page keys, then delete them from the backend in bundles and return how many | `central/reef-service/src/store.rs::Store::prune_pages` | 3 | 9 | 1 | 1 | 3 | 2 | 1 |
| 15 | reef | Doc | which transcript records count as a turn: a user prompt or an assistant reply by its timestamp, never idle or broken lines | `crates/reef/src/wait.rs::tests::only_prompts_and_replies_are_turns` | 2 | 1 | 1 | 6 | 1 | 1 | 3 |
| 16 | reef | Body | compare getpgrp with tcgetpgrp of stdin, stdout or stderr's terminal | `crates/reef/src/test_run/mod.rs::interrupts_reach_cargo` | 1 | 1 | 1 | 1 | 1 | 1 | 1 |
| 17 | reef | Doc | print a loop's pane as its key, such as zellij:session:pane or claude:pid | `crates/reef-api/src/loops.rs::<Pane as fmt::Display>::fmt` | 1 | 6 | 2 | 2 | 3 | 1 | 1 |
| 18 | reef | Body | note homes of the plan and of its project, then the signed-in user's own, each paired with its scope | `central/reef-service/src/store/note.rs::homes_under` | 1 | 1 | 1 | 1 | 1 | 1 | 1 |
| 19 | reef | Doc | tell whether a page write added it, changed its text, removed it, or changed nothing | `central/reef-service/src/store/history.rs::page_edit` | 4 | 4 | 8 | 6 | 3 | 2 | 2 |
| 20 | reef | Body | check the plan is listed, read the notes under it and the asker, then flag stale paths and changed code ties | `central/reef-service/src/service/notes.rs::Service::notes` | — | 2 | 4 | 1 | 5 | 4 | 2 |
| 21 | reef | Doc | only send an access token to an https remote, or to plain http on this host | `central/reef-service/src/remote.rs::fits_token` | 4 | 2 | 2 | 1 | 3 | 2 | 2 |
| 22 | reef | Body | a name with no slash is a node of the current plan, anything else is parsed as project/plan/id | `crates/reef-model/src/name.rs::NodeName::resolve` | 1 | — | 8 | 9 | 2 | 2 | 2 |
| 23 | reef | Doc | gather the text a node wrote itself: changed sections of repo docs, pages edited since it started, and notes that link it | `crates/reef/src/tie/suggest.rs::own_texts` | 2 | 1 | 1 | 2 | 1 | 1 | 1 |
| 24 | reef | Body | plant another project's node row in a plan's partition of the memory store and expect get and list to fail with a collision | `central/reef-service/src/store.rs::tests::collided_row_is_an_error` | — | 1 | 1 | 2 | 3 | 4 | 5 |
| 25 | reef | Doc | projection of a node row with only its keys and version, for pruning a revision | `spikes/x2-rows/src/tables.rs::NodeKey`<br>`central/reef-service/src/schema.rs::NodeKey` | 1 | 1 | 1 | 2 | 1 | 1 | 1 |
| 26 | reef | Body | check the built-in manifest's shoal and glommio revs are 40 characters over https and its toolchain a dated nightly | `crates/reefadm/src/sources.rs::tests::the_manifest_pins_each_sibling` | 1 | 2 | 1 | 6 | 1 | 1 | 1 |
| 27 | reef | Doc | each revision of a node in a hooks test: whether it is sealed, the paths it holds, and its added and removed lines | `central/reef-service/tests/hooks.rs::held` | 1 | 1 | 1 | 1 | 1 | 1 | 1 |
| 28 | reef | Body | reef-attached:/ prefix of attachment links in rendered markdown | `crates/reef-render/src/markdown.rs::ATTACHED` | 8 | 4 | 1 | 1 | 5 | 2 | 2 |
| 29 | reef | Doc | write an executable shell script that answers version --json with some JSON | `central/reef-service/src/served.rs::tests::script`<br>`central/reef-service/tests/common/http.rs::fake_client` | 1 | 1 | 1 | 1 | 1 | 1 | 1 |
| 30 | reef | Body | for each shard look up the project's code blob partition and keep only the rows whose key was named, returning their keys | `central/reef-service/src/memory.rs::<MemoryBackend as Backend>::code_blob_keys`<br>`central/reef-service/src/client.rs::<ShoalBackend as Backend>::code_blob_keys`<br>`central/reef-service/tests/common/faulty.rs::<Faulty as Backend>::code_blob_keys`<br>`central/reef-service/src/backend.rs::Backend::code_blob_keys` | 5 | 2 | 1 | 1 | 1 | 1 | 1 |
| 31 | reef | Doc | test that the change stream's URL adds project and plan only when given, and find-project percent-encodes its dir and remotes | `crates/reef-api/src/paths.rs::tests::changes_takes_only_the_narrowings_given` | 1 | — | 1 | 1 | 1 | 1 | 1 |
| 32 | reef | Body | a project's name with its plans, its own pages and its own notes, as the service served them | `central/reef-service/examples/index_bench.rs::Corpus` | — | — | — | — | — | — | — |
| 33 | reef | Doc | a test run stored before runs kept their commit reads back with no commit, and writes none | `crates/reef-api/src/test_run.rs::tests::a_run_kept_before_commits_reads_with_none` | 1 | 1 | 1 | 2 | 1 | 1 | 1 |
| 34 | reef | Body | rev_walk back from the current commit, removing each commit found from the set until it is empty or a limit is reached | `central/reef-service/src/written.rs::reached` | 1 | — | 6 | 1 | 3 | 1 | 1 |
| 35 | reef | Doc | write a user row only if none is stored yet or it is still at the version read | `central/reef-service/src/client.rs::<ShoalBackend as Backend>::write_user`<br>`central/reef-service/src/memory.rs::<MemoryBackend as Backend>::write_user`<br>`central/reef-service/tests/common/faulty.rs::<Faulty as Backend>::write_user`<br>`central/reef-service/src/backend.rs::Backend::write_user` | — | 2 | 1 | 1 | 5 | 4 | 7 |
| 36 | reef | Body | read a project's plan rows, drop any whose project differs after a hash collision, and sort them by name | `central/reef-service/src/store/removing.rs::Store::plan_rows_of` | — | 1 | 1 | 1 | 1 | 1 | 1 |
| 37 | reef | Doc | what the clear injector waits on before it types into a Claude session | `crates/reef/src/clear.rs::Watch` | 1 | 5 | 1 | 10 | 3 | 1 | 3 |
| 38 | reef | Body | test book whose design page links plan/m.md#rows by reference and whose node's docs point at the design page's rows | `central/reef-service/tests/cli.rs::NODE_LINKED_BOOK` | 1 | — | 9 | — | 3 | 1 | — |
| 39 | reef | Doc | store an edit row in another subject's partition, as a hash collision would, for a test | `central/reef-service/src/memory.rs::MemoryBackend::plant_edit` | 2 | 1 | 1 | 1 | 1 | 1 | 1 |
| 40 | reef | Body | pull the text blocks and tool_use calls out of an assistant message's content, skipping thinking and the question and plan tools | `crates/reef/src/run/transcript.rs::said`<br>`crates/reef/src/run/transcript.rs::Recorder::said` | 1 | 1 | 1 | 1 | 1 | 1 | 1 |
| 41 | shoal | Doc | a row read from a dataset file and turned into the insert and read queries a benchmark sends | `shoal-proto/src/shared/dataset.rs::DatasetRow` | 1 | 2 | 1 | 6 | 1 | 1 | 2 |
| 42 | shoal | Body | serde default returning 16 for fragment_max_chain | `shoal-core/src/server/tables/storage/fs/conf.rs::default_fragment_max_chain` | 1 | — | 1 | 1 | 6 | 1 | 1 |
| 43 | shoal | Doc | test that a bench cluster's shape digest ignores where it is but changes with its memory | `shoaladm/src/bench/owned.rs::tests::the_shape_digest_ignores_names_and_paths` | 1 | 1 | 1 | 1 | 1 | 1 | 1 |
| 44 | shoal | Body | start a server on the existing data dir, exit its pool right away, then sleep a second for its threads | `shoal/tests/composite_partition_keys.rs::cycle_server`<br>`shoal/tests/conditional_writes.rs::cycle_server`<br>`shoal/tests/persistent_sorted_table.rs::cycle_server`<br>`shoal/tests/persistent_unsorted_table.rs::cycle_server`<br>`shoal/tests/storage_meta.rs::cycle_server` | 3 | 2 | 1 | 1 | 1 | 2 | 1 |
| 45 | shoal | Doc | the setup wizard's resources as typed: cores, excluded cores, memory and object cpus | `shoaladm/src/wizard/form.rs::ResourcesDraft` | 2 | 1 | 2 | 7 | 2 | 2 | 2 |
| 46 | shoal | Body | match a GlommioError: pass IoError through, rebuild EnhancedIoError with its op and path in the message, anything else io::Error::other | `shoal-core/src/server/wal/mod.rs::io`<br>`shoal-core/src/server/control/store.rs::io` | 2 | 2 | 1 | 2 | 2 | 1 | 2 |
| 47 | shoal | Doc | count the bytes of work done and give the core up to other tasks once a step's worth has been done | `shoal-core/src/server/steps.rs::Steps::take` | 1 | 1 | 1 | 1 | 1 | 1 | 1 |
| 48 | shoal | Body | compare the workload ids a preset selects with the page's arms, then check one series per table kind in its TABLE_ORDER hue with no marker | `shoal-bench/tests/explore_index.rs::reproduces` | 1 | 2 | 1 | 2 | 1 | 1 | 1 |
| 49 | shoal | Doc | buffers a read of a range of the order index fills and keeps from range to range, with its page reads, cache hits and where to resume | `shoal-core/src/server/tables/storage/fs/order_index/mod.rs::RangeRead` | 1 | 4 | 4 | 4 | 1 | 1 | 1 |
| 50 | shoal | Body | assert retriable for OutcomeUnknown, NotLeader and StaleTopology but not for CorruptArchive or WrongCluster | `shoal-loadgen/src/driver.rs::tests::only_a_failure_that_says_to_try_again_is_retried` | — | 1 | 1 | — | 2 | 3 | 4 |
| 51 | shoal | Doc | turn a refusal of the scan spike node's own into an invalid config server error | `shoal-spike-scan/src/bin/m24_node.rs::refused` | 1 | 2 | 1 | 1 | 1 | 1 | 1 |
| 52 | shoal | Body | insert 1,500 films of 3 KiB into one tablet, scan with a year filter, check two pages read to their work and none ended at its deadline | `shoal/tests/scan_rows.rs::a_filtered_page_reads_its_tablet_to_its_work` | 1 | 1 | 1 | 1 | 1 | 1 | 1 |
| 53 | shoal | Doc | the last key a scan page covered among the tablets below the one it stopped at, never in a refused tablet | `shoal-core/src/server/shard/scan.rs::PageTask::done_before` | 7 | 1 | 6 | 8 | 2 | 4 | 2 |
| 54 | shoal | Body | connect, wait until start_at, spawn insert workers and a cpu sampler, run the scan under a bound, then write the capture JSON and fail if a row wasn't handed out once | `shoal-spike-scan/src/bin/m24_exit.rs::run` | — | 3 | 1 | 4 | 4 | 4 | 2 |
| 55 | shoal | Doc | an archived tombstone of a deleted unsorted partition is still a tombstone and answers no get | `shoal-core/src/server/tables/partitions.rs::tests::an_accessible_unsorted_tombstone_is_tombstoned` | 1 | 1 | 1 | 1 | 1 | 1 | 1 |
| 56 | shoal | Body | seed rows through a real server, change the config, then open the tables again on a LocalExecutor the test owns and panic on the test's thread if it failed | `shoal/tests/resident_reads.rs::with_harness_under`<br>`shoal/tests/table_backlog.rs::with_harness` | 6 | 4 | 4 | — | 5 | 5 | 5 |
| 57 | shoal | Doc | a benchmark run traced at another level than its baseline is called out rather than compared silently | `shoal-bench/src/compare/macro_layer.rs::tests::a_traced_capture_does_not_compare_to_an_untraced_one` | 1 | 3 | 1 | 3 | 1 | 1 | 1 |
| 58 | shoal | Body | a payload digest, the command's result and the log index it was applied at, per request identity | `shoal-core/src/server/replication/types.rs::Remembered` | 1 | 1 | 1 | — | 1 | 1 | 2 |
| 59 | shoal | Doc | add a device of some class and size to a host in a placement spike's cluster shape | `shoal-spike/src/placement/shape.rs::Shape::device` | 1 | 1 | 1 | 1 | 1 | 1 | 1 |
| 60 | shoal | Body | at every arrival slot spawn the op on its own task, time it from its slot, track how many are in flight and a gauge, then wait for all of them | `shoal-spike/src/device/paced.rs::open_loop_with` | 1 | 1 | 1 | 1 | 1 | 1 | 1 |
| 61 | shoal | Doc | benchmark routing a get straight from its archived bytes without deserializing it | `shoal/benches/routing.rs::bench_route_archived_get` | 1 | 1 | 1 | 1 | 1 | 1 | 1 |
| 62 | shoal | Body | commit a reclaimed stripe row over the version read, then ask each holder of its chunks to discard through its sequence and count the reclaim | `shoal-core/src/server/shard/objects/reclaim.rs::Reclaimer::tombstone_stripe` | 2 | — | 2 | 5 | 3 | 1 | 1 |
| 63 | shoal | Doc | an insert past an unsorted table's pending write bound is shed and nothing of it is written | `shoal/tests/table_backlog.rs::an_unsorted_write_past_the_pending_bound_is_shed_and_never_written` | 1 | 1 | 1 | 1 | 1 | 1 | 1 |
| 64 | shoal | Body | with no read options write the plain traced preamble, else a header with flags, then the trace context, then the encoded options section | `shoal-proto/src/shared/protocol.rs::request_preamble_with` | 1 | 1 | 1 | 1 | 1 | 1 | 1 |
| 65 | shoal | Doc | the selected chart's place among the current tab's metrics in the stats screen | `shoaladm/src/cluster/stats/screen.rs::Screen::position` | 1 | 1 | 1 | 1 | 1 | 1 | 1 |
| 66 | shoal | Body | a query's client id, its own id, its index in the bundle, the shard gathering its pieces, its tracing span, skip_disk and the failure it must answer with | `shoal-core/src/server/messages.rs::QueryMetadata` | — | 1 | 1 | 3 | — | — | — |
| 67 | shoal | Doc | how many shards node zero runs so a benchmark's queries cross the mesh | `shoal-bench/src/workloads/cluster_hop.rs::LOCAL_SHARDS` | 1 | 1 | 3 | 4 | 1 | 2 | 2 |
| 68 | shoal | Body | winnow: caseless SELECT, a projection, caseless FROM, then the table's identifier | `shoal-proto/src/shared/queries/parser.rs::select_from` | 1 | 1 | 1 | 2 | 1 | 1 | 1 |
| 69 | shoal | Doc | how a scan page's ask to a member ended: answered, shed, wait, stale or refused | `shoal-loadgen/src/scans.rs::Asked` | 8 | 1 | 1 | 3 | 2 | 2 | 1 |
| 70 | shoal | Body | BTreeMaps of figure rounds and of label values keyed by measurement, cell, side and name | `shoal-spike-rows/src/report.rs::Index`<br>`shoal-spike-bytes/src/report.rs::Index`<br>`shoal-spike-small/src/report.rs::Index` | — | 1 | 7 | 1 | 8 | 8 | 7 |
| 71 | shoal | Doc | every capability bit a client of this build asks the server for | `shoal-proto/src/shared/protocol/stream.rs::CLIENT_CAPS` | 1 | 1 | 1 | 1 | 1 | 1 | 1 |
| 72 | shoal | Body | fill at near offsets and compare with slices of one fill from zero, then split far fills at several points and compare them whole | `shoal-spike/src/driver/generate.rs::seeks` | 2 | 4 | 2 | 9 | 2 | 2 | 2 |
| 73 | shoal | Doc | a struct a project scan found with the db attribute: its schema, whether it is client only, and whether it is public | `shoaladm/src/project.rs::Candidate` | 4 | 1 | 2 | 3 | 2 | 2 | 2 |
| 74 | shoal | Body | for each node in the raft config other than me, send it an append | `shoal-model/src/raft.rs::Group::send_append_to_all` | 1 | 1 | 1 | 1 | 1 | 1 | 1 |
| 75 | shoal | Doc | bind a SHQL statement's aggregates to the table's fields, an average sharing its field's sum | `shoal-proto/src/shared/queries/scan.rs::ShqlAggregate::bind` | 2 | 1 | 1 | 1 | 1 | 1 | 1 |
| 76 | shoal | Body | append, vote, commit and purge in the first wal segment, rotate twice, delete the old segments, reopen and check the vote, purge point and commit | `shoal-core/src/server/wal/tests.rs::markers_survive_the_deletion_of_their_segment` | 1 | 1 | 1 | 1 | 1 | 1 | 1 |
| 77 | shoal | Doc | ask that reads be served past a session token an earlier write handed back | `shoal-client/src/client/messages.rs::SendOptions::token` | 2 | 1 | 1 | 1 | 1 | 1 | 1 |
| 78 | shoal | Body | rkyv-archive a canonical object entry and pending bytes, hash them, and compare lengths, hashes, layout and version with frozen values | `shoal-proto/src/shared/objects.rs::tests::generated_rows_archive_to_frozen_bytes` | 2 | 1 | 2 | 3 | 1 | 1 | 2 |
| 79 | shoal | Doc | which shard owns a tablet | `shoal-core/src/server/ring.rs::Ring::owner` | — | 10 | 1 | 3 | — | — | — |
| 80 | shoal | Body | loop calling ask; on a Shedding refusal with tries left count it, log it and sleep SHED_WAIT, else return the answer | `shoal-core/src/server/shard/walk.rs::asked_past_sheds` | 1 | 1 | 1 | 1 | 1 | 1 | 1 |
