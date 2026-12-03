# Where a way and the truth disagree

## reef

| Site | Stratum | Truth | scip | typed-unique | rustdoc-unique |
|---|---|---|---|---|---|
| 31 `central/reef-service/src/api.rs:1657:26` | method-a | central/reef-service/src/api.rs::Serves::service | central/reef-service/src/api.rs::Serves::service | none | none |
| 37 `central/reef-service/tests/common/test_run_cases.rs:171:46` | macro-a | crates/reef-api/src/test_run.rs::TestRun::left | crates/reef-api/src/test_run.rs::TestRun::left | none | none |
| 43 `central/reef-app/src/calls.rs:1077:16` | path-n | central/reef-app/src/calls.rs::plan_name | none | central/reef-app/src/calls.rs::plan_name | central/reef-app/src/calls.rs::plan_name |
| 45 `central/reef-app/src/calls.rs:818:9` | path-n | central/reef-app/src/calls.rs::plan_name | none | central/reef-app/src/calls.rs::plan_name | central/reef-app/src/calls.rs::plan_name |
| 46 `central/reef-app/src/calls.rs:584:20` | path-n | central/reef-app/src/server.rs::service | none | central/reef-app/src/server.rs::service | central/reef-app/src/server.rs::service |
| 51 `central/reef-app/src/server.rs:94:24` | macro-n | central/reef-service/src/client.rs::Mode::name | none | external | external |
| 53 `central/reef-service/tests/cli.rs:5991:18` | macro-n | crates/reef/tests/support/oracle.rs::git_diff | none | crates/reef/tests/support/oracle.rs::git_diff | crates/reef/tests/support/oracle.rs::git_diff |
| 58 `crates/reefadm/src/commands/adopt.rs:327:26` | path-b | external | external | central/reef-app/src/panes.rs::<Kept as Default>::default | external |
| 62 `central/reef-service/src/store/everyone.rs:156:27` | path-b | external | external | central/reef-app/src/panes.rs::<Kept as Default>::default | external |

## shoal

| Site | Stratum | Truth | scip | typed-unique | rustdoc-unique |
|---|---|---|---|---|---|
| 110 `shoal-bench/src/render/chart/legend.rs:235:23` | path-a | shoal-bench/src/render/chart/legend.rs::tests::entries | shoal-bench/src/render/chart/legend.rs::tests::entries | local | local |
| 124 `shoal-model/src/stripe/check.rs:796:22` | method-a | shoal-model/src/stripe/group.rs::RowState::current_labels | shoal-model/src/stripe/group.rs::RowState::current_labels | none | none |
| 126 `shoal-model/src/stripe/check.rs:623:69` | method-a | shoal-model/src/stripe/group.rs::StripeGroup::latest | shoal-model/src/stripe/group.rs::StripeGroup::latest | none | none |
| 129 `shoal-core/src/server/tables/walk.rs:3468:52` | method-a | shoal-core/src/server/tables/storage/fs/map.rs::ArchiveMap::read_alignment | shoal-core/src/server/tables/storage/fs/map.rs::ArchiveMap::read_alignment | none | shoal-core/src/server/tables/storage/fs/map.rs::ArchiveMap::read_alignment |
| 134 `shoal-core/src/server/objects/faults.rs:941:58` | macro-a | shoal-core/src/server/objects/faults.rs::StripeCrashPoint::name | shoal-core/src/server/objects/faults.rs::StripeCrashPoint::name | external | external |
| 135 `shoal-core/src/server/map.rs:1504:23` | macro-a | shoal-core/src/server/map.rs::MapCell::install | shoal-core/src/server/map.rs::MapCell::install | none | none |
| 139 `shoal/tests/scan_edges.rs:797:23` | macro-a | shoal-core/src/server/budget.rs::Budget::used | shoal-core/src/server/budget.rs::Budget::used | none | none |
| 143 `shoal-spike-erasure/src/check.rs:319:30` | path-n | shoal-spike-erasure/src/buffers.rs::Stripe::new | none | shoal-spike-erasure/src/buffers.rs::Stripe::new | shoal-spike-erasure/src/buffers.rs::Stripe::new |
| 146 `shoaladm/src/bench/s3.rs:790:56` | path-n | shoal-loadgen/src/dataset.rs::Dataset::open_described | none | shoal-loadgen/src/dataset.rs::Dataset::open_described | shoal-loadgen/src/dataset.rs::Dataset::open_described |
| 148 `shoal-bench/src/workloads/harness.rs:777:25` | method-n | shoal-bench/src/workloads/stage_log.rs::StageLog::records | none | none | external |
| 149 `shoal-spike-checksum/src/speed.rs:248:32` | method-n | shoal-spike-checksum/src/sums.rs::CrcMath::combine | none | none | none |
| 153 `shoal-spike-checksum/src/report.rs:513:29` | macro-n | shoal-spike-checksum/src/report.rs::cell | none | shoal-spike-checksum/src/report.rs::cell | shoal-spike-checksum/src/report.rs::cell |
| 162 `shoaladm/src/deploy/inventory.rs:1424:39` | path-b | local | local | shoal-derive/src/order.rs::tests::field | shoal-derive/src/order.rs::tests::field |

