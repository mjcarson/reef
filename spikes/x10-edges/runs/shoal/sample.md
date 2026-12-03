# shoal's sample, blind

Each site's truth is one of: the link of the repo's fn it calls (an impl's method where the receiver's type is known, the trait's own fn where it is generic or `dyn`), `external`, `local` (a closure or fn value), `ctor` (a tuple struct or variant built) or `none` (not a call).

## 181. `dangerous_into_kernel_connection` (method), shoal-proto/src/shared/tls.rs:884:14

Caller: `shoal-proto/src/shared/tls.rs::<UnbufferedServerConnection as Handshaker>::into_kernel`

```rust
    879 
    880     /// Give up this session in favour of the kernel's record layer
    881     fn into_kernel(
    882         self,
    883     ) -> Result<(ExtractedSecrets, KernelConnection<Self::Data>), rustls::Error> {
>   884         self.dangerous_into_kernel_connection()
    885     }
    886 
```

No fn of the repo is named `dangerous_into_kernel_connection`.

## 160. `fold` (path), shoal-core/src/server/tables/storage/fs/map.rs:2197:35

Caller: `shoal-core/src/server/tables/storage/fs/map.rs::ArchiveMap::fold_records`

```rust
   2192                 "partition {key} of {} is written as fragments and this map has no fold for it",
   2193                 self.table_name
   2194             )));
   2195         };
   2196         let fragments: Vec<&[u8]> = fragments.iter().map(|read| &read[..]).collect();
>  2197         Ok(PartitionBytes::Folded(fold(base, &fragments)?))
   2198     }
   2199 
```

The repo's fns named `fold` (17):

- `shoal-bench/src/collect/macro_layer.rs::tests::fold`
- `shoal-core/src/server/objects/codec.rs::fold`
- `shoal-core/src/server/objects/store/slice.rs::Slice::fold`
- `shoal-core/src/server/replication/report.rs::NodeReplication::fold`
- `shoal-core/src/server/replication/snapshot.rs::FileHasher::fold`
- `shoal-core/src/server/tables/persistent/sorted.rs::<SortedPartition as IntentReadSupport>::fold`
- `shoal-core/src/server/tables/storage.rs::IntentReadSupport::fold`
- `shoal-core/src/server/tables/storage/fs/compactor.rs::FileSystemCompactor::fold`
- `shoal-core/src/server/tables/walk/aggregate.rs::fold`
- `shoal-core/src/server/tables/walk/reads.rs::tests::fold`
- `shoal-model/examples/stripe_search.rs::fold`
- `shoal-model/src/stripe/content.rs::fold`
- `shoal-model/src/stripe/holder.rs::Slice::fold`
- `shoal-proto/src/shared/aggregates.rs::Number::fold`
- `shoal-proto/src/shared/aggregates.rs::TermValue::fold`
- `shoal-proto/src/shared/aggregates.rs::Partial::fold`
- `shoal-spike-small/src/holder/mod.rs::Holder::fold`

## 147. `to_string` (method), shoal-spike-erasure/src/report.rs:891:27

Caller: `shoal-spike-erasure/src/report.rs::full`

```rust
    886             .and_then(|m| m.parse().ok())
    887             .unwrap_or(1);
    888         let mut ops = vec!["encode".to_string(), "decode-0".to_string()];
    889         ops.extend((1..=m).map(|j| format!("decode-{j}")));
    890         ops.push("rebuild".to_string());
>   891         ops.push("update".to_string());
    892         for op in ops {
    893             if !run
```

No fn of the repo is named `to_string`.

## 132. `bucket` (method), shoal/tests/objects.rs:2090:25

Caller: `shoal/tests/objects.rs::consumers_share_a_pool_and_nothing_else`

```rust
   2085     let addr = node.ready(utils::READY_TIMEOUT)?.to_string();
   2086     let client = Shoal::<GalleryClient>::new(&addr).await?;
   2087     // one object id in both buckets
   2088     let forced: u128 = 0x0192_6f1e_7a00_7000_8000_0000_0000_beef;
   2089     faults::force_object_id("same/", forced);
>  2090     let prints = client.bucket::<Prints>();
   2091     let stills = client.bucket::<Stills>();
   2092     let print = bytes(5 << 20, 61);
```

The repo's fns named `bucket` (11):

- `shoal-bench/src/model/stages.rs::StageReport::bucket`
- `shoal-bench/src/workloads/stages.rs::bucket`
- `shoal-client/src/client/objects.rs::Shoal::bucket`
- `shoal-core/src/server/shard/objects/moves.rs::Mover::bucket`
- `shoal-core/src/server/shard/objects/reclaim.rs::Reclaimer::bucket`
- `shoal-core/src/server/shard/objects/recover.rs::Recovery::bucket`
- `shoal-core/src/server/shard/objects/scrub.rs::Scrubber::bucket`
- `shoal-loadgen/src/objects/s3.rs::S3Endpoint::bucket`
- `shoal-proto/src/shared/objects.rs::ObjectOps::bucket`
- `shoal-proto/src/shared/objects.rs::<MarkerOps as ObjectOps>::bucket`
- `shoal-proto/src/shared/traits.rs::TableNameSupport::bucket`

## 131. `bucket` (method), shoal-core/src/server/shard/objects/moves.rs:265:46

Caller: `shoal-core/src/server/shard/objects/moves.rs::Mover::work`

```rust
    260             };
    261             targets.insert(consumer, target);
    262             let Some(ops) = <D::ClientType as QuerySupport>::object_queries(BucketId::of(name)) else {
    263                 continue;
    264             };
>   265             let Ok((_, _, placement)) = self.bucket(&installed, consumer) else {
    266                 continue;
    267             };
```

The repo's fns named `bucket` (11):

- `shoal-bench/src/model/stages.rs::StageReport::bucket`
- `shoal-bench/src/workloads/stages.rs::bucket`
- `shoal-client/src/client/objects.rs::Shoal::bucket`
- `shoal-core/src/server/shard/objects/moves.rs::Mover::bucket`
- `shoal-core/src/server/shard/objects/reclaim.rs::Reclaimer::bucket`
- `shoal-core/src/server/shard/objects/recover.rs::Recovery::bucket`
- `shoal-core/src/server/shard/objects/scrub.rs::Scrubber::bucket`
- `shoal-loadgen/src/objects/s3.rs::S3Endpoint::bucket`
- `shoal-proto/src/shared/objects.rs::ObjectOps::bucket`
- `shoal-proto/src/shared/objects.rs::<MarkerOps as ObjectOps>::bucket`
- `shoal-proto/src/shared/traits.rs::TableNameSupport::bucket`

## 118. `term` (method), shoal/tests/scan_aggregates.rs:216:10

Caller: `shoal/tests/scan_aggregates.rs::assert_totals`

```rust
    211         Some(got) => assert!((got - price).abs() <= price.abs() * 1e-12, "the prices summed to {got}, not {price}"),
    212         None => assert_eq!(priced, 0),
    213     }
    214     // the average is over the sales that had a price alone
    215     let counted = total
>   216         .term(shoal::aggregates::AggregateOp::Sum, SaleAggregate::Price.position())
    217         .map(|term| term.counted);
    218     assert_eq!(counted, Some(priced), "the prices counted");
```

The repo's fns named `term` (1):

- `shoal-proto/src/shared/aggregates.rs::Partial::term`

## 182. `unwrap_or_default` (method), shoaladm/src/bench.rs:177:10

Caller: `shoaladm/src/bench.rs::choose`

```rust
    172     S: DatasetSupport,
    173 {
    174     // the dataset's tables, for the weights; a folder that is not a dataset is refused after
    175     let tables = Dataset::open::<S>(&spec.dataset)
    176         .map(|dataset| dataset.files.iter().map(|file| file.table.to_string()).collect())
>   177         .unwrap_or_default();
    178     // a spec is saved beside the project by default
    179     let save_path = project.dir()?.join("bench.yml");
```

No fn of the repo is named `unwrap_or_default`.

## 164. `map` (method), shoal-core/src/server/objects/executor.rs:394:26

Caller: `shoal-core/src/server/objects/executor.rs::moved_bytes`

```rust
    389 /// * `request` - The request
    390 pub(crate) fn moved_bytes(request: &ChunkRequest) -> u64 {
    391     match request {
    392         ChunkRequest::Write(piece) | ChunkRequest::Stage(piece) => piece.bytes.len() as u64,
    393         ChunkRequest::StageUnits { units, .. } | ChunkRequest::Fold { units, .. } => {
>   394             units.iter().map(|unit| unit.bytes.len() as u64).sum()
    395         }
    396         ChunkRequest::Read { len, .. } | ChunkRequest::Verify { len, .. } | ChunkRequest::VerifySummary { len, .. } => *len,
```

The repo's fns named `map` (6):

- `shoal-bench/src/render/chart/sweep.rs::<Scale as plotters::coord::ranged1d::Ranged>::map`
- `shoal-core/src/server.rs::ShoalPool::map`
- `shoal-core/src/server/control/plane.rs::ControlHandle::map`
- `shoal-core/src/server/objects/lane/tests.rs::map`
- `shoal-core/src/server/shard/scan.rs::ScanRead::map`
- `shoal-core/src/server/tables/storage/fs/conf.rs::FileSystemTableConf::map`

## 123. `path` (method), shoal-bench/src/render/family.rs:101:14

Caller: `shoal-bench/src/render/family.rs::Surface::link`

```rust
     96     }
     97 
     98     /// This page's file name, for a link from another page in the same directory
     99     pub fn link(self) -> &'static str {
    100         // every page lives in one directory, so a sibling link is the bare file name
>   101         self.path()
    102             .rsplit_once('/')
    103             .map(|(_, name)| name)
```

The repo's fns named `path` (15):

- `shoal-bench/src/render/family.rs::Surface::path`
- `shoal-core/src/server/devices/mod.rs::DeviceState::path`
- `shoal-core/src/server/hosting.rs::Hosting::path`
- `shoal-core/src/server/meta.rs::DirectoryLock::path`
- `shoal-core/src/server/meta.rs::StorageMeta::path`
- `shoal-core/src/server/objects/store/free.rs::FreePool::path`
- `shoal-core/src/server/rehome/manifest.rs::Manifest::path`
- `shoal-core/src/server/shard/walk.rs::ListedEntry::path`
- `shoal-core/src/server/tables/storage/fs/conf.rs::FileSystemLatencyWriterConf::path`
- `shoal-core/src/server/tables/storage/fs/conf.rs::FileSystemThroughputWriterConf::path`
- `shoal-loadgen/src/scans.rs::ScanDriver::path`
- `shoal-spike-rows/src/shape.rs::path`
- `shoal-spike/src/device/short.rs::Pool::path`
- `shoaladm/src/config.rs::Config::path`
- `shoaladm/src/project.rs::Schema::path`

## 168. `iter` (method), shoal-core/src/server/tables/persistent/unsorted.rs:2330:14

Caller: `shoal-core/src/server/tables/persistent/unsorted.rs::PersistentUnsortedTable::canonical_cut`

```rust
   2325         let mut resident_keys = HashSet::new();
   2326         let mut resident = BTreeMap::new();
   2327         // every resident partition of the tablets, hashed as the row it holds, read from those
   2328         // tablets' maps alone
   2329         let held = tablets
>  2330             .iter()
   2331             .filter_map(|tablet| self.partitions.tablet_map(*tablet))
   2332             .flat_map(|map| map.iter());
```

The repo's fns named `iter` (3):

- `shoal-core/src/server/tables/persistent.rs::RowSink::iter`
- `shoal-core/src/server/tables/resident.rs::ResidentPartitions::iter`
- `shoal-proto/src/shared/protocol/scan/frames.rs::TabletSet::iter`

## 162. `field` (path), shoaladm/src/deploy/inventory.rs:1424:39

Caller: `shoaladm/src/deploy/inventory.rs::Inventory::resolve_storage`

```rust
   1419         ];
   1420         // the first level that sets a field wins it
   1421         let pick = |field: fn(&StorageSpec) -> Option<&String>| {
   1422             levels.iter().find_map(|(level, source)| {
   1423                 level
>  1424                     .and_then(|level| field(level))
   1425                     .map(|path| (trim_dir(path), source.clone()))
   1426             })
```

The repo's fns named `field` (1):

- `shoal-derive/src/order.rs::tests::field`

## 111. `utils::start` (path), shoal/tests/ephemeral_sorted_table.rs:457:33

Caller: `shoal/tests/ephemeral_sorted_table.rs::exists_by_range_answers_for_its_rows`

```rust
    452 #[tokio::test]
    453 async fn exists_by_range_answers_for_its_rows() -> Result<(), TestError> {
    454     // get a new temp dir for this test
    455     let temp_dir = utils::test_dir();
    456     // start a shoal server and build a client
>   457     let (client, pool) = utils::start::<TestDb>(&temp_dir).await?;
    458     // write three rows into one partition
    459     insert_rows(&client, "partition_key", &["a", "b", "c"]).await?;
```

The repo's fns named `start` (49):

- `shoal-bench/src/workloads/harness.rs::start`
- `shoal-client/src/client.rs::TcpProxy::start`
- `shoal-client/src/client.rs::ShoalTcpProxy::start`
- `shoal-client/src/client/scans.rs::ScanBuilder::start`
- `shoal-client/src/client/scans/ordered.rs::OrderedBuilder::start`
- `shoal-core/src/server.rs::ShoalPool::start`
- `shoal-core/src/server/control/plane.rs::ControlPlane::start`
- `shoal-core/src/server/objects/executor.rs::ObjectStore::start`
- `shoal-core/src/server/objects/lane.rs::Lanes::start`
- `shoal-core/src/server/objects/put.rs::start`
- `shoal-core/src/server/objects/store/applier.rs::Applier::start`
- `shoal-core/src/server/objects/store/sync.rs::Committer::start`
- `shoal-core/src/server/shard.rs::Shard::start`
- `shoal-core/src/server/shard.rs::start`
- `shoal-core/src/server/shard/objects/mod.rs::MetaClient::start`
- `shoal-core/src/server/step_clock.rs::StepClock::start`
- `shoal-core/src/server/step_clock.rs::CaptureClock::start`
- `shoal-core/src/server/tables/partitions.rs::SeekBytes::start`
- `shoal-core/src/server/tables/storage/fs/compactor.rs::FileSystemCompactor::start`
- `shoal-core/src/server/tables/storage/fs/loader.rs::FsLoader::start`
- `shoal-core/src/server/tables/storage/fs/order_index/delta.rs::DeltaTree::start`
- `shoal-loadgen/src/driver.rs::ArmClock::start`
- `shoal-loadgen/src/objects/s3_local.rs::LocalStore::start`
- `shoal-spike-bytes/src/local.rs::start`
- `shoal-spike-small/src/holder/journal.rs::Committer::start`
- and 24 more

## 148. `records` (method), shoal-bench/src/workloads/harness.rs:777:25

Caller: `shoal-bench/src/workloads/harness.rs::write_stage_report`

```rust
    772     // floor rather than printed as though they were measurements
    773     let overhead = shoal::server::stage_profile::Stamp::measure_overhead(4096);
    774     // join the two halves and summarize them
    775     let report = crate::workloads::stages::build_report(
    776         &server_records,
>   777         measured.stages.records(),
    778         request.label.clone(),
    779         Some(workload.id().to_string()),
```

The repo's fns named `records` (3):

- `shoal-bench/src/workloads/stage_log.rs::StageLog::records`
- `shoal-core/src/server/tables/partitions.rs::PartitionRead::records`
- `shoal-core/src/server/tables/storage/fs/map.rs::ChainEntry::records`

## 120. `complete` (method), shoal-model/src/stripe/actors.rs:2037:26

Caller: `shoal-model/src/stripe/actors.rs::StripeWorld::mover_receive`

```rust
   2032                     None => state.current(pos) || state.tombstone,
   2033                     Some(to) => state.slice(pos) == to || state.tombstone,
   2034                 };
   2035                 if done {
   2036                     self.drivers.remove(&op);
>  2037                     self.complete(op, StripeOutcome::Ok);
   2038                     return;
   2039                 }
```

The repo's fns named `complete` (5):

- `shoal-core/src/server/replication/install.rs::Assembler::complete`
- `shoal-model/src/bytes/mod.rs::ByteLedger::complete`
- `shoal-model/src/oracle.rs::Ledger::complete`
- `shoal-model/src/stripe/oracle.rs::StripeLedger::complete`
- `shoal-model/src/stripe/world.rs::StripeWorld::complete`

## 112. `TabletMap::from_state` (path), shoal-core/src/server/map.rs:1411:30

Caller: `shoal-core/src/server/map.rs::tests::write_admission_follows_the_policy_and_the_up_count`

```rust
   1406         // the bootstrapper places on itself before any initialization
   1407         assert_eq!(map.placement, vec![node]);
   1408         assert_eq!(map.active_rf(), 1);
   1409         // at rf one, one is enough
   1410         let (state, node) = state_with(Cluster::default().replication_factor(1).policy());
>  1411         let map = TabletMap::from_state(&state, Some(node), &[]);
   1412         assert_eq!(map.write_admission(), Ok(()));
   1413         // three up under rf three admits, and a down one is not counted
```

The repo's fns named `from_state` (1):

- `shoal-core/src/server/map.rs::TabletMap::from_state`

## 106. `object_bytes` (path), shoal/tests/cluster_fixture.rs:35027:20

Caller: `shoal/tests/cluster_fixture.rs::degraded_read_decodes_only_what_it_needs`

```rust
  35022     let mut cluster = replicated_cluster(erasure_pool(2, 1, FailureDomain::Host), |builder| {
  35023         builder.decide_after(Duration::from_secs(2))
  35024     })
  35025     .await?;
  35026     let addr = |cluster: &Cluster, node: usize| cluster.node(node).endpoints.client.to_string();
> 35027     let expected = object_bytes(4 << 20, 910);
  35028     let client = objects_client(addr(&cluster, 0)).await?;
  35029     let put = put_when_ready(&client, "degraded.bin", &expected, Duration::from_secs(60)).await?;
```

The repo's fns named `object_bytes` (1):

- `shoal/tests/cluster_fixture.rs::object_bytes`

## 143. `Stripe::new` (path), shoal-spike-erasure/src/check.rs:319:30

Caller: `shoal-spike-erasure/src/check.rs::updates`

```rust
    314         return result;
    315     }
    316     let Ok(shape) = code.prepare(layout, UNIT) else {
    317         return result;
    318     };
>   319     let mut stripe = Stripe::new(layout.k, UNIT, shape.count, shape.len, 0x0bda7e);
    320     {
    321         let (data, mut stored) = stripe.encode_refs();
```

The repo's fns named `new` (292):

- `examples/tmdb_dataset/src/bench.rs::KindStats::new`
- `examples/tmdb_dataset/src/bench.rs::Window::new`
- `examples/tmdb_dataset/src/load.rs::Pipeline::new`
- `examples/tmdb_dataset/src/walk.rs::PageCheck::new`
- `shoal-bench/src/fingerprint.rs::RealFacts::new`
- `shoal-bench/src/model/macro_layer.rs::MacroCaptureV2::new`
- `shoal-bench/src/model/micro.rs::MicroCapture::new`
- `shoal-bench/src/model/stages.rs::StageReports::new`
- `shoal-bench/src/registry.rs::BenchId::new`
- `shoal-bench/src/render/chart/legend.rs::Entry::new`
- `shoal-bench/src/render/chart/sweep.rs::Scale::new`
- `shoal-bench/src/store.rs::Store::new`
- `shoal-bench/src/workloads/cluster_background.rs::Background::new`
- `shoal-bench/src/workloads/cluster_backup.rs::Backup::new`
- `shoal-bench/src/workloads/cluster_failover.rs::Failover::new`
- `shoal-bench/src/workloads/cluster_migration.rs::Migration::new`
- `shoal-bench/src/workloads/cluster_rebalance.rs::Rebalance::new`
- `shoal-bench/src/workloads/encryption.rs::Encryption::new`
- `shoal-bench/src/workloads/harness/keys.rs::Keys::new`
- `shoal-bench/src/workloads/harness/seed.rs::Seeded::new`
- `shoal-bench/src/workloads/stage_log.rs::StageLog::new`
- `shoal-bench/src/workloads/stage_log.rs::StageLog::new#1`
- `shoal-client/src/client.rs::TopologyState::new`
- `shoal-client/src/client.rs::ClientOptions::new`
- `shoal-client/src/client.rs::ShoalConnectionManager::new`
- and 267 more

## 158. `build` (path), shoal-model/examples/stripe_search.rs:1139:26

Caller: `shoal-model/examples/stripe_search.rs::scenarios`

```rust
   1134     {
   1135         if !only.is_empty() && only != setting {
   1136             continue;
   1137         }
   1138         // what it finds as written, and what the repair finds
>  1139         let unsafe_run = build(policy_named(setting));
   1140         // a placement scenario's repair is the safe policy with the group's state taken, and a
   1141         // reclamation scenario's with M20's reclamation taken too
```

The repo's fns named `build` (43):

- `examples/bench_dataset/tests/driver_kinds.rs::<Lookup as OperationKind>::build`
- `shoal-bench/src/explore/index.rs::build`
- `shoal-bench/src/render/pages/access.rs::build`
- `shoal-bench/src/render/pages/all_workloads.rs::build`
- `shoal-bench/src/render/pages/attribution.rs::build`
- `shoal-bench/src/render/pages/configuration.rs::build`
- `shoal-bench/src/render/pages/fanout.rs::build`
- `shoal-bench/src/render/pages/grid.rs::build`
- `shoal-bench/src/render/pages/micro.rs::build`
- `shoal-bench/src/render/pages/overview.rs::build`
- `shoal-bench/src/render/pages/row_size.rs::build`
- `shoal-bench/src/render/pages/table_types.rs::build`
- `shoal-bench/src/render/pages/transport.rs::build`
- `shoal-bench/src/run/plan.rs::build`
- `shoal-bench/src/workloads/grid.rs::Payloads::build`
- `shoal-client/src/client/builder.rs::ShoalBuilder::build`
- `shoal-client/src/client/routing.rs::Router::build`
- `shoal-core/src/server/budget.rs::Budget::build`
- `shoal-core/src/server/control/store.rs::tests::<Builder as StoreBuilder>::build`
- `shoal-core/src/server/replication/network.rs::ShardNetwork::build`
- `shoal-core/src/server/tables/storage/fs/stream.rs::StreamWriterBuilder::build`
- `shoal-core/src/server/wal/tests.rs::<SharedBuilder as StoreBuilder>::build`
- `shoal-core/src/server/wal/tests.rs::<DirectBuilder as StoreBuilder>::build`
- `shoal-core/src/server/wal/tests.rs::<VolatileBuilder as StoreBuilder>::build`
- `shoal-derive/src/schema.rs::build`
- and 18 more

## 138. `grants_above_floor` (macro), shoal-core/src/server/shard/groups.rs:6120:17

Caller: `shoal-core/src/server/shard/groups.rs::tests::a_copy_below_its_floor_grants_only_to_a_candidate_past_it`

```rust
   6115         assert!(!grants_above_floor(Some(&floor), None, None));
   6116         assert!(!grants_above_floor(Some(&floor), Some(12), Some(&at(3, 39))));
   6117         // a candidate at a later index of an older term is behind it
   6118         assert!(!grants_above_floor(Some(&floor), None, Some(&at(2, 90))));
   6119         // a candidate at or past it holds what this copy held
>  6120         assert!(grants_above_floor(Some(&floor), None, Some(&at(3, 40))));
   6121         assert!(grants_above_floor(Some(&floor), None, Some(&at(4, 10))));
   6122     }
```

The repo's fns named `grants_above_floor` (1):

- `shoal-core/src/server/shard/groups.rs::grants_above_floor`

## 180. `collect` (method), shoal-core/src/server/objects/lane.rs:1155:18

Caller: `shoal-core/src/server/objects/lane.rs::sweep`

```rust
   1150             let mut waiters = chunk_link.waiters.borrow_mut();
   1151             let ids: Vec<u64> = waiters
   1152                 .iter()
   1153                 .filter(|(_, pending)| pending.bounded.as_ref().is_some_and(|bounded| bounded.until <= now))
   1154                 .map(|(id, _)| *id)
>  1155                 .collect();
   1156             ids.into_iter()
   1157                 .filter_map(|id| waiters.remove(&id).map(|pending| (id, pending)))
```

The repo's fns named `collect` (4):

- `shoal-bench/src/collect/macro_layer.rs::collect`
- `shoal-bench/src/collect/micro.rs::collect`
- `shoal-bench/src/collect/stages.rs::collect`
- `shoaladm/src/bench/profile.rs::collect`

## 121. `drive` (method), shoal-model/src/stripe/scenarios.rs:760:10

Caller: `shoal-model/src/stripe/scenarios.rs::release_races_a_move`

```rust
    755     })
    756     .drive(OpId(4), &[]);
    757     // the release arrives, and then the move goes on to its end
    758     b.pass(OpId(3), "release", Some(2))
    759         .drive(OpId(3), &[])
>   760         .drive(OpId(4), &[]);
    761     for stripe in 0..2 {
    762         b.apply_all(2, stripe);
```

The repo's fns named `drive` (12):

- `shoal-bench/src/workloads/harness/driver.rs::drive`
- `shoal-bench/src/workloads/harness/object_load.rs::drive`
- `shoal-client-check/tests/client_half.rs::drive`
- `shoal-client/src/client/scans/cluster/tests.rs::drive`
- `shoal-loadgen/src/driver.rs::Driver::drive`
- `shoal-model/src/stripe/scenarios.rs::StripeBuilder::drive`
- `shoal-spike-scan/src/bin/m24_exit.rs::drive`
- `shoal-spike/src/stream/mod.rs::drive`
- `shoal/tests/ordered_index.rs::drive`
- `shoal/tests/shared_flush.rs::drive`
- `shoaladm/src/bench/orchestrate.rs::drive`
- `shoaladm/src/bench/s3.rs::drive`

## 108. `held` (path), shoal/tests/scan_pages.rs:916:9

Caller: `shoal/tests/scan_pages.rs::a_search_for_a_position_is_held_to_its_pages_work`

```rust
    911     let mut scan = Scan::of("Entry");
    912     scan.answer_bytes = 128 << 10;
    913     let mut inside = 0;
    914     while inside < 3 {
    915         let paged = scan.page(&pool);
>   916         held(&paged);
    917         inside += usize::from(take_rows(&paged, &mut rows));
    918         assert!(!scan.done(), "the scan ended before it stood inside the big group");
```

The repo's fns named `held` (8):

- `shoal-core/src/server/replication/install.rs::crash_point::held`
- `shoal-core/src/server/replication/network.rs::SnapshotHolds::held`
- `shoal-core/src/server/tables/walk.rs::batch_tests::held`
- `shoal-core/src/server/wal/mod.rs::ShardWal::held`
- `shoal-proto/src/shared/protocol/stats.rs::tests::held`
- `shoal/tests/scan_encodes.rs::held`
- `shoal/tests/scan_pages.rs::held`
- `shoaladm/src/deploy/ship.rs::Deployment::held`

## 177. `FrameKey::Bulk` (path), shoal-core/src/server/shard.rs:7365:27

Caller: `shoal-core/src/server/shard.rs::Shard::probe_bulk`

```rust
   7360                 MessageType::SnapshotChunk,
   7361                 vec![
   7362                     Bytes::copy_from_slice(&chunk),
   7363                     Bytes::copy_from_slice(&payload[..len]),
   7364                 ],
>  7365                 FrameKey::Bulk(len),
   7366                 max,
   7367             ) {
```

No fn of the repo is named `Bulk`.

## 137. `render` (macro), shoal-spike/src/device/remove.rs:232:24

Caller: `shoal-spike/src/device/remove.rs::run`

```rust
    227                 fmt(out.get("cpu_us")),
    228             ]);
    229             records.push(ctx.record("remove", round, out));
    230         }
    231     }
>   232     print!("{}", table.render(&format!("4. Removing chunks, round {round}"), &ctx.label()));
    233     ctx.emit(&records);
    234 }
```

The repo's fns named `render` (23):

- `shoal-bench/src/render/stores.rs::render`
- `shoal-spike-bytes/src/report.rs::render`
- `shoal-spike-bytes/src/table.rs::Table::render`
- `shoal-spike-rows/src/report.rs::render`
- `shoal-spike-rows/src/table.rs::Table::render`
- `shoal-spike-small/src/report.rs::render`
- `shoal-spike-small/src/table.rs::Table::render`
- `shoal-spike/src/device/table.rs::Table::render`
- `shoaladm/src/bench/wizard/view.rs::render`
- `shoaladm/src/cluster/actions.rs::Follow::render`
- `shoaladm/src/cluster/stats/view.rs::render`
- `shoaladm/src/deploy/render.rs::render`
- `shoaladm/src/deploy/unit.rs::render`
- `shoaladm/src/wizard/view.rs::render`
- `shoalctl/src/app.rs::App::render`
- `shoalctl/src/components/help_overlay.rs::HelpOverlay::render`
- `shoalctl/src/components/status_bar.rs::StatusBar::render`
- `shoalctl/src/components/tab.rs::TabSelector::render`
- `shoalctl/src/components/tab/completion.rs::CompletionMenu::render`
- `shoalctl/src/components/tab/content.rs::TabContent::render`
- `shoalctl/src/components/tab/error.rs::ErrorBar::render`
- `shoalctl/src/components/tab/query_bar.rs::TabQueryBar::render`
- `shoalctl/tests/completion.rs::render`

## 114. `Cluster::builder` (path), shoal/tests/cluster_fixture.rs:24045:32

Caller: `shoal/tests/cluster_fixture.rs::a_stalled_copy_survives_a_restart_and_an_operator_repairs_it`

```rust
  24040 /// serves. An operator's `Repair` of the tablet then installs a snapshot from the leader on a
  24041 /// copy with no handle, and the copy serves the update.
  24042 #[tokio::test(flavor = "multi_thread")]
  24043 async fn a_stalled_copy_survives_a_restart_and_an_operator_repairs_it() -> Result<(), FixtureError>
  24044 {
> 24045     let mut cluster = Cluster::builder()
  24046         .cluster(3, CoreClaim::Count(1))
  24047         .replication_factor(3)
```

The repo's fns named `builder` (9):

- `shoal-client/src/client.rs::Shoal::builder`
- `shoal-core/src/server/tables/storage/fs/conf.rs::FileSystemLatencyWriterConf::builder`
- `shoal-core/src/server/tables/storage/fs/conf.rs::FileSystemThroughputWriterConf::builder`
- `shoal-core/src/server/tables/storage/fs/conf.rs::ArchiveMapConf::builder`
- `shoal-core/src/server/tables/storage/fs/conf.rs::FileSystemTableConf::builder`
- `shoal-core/src/server/tables/storage/fs/stream.rs::StreamWriter::builder`
- `shoal-model/src/raft.rs::tests::builder`
- `shoal-model/src/stripe/scenarios.rs::builder`
- `shoal/tests/cluster/mod.rs::Cluster::builder`

## 167. `clone` (method), shoal-bench/src/collect/macro_layer.rs:94:47

Caller: `shoal-bench/src/collect/macro_layer.rs::fold_one`

```rust
     89     let mut walls: Vec<u64> = runs_detail.iter().map(|run| run.wall_clock_ns).collect();
     90     walls.sort_unstable();
     91     // the middle run is kept whole rather than averaged into anything
     92     let mut ordered: Vec<&WorkloadCapture> = captures.iter().collect();
     93     ordered.sort_by_key(|capture| run_wall_clock(capture));
>    94     let mut kept = ordered[ordered.len() / 2].clone();
     95     // the spread, which is the error bar the median otherwise would not have
     96     let spread_pct = if walls[0] > 0 {
```

The repo's fns named `clone` (24):

- `shoal-client/src/client/objects.rs::<Objects as Clone>::clone`
- `shoal-client/src/client/scans.rs::<PageReader as Clone>::clone`
- `shoal-client/src/client/scans.rs::<ScanOf as Clone>::clone`
- `shoal-core/src/server/comms.rs::<Comms as Clone>::clone`
- `shoal-core/src/server/control/runtime/channel.rs::<Sender as Clone>::clone`
- `shoal-core/src/server/control/runtime/channel.rs::<WeakSender as Clone>::clone`
- `shoal-core/src/server/control/runtime/watch.rs::<Sender as Clone>::clone`
- `shoal-core/src/server/control/runtime/watch.rs::<Receiver as Clone>::clone`
- `shoal-core/src/server/messages.rs::<LoadedPartitionKinds as Clone>::clone`
- `shoal-core/src/server/peer/listener.rs::<ListenerContext as Clone>::clone`
- `shoal-core/src/server/replication/machine.rs::<GroupMachine as Clone>::clone`
- `shoal-core/src/server/request_body.rs::<RequestBody as Clone>::clone`
- `shoal-core/src/server/shard/objects/archive.rs::<ObjectsBase as Clone>::clone`
- `shoal-core/src/server/shard/objects/mod.rs::<Meta as Clone>::clone`
- `shoal-core/src/server/tables/partitions.rs::<PartitionBytes as Clone>::clone`
- `shoal-loadgen/src/driver.rs::<Work as Clone>::clone`
- `shoal-loadgen/src/driver.rs::<Supplied as Clone>::clone`
- `shoal-loadgen/src/scans.rs::<ScanMember as Clone>::clone`
- `shoal-proto/src/shared/queries/ordered.rs::<OrderedScan as Clone>::clone`
- `shoal-proto/src/shared/queries/scan.rs::<TableScan as Clone>::clone`
- `shoal-proto/src/shared/rearchive.rs::<ArchivedRef as Clone>::clone`
- `shoal-proto/src/shared/row_ref.rs::<RowRef as Clone>::clone`
- `shoal-spike/src/device/io.rs::clone`
- `shoal-spike/src/main.rs::<Loopback as Clone>::clone`

## 130. `clients` (method), shoaladm/src/bench/orchestrate.rs:990:39

Caller: `shoaladm/src/bench/orchestrate.rs::drive`

```rust
    985         }
    986         // an object arm's buckets, over a client of every member, with its size's objects put
    987         // before its clock starts (F80)
    988         if let Some(object) = &arm.object {
    989             if objects.is_none() {
>   990                 let clients = cluster.clients::<S>(spec.routing).await?;
    991                 // a count is that many objects of each description, where before F94 it was half,
    992                 // and a bucket may name its own (F104)
```

The repo's fns named `clients` (3):

- `shoal-spike-bytes/src/measure.rs::clients`
- `shoal-spike-rows/src/measure/mod.rs::Ctx::clients`
- `shoaladm/src/bench/orchestrate.rs::Cluster::clients`

## 185. `to_string` (macro), examples/tmdb_dataset/src/contend.rs:273:34

Caller: `examples/tmdb_dataset/src/contend.rs::contend`

```rust
    268             }
    269         }
    270     }
    271     // a delete built on a value the counter never held is refused, and the counter stays
    272     let stale = MovieDelete::new(ids[0]).if_matches(MovieFilter {
>   273         title: Some(vec!["stale".to_string()]),
    274     });
    275     let stale = outcome(&clients[0], stale).await;
```

No fn of the repo is named `to_string`.

## 110. `entries` (path), shoal-bench/src/render/chart/legend.rs:235:23

Caller: `shoal-bench/src/render/chart/legend.rs::tests::one_enormous_name_still_lays_out`

```rust
    230     ///
    231     /// A scope name from the profile is longer than the chart is wide, and a zero column count
    232     /// would be a division by zero rather than an ugly legend.
    233     #[test]
    234     fn one_enormous_name_still_lays_out() {
>   235         let entries = entries(1, 400);
    236         let (columns, rows) = layout(&entries);
    237         assert_eq!(columns, 1);
```

The repo's fns named `entries` (7):

- `shoal-bench/src/registry.rs::Registry::entries`
- `shoal-bench/src/render/chart/legend.rs::tests::entries`
- `shoal-core/src/server/scan_shares.rs::PrincipalHolds::entries`
- `shoal-core/src/server/wal/memory.rs::MemoryWal::entries`
- `shoal-proto/src/shared/protocol/scan.rs::ChunkHead::entries`
- `shoal-proto/src/shared/protocol/scan/listing.rs::ListingPage::entries`
- `shoal-proto/src/shared/protocol/scan/ordered.rs::OrderedPage::entries`

## 128. `hint` (method), shoaladm/src/cli.rs:460:24

Caller: `shoaladm/src/cli.rs::run`

```rust
    455     // the commands that never connect, then the ones that do
    456     let command = match run_local(project, command).await? {
    457         Some(command) => command,
    458         None => return Ok(()),
    459     };
>   460     let hint = project.hint();
    461     let open = |inventory: &InventoryArg| -> color_eyre::Result<Deployment> {
    462         let deployment = Deployment::open(&inventory.resolve(project)?, hint.clone())?;
```

The repo's fns named `hint` (3):

- `shoaladm/src/bench/orchestrate.rs::Context::hint`
- `shoaladm/src/cli.rs::ProjectArgs::hint`
- `shoalctl/src/components/tab/query_bar.rs::TabQueryBar::hint`

## 175. `as_ref` (macro), shoal-bench/src/workloads/cluster_hop.rs:417:29

Caller: `shoal-bench/src/workloads/cluster_hop.rs::tests::the_hop_arms_share_one_placement_and_differ_in_keys_and_node_zero_shards`

```rust
    412             let cluster = conf.cluster.as_ref().expect("a cluster block");
    413             // every arm places one peer of one shard, at replication factor one
    414             assert_eq!(cluster.peers, vec![PEER_SHARDS]);
    415             assert_eq!(cluster.replication_factor, 1);
    416             assert_eq!(
>   417                 cluster.hop.as_ref().map(|hop| hop.target.as_str()),
    418                 Some(arm.hop.target())
    419             );
```

The repo's fns named `as_ref` (4):

- `shoal-core/src/server/objects/store/mod.rs::<HeapRange as AsRef>::as_ref`
- `shoal-core/src/server/tables/storage/fs/map.rs::<HeapRead as AsRef>::as_ref`
- `shoal-core/src/server/tables/walk/body.rs::<HeldRoot as AsRef>::as_ref`
- `shoal-proto/src/shared/queries/parser/complete.rs::<Suggestion as AsRef>::as_ref`

## 113. `Progress::none` (path), examples/bench_dataset/tests/bench_run.rs:162:70

Caller: `examples/bench_dataset/tests/bench_run.rs::an_aborted_run_stops_and_keeps_what_it_measured`

```rust
    157     let started = std::time::Instant::now();
    158     // the run on a thread and runtime of its own, as `shoaladm bench` runs it: it holds a
    159     // deployment, which is not Send
    160     let run = std::thread::spawn(move || {
    161         let runtime = tokio::runtime::Builder::new_multi_thread().enable_all().build().unwrap();
>   162         runtime.block_on(orchestrate::<CatalogClient>(ctx, Progress::none(), control_rx, None))
    163     });
    164     tokio::time::sleep(Duration::from_secs(5)).await;
```

The repo's fns named `none` (2):

- `shoal-loadgen/src/progress.rs::Progress::none`
- `shoal-proto/src/shared/auth.rs::Credentials::none`

## 153. `cell` (macro), shoal-spike-checksum/src/report.rs:513:29

Caller: `shoal-spike-checksum/src/report.rs::across`

```rust
    508             let figures: Vec<String> = timed
    509                 .iter()
    510                 .map(|run| {
    511                     format!(
    512                         "{} / {}",
>   513                         fig(cell(run, &sum, unit, "one-shot", false, |c| &c.gib_per_sec)),
    514                         fig(cell(run, &sum, unit, "one-shot", true, |c| &c.gib_per_sec))
    515                     )
```

The repo's fns named `cell` (10):

- `shoal-bench/src/render/stores.rs::cell`
- `shoal-bench/src/render/stores/verdict.rs::Verdict::cell`
- `shoal-bench/src/workloads/grid.rs::Grid::cell`
- `shoal-spike-checksum/src/report.rs::cell`
- `shoal-spike-erasure/src/report.rs::cell`
- `shoal-spike-small/src/measure.rs::cell`
- `shoal-spike/src/device/deep.rs::Side::cell`
- `shoal-spike/src/device/rebuild.rs::Side::cell`
- `shoal-spike/src/device/slices.rs::cell`
- `shoal-spike/src/device/sync.rs::cell`

## 172. `iter` (macro), shoal-bench/src/run/plan.rs:1169:18

Caller: `shoal-bench/src/run/plan.rs::tests::criterion_output_is_cleared_by_default`

```rust
   1164         kept.keep_criterion = true;
   1165         let plan = build_plan(&kept);
   1166         assert!(
   1167             !plan.phases[0]
   1168                 .steps
>  1169                 .iter()
   1170                 .any(|step| matches!(step, Step::ClearCriterion(_)))
   1171         );
```

The repo's fns named `iter` (3):

- `shoal-core/src/server/tables/persistent.rs::RowSink::iter`
- `shoal-core/src/server/tables/resident.rs::ResidentPartitions::iter`
- `shoal-proto/src/shared/protocol/scan/frames.rs::TabletSet::iter`

## 127. `fail_partition` (method), shoal-core/src/server/tables/persistent/unsorted.rs:577:30

Caller: `shoal-core/src/server/tables/persistent/unsorted.rs::PersistentUnsortedTable::load_partition`

```rust
    572                         msg = "An unsorted partition was read as a chain",
    573                         table = %self.table_name,
    574                         partition_id,
    575                     );
    576                     return Ok(PartitionLoad::Failed(
>   577                         self.fail_partition(
    578                             partition_id,
    579                             &read_span,
```

The repo's fns named `fail_partition` (3):

- `shoal-core/src/server/database.rs::ShoalDatabase::fail_partition`
- `shoal-core/src/server/tables/persistent/sorted.rs::PersistentSortedTable::fail_partition`
- `shoal-core/src/server/tables/persistent/unsorted.rs::PersistentUnsortedTable::fail_partition`

## 156. `build` (path), shoal-model/examples/stripe_search.rs:1151:24

Caller: `shoal-model/examples/stripe_search.rs::scenarios`

```rust
   1146             StripePolicy::safe()
   1147         };
   1148         if named.reclamation.released() {
   1149             safe = safe.released();
   1150         }
>  1151         let safe_run = build(safe);
   1152         println!(
   1153             "{:?} {setting}: {} events -> {:?} / {:?} | safe: {:?} / {:?}",
```

The repo's fns named `build` (43):

- `examples/bench_dataset/tests/driver_kinds.rs::<Lookup as OperationKind>::build`
- `shoal-bench/src/explore/index.rs::build`
- `shoal-bench/src/render/pages/access.rs::build`
- `shoal-bench/src/render/pages/all_workloads.rs::build`
- `shoal-bench/src/render/pages/attribution.rs::build`
- `shoal-bench/src/render/pages/configuration.rs::build`
- `shoal-bench/src/render/pages/fanout.rs::build`
- `shoal-bench/src/render/pages/grid.rs::build`
- `shoal-bench/src/render/pages/micro.rs::build`
- `shoal-bench/src/render/pages/overview.rs::build`
- `shoal-bench/src/render/pages/row_size.rs::build`
- `shoal-bench/src/render/pages/table_types.rs::build`
- `shoal-bench/src/render/pages/transport.rs::build`
- `shoal-bench/src/run/plan.rs::build`
- `shoal-bench/src/workloads/grid.rs::Payloads::build`
- `shoal-client/src/client/builder.rs::ShoalBuilder::build`
- `shoal-client/src/client/routing.rs::Router::build`
- `shoal-core/src/server/budget.rs::Budget::build`
- `shoal-core/src/server/control/store.rs::tests::<Builder as StoreBuilder>::build`
- `shoal-core/src/server/replication/network.rs::ShardNetwork::build`
- `shoal-core/src/server/tables/storage/fs/stream.rs::StreamWriterBuilder::build`
- `shoal-core/src/server/wal/tests.rs::<SharedBuilder as StoreBuilder>::build`
- `shoal-core/src/server/wal/tests.rs::<DirectBuilder as StoreBuilder>::build`
- `shoal-core/src/server/wal/tests.rs::<VolatileBuilder as StoreBuilder>::build`
- `shoal-derive/src/schema.rs::build`
- and 18 more

## 150. `clone_from` (method), shoaladm/src/bench/s3.rs:191:31

Caller: `shoaladm/src/bench/s3.rs::BenchS3Args::spec`

```rust
    186         }
    187         if let Some(List(objects)) = &self.objects {
    188             spec.objects.clone_from(objects);
    189         }
    190         if let Some(List(sizes)) = &self.object_sizes {
>   191             spec.object_sizes.clone_from(sizes);
    192         }
    193         if let Some(List(concurrency)) = &self.concurrency {
```

No fn of the repo is named `clone_from`.

## 163. `map` (method), shoal/tests/cluster_fixture.rs:3817:10

Caller: `shoal/tests/cluster_fixture.rs::store_command`

```rust
   3812         .ok_or_else(|| "this node has no object executors".to_string())?;
   3813     let slice = pool
   3814         .devices()
   3815         .get(command.device)
   3816         .and_then(|device| device.slices.get(usize::from(command.slice)))
>  3817         .map(|slice| slice.id)
   3818         .ok_or_else(|| format!("no slice {} of device {}", command.slice, command.device))?;
   3819     let id = ChunkId {
```

The repo's fns named `map` (6):

- `shoal-bench/src/render/chart/sweep.rs::<Scale as plotters::coord::ranged1d::Ranged>::map`
- `shoal-core/src/server.rs::ShoalPool::map`
- `shoal-core/src/server/control/plane.rs::ControlHandle::map`
- `shoal-core/src/server/objects/lane/tests.rs::map`
- `shoal-core/src/server/shard/scan.rs::ScanRead::map`
- `shoal-core/src/server/tables/storage/fs/conf.rs::FileSystemTableConf::map`

## 115. `key` (path), shoal-core/src/server/tables/storage/fs/index/mod.rs:1479:60

Caller: `shoal-core/src/server/tables/storage/fs/index/mod.rs::tests::a_scans_start_allocates_alike_whatever_its_runs_and_entries`

```rust
   1474             // apart, and 200 delta entries, each a chain of a piece and a fragment
   1475             let large_dir = test_dir();
   1476             let large = open(large_dir.path(), &conf).await;
   1477             for (first, last) in [(0u64, 2_000u64), (2_000, 2_400), (2_400, 2_480), (2_480, 2_496)] {
   1478                 for at in first..last {
>  1479                     large.apply(key(at), Change::Set(chain(key(at), archive, at)));
   1480                 }
   1481                 large.commit(MapState::default()).await.expect("a commit");
```

The repo's fns named `key` (27):

- `examples/tmdb_dataset/src/lib.rs::MovieRelease::key`
- `shoal-client/src/client/routing.rs::tests::key`
- `shoal-client/src/client/steps.rs::KeyRows::key`
- `shoal-core/src/server/shard/objects/mod.rs::ObjectTask::key`
- `shoal-core/src/server/tables/resident.rs::tests::key`
- `shoal-core/src/server/tables/storage/fs/index/mod.rs::tests::key`
- `shoal-core/src/server/tables/storage/fs/index/page.rs::PageView::key`
- `shoal-core/src/server/tables/storage/fs/order_index/mod.rs::RangeRead::key`
- `shoal-core/src/server/tables/storage/fs/order_index/page.rs::PageView::key`
- `shoal-core/src/server/tables/storage/fs/order_index/tests.rs::key`
- `shoal-model/src/event.rs::ClientOp::key`
- `shoal-model/src/event.rs::MutationOp::key`
- `shoal-model/src/scan.rs::tests::key`
- `shoal-model/src/storage.rs::Command::key`
- `shoal-proto/src/shared/partitions.rs::ArchivedPartition::key`
- `shoal-proto/src/shared/partitions.rs::<ArchivedUnsortedPartitionLayout as ArchivedPartition>::key`
- `shoal-proto/src/shared/partitions.rs::<ArchivedSortedPartitionLayout as ArchivedPartition>::key`
- `shoal-proto/src/shared/placement_state.rs::PlacementCommand::key`
- `shoal-proto/src/shared/placement_state/tests.rs::key`
- `shoal-proto/src/shared/stripes.rs::StripeRow::key`
- `shoal-proto/src/shared/tls/ktls.rs::tests::key`
- `shoal/tests/storage_meta.rs::key`
- `shoaladm/src/bench/wizard/form.rs::tests::key`
- `shoaladm/src/cluster/stats/screen.rs::tests::key`
- `shoaladm/src/deploy/render.rs::Layout::key`
- and 2 more

## 103. `stage` (path), shoal-loadgen/src/driver.rs:1299:23

Caller: `shoal-loadgen/src/driver.rs::drive_stream`

```rust
   1294                     .slot(cursor.worker, cursor.index)
   1295                     .is_some_and(|due| due > Instant::now());
   1296                 if early && !retry_due && !cursor.spent {
   1297                     break;
   1298                 }
>  1299                 match stage(shared, cursor, &mut buffer, retries) {
   1300                     Ok(sent) => staged.push(sent),
   1301                     Err(true) => {
```

The repo's fns named `stage` (13):

- `examples/tmdb_dataset/src/load.rs::Pipeline::stage`
- `shoal-bench/src/workloads/harness/cluster.rs::stage`
- `shoal-core/src/server/tables/storage/fs/index/mod.rs::PagedIndex::stage`
- `shoal-core/src/server/wal/mod.rs::Retries::stage`
- `shoal-core/src/server/wal/mod.rs::ShardWal::stage`
- `shoal-loadgen/src/driver.rs::stage`
- `shoal-model/src/stripe/actors.rs::StripeWorld::stage`
- `shoal-model/src/stripe/holder.rs::Slice::stage`
- `shoal-spike-bytes/src/local.rs::stage`
- `shoal-spike-small/src/holder/mod.rs::Holder::stage`
- `shoal-spike-small/src/local.rs::stage`
- `shoal-spike/src/device/contend.rs::Journal::stage`
- `shoaladm/src/deploy/ops.rs::Deployment::stage`

## 176. `iter` (macro), shoal-core/src/server/tables/storage/fs/map.rs:4109:38

Caller: `shoal-core/src/server/tables/storage/fs/map.rs::tests::a_partition_with_a_fields_record_is_replayed_counted_gathered_and_saved`

```rust
   4104             // no chain: a fields record is no fragment
   4105             let usage = map.tablet_usage();
   4106             assert_eq!(usage, map.tablet_usage_by_pass().await.expect("a pass"));
   4107             assert_eq!(usage.bytes.iter().sum::<u64>(), 4300);
   4108             assert_eq!(usage.partitions.iter().sum::<u64>(), 1);
>  4109             assert_eq!(usage.chained.iter().sum::<u64>(), 0);
   4110             // gathered as a chain for both archives, never as a record of its own
   4111             let gathered = map.gather(&HashSet::from([a, b])).await.expect("a gather");
```

The repo's fns named `iter` (3):

- `shoal-core/src/server/tables/persistent.rs::RowSink::iter`
- `shoal-core/src/server/tables/resident.rs::ResidentPartitions::iter`
- `shoal-proto/src/shared/protocol/scan/frames.rs::TabletSet::iter`

## 126. `latest` (method), shoal-model/src/stripe/check.rs:623:69

Caller: `shoal-model/src/stripe/check.rs::StripeChecker::on_fact`

```rust
    618                         && !row.current_labels(staged.pos).contains(&staged.label)
    619                 });
    620                 if excluded {
    621                     return None;
    622                 }
>   623                 let (_, latest) = world.rows[usize::from(stripe.0)].latest();
    624                 Some(Self::violation(
    625                     Property::P16,
```

The repo's fns named `latest` (3):

- `shoal-model/src/stripe/group.rs::EntryGroup::latest`
- `shoal-model/src/stripe/group.rs::StripeGroup::latest`
- `shoal-model/src/stripe/group.rs::PgGroup::latest`

## 125. `reread` (method), shoal-model/src/stripe/actors.rs:1906:34

Caller: `shoal-model/src/stripe/actors.rs::StripeWorld::reader_receive`

```rust
   1901                         } else if !self.reread(op, &mut reader, false) {
   1902                             return;
   1903                         }
   1904                     }
   1905                     ReadStep::Exhausted => {
>  1906                         if !self.reread(op, &mut reader, false) {
   1907                             return;
   1908                         }
```

The repo's fns named `reread` (1):

- `shoal-model/src/stripe/actors.rs::StripeWorld::reread`

## 165. `clone` (method), shoal-loadgen/src/results.rs:982:68

Caller: `shoal-loadgen/src/results.rs::Capture::arm_mut`

```rust
    977         self.arms.push(ArmResult {
    978             id: arm.id.clone(),
    979             workload: arm.workload.name.clone(),
    980             bundle: arm.bundle,
    981             in_flight: arm.in_flight,
>   982             overrides: arm.overrides.as_ref().map(|over| over.name.clone()),
    983             event: arm.event,
    984             runs: Vec::new(),
```

The repo's fns named `clone` (24):

- `shoal-client/src/client/objects.rs::<Objects as Clone>::clone`
- `shoal-client/src/client/scans.rs::<PageReader as Clone>::clone`
- `shoal-client/src/client/scans.rs::<ScanOf as Clone>::clone`
- `shoal-core/src/server/comms.rs::<Comms as Clone>::clone`
- `shoal-core/src/server/control/runtime/channel.rs::<Sender as Clone>::clone`
- `shoal-core/src/server/control/runtime/channel.rs::<WeakSender as Clone>::clone`
- `shoal-core/src/server/control/runtime/watch.rs::<Sender as Clone>::clone`
- `shoal-core/src/server/control/runtime/watch.rs::<Receiver as Clone>::clone`
- `shoal-core/src/server/messages.rs::<LoadedPartitionKinds as Clone>::clone`
- `shoal-core/src/server/peer/listener.rs::<ListenerContext as Clone>::clone`
- `shoal-core/src/server/replication/machine.rs::<GroupMachine as Clone>::clone`
- `shoal-core/src/server/request_body.rs::<RequestBody as Clone>::clone`
- `shoal-core/src/server/shard/objects/archive.rs::<ObjectsBase as Clone>::clone`
- `shoal-core/src/server/shard/objects/mod.rs::<Meta as Clone>::clone`
- `shoal-core/src/server/tables/partitions.rs::<PartitionBytes as Clone>::clone`
- `shoal-loadgen/src/driver.rs::<Work as Clone>::clone`
- `shoal-loadgen/src/driver.rs::<Supplied as Clone>::clone`
- `shoal-loadgen/src/scans.rs::<ScanMember as Clone>::clone`
- `shoal-proto/src/shared/queries/ordered.rs::<OrderedScan as Clone>::clone`
- `shoal-proto/src/shared/queries/scan.rs::<TableScan as Clone>::clone`
- `shoal-proto/src/shared/rearchive.rs::<ArchivedRef as Clone>::clone`
- `shoal-proto/src/shared/row_ref.rs::<RowRef as Clone>::clone`
- `shoal-spike/src/device/io.rs::clone`
- `shoal-spike/src/main.rs::<Loopback as Clone>::clone`

## 155. `pick` (path), shoaladm/src/cluster/stats/view.rs:725:33

Caller: `shoaladm/src/cluster/stats/view.rs::cluster_cells`

```rust
    720     };
    721     // the slowest member's wait
    722     let slowest = |pick: fn(&NodeStats) -> Option<f64>| {
    723         current
    724             .iter()
>   725             .filter_map(|stats| pick(stats))
    726             .reduce(f64::max)
    727             .map_or("-".to_string(), |ms| format!("{ms:.2}"))
```

The repo's fns named `pick` (3):

- `shoal-model/src/stripe/schedule.rs::pick`
- `shoal-spike-scan/src/bin/m24_exit.rs::CellState::pick`
- `shoal-top/src/index.rs::tests::pick`

## 151. `canonical_cut` (macro), shoal-derive/src/traits/db.rs:460:69

Caller: `shoal-derive/src/traits/db.rs::add`

```rust
    455     // build our canonical cut arms
    456     let canonical_cut_arms = schema.tables.iter().map(|table| {
    457         let field_ident = &table.access;
    458         let variant_ident = &table.row;
    459         quote! {
>   460             #table_names_ident::#variant_ident => self.#field_ident.canonical_cut(tablets).await,
    461         }
    462     });
```

The repo's fns named `canonical_cut` (3):

- `shoal-core/src/server/database.rs::ShoalDatabase::canonical_cut`
- `shoal-core/src/server/tables/persistent/sorted.rs::PersistentSortedTable::canonical_cut`
- `shoal-core/src/server/tables/persistent/unsorted.rs::PersistentUnsortedTable::canonical_cut`

## 105. `label` (path), shoal-core/src/server/objects/store/slice/tests.rs:518:29

Caller: `shoal-core/src/server/objects/store/slice/tests.rs::a_previous_state_is_kept_only_when_asked`

```rust
    513         )
    514         .await
    515         .expect("the slice opens");
    516         stage_whole(&slice, label(1), 5, CHUNK).await;
    517         slice.apply(chunk(), label(1)).await.expect("applied");
>   518         stage_whole(&slice, label(2), 6, CHUNK).await;
    519         slice.apply(chunk(), label(2)).await.expect("applied");
    520         assert_eq!(slice.read(chunk(), 0, 10, label(1)).await.expect("read"), ReadAnswer::Label(Some(label(2))));
```

The repo's fns named `label` (37):

- `shoal-bench/src/stale.rs::CodeVerdict::label`
- `shoal-bench/src/stale.rs::EnvVerdict::label`
- `shoal-bench/src/workloads/conf_sweep.rs::Setting::label`
- `shoal-core/src/server/objects/store/cache.rs::tests::label`
- `shoal-core/src/server/objects/store/record.rs::tests::label`
- `shoal-core/src/server/objects/store/slice/tests.rs::label`
- `shoal-core/src/server/shard/objects/erasure/tests.rs::label`
- `shoal-core/src/server/tables/storage/fs/compactor.rs::order_tests::label`
- `shoal-loadgen/src/progress.rs::Phase::label`
- `shoal-model/src/stripe/group.rs::RowState::label`
- `shoal-model/src/stripe/holder.rs::tests::label`
- `shoal-proto/src/shared/placement_state/tests.rs::label`
- `shoal-proto/src/shared/protocol/peer/chunk.rs::Reader::label`
- `shoal-proto/src/shared/protocol/peer/chunk.rs::tests::label`
- `shoal-proto/src/shared/stripes/tests.rs::label`
- `shoal-proto/tests/stripe_model_conformance.rs::label`
- `shoal-spike-bytes/src/record.rs::Record::label`
- `shoal-spike-rows/src/record.rs::Record::label`
- `shoal-spike-rows/src/report.rs::Index::label`
- `shoal-spike-small/src/record.rs::Record::label`
- `shoal-spike-small/src/report.rs::Index::label`
- `shoal-spike-small/src/wire.rs::Cursor::label`
- `shoal-spike/src/device/facts.rs::Facts::label`
- `shoal-spike/src/device/mod.rs::Ctx::label`
- `shoal-spike/src/driver/mod.rs::label`
- and 12 more

## 141. `k` (macro), shoal-spike/src/device/stripes.rs:841:64

Caller: `shoal-spike/src/device/stripes.rs::tests::linearity`

```rust
    836         let mut twice = chunks[layout.k()].clone();
    837         twice[3 * UNIT as usize + 17] ^= 1;
    838         twice[9 * UNIT as usize + 17] ^= 1;
    839         bad[layout.k()] = summary(&twice);
    840         assert!(codec.summaries_match(&bad, &mut scratch, &mut steps), "two flips that cancel are not seen by the summary");
>   841         assert_ne!(crc_table(&twice), crc_table(&chunks[layout.k()]), "but every unit's checksum sees them");
    842     }
    843 
```

The repo's fns named `k` (2):

- `shoal-model/src/stripe/layout.rs::Layout::k`
- `shoal-spike/src/device/stripes.rs::Layout::k`

## 170. `map` (method), shoal-bench/src/explore/index.rs:452:14

Caller: `shoal-bench/src/explore/index.rs::cluster_facts`

```rust
    447         durability: cluster.durability.clone(),
    448         driver: cluster.driver.clone(),
    449         cores: cluster
    450             .cores
    451             .iter()
>   452             .map(|node| NodeCoresLite {
    453                 data: node.data.clone(),
    454                 control: node.control,
```

The repo's fns named `map` (6):

- `shoal-bench/src/render/chart/sweep.rs::<Scale as plotters::coord::ranged1d::Ranged>::map`
- `shoal-core/src/server.rs::ShoalPool::map`
- `shoal-core/src/server/control/plane.rs::ControlHandle::map`
- `shoal-core/src/server/objects/lane/tests.rs::map`
- `shoal-core/src/server/shard/scan.rs::ScanRead::map`
- `shoal-core/src/server/tables/storage/fs/conf.rs::FileSystemTableConf::map`

## 149. `combine` (method), shoal-spike-checksum/src/speed.rs:248:32

Caller: `shoal-spike-checksum/src/speed.rs::combine`

```rust
    243                 ("crc64nvme", CrcMath::crc64nvme()),
    244             ] {
    245                 let mut acc = ring[0].len() as u64;
    246                 let timed = time(ring.len(), 1024, plan.budget, |i| {
    247                     let b = u64::from_le_bytes(ring[i % ring.len()]);
>   248                     acc = math.combine(black_box(acc), b, black_box(len_b));
    249                 });
    250                 black_box(acc);
```

The repo's fns named `combine` (8):

- `shoal-proto/src/shared/checksum.rs::Multiplier::combine`
- `shoal-proto/src/shared/checksum.rs::combine`
- `shoal-spike-checksum/src/speed.rs::combine`
- `shoal-spike-checksum/src/sums.rs::Sum::combine`
- `shoal-spike-checksum/src/sums.rs::<Crc32c as Sum>::combine`
- `shoal-spike-checksum/src/sums.rs::<CrcFast as Sum>::combine`
- `shoal-spike-checksum/src/sums.rs::<Crc32Fast as Sum>::combine`
- `shoal-spike-checksum/src/sums.rs::CrcMath::combine`

## 183. `is_some_and` (macro), shoal/tests/cluster_fixture.rs:26194:18

Caller: `shoal/tests/cluster_fixture.rs::every_root_reports_its_free_bytes`

```rust
  26189         }
  26190         // one filesystem under both, so one device and one size
  26191         assert!(
  26192             roots[0]["device"]
  26193                 .as_str()
> 26194                 .is_some_and(|device| device.contains(':')),
  26195             "{view}"
  26196         );
```

No fn of the repo is named `is_some_and`.

## 133. `released_code` (macro), shoal/tests/intent_log_failure.rs:637:24

Caller: `shoal/tests/intent_log_failure.rs::a_sorted_log_that_fails_an_fdatasync_answers_what_it_cannot_know`

```rust
    632             );
    633             // the sweep answers it with what it cannot know, rather than failing
    634             let released = tables.settle_sorted().await?;
    635             check!(
    636                 released.len() == 1
>   637                     && released_code(&released[0]) == Some(ErrorCode::OutcomeUnknown),
    638                 "the insert behind the failed fdatasync was answered {released:?}"
    639             );
```

The repo's fns named `released_code` (1):

- `shoal/tests/intent_log_failure.rs::released_code`

## 152. `to_string` (macro), shoal-spike-erasure/src/report.rs:219:39

Caller: `shoal-spike-erasure/src/report.rs::by_layout`

```rust
    214     unit: usize,
    215     op: &str,
    216     layouts: &[String],
    217     hot: bool,
    218 ) {
>   219     let mut header = vec!["Candidate".to_string()];
    220     header.extend(layouts.iter().cloned());
    221     // the operation at a layout, where decode-m is resolved against the layout's m
```

No fn of the repo is named `to_string`.

## 119. `iter` (method), shoal-proto/src/shared/protocol/scan/frames.rs:379:14

Caller: `shoal-proto/src/shared/protocol/scan/frames.rs::TabletSet::first`

```rust
    374     }
    375 
    376     /// The set's lowest tablet
    377     #[must_use]
    378     pub fn first(&self) -> Option<u16> {
>   379         self.iter().next()
    380     }
    381 
```

The repo's fns named `iter` (3):

- `shoal-core/src/server/tables/persistent.rs::RowSink::iter`
- `shoal-core/src/server/tables/resident.rs::ResidentPartitions::iter`
- `shoal-proto/src/shared/protocol/scan/frames.rs::TabletSet::iter`

## 122. `apply_quarantine` (method), shoal-core/src/server/shard/repair.rs:1219:28

Caller: `shoal-core/src/server/shard/repair.rs::Shard::handle_quarantine`

```rust
   1214         &mut self,
   1215         group: GroupId,
   1216         action: QuarantineAction,
   1217         reply: Option<oneshot::Sender<Result<(), String>>>,
   1218     ) {
>  1219         let outcome = self.apply_quarantine(group, action).await;
   1220         if let Err(error) = &outcome {
   1221             event!(Level::ERROR, msg = "a quarantine could not be applied", group = %group, ?action, error);
```

The repo's fns named `apply_quarantine` (1):

- `shoal-core/src/server/shard/repair.rs::Shard::apply_quarantine`

## 184. `to_string` (macro), shoal-spike-bytes/src/local.rs:394:48

Caller: `shoal-spike-bytes/src/local.rs::tests::local_nodes_never_share_a_listener_core_or_root`

```rust
    389                 .expect("renders");
    390             let conf: Value = serde_yaml::from_str(&localize(&rendered, node, CONTROL_CORES[place]).expect("localizes"))
    391                 .expect("parses");
    392             // the client and peer listeners bind the interface, the control one the advertised address
    393             let interface = conf["networking"]["interface"].as_str().expect("interface");
>   394             assert_eq!(interface, node.address.to_string());
    395             assert_eq!(conf["cluster"]["advertise"].as_str(), Some(interface));
    396             assert!(seen_addresses.insert(interface.to_string()));
```

No fn of the repo is named `to_string`.

## 117. `filled_before` (method), shoal-core/src/server/tables/persistent/unsorted.rs:1089:24

Caller: `shoal-core/src/server/tables/persistent/unsorted.rs::PersistentUnsortedTable::get`

```rust
   1084                 // we have already read this partition, so it has nothing left to give
   1085                 continue;
   1086             };
   1087             // once the partitions named before this one hold every row this get asked for,
   1088             // nothing this one holds can reach the answer, so it is not worth reading at all
>  1089             if pending.filled_before(rank) {
   1090                 pending.fill(rank, Vec::new());
   1091                 continue;
```

The repo's fns named `filled_before` (1):

- `shoal-core/src/server/tables/persistent.rs::PendingGet::filled_before`

## 179. `std::mem::replace` (path), shoal-proto/src/shared/auth/scram.rs:512:25

Caller: `shoal-proto/src/shared/auth/scram.rs::ScramServer::step`

```rust
    507     /// # Arguments
    508     ///
    509     /// * `input` - The payload of the client's `Auth` frame
    510     pub fn step(&mut self, input: &[u8]) -> Result<ServerStep, AuthError> {
    511         // read whichever message this is, by where the exchange has got to
>   512         match std::mem::replace(&mut self.state, ServerState::Done) {
    513             ServerState::Initial => self.first(input),
    514             ServerState::Challenged {
```

The repo's fns named `replace` (3):

- `shoal-proto/src/shared/objects.rs::ObjectQueries::replace`
- `shoal-proto/src/shared/objects.rs::ObjectOps::replace`
- `shoal-proto/src/shared/objects.rs::<MarkerOps as ObjectOps>::replace`

## 116. `ScanCursor::past` (path), shoal-proto/src/shared/protocol/scan/frames.rs:683:39

Caller: `shoal-proto/src/shared/protocol/scan/frames.rs::read_sections`

```rust
    678         if length > SCAN_MAX_POSITION_BYTES {
    679             return Err(ProtocolError::MalformedScan(
    680                 "a scan's cursor holds a position longer than a frame may carry",
    681             ));
    682         }
>   683         read_cursors.push(ScanCursor::past(le_u64(&raw[..8])));
    684         lengths.push(length);
    685     }
```

The repo's fns named `past` (3):

- `shoal-core/src/server/tables/storage/fs/order_index/tests.rs::Spread::past`
- `shoal-proto/src/shared/protocol/scan/frames.rs::ScanCursor::past`
- `shoal/tests/bounded_records.rs::Latencies::past`

## 140. `next_cancel` (macro), shoal-client/src/client.rs:6741:20

Caller: `shoal-client/src/client.rs::tests::a_dropped_stream_cancels_on_every_connection_that_owes_it`

```rust
   6736         let settled = Uuid::now_v7();
   6737         let waiter = Waiter::written(1, 1, tx);
   6738         waiter.owed.answered(1);
   6739         channel_map.pin().insert(settled, waiter);
   6740         super::cancel_owed(&channel_map, Some(&canceller), settled, None);
>  6741         assert_eq!(next_cancel(&mut first).await, None);
   6742         // and a client built not to cancel only gives the slot back
   6743         let (tx, _rx) = kanal::unbounded_async();
```

The repo's fns named `next_cancel` (1):

- `shoal-client/src/client.rs::tests::next_cancel`

## 174. `with` (macro), shoal-core/src/server/tables/walk.rs:4193:31

Caller: `shoal-core/src/server/tables/walk.rs::capture_tests::an_ended_pages_resident_deque_is_kept_within_its_bounds`

```rust
   4188                 estimate: 1,
   4189             },
   4190         ));
   4191         drop(one);
   4192         assert_eq!(kept().len(), 1);
>  4193         assert!(RESIDENT_POOL.with(|pool| pool.borrow().iter().all(std::collections::VecDeque::is_empty)));
   4194         // a deque past a page's partitions is let go, and a deque taken back is the kept one
   4195         drop(Resident::with_room(RESIDENT_POOL_ENTRIES + 1));
```

The repo's fns named `with` (2):

- `shoal-client/src/client/scans.rs::AskFront::with`
- `shoal-proto/src/shared/aggregates.rs::Aggregates::with`

## 173. `is_none` (macro), shoal-bench/src/workloads/harness/background.rs:1215:33

Caller: `shoal-bench/src/workloads/harness/background.rs::tests::rebalance_capture_records_plan_and_windows`

```rust
   1210                 "nodes": 3, "desired_rf": 3, "active_rf": 3, "write_policy": "quorum",
   1211                 "read_policy": "one", "durability": "durable", "driver": "node", "cores": [],
   1212                 "tables": 1, "tablets": 4096, "emulated": true
   1213             }))
   1214             .expect("an F45 record loads");
>  1215         assert!(older.rebalance.is_none());
   1216     }
   1217 }
```

The repo's fns named `is_none` (2):

- `shoal-proto/src/shared/auth.rs::Credentials::is_none`
- `shoal-proto/src/shared/objects.rs::ChangedUnits::is_none`

## 171. `to_vec` (macro), shoal-core/src/server/tables/storage/fs/tests.rs:1446:69

Caller: `shoal-core/src/server/tables/storage/fs/tests.rs::a_range_scan_returns_only_its_range`

```rust
   1441             fragments: Vec::new(),
   1442             fields: None,
   1443         };
   1444         map.remove_partition(removed, Some(&old));
   1445         // the range's keys alone, ascending
>  1446         assert_eq!(scanned(map.scan_range(low, high)).await, inside.to_vec());
   1447         // and a sub-range of it, a placement group's, holds only its own
   1448         assert_eq!(
```

The repo's fns named `to_vec` (1):

- `shoal-core/src/server/objects/store/cache.rs::CachedRange::to_vec`

## 157. `build` (path), shoal-model/tests/stripe_model.rs:502:24

Caller: `shoal-model/tests/stripe_model.rs::every_s7_schedule_is_saved_and_the_safe_policy_rejects_it`

```rust
    497             .iter()
    498             .find(|(_, schedule)| schedule.name == unsafe_run.name)
    499             .unwrap_or_else(|| panic!("{} is not saved", unsafe_run.name));
    500         assert_eq!(&unsafe_run, file, "{} was not regenerated", unsafe_run.name);
    501         assert_eq!(unsafe_run.s7, number);
>   502         let safe_run = build(StripePolicy::safe());
    503         assert_eq!(
    504             safe_run.expected, None,
```

The repo's fns named `build` (43):

- `examples/bench_dataset/tests/driver_kinds.rs::<Lookup as OperationKind>::build`
- `shoal-bench/src/explore/index.rs::build`
- `shoal-bench/src/render/pages/access.rs::build`
- `shoal-bench/src/render/pages/all_workloads.rs::build`
- `shoal-bench/src/render/pages/attribution.rs::build`
- `shoal-bench/src/render/pages/configuration.rs::build`
- `shoal-bench/src/render/pages/fanout.rs::build`
- `shoal-bench/src/render/pages/grid.rs::build`
- `shoal-bench/src/render/pages/micro.rs::build`
- `shoal-bench/src/render/pages/overview.rs::build`
- `shoal-bench/src/render/pages/row_size.rs::build`
- `shoal-bench/src/render/pages/table_types.rs::build`
- `shoal-bench/src/render/pages/transport.rs::build`
- `shoal-bench/src/run/plan.rs::build`
- `shoal-bench/src/workloads/grid.rs::Payloads::build`
- `shoal-client/src/client/builder.rs::ShoalBuilder::build`
- `shoal-client/src/client/routing.rs::Router::build`
- `shoal-core/src/server/budget.rs::Budget::build`
- `shoal-core/src/server/control/store.rs::tests::<Builder as StoreBuilder>::build`
- `shoal-core/src/server/replication/network.rs::ShardNetwork::build`
- `shoal-core/src/server/tables/storage/fs/stream.rs::StreamWriterBuilder::build`
- `shoal-core/src/server/wal/tests.rs::<SharedBuilder as StoreBuilder>::build`
- `shoal-core/src/server/wal/tests.rs::<DirectBuilder as StoreBuilder>::build`
- `shoal-core/src/server/wal/tests.rs::<VolatileBuilder as StoreBuilder>::build`
- `shoal-derive/src/schema.rs::build`
- and 18 more

## 142. `encode` (macro), shoal-proto/src/shared/ordered.rs:362:46

Caller: `shoal-proto/src/shared/ordered.rs::tests::an_ordered_spec_round_trips_and_refuses_what_cannot_be_right`

```rust
    357         let spec = OrderedSpec {
    358             lower: vec![0, 7, 1],
    359             upper: vec![0, 7, 2],
    360             rows: None,
    361         };
>   362         assert_eq!(OrderedSpec::decode(&spec.encode()), Ok(spec.clone()));
    363         let rows = OrderedSpec {
    364             rows: Some(vec![1, 2, 3]),
```

The repo's fns named `encode` (54):

- `shoal-core/src/server/objects/codec.rs::encode`
- `shoal-core/src/server/objects/store/chunk.rs::ChunkHeader::encode`
- `shoal-core/src/server/replication/snapshot.rs::SnapshotHeader::encode`
- `shoal-core/src/server/tables/storage/fs/index/page.rs::PageBuilder::encode`
- `shoal-core/src/server/tables/walk.rs::Position::encode`
- `shoal-core/src/server/tables/walk/listing.rs::encode`
- `shoal-core/src/server/tables/walk/rows.rs::encode`
- `shoal-core/src/server/wal/mod.rs::Retries::encode`
- `shoal-model/src/stripe/content.rs::encode`
- `shoal-proto/src/shared/ordered.rs::OrderedSpec::encode`
- `shoal-proto/src/shared/placement_state.rs::PlacementCommand::encode`
- `shoal-proto/src/shared/protocol.rs::Header::encode`
- `shoal-proto/src/shared/protocol/handshake.rs::Hello::encode`
- `shoal-proto/src/shared/protocol/handshake.rs::HelloAck::encode`
- `shoal-proto/src/shared/protocol/object.rs::ObjectOp::encode`
- `shoal-proto/src/shared/protocol/object.rs::ObjectAnswer::encode`
- `shoal-proto/src/shared/protocol/peer/control.rs::ControlRequestHead::encode`
- `shoal-proto/src/shared/protocol/peer/control.rs::ControlResponseHead::encode`
- `shoal-proto/src/shared/protocol/peer/forward.rs::ForwardPreamble::encode`
- `shoal-proto/src/shared/protocol/peer/forward.rs::ForwardedPreamble::encode`
- `shoal-proto/src/shared/protocol/peer/forward.rs::PeerCancel::encode`
- `shoal-proto/src/shared/protocol/peer/hello.rs::PeerHello::encode`
- `shoal-proto/src/shared/protocol/peer/hello.rs::PeerHelloAck::encode`
- `shoal-proto/src/shared/protocol/peer/replicate.rs::ReplicateRequestHead::encode`
- `shoal-proto/src/shared/protocol/peer/replicate.rs::ReplicateResponseHead::encode`
- and 29 more

## 144. `at` (path), shoal-bench/src/workloads/stages.rs:394:18

Caller: `shoal-bench/src/workloads/stages.rs::journey`

```rust
    389     let write_completed = at(stamps.write_completed);
    390     let sync_issued = at(stamps.sync_issued);
    391     let sync_completed = at(stamps.sync_completed);
    392     let released = at(stamps.released);
    393     let replied = at(stamps.replied);
>   394     let queued = at(stamps.queued_to_client);
    395     let written = at(stamps.socket_written);
    396     // the moment the durability wait ends is whichever of these a write actually reached,
```

The repo's fns named `at` (21):

- `shoal-bench/src/workloads/grid.rs::Payloads::at`
- `shoal-bench/src/workloads/harness/catchup.rs::tests::at`
- `shoal-bench/src/workloads/harness/keys.rs::Keys::at`
- `shoal-bench/src/workloads/harness/seed.rs::Seeded::at`
- `shoal-core/src/server/link_pace.rs::tests::Recorder::at`
- `shoal-core/src/server/peer/link.rs::Frame::at`
- `shoal-core/src/server/replication/machine.rs::MachineState::at`
- `shoal-core/src/server/replication/snapshot.rs::SnapshotProvenance::at`
- `shoal-core/src/server/shard/restore.rs::RestoreContext::at`
- `shoal-core/src/server/shard/scan.rs::ScanAsk::at`
- `shoal-core/src/server/tables/storage/fs/compactor.rs::cut_run_tests::at`
- `shoal-core/src/server/tables/storage/fs/order_index/delta.rs::DeltaTree::at`
- `shoal-loadgen/src/keys.rs::Keys::at`
- `shoal-loadgen/src/pick.rs::Picker::at`
- `shoal-loadgen/src/seed.rs::Seeded::at`
- `shoal-proto/src/shared/placement_state.rs::PlacementHistory::at`
- `shoal-proto/src/shared/protocol.rs::Header::at`
- `shoal-spike-rows/src/measure/mod.rs::Keys::at`
- `shoal-spike/src/device/stats.rs::at`
- `shoal-top/src/index.rs::OpStats::at`
- `shoal/tests/bounded_records.rs::Latencies::at`

## 124. `current_labels` (method), shoal-model/src/stripe/check.rs:796:22

Caller: `shoal-model/src/stripe/check.rs::StripeChecker::after_step`

```rust
    791                 if slice.gone || !world.disk_of(id).is_some_and(|disk| disk.healthy) {
    792                     continue;
    793                 }
    794                 // a chunk the row's pending bytes fold from into its label is current too
    795                 let held = row
>   796                     .current_labels(pos)
    797                     .into_iter()
    798                     .any(|label| slice.holds(StripeIx(stripe as u8), pos, label));
```

The repo's fns named `current_labels` (2):

- `shoal-model/src/stripe/group.rs::RowState::current_labels`
- `shoal-proto/src/shared/stripes.rs::StripeRow::current_labels`

## 135. `install` (macro), shoal-core/src/server/map.rs:1504:23

Caller: `shoal-core/src/server/map.rs::tests::a_map_cell_installs_newer_maps_and_judges_by_them`

```rust
   1499         // an empty cell trusts anybody, which is the joiner before it has been told anything
   1500         assert_eq!(cell.judge(NodeId::mint(), 1, 1), Verdict::Member);
   1501         assert!(cell.install(Arc::new(TabletMap::from_state(&state, None, &[]))));
   1502         assert_eq!(cell.get().version, 1);
   1503         // the same version again is not installed
>  1504         assert!(!cell.install(Arc::new(TabletMap::from_state(&state, None, &[]))));
   1505         // a member is judged by its record
   1506         assert_eq!(cell.judge(node, 1, 2), Verdict::Member);
```

The repo's fns named `install` (7):

- `shoal-bench/src/workloads/harness/metrics.rs::Meters::install`
- `shoal-client/src/client.rs::TopologyState::install`
- `shoal-core/src/server/map.rs::MapCell::install`
- `shoal-core/src/server/objects/codec.rs::install`
- `shoal-core/src/server/objects/lane.rs::Lanes::install`
- `shoal-top/src/theme.rs::install`
- `shoaladm/src/config.rs::install`

## 101. `TableId::of` (path), shoal/tests/ordered_steps.rs:128:26

Caller: `shoal/tests/ordered_steps.rs::ordered_page`

```rust
    123 /// * `spec` - The page's bounds
    124 /// * `position` - Where the page before it left the range, empty for none
    125 /// * `rows` - The most entries or rows it hands out
    126 fn ordered_page(spec: &OrderedSpec, position: &[u8], rows: u32) -> ScanPage {
    127     let tablet = spec.tablet().expect("its bounds are in a tablet");
>   128     let table = TableId::of("Reading");
    129     let fingerprint = StepDbClient::table_fingerprint_of(table).map(ordered_fingerprint).unwrap_or(0);
    130     ScanPage {
```

The repo's fns named `of` (63):

- `shoal-bench/src/render/chart/micro_scaling.rs::ScalingAxis::of`
- `shoal-bench/src/render/stores.rs::Results::of`
- `shoal-bench/src/render/stores/verdict.rs::Interval::of`
- `shoal-bench/src/workloads/harness/catchup.rs::Sample::of`
- `shoal-bench/src/workloads/harness/object_load.rs::Percentiles::of`
- `shoal-client/src/client/objects.rs::ObjectInfo::of`
- `shoal-client/src/client/scans.rs::AskFront::of`
- `shoal-core/src/server/authorize.rs::Positions::of`
- `shoal-core/src/server/conf.rs::Share::of`
- `shoal-core/src/server/control/backup.rs::BackupRecordFile::of`
- `shoal-core/src/server/control/backup.rs::BackupManifest::of`
- `shoal-core/src/server/control/schema.rs::SchemaRecord::of`
- `shoal-core/src/server/control/schema.rs::SchemaBuild::of`
- `shoal-core/src/server/link_pace.rs::Links::of`
- `shoal-core/src/server/objects/lane.rs::Batched::of`
- `shoal-core/src/server/peer/handshake.rs::Negotiated::of`
- `shoal-core/src/server/replication/lease.rs::Lease::of`
- `shoal-core/src/server/scan_shares.rs::ScanPrincipal::of`
- `shoal-core/src/server/scan_shares.rs::PrincipalHolds::of`
- `shoal-core/src/server/scans.rs::Paces::of`
- `shoal-core/src/server/shard.rs::ObjectCongestion::of`
- `shoal-core/src/server/shard/scan.rs::ScanAsk::of`
- `shoal-core/src/server/tables/persistent.rs::ParkKey::of`
- `shoal-core/src/server/tables/storage/fs/order_index/merge.rs::StepCosts::of`
- `shoal-core/src/server/tables/walk/body.rs::AnswerHolds::of`
- and 38 more

## 134. `name` (macro), shoal-core/src/server/objects/faults.rs:941:58

Caller: `shoal-core/src/server/objects/faults.rs::tests::crash_points_are_named`

```rust
    936 
    937     /// Every crash point's name reads back as the point, and nothing else does
    938     #[test]
    939     fn crash_points_are_named() {
    940         for point in StripeCrashPoint::ALL {
>   941             assert_eq!(StripeCrashPoint::from_name(point.name()), Some(point));
    942         }
    943         assert_eq!(StripeCrashPoint::from_name("nowhere"), None);
```

The repo's fns named `name` (98):

- `examples/bench_dataset/tests/driver_kinds.rs::<Lookup as OperationKind>::name`
- `examples/tmdb_dataset/src/bench.rs::OpKind::name`
- `shoal-bench/src/workloads/cluster_rebalance.rs::RebalanceKind::name`
- `shoal-core/src/server/budget.rs::Budget::name`
- `shoal-core/src/server/control/migrate.rs::MovePhase::name`
- `shoal-core/src/server/control/plan.rs::PlanKind::name`
- `shoal-core/src/server/control/plan.rs::StepState::name`
- `shoal-core/src/server/control/plan.rs::PlanPhase::name`
- `shoal-core/src/server/control/plan.rs::PlanOutcome::name`
- `shoal-core/src/server/control/plane.rs::JoinStatus::name`
- `shoal-core/src/server/control/types.rs::MemberHealth::name`
- `shoal-core/src/server/control/types.rs::MemberPhase::name`
- `shoal-core/src/server/control/types.rs::MemberRole::name`
- `shoal-core/src/server/link_pace.rs::LinkPace::name`
- `shoal-core/src/server/objects/faults.rs::StripeCrashPoint::name`
- `shoal-core/src/server/rehome/mod.rs::CrashPoint::name`
- `shoal-core/src/server/replication/install.rs::CrashPoint::name`
- `shoal-core/src/server/tables/partitions.rs::tests::<TestRow as PartitionKeySupport>::name`
- `shoal-core/src/server/tables/partitions.rs::tests::<SortKeyOnly as PartitionKeySupport>::name`
- `shoal-proto/src/shared/aggregates.rs::AggregateOp::name`
- `shoal-proto/src/shared/aggregates.rs::AggregateFields::name`
- `shoal-proto/src/shared/aggregates.rs::<NoAggregates as AggregateFields>::name`
- `shoal-proto/src/shared/aggregates/tests.rs::<TestFields as AggregateFields>::name`
- `shoal-proto/src/shared/capacity.rs::RootUse::name`
- `shoal-proto/src/shared/dataset.rs::OperationKind::name`
- and 73 more

## 146. `shoal_loadgen::dataset::Dataset::open_described` (path), shoaladm/src/bench/s3.rs:790:56

Caller: `shoaladm/src/bench/s3.rs::tests::a_run_against_local_servers_writes_a_capture`

```rust
    785         args.drop_caches = false;
    786         args.hosts.clear();
    787         args.devices.clear();
    788         args.endpoints = Some(List(vec![store.address.clone()]));
    789         let spec = args.spec().unwrap();
>   790         let dataset = shoal_loadgen::dataset::Dataset::open_described(folder.path()).unwrap();
    791         let dir = tempfile::tempdir().unwrap();
    792         let (tx, mut rx) = tokio::sync::mpsc::channel(4096);
```

The repo's fns named `open_described` (1):

- `shoal-loadgen/src/dataset.rs::Dataset::open_described`

## 104. `Steps::yielding` (path), shoal-core/src/server/tables/walk/reads.rs:1662:32

Caller: `shoal-core/src/server/tables/walk/reads.rs::tests::a_record_in_a_run_is_verified_as_a_lone_read_is`

```rust
   1657             }
   1658             // a scan's page over the three fails naming it, counted once, as a driver's page
   1659             // reading each alone fails
   1660             let failures = map.integrity.checksum_failures.get();
   1661             let scan = page_of(&map, 0, 1000, true)
>  1662                 .finish(Steps::yielding(), None, None)
   1663                 .await
   1664                 .expect_err("a scan's page handed out a corrupt record");
```

The repo's fns named `yielding` (1):

- `shoal-core/src/server/steps.rs::Steps::yielding`

## 139. `used` (macro), shoal/tests/scan_edges.rs:797:23

Caller: `shoal/tests/scan_edges.rs::a_large_partitions_page_waits_its_turn`

```rust
    792     assert_eq!(first_answer.map(|page| page.partitions.len()).map_err(|refusal| refusal.code), Ok(1));
    793     let large_answer = large_page.recv_timeout(Duration::from_secs(30)).expect("the large page was answered");
    794     assert_eq!(large_answer.map(|page| page.partitions.len()).map_err(|refusal| refusal.code), Ok(1));
    795     let budget = pool.scan_budget();
    796     assert!(budget.peak() <= budget.limit());
>   797     assert_eq!(budget.used(), 0);
    798     drop(client);
    799     pool.exit()?;
```

The repo's fns named `used` (3):

- `shoal-core/src/server/budget.rs::Budget::used`
- `shoal-core/src/server/objects/budget.rs::Budget::used`
- `shoal-core/src/server/objects/store/cache.rs::UnitCache::used`

## 136. `fmt` (macro), shoal-spike/src/device/scrub.rs:215:13

Caller: `shoal-spike/src/device/scrub.rs::run`

```rust
    210             ms(&out, "write_p50"),
    211             ms(&out, "write_p99"),
    212             ms(&out, "write_max"),
    213             ms(&out, "read_p50"),
    214             ms(&out, "read_p99"),
>   215             fmt(out.get("busy")),
    216             fmt(out.get("flushes_s")),
    217         ]);
```

The repo's fns named `fmt` (129):

- `shoal-bench/src/registry.rs::<Layer as fmt::Display>::fmt`
- `shoal-bench/src/registry.rs::<BenchId as fmt::Display>::fmt`
- `shoal-client/src/client.rs::<ShoalResponse as std::fmt::Debug>::fmt`
- `shoal-core/src/server/conf.rs::<Share as std::fmt::Display>::fmt`
- `shoal-core/src/server/conf.rs::<LinkSpeed as std::fmt::Display>::fmt`
- `shoal-core/src/server/conf/cluster.rs::<DurationSpec as std::fmt::Display>::fmt`
- `shoal-core/src/server/control/network.rs::<RpcFailure as std::fmt::Display>::fmt`
- `shoal-core/src/server/control/network.rs::<LinkFailed as std::fmt::Display>::fmt`
- `shoal-core/src/server/control/plane.rs::<ProposeError as std::fmt::Display>::fmt`
- `shoal-core/src/server/control/runtime/mod.rs::<GlommioRuntime as std::fmt::Debug>::fmt`
- `shoal-core/src/server/control/runtime/task.rs::<JoinError as fmt::Display>::fmt`
- `shoal-core/src/server/control/runtime/timer.rs::<TimeoutError as fmt::Display>::fmt`
- `shoal-core/src/server/control/types.rs::<MemberRecord as fmt::Display>::fmt`
- `shoal-core/src/server/control/types.rs::<ControlCommand as fmt::Display>::fmt`
- `shoal-core/src/server/errors.rs::<ServerError as std::fmt::Display>::fmt`
- `shoal-core/src/server/errors.rs::<ShoalError as std::fmt::Display>::fmt`
- `shoal-core/src/server/objects/codec.rs::<CodecError as std::fmt::Display>::fmt`
- `shoal-core/src/server/objects/executor.rs::<ObjectStore as std::fmt::Debug>::fmt`
- `shoal-core/src/server/objects/put.rs::<PutFailure as std::fmt::Display>::fmt`
- `shoal-core/src/server/objects/store/mod.rs::<StoreError as std::fmt::Display>::fmt`
- `shoal-core/src/server/replication/network.rs::<RpcFailure as std::fmt::Display>::fmt`
- `shoal-core/src/server/replication/network.rs::<LinkFailed as std::fmt::Display>::fmt`
- `shoal-core/src/server/request_body.rs::<BodyAssembly as std::fmt::Debug>::fmt`
- `shoal-core/src/server/request_body.rs::<RequestBody as std::fmt::Debug>::fmt`
- `shoal-core/src/server/scan_shares.rs::<ScanPrincipal as std::fmt::Display>::fmt`
- and 104 more

## 109. `utils::build_pressured_config` (path), shoal/tests/ordered_index.rs:223:26

Caller: `shoal/tests/ordered_index.rs::writes_keep_the_index_naming_its_live_partitions`

```rust
    218 /// partitions, resident and archived, after the writes and after a clean restart
    219 #[tokio::test]
    220 async fn writes_keep_the_index_naming_its_live_partitions() -> Result<(), TestError> {
    221     // logs rotated every few writes, partitions evicted at every turn, the map paged hard
    222     let temp_dir = utils::test_dir();
>   223     let conf = || utils::build_pressured_config(&temp_dir);
    224     let (client, pool) = utils::start_with_conf::<IndexDb>(conf()).await?;
    225     let mut model = BTreeMap::new();
```

The repo's fns named `build_pressured_config` (1):

- `shoal/tests/utils.rs::build_pressured_config`

## 169. `position` (method), shoal-top/src/index.rs:1432:48

Caller: `shoal-top/src/index.rs::hues`

```rust
   1427                 if let Some(at) = TABLE_ORDER.iter().position(|known| known == kind) {
   1428                     return at as u32;
   1429                 }
   1430                 // an unknown kind is still a kind, so every curve on it shares one slot rather than
   1431                 // taking one each
>  1432                 if let Some(at) = extra.iter().position(|seen| seen.as_deref() == Some(kind)) {
   1433                     return base + at as u32;
   1434                 }
```

The repo's fns named `position` (10):

- `shoal-client/src/client/objects.rs::ObjectFile::position`
- `shoal-proto/src/shared/aggregates.rs::AggregateFields::position`
- `shoal-proto/src/shared/aggregates.rs::<NoAggregates as AggregateFields>::position`
- `shoal-proto/src/shared/aggregates/tests.rs::<TestFields as AggregateFields>::position`
- `shoal-proto/src/shared/objects.rs::ObjectRow::position`
- `shoal-proto/src/shared/protocol/stream.rs::Inbound::position`
- `shoal-proto/src/shared/traits.rs::TableNameSupport::position`
- `shoal-proto/src/shared/traits.rs::BucketNameSupport::position`
- `shoaladm/src/cluster/stats/screen.rs::Screen::position`
- `shoalctl/src/components/tab/query_bar.rs::Wrapper::position`

## 129. `read_alignment` (method), shoal-core/src/server/tables/walk.rs:3468:52

Caller: `shoal-core/src/server/tables/walk.rs::PendingWalk::read_one`

```rust
   3463         entry: &ArchiveEntry,
   3464         page: &mut WalkRows,
   3465         pace: Option<&mut PagePace>,
   3466     ) -> Result<RecordBytes, ServerError> {
   3467         // what it takes of its device, the whole blocks it reads (item 449)
>  3468         let bytes = record_device_bytes(entry, map.read_alignment());
   3469         // a page given up while it waited for its device reads nothing (item 355)
   3470         if let Some(pace) = pace {
```

The repo's fns named `read_alignment` (2):

- `shoal-core/src/server/tables/storage/fs/map.rs::ArchiveMap::read_alignment`
- `shoal-core/src/server/tables/walk.rs::PendingWalk::read_alignment`

## 107. `default_fragment_max_chain` (path), shoal-core/src/server/tables/storage/fs/conf.rs:292:33

Caller: `shoal-core/src/server/tables/storage/fs/conf.rs::<FileSystemThroughputWriterConf as Default>::default`

```rust
    287             write_behind: default_throughput_write_behind(),
    288             archive_pass_bytes: default_archive_pass_bytes(),
    289             archive_pass_interval: default_archive_pass_interval(),
    290             archive_pass_live_percent: default_archive_pass_live_percent(),
    291             fragment_min_bytes: default_fragment_min_bytes(),
>   292             fragment_max_chain: default_fragment_max_chain(),
    293             max_record_bytes: default_max_record_bytes(),
    294         }
```

The repo's fns named `default_fragment_max_chain` (1):

- `shoal-core/src/server/tables/storage/fs/conf.rs::default_fragment_max_chain`

## 154. `to_string` (macro), shoal-spike-checksum/src/report.rs:175:28

Caller: `shoal-spike-checksum/src/report.rs::facts`

```rust
    170             out,
    171             "| {} | {} | {} | {} | {} | {} |",
    172             sum,
    173             first.bits,
    174             if kernels.is_empty() {
>   175                 "not said".to_string()
    176             } else {
    177                 kernels.join("<br>")
```

No fn of the repo is named `to_string`.

## 159. `build` (path), shoal-model/tests/stripe_model.rs:548:20

Caller: `shoal-model/tests/stripe_model.rs::the_rules_as_written_break_and_their_repairs_hold`

```rust
    543                 Some(Property::P11)
    544             } else {
    545                 Some(Property::P13)
    546             }
    547         );
>   548         let safe = build(StripePolicy::safe());
    549         assert_eq!(safe.expected, None, "{setting}'s repair breaks a clause");
    550     }
```

The repo's fns named `build` (43):

- `examples/bench_dataset/tests/driver_kinds.rs::<Lookup as OperationKind>::build`
- `shoal-bench/src/explore/index.rs::build`
- `shoal-bench/src/render/pages/access.rs::build`
- `shoal-bench/src/render/pages/all_workloads.rs::build`
- `shoal-bench/src/render/pages/attribution.rs::build`
- `shoal-bench/src/render/pages/configuration.rs::build`
- `shoal-bench/src/render/pages/fanout.rs::build`
- `shoal-bench/src/render/pages/grid.rs::build`
- `shoal-bench/src/render/pages/micro.rs::build`
- `shoal-bench/src/render/pages/overview.rs::build`
- `shoal-bench/src/render/pages/row_size.rs::build`
- `shoal-bench/src/render/pages/table_types.rs::build`
- `shoal-bench/src/render/pages/transport.rs::build`
- `shoal-bench/src/run/plan.rs::build`
- `shoal-bench/src/workloads/grid.rs::Payloads::build`
- `shoal-client/src/client/builder.rs::ShoalBuilder::build`
- `shoal-client/src/client/routing.rs::Router::build`
- `shoal-core/src/server/budget.rs::Budget::build`
- `shoal-core/src/server/control/store.rs::tests::<Builder as StoreBuilder>::build`
- `shoal-core/src/server/replication/network.rs::ShardNetwork::build`
- `shoal-core/src/server/tables/storage/fs/stream.rs::StreamWriterBuilder::build`
- `shoal-core/src/server/wal/tests.rs::<SharedBuilder as StoreBuilder>::build`
- `shoal-core/src/server/wal/tests.rs::<DirectBuilder as StoreBuilder>::build`
- `shoal-core/src/server/wal/tests.rs::<VolatileBuilder as StoreBuilder>::build`
- `shoal-derive/src/schema.rs::build`
- and 18 more

## 145. `Some` (path), shoal-spike-erasure/src/check.rs:371:9

Caller: `shoal-spike-erasure/src/check.rs::digest`

```rust
    366     let mut stripe = Stripe::new(layout.k, UNIT, shape.count, shape.len, 0xd16e57);
    367     let mut once = || {
    368         code.reseed();
    369         let (data, mut stored) = stripe.encode_refs();
    370         code.encode(&data, &mut stored).ok()?;
>   371         Some(fnv1a(stored.iter().map(|chunk| &**chunk)))
    372     };
    373     let first = once()?;
```

No fn of the repo is named `Some`.

## 166. `map` (method), shoal/tests/tablet_walk.rs:887:70

Caller: `shoal/tests/tablet_walk.rs::the_floor_holds_while_writes_run`

```rust
    882                 }
    883                 let mut answers = client.send(bundle).await?;
    884                 while let Some(answer) = answers.next().await? {
    885                     assert!(answer.error().is_none(), "a write failed");
    886                 }
>   887                 for id in (pages as u64 * 13..pages as u64 * 13 + 3).map(|id| id % 3_000) {
    888                     if deleted.contains_key(&id) {
    889                         continue;
```

The repo's fns named `map` (6):

- `shoal-bench/src/render/chart/sweep.rs::<Scale as plotters::coord::ranged1d::Ranged>::map`
- `shoal-core/src/server.rs::ShoalPool::map`
- `shoal-core/src/server/control/plane.rs::ControlHandle::map`
- `shoal-core/src/server/objects/lane/tests.rs::map`
- `shoal-core/src/server/shard/scan.rs::ScanRead::map`
- `shoal-core/src/server/tables/storage/fs/conf.rs::FileSystemTableConf::map`

## 161. `reply` (path), shoal-core/src/server/objects/serve.rs:561:25

Caller: `shoal-core/src/server/objects/serve.rs::Streams::write`

```rust
    556                         *state = StreamState::Failed;
    557                     }
    558                     // and every piece already queued to this task is refused now
    559                     pieces.close();
    560                     while let Ok(Some((_, _, reply))) = pieces.try_next() {
>   561                         reply(refused(&StoreError::Invalid(
    562                             "an earlier piece of this chunk's stream failed".to_string(),
    563                         )));
```

The repo's fns named `reply` (4):

- `shoal-bench/src/explore/serve.rs::reply`
- `shoal-core/src/server/shard.rs::Shard::reply`
- `shoal-core/src/server/shard.rs::tests::reply`
- `shoal-core/src/server/shard/objects/mod.rs::reply`

## 102. `shape` (path), shoal-spike/src/device/rebuild.rs:291:22

Caller: `shoal-spike/src/device/rebuild.rs::dest_stream`

```rust
    286 /// * `stream` - This stream's number
    287 /// * `streams` - Streams running
    288 /// * `window` - The side's window
    289 /// * `tally` - Where counted bytes go
    290 async fn dest_stream(rig: Rc<Rig>, pace: Pace, stream: usize, streams: usize, window: Window, tally: Rc<Tally>) -> Rebuilt {
>   291     let (depth, _) = shape(pace, rig.rotational);
    292     let mut pacer = Pacer::new(pace, PIECE, rig.fg.gauge.clone());
    293     let codec = rig.codec(Layout::Rs42);
```

The repo's fns named `shape` (1):

- `shoal-spike/src/device/rebuild.rs::shape`

## 178. `std::fs::remove_file` (path), shoal-core/src/server/objects/store/slice/reclaim.rs:500:26

Caller: `shoal-core/src/server/objects/store/slice/reclaim.rs::Slice::free_file`

```rust
    495                     sync_dir(dir).await?;
    496                 }
    497                 self.free.give_back(file_bytes, number);
    498             }
    499             None => {
>   500                 std::fs::remove_file(path).map_err(|error| failed("removing a reclaimed chunk", error))?;
    501                 if let Some(dir) = path.parent() {
    502                     sync_dir(dir).await?;
```

The repo's fns named `remove_file` (1):

- `shoal-core/src/server/tables/storage/fs/order_index/mod.rs::OrderIndex::remove_file`

