# shoal's sample at `dbfb82e25b8143aa8a6e3e8748022c5194990e5f`

Each unit asks where a value goes. An into unit's truth is the repo fn and the param the value becomes there (`<link>@<index>`, `self` being 0 where a fn takes it), `external`, or `none` where the slot holds something computed from it. A returns unit's is `yes` if what the fn returns holds the param's value, else `no`. A param or a return holds the value if it is the value, a borrow of it or of a part, a clone or conversion of it, or a struct, tuple, collection or closure holding it.

## 101 · plain

`shoal-model/src/stripe/actors.rs` line 523, in `shoal-model/src/stripe/actors.rs::StripeWorld::invoke_write`. The value `op`, bound on line 502: `pub(crate) fn invoke_write(&mut self, op: OpId, stripe: StripeIx, units: &[u8]) -> bool {`
Passed to `start_write` (a method call) as its argument 0, of 3 arguments

```text
   519 |         };
   520 |         if !self.ledger.invoke(op, kind, self.step) {
   521 |             return false;
   522 |         }
>  523 |         self.start_write(op, stripe, units.to_vec());
   524 |         true
   525 |     }
   526 | 
```

Fns named `start_write`:
- `shoal-model/src/stripe/actors.rs::StripeWorld::start_write` — 0 `self`, 1 `op`, 2 `stripe`, 3 `units` — `fn start_write(&mut self, op: OpId, stripe: StripeIx, units: Vec<u8>) {`
- `shoal-spike/src/stream/client.rs::start_write` — 0 `conn`, 1 `id`, 2 `frame` — `pub fn start_write(conn: &Conn, id: u64, frame: usize) -> Running {`

## 102 · plain

`shoal-bench/src/workloads/sort_key.rs` line 344, in `shoal-bench/src/workloads/sort_key.rs::<SortKeyArm as Workload>::run`. The value `first`, bound on line 337: `let (partition, first) = placed(index, partitions, access);`
Passed to `sort_key` (a path call) as its argument 0, of 1 arguments

```text
   340 |                             let get = EventGet::new(vec![partition]);
   341 |                             match access {
   342 |                                 Access::Get => get.sort_keys((0..NAMED).map(|at| sort_key((first + at * 127) % ROWS)).collect()),
   343 |                                 Access::Range => get.sort_range(SortRange::new(
>  344 |                                     Bound::Included(sort_key(first)),
   345 |                                     Bound::Excluded(sort_key(first + SPAN)),
   346 |                                 )),
   347 |                                 // a page after its cursor: the key before its first row, or the start
```

Fns named `sort_key`:
- `shoal-bench/src/workloads/schema.rs::sort_key` — 0 `at` — `pub fn sort_key(at: u64) -> String {`
- `shoal-core/src/server/tables/partitions.rs::<tests::RowRef as Keys<'a>>::sort_key` — 0 `self` — `fn sort_key(self) -> &'a str {`
- `shoal-core/src/server/tables/partitions.rs::<tests::RowRef as Keys<'a>>::sort_key#2` — 0 `self` — `fn sort_key(self) -> &'a str {`
- `shoal-core/src/server/tables/partitions.rs::tests::Keys::sort_key` — 0 `self` — `fn sort_key(self) -> &'a str;`
- `shoal-proto/src/shared/queries/sorted.rs::SortedWrite::sort_key` — 0 `self` — `pub fn sort_key(&self) -> T::Sort {`
- `shoal/benches/partitions.rs::sort_key` — 0 `index` — `fn sort_key(index: usize) -> String {`

## 103 · plain

`shoal-core/src/server/shard/objects/reclaim.rs` line 976, in `shoal-core/src/server/shard/objects/reclaim.rs::Reclaimer::commit_entries`. The value `query`, bound on line 964: `let query = if entries.is_empty() {`
Passed to `ask` (a method call) as its argument 0, of 2 arguments

```text
   972 |                 },
   973 |                 row.version,
   974 |             )
   975 |         };
>  976 |         match bucket.meta.ask(query, None).await {
   977 |             MetaAnswer::Written => Ok(true),
   978 |             MetaAnswer::Refused(_) => Ok(false),
   979 |             MetaAnswer::Failed(code, why) => Err(format!("{code}: {why}")),
```

Fns named `ask`:
- `shoal-bench/src/workloads/harness/background.rs::ask` — 0 `admin`, 1 `op`, 2 `kind`, 3 `what` — `fn ask(admin: &AdminSender, op: uuid::Uuid, kind: AdminKind, what: &str) -> Result<(), String> {`
- `shoal-client/src/client/scans.rs::ask` — 0 `client`, 1 `page` — `async fn ask<S: QuerySupport>(client: &Shoal<S>, page: &ScanPage) -> Result<(ScanAnswer, AlignedVec, u32), Errors> {`
- `shoal-core/src/server/control/plane.rs::ControlHandle::ask` — 0 `self`, 1 `build`, 2 `what` — `fn ask<T>( &self, build: impl FnOnce(mpsc::Sender<T>) -> ControlRequest, what: &str, ) -> Result<T, ServerError> {`
- `shoal-core/src/server/objects/executor.rs::ObjectStore::ask` — 0 `self`, 1 `slice`, 2 `op`, 3 `draw` — `async fn ask(&self, slice: SliceId, op: Op, draw: u64) -> Result<Answer, StoreError> {`
- `shoal-core/src/server/shard/objects/mod.rs::Meta::ask` — 0 `self`, 1 `query`, 2 `level` — `async fn ask( &self, query: <D::ClientType as QuerySupport>::QueryKinds, level: Option<ReadLevel>, ) -> MetaAnswer {`
- `shoal-model/src/stripe/world.rs::StripeWorld::ask` — 0 `self`, 1 `slice`, 2 `stripe` — `fn ask(&mut self, slice: SliceId, stripe: StripeIx) -> bool {`
- `shoal-proto/src/shared/scrub.rs::ScrubRequests::ask` — 0 `self`, 1 `kind` — `pub fn ask(&mut self, kind: ScrubKind) -> u64 {`
- `shoal/tests/scan_admission.rs::ask` — 0 `client`, 1 `class` — `async fn ask(client: &Shoal<AdmitDbClient>, class: Option<WalkClass>) -> Result<WalkAnswer, (ErrorCode, String)> {`
- `shoal/tests/scan_frames.rs::ask` — 0 `sock`, 1 `page` — `async fn ask(sock: &mut TcpStream, page: &ScanPage) -> Result<Answered, TestError> {`

## 104 · plain

`shoal/tests/cluster/mod.rs` line 2226, in `shoal/tests/cluster/mod.rs::Cluster::spawn_clone_with`. The value `dir`, bound on line 2217: `) -> Result<Node, FixtureError> {`
Passed to `Node::spawn_with` (a path call) as its argument 3, of 9 arguments

```text
  2222 |         staged.control_port = control_port;
  2223 |         // the clone runs on the original's allocation, so it runs the shard count the
  2224 |         // directory was written by; the two share those cores, which a fencing test can afford
  2225 |         let allocation = self.plan.nodes[id].1.clone();
> 2226 |         let node = Node::spawn_with(
  2227 |             id,
  2228 |             NodeKind::Server,
  2229 |             allocation,
  2230 |             dir,
  2231 |             None,
  2232 |             None,
  2233 |             Some(staged),
  2234 |             None,
  2235 |             overrides,
  2236 |         )?;
  2237 |         Ok(node)
  2238 |     }
  2239 | 
```

Fns named `spawn_with`:
- `shoal/tests/cluster/node.rs::Node::spawn_with` — 0 `id`, 1 `kind`, 2 `allocation`, 3 `dir`, 4 `affinity`, 5 `staged_marker`, 6 `cluster`, 7 `durability`, 8 `overrides` — `pub fn spawn_with( id: usize, kind: NodeKind, allocation: Allocation, dir: &Path, affinity: Option<Vec<usize>>, staged_marker: Option<String>, cluster: Option<S…`

## 105 · plain

`shoal-core/src/server/tables/persistent/sorted.rs` line 1433, in `shoal-core/src/server/tables/persistent/sorted.rs::PersistentSortedTable::get`. The value `pending`, bound on line 1351: `let mut pending = match self`
Passed to `park` (a method call) as its argument 1, of 2 arguments

```text
  1429 |         }
  1430 |         // hold this get until every partition it named has been read
  1431 |         if pending.is_pending() {
  1432 |             // remember what we have found so far for the replay to carry on from
> 1433 |             self.pending_data.park(key, pending);
  1434 |             // we have blocked partitions so return None
  1435 |             return None;
  1436 |         }
```

Fns named `park`:
- `shoal-core/src/server/tables/persistent.rs::ParkedQueries::park` — 0 `self`, 1 `partition_key`, 2 `meta`, 3 `query` — `pub fn park(&mut self, partition_key: u64, meta: &QueryMetadata, query: Q) {`
- `shoal-core/src/server/tables/persistent.rs::PendingGets::park` — 0 `self`, 1 `key`, 2 `pending` — `pub fn park<P: 'static>(&mut self, key: ParkKey, pending: PendingGet<P>) {`

## 106 · plain

`shoal/tests/cluster_fixture.rs` line 22832, in `shoal/tests/cluster_fixture.rs::a_node_under_the_append_reserve_leads_nothing_and_serves`. The value `led_key`, bound on line 22817: `let (led_key, _group) = key_led_by(&mut cluster, "Note", 1, 14_500)?;`
Passed to `write_note` (a path call) as its argument 1, of 3 arguments

```text
 22828 |         }
 22829 |     }
 22830 |     let through_one = cluster.node(1).endpoints.client.to_string();
 22831 |     let through_zero = cluster.node(0).endpoints.client.to_string();
>22832 |     write_note(&through_one, led_key, "before").await?;
 22833 |     wait_note(&through_one, led_key, Some("before"), Duration::from_secs(10)).await?;
 22834 |     assert!(groups_led_by(&mut cluster, 1)? > 0, "node one leads nothing to hand on");
 22835 |     // node one's storage reads 100 MiB free, under the 512 MiB default reserve
```

Fns named `write_note`:
- `shoal/tests/cluster_fixture.rs::write_note` — 0 `addr`, 1 `key`, 2 `text` — `async fn write_note(addr: &str, key: u64, text: &str) -> Result<(), shoal::client::Errors> {`

## 107 · ref-clone

`shoal-proto/src/shared/pool_placement/tests.rs` line 421, in `shoal-proto/src/shared/pool_placement/tests.rs::exceptions_keep_the_domain_rule_and_even_the_fill`. The value `pool`, bound on line 416: `let pool = PoolSpec::new("ssd", Redundancy::Replicas(2)).failure_domain(FailureDomain::Host);`
Passed to `View::new` (a path call) as its argument 2, of 4 arguments

```text
   417 |     let view = View::new(&map, "p", &pool, map.generation);
   418 |     let found = exceptions_for(&view, 3, 1, 0.05, 100_000);
   419 |     let mut balanced = map.clone();
   420 |     balanced.set_exceptions("p", 3, &found);
>  421 |     let after = View::new(&balanced, "p", &pool, balanced.generation);
   422 |     let mut loads: BTreeMap<DeviceId, u64> = BTreeMap::new();
   423 |     for answer in answers(&after, 3, 1) {
   424 |         // still never two slices of one host
```

Fns named `new`:
- `shoal-proto/src/shared/pool_placement.rs::View::new` — 0 `map`, 1 `name`, 2 `pool`, 3 `generation` — `pub fn new(map: &PoolMap, name: &str, pool: &PoolSpec, generation: u64) -> Self {`
- `shoal-spike/src/placement/candidates.rs::View::new` — 0 `shape`, 1 `pool` — `pub fn new(shape: &Shape, pool: &Pool) -> Self {`
- `examples/tmdb_dataset/src/bench.rs::KindStats::new` —  — `fn new() -> Self {`
- `examples/tmdb_dataset/src/bench.rs::Window::new` —  — `fn new() -> Self {`
- `examples/tmdb_dataset/src/load.rs::Pipeline::new` — 0 `queries_tx`, 1 `capacity` — `fn new(queries_tx: ShoalQueryStream<TmdbClient>, capacity: usize) -> Self {`
- `examples/tmdb_dataset/src/walk.rs::PageCheck::new` — 0 `tablet` — `pub fn new(tablet: u16) -> Self {`
- `shoal-bench/src/fingerprint.rs::RealFacts::new` — 0 `root` — `pub fn new<P: Into<PathBuf>>(root: P) -> Self {`
- `shoal-bench/src/model/macro_layer.rs::MacroCaptureV2::new` — 0 `label` — `pub fn new(label: Option<String>) -> Self {`
- `shoal-bench/src/model/micro.rs::MicroCapture::new` — 0 `captured` — `pub fn new<S: Into<String>>(captured: S) -> Self {`
- `shoal-bench/src/model/stages.rs::StageReports::new` — 0 `reports` — `pub fn new(reports: BTreeMap<String, StageReport>) -> Self {`
- `shoal-bench/src/registry.rs::BenchId::new` — 0 `layer`, 1 `id` — `pub fn new<S: Into<String>>(layer: Layer, id: S) -> Self {`
- `shoal-bench/src/render/chart/legend.rs::Entry::new` — 0 `name`, 1 `colour` — `pub fn new<N: Into<String>>(name: N, colour: RGBColor) -> Self {`
- `shoal-bench/src/render/chart/sweep.rs::Scale::new` — 0 `range`, 1 `axis` — `pub(super) fn new(range: std::ops::Range<f64>, axis: Axis) -> Self {`
- `shoal-bench/src/store.rs::Store::new` — 0 `root` — `pub fn new<P: Into<PathBuf>>(root: P) -> Self {`
- `shoal-bench/src/workloads/cluster_background.rs::Background::new` —  — `pub fn new() -> Self {`
- `shoal-bench/src/workloads/cluster_backup.rs::Backup::new` —  — `pub fn new() -> Self {`
- `shoal-bench/src/workloads/cluster_failover.rs::Failover::new` —  — `pub fn new() -> Self {`
- `shoal-bench/src/workloads/cluster_migration.rs::Migration::new` —  — `pub fn new() -> Self {`
- `shoal-bench/src/workloads/cluster_rebalance.rs::Rebalance::new` — 0 `kind` — `pub fn new(kind: RebalanceKind) -> Self {`
- `shoal-bench/src/workloads/encryption.rs::Encryption::new` — 0 `axis`, 1 `wire`, 2 `row_bytes`, 3 `depth`, 4 `clients` — `fn new(axis: Axis, wire: Wire, row_bytes: u64, depth: u32, clients: u32) -> Self {`
- `shoal-bench/src/workloads/harness/keys.rs::Keys::new` — 0 `distribution`, 1 `count`, 2 `seed`, 3 `stream` — `pub fn new(distribution: KeyDistribution, count: u64, seed: u64, stream: &str) -> Self {`
- `shoal-bench/src/workloads/harness/seed.rs::Seeded::new` — 0 `seed` — `pub fn new(seed: u64) -> Self {`
- `shoal-bench/src/workloads/stage_log.rs::StageLog::new` —  — `pub fn new() -> Self {`
- `shoal-bench/src/workloads/stage_log.rs::StageLog::new#2` —  — `pub fn new() -> Self {`
- `shoal-client/src/client.rs::ClientOptions::new` —  — `pub fn new() -> Self {`
- `shoal-client/src/client.rs::Parts::new` — 0 `endpoints`, 1 `options` — `pub(crate) fn new(endpoints: Vec<SocketAddr>, options: ClientOptions) -> Self {`
- `shoal-client/src/client.rs::Shoal::new` — 0 `addr` — `pub async fn new<A: ToSocketAddrs>(addr: A) -> Result<Self, Errors> where for<'a> <<S as QuerySupport>::ResponseKinds as Archive>::Archived: rkyv::bytecheck::Ch…`
- `shoal-client/src/client.rs::ShoalConnectionManager::new` — 0 `endpoints`, 1 `handshake_timeout`, 2 `proxy_tx`, 3 `dead_conns`, 4 `writers`, 5 `peer_max_frame_bytes`, 6 `peer_max_body`, 7 `schema_fingerprint`, 8 `options`, 9 `streams`, 10 `shutting_down` — `pub fn new( endpoints: Vec<SocketAddr>, handshake_timeout: std::time::Duration, proxy_tx: AsyncSender<(u64, Option<NodeId>, OwnedReadHalf)>, dead_conns: &Arc<Ha…`
- `shoal-client/src/client.rs::ShoalResponse::new` — 0 `buff`, 1 `stamps`, 2 `token`, 3 `bundle`, 4 `framing` — `pub(super) fn new( buff: AlignedVec, stamps: ClientStamps, token: Option<SessionToken>, bundle: Uuid, framing: Framing, ) -> Result<Self, Errors> where for<'a> …`
- `shoal-client/src/client.rs::ShoalTcpProxy::new` — 0 `proxy_rx`, 1 `channel_map`, 2 `dead_conns`, 3 `is_shutting_down`, 4 `topology`, 5 `suspects`, 6 `hints`, 7 `streams` — `pub fn new( proxy_rx: AsyncReceiver<(u64, Option<NodeId>, OwnedReadHalf)>, channel_map: &Arc<HashMap<Uuid, Waiter>>, dead_conns: &Arc<HashMap<u64, ()>>, is_shut…`
- …and 259 more named `new`

## 108 · ref-clone

`shoal/tests/cluster_fixture.rs` line 10665, in `shoal/tests/cluster_fixture.rs::retention_and_recovery_memory_are_bounded`. The value `cluster`, bound on line 10641: `let mut cluster = Cluster::builder()`
Passed to `wait_digests_equal` (a path call) as its argument 0, of 4 arguments

```text
 10661 |             })
 10662 |             .await
 10663 |             .map_err(ok)?;
 10664 |     }
>10665 |     wait_digests_equal(&mut cluster, &[0, 1, 2], "Note", Duration::from_secs(30))?;
 10666 |     // node two's data lanes cut both ways - its control lanes stay up, so the control plane is
 10667 |     // not what this measures (item 106) - and the leader written to well past the budget
 10668 |     for (from, to) in [(0, 2), (1, 2), (2, 0), (2, 1)] {
```

Fns named `wait_digests_equal`:
- `shoal/tests/cluster_fixture.rs::wait_digests_equal` — 0 `cluster`, 1 `nodes`, 2 `table`, 3 `within` — `fn wait_digests_equal( cluster: &mut Cluster, nodes: &[usize], table: &str, within: Duration, ) -> Result<serde_json::Value, FixtureError> {`

## 109 · ref-clone

`shoal-core/src/server/shard/objects/mod.rs` line 759, in `shoal-core/src/server/shard/objects/mod.rs::Meta::placement_for`. The value `key`, bound on line 758: `pub(super) async fn placement_for(&self, placement: &place::Placement, key: PgKey) -> PgView {`
Passed to `cached` (a method call) as its argument 0, of 1 arguments

```text
   755 |     ///
   756 |     /// * `placement` - The pool's placement
   757 |     /// * `key` - The placement group
   758 |     pub(super) async fn placement_for(&self, placement: &place::Placement, key: PgKey) -> PgView {
>  759 |         if let Some(view) = self.client.cached(&key) {
   760 |             return view;
   761 |         }
   762 |         if placement.may_have_moved() {
```

Fns named `cached`:
- `shoal-bench/src/registry.rs::Registry::cached` — 0 `store` — `pub fn cached(store: &Store) -> Option<Registry> {`
- `shoal-bench/src/registry/criterion_list.rs::cached` — 0 `store` — `pub fn cached(store: &Store) -> Option<Vec<String>> {`
- `shoal-core/src/server/objects/store/mod.rs::Span::cached` — 0 `parts` — `pub(crate) fn cached(parts: Vec<bytes::Bytes>) -> Self {`
- `shoal-core/src/server/shard/objects/mod.rs::MetaClient::cached` — 0 `self`, 1 `key` — `pub fn cached(&self, key: &PgKey) -> Option<PgView> {`

## 110 · ref-clone

`shoal-spike-small/src/report.rs` line 403, in `shoal-spike-small/src/report.rs::render`. The value `sizes`, bound on line 399: `let sizes = sizes_of(&index, leg);`
Passed to `deep` (a path call) as its argument 2, of 3 arguments

```text
   399 |         let sizes = sizes_of(&index, leg);
   400 |         let caption = format!("{label} Leg `{leg}`.");
   401 |         out.push_str(&format!("## {leg}\n\n"));
   402 |         out.push_str(&depth_one(&index, leg, &sizes).render("Depth 1: a write's latency, µs", &caption));
>  403 |         out.push_str(&deep(&index, leg, &sizes).render("Depth 32: writes a second and the tail", &caption));
   404 |         out.push_str(&parts(&index, leg, &sizes).render("A write's parts: the median, µs", &caption));
   405 |         out.push_str(&syncs(&index, leg, &sizes).render("Syncs a write: the WAL's, every member's, and the holders'", &caption));
   406 |         out.push_str(&devices(&index, leg, &sizes).render("Device bytes written a byte of payload, every host, merges finished", &caption));
```

Fns named `deep`:
- `shoal-spike-small/src/report.rs::deep` — 0 `index`, 1 `leg`, 2 `sizes` — `fn deep(index: &Index, leg: &str, sizes: &[usize]) -> Table {`

## 111 · ref-clone

`shoal/tests/cluster_fixture.rs` line 8045, in `shoal/tests/cluster_fixture.rs::snapshot_has_one_stable_boundary_under_writes`. The value `cluster`, bound on line 8032: `let mut cluster = Cluster::builder()`
Passed to `keys_in_group` (a path call) as its argument 0, of 5 arguments

```text
  8041 |     let client = pinned(&addr0)
  8042 |         .await
  8043 |         .map_err(|error| FixtureError::NotReady(format!("{error:?}")))?;
  8044 |     let (group, _) = group_of(&mut cluster, 0, "Note", 7000)?;
> 8045 |     let keys = keys_in_group(&mut cluster, "Note", &group, 7000, 50)?;
  8046 |     // every write, with the index it committed at: (index, key, text or none for a delete)
  8047 |     let mut history: Vec<(u64, u64, Option<String>)> = Vec::new();
  8048 |     let mut step = |history: &mut Vec<(u64, u64, Option<String>)>,
```

Fns named `keys_in_group`:
- `shoal/tests/cluster_fixture.rs::keys_in_group` — 0 `cluster`, 1 `table`, 2 `group`, 3 `from`, 4 `count` — `fn keys_in_group( cluster: &mut Cluster, table: &str, group: &str, from: u64, count: usize, ) -> Result<Vec<u64>, FixtureError> {`

## 112 · ref-clone

`shoal/tests/devices.rs` line 290, in `shoal/tests/devices.rs::rotational_device_needs_a_journal_device`. The value `dir`, bound on line 276: `let dir = utils::test_dir();`
Passed to `node` (a path call) as its argument 0, of 2 arguments

```text
   286 |         refused_naming(node(&dir, &[spec.clone().slices(2)]), "a disk has one slice");
   287 |         // a journal that is not there, which is never created
   288 |         let missing = journal.path().join("not-mounted");
   289 |         refused_naming(
>  290 |             node(&dir, &[DeviceSpec::new(device.path(), "hdd").journal(&missing)]),
   291 |             "never created",
   292 |         );
   293 |         assert!(!missing.exists(), "the claim created a journal's directory");
```

Fns named `node`:
- `examples/bench_dataset/tests/objects.rs::node` — 0 `dir` — `async fn node(dir: &Path) -> (ShoalPool<Catalog>, Arc<Shoal<CatalogClient>>) {`
- `shoal-core/src/server/objects/executor.rs::ObjectStore::node` — 0 `self` — `pub fn node(&self) -> NodeId {`
- `shoal-core/src/server/peer/link.rs::Link::node#2` — 0 `self` — `pub fn node(&self) -> NodeId {`
- `shoal/tests/cluster/mod.rs::Cluster::node` — 0 `self`, 1 `id` — `pub fn node(&self, id: usize) -> &Node {`
- `shoal/tests/device_store.rs::node` — 0 `dir`, 1 `devices`, 2 `executors`, 3 `tune` — `fn node( dir: &tempfile::TempDir, devices: &[DeviceSpec], executors: usize, tune: impl FnOnce(shoal::server::conf::Conf) -> shoal::server::conf::Conf, ) -> shoa…`
- `shoal/tests/devices.rs::node` — 0 `dir`, 1 `devices` — `fn node( dir: &tempfile::TempDir, devices: &[DeviceSpec], ) -> Result<ShoalPool<plain::Notes>, ServerError> {`
- `shoal/tests/objects.rs::node` —  — `async fn node() -> Result<Node, TestError> {`
- `shoaladm/src/deploy/inventory.rs::Inventory::node` — 0 `self`, 1 `name` — `pub fn node(&self, name: &str) -> color_eyre::Result<Node> {`

## 113 · field

`shoal-client/src/client/scans/cluster/tests.rs` line 931, in `shoal-client/src/client/scans/cluster/tests.rs::an_answer_leaving_out_a_group_it_read_is_dropped`. The value `asks`, bound on line 926: `let asks = state.next_asks(64, now).expect("patient");`
Passed to `take` (a method call) as its argument 0, of 5 arguments

```text
   927 |     let page = page_of(&asks[0]);
   928 |     let mut answer = whole(&routes, &page, 10);
   929 |     answer.reached = Some(tablet_range(tablet).0 + 1);
   930 |     state.judge(&asks[0], &page, &answer, now).expect("no token");
>  931 |     state.take(&asks[0], &answer, &TabletSet::new(), true, now).expect("patient");
   932 |     // the next asks no groups, and its answer reads the tablet naming no group
   933 |     let asks = state.next_asks(64, now).expect("patient");
   934 |     assert!(!asks[0].groups);
```

Fns named `take`:
- `shoal-client/src/client/scans/cluster.rs::ClusterState::take` — 0 `self`, 1 `ask`, 2 `answer`, 3 `finished`, 4 `moved`, 5 `now` — `pub(super) fn take( &mut self, ask: &ClusterAsk, answer: &ScanAnswer, finished: &TabletSet, moved: bool, now: Instant, ) -> Result<(), Errors> {`
- `shoal-core/src/server/budget.rs::Budget::take` — 0 `_`, 1 `bytes` — `fn take(self: &Arc<Self>, bytes: u64) -> Option<Permit> {`
- `shoal-core/src/server/devices/mod.rs::Ceiling::take` — 0 `self`, 1 `bytes` — `pub fn take(&self, bytes: u64) -> Result<(), std::time::Duration> {`
- `shoal-core/src/server/link_pace.rs::tests::Recorder::take` — 0 `self` — `fn take(&self) -> Vec<Asked> {`
- `shoal-core/src/server/objects/serve.rs::Streams::take` — 0 `self`, 1 `slice`, 2 `origin`, 3 `place`, 4 `piece`, 5 `aligned`, 6 `reply` — `pub fn take( &self, slice: Rc<Slice>, origin: u64, place: bool, piece: Piece, aligned: Option<glommio::io::DmaBuffer>, reply: Replier, ) {`
- `shoal-core/src/server/objects/store/free.rs::FreePool::take` — 0 `self`, 1 `length` — `pub fn take(&self, length: u64) -> Option<u64> {`
- `shoal-core/src/server/objects/store/journal.rs::Journal::take` — 0 `self`, 1 `len` — `fn take(&self, len: u64) -> Result<(usize, u64, u64, bool), StoreError> {`
- `shoal-core/src/server/peer/peers.rs::Peers::take` — 0 `self`, 1 `bundle`, 2 `index`, 3 `node` — `pub fn take(&mut self, bundle: Uuid, index: u64, node: NodeId) -> Option<Pending<D>> {`
- `shoal-core/src/server/replication/network.rs::StreamBudget::take` — 0 `self`, 1 `bytes` — `pub fn take(&self, bytes: u64) -> Result<(), Duration> {`
- `shoal-core/src/server/replication/snapshot.rs::SnapshotReader::take` — 0 `self`, 1 `len` — `async fn take(&mut self, len: usize) -> io::Result<Vec<u8>> {`
- `shoal-core/src/server/scans.rs::OwedPage::take` — 0 `count`, 1 `most` — `pub fn take(count: &Arc<AtomicU64>, most: u64) -> Option<Arc<Self>> {`
- `shoal-core/src/server/scans.rs::PagePace::take` — 0 `self`, 1 `bytes` — `pub async fn take(&mut self, bytes: u64) -> bool {`
- `shoal-core/src/server/scans.rs::TablePace::take` — 0 `self`, 1 `bytes`, 2 `time` — `pub fn take(&self, bytes: u64, time: u64) -> Result<(), Duration> {`
- `shoal-core/src/server/shard/objects/erasure.rs::take` — 0 `row`, 1 `position`, 2 `reply` — `pub(super) fn take(row: &StripeRow, position: usize, reply: ChunkReply) -> Taken {`
- `shoal-core/src/server/shard/scan.rs::PageTask::take` — 0 `self`, 1 `page`, 2 `read` — `async fn take(&mut self, page: &mut ScanRead, mut read: WalkPage) -> Result<Option<u64>, Stop> {`
- `shoal-core/src/server/shard/scan.rs::StepTally::take` — 0 `self` — `fn take(&self) -> (u64, u64, u64) {`
- `shoal-core/src/server/steps.rs::Steps::take` — 0 `self`, 1 `bytes` — `pub async fn take(&mut self, bytes: usize) {`
- `shoal-core/src/server/tables/persistent.rs::ParkedQueries::take` — 0 `self`, 1 `partition_key` — `pub fn take(&mut self, partition_key: &u64) -> Option<Vec<(QueryMetadata, Q)>> {`
- `shoal-core/src/server/tables/saved.rs::SavedPositions::take` — 0 `self`, 1 `table`, 2 `tablet`, 3 `stamp`, 4 `start`, 5 `high` — `pub fn take(&mut self, table: u64, tablet: u16, stamp: u64, start: u64, high: u64) -> Option<Saved> {`
- `shoal-core/src/server/tables/saved.rs::take` — 0 `table`, 1 `tablet`, 2 `stamp`, 3 `start`, 4 `high` — `pub fn take(table: u64, tablet: u16, stamp: u64, start: u64, high: u64) -> Option<Saved> {`
- `shoal-core/src/server/tables/storage/fs/compactor.rs::FieldsStretch::take` — 0 `self` — `fn take(&mut self) -> Vec<(ArchiveEntry, rkyv::util::AlignedVec)> {`
- `shoal-core/src/server/tables/walk/reads.rs::PageReads::take` — 0 `self`, 1 `answer` — `fn take(&mut self, answer: Answer) {`
- `shoal-loadgen/src/scans.rs::Queue::take` — 0 `self`, 1 `home`, 2 `live` — `async fn take(&self, home: Option<usize>, live: impl Fn() -> bool) -> Option<Taken> {`
- `shoal-loadgen/src/scans.rs::TabletQueue::take` — 0 `self`, 1 `live` — `async fn take(&self, live: impl Fn() -> bool) -> Option<TabletWalk> {`
- `shoal-proto/src/shared/protocol/object.rs::Cursor::take` — 0 `self`, 1 `len` — `fn take(&mut self, len: usize) -> Result<&[u8], ProtocolError> {`
- `shoal-proto/src/shared/protocol/peer/chunk.rs::Reader::take` — 0 `self`, 1 `len` — `fn take(&mut self, len: usize) -> Result<&'a [u8], ProtocolError> {`
- `shoal-proto/src/shared/scan_lanes.rs::take` — 0 `lanes`, 1 `member`, 2 `prefer`, 3 `fits` — `pub fn take<T: Dealt>( lanes: &mut [VecDeque<T>], member: usize, prefer: Prefer, fits: impl Fn(&T) -> bool, ) -> Option<(T, bool)> {`
- `shoal-proto/src/shared/traits/cover.rs::take` — 0 `input` — `fn take<const N: usize>(input: &mut &[u8]) -> Result<[u8; N], OrderedKeyError> {`
- `shoal-spike-rows/src/measure/mod.rs::Keys::take` — 0 `self`, 1 `kind` — `fn take(&mut self, kind: Kind) -> Option<(usize, Key, u64)> {`
- `shoal-spike-rows/src/measure/rows.rs::take` — 0 `pool`, 1 `count` — `pub(crate) fn take(pool: &mut VecDeque<Key>, count: usize) -> color_eyre::Result<Vec<Key>> {`
- …and 9 more named `take`

## 114 · field

`shoaladm/src/deploy/ops.rs` line 938, in `shoaladm/src/deploy/ops.rs::Deployment::stage`. The value `facts`, bound on line 885: `) -> color_eyre::Result<()> {`
Passed to `install_binary` (a path call) as its argument 3, of 4 arguments

```text
   934 |         ))?;
   935 |         // the program, copied to the login's own temp dir and checked before it replaces anything,
   936 |         // since the node's directory is not the login's to write
   937 |         let partial = self.push_binary(&host, &node.name)?;
>  938 |         install_binary(&host, &partial, &layout.binary(&server), &facts.user)?;
   939 |         // the configuration, which holds a credential and so is the node's alone
   940 |         let conf = render::render(&self.inventory, node, entry, passwords)?;
   941 |         host.write(&layout.conf(), conf.as_bytes(), 0o600, Some(&facts.user))?;
```

Fns named `install_binary`:
- `shoaladm/src/deploy/ops.rs::install_binary` — 0 `host`, 1 `partial`, 2 `binary`, 3 `user` — `pub(super) fn install_binary( host: &Host, partial: &str, binary: &str, user: &str, ) -> color_eyre::Result<()> {`

## 115 · field

`shoal-proto/src/shared/protocol/scan/token.rs` line 246, in `shoal-proto/src/shared/protocol/scan/token.rs::ScanToken::decode`. The value `covered`, bound on line 240: `let (covered, check) = bytes.split_at(bytes.len() - TOKEN_CHECK_LEN);`
Passed to `ReadLevel::from_byte` (a path call) as its argument 0, of 1 arguments

```text
   242 |             return Err(TokenError::Damaged("its check does not hold"));
   243 |         }
   244 |         let kind = ScanTarget::from_byte(covered[5])
   245 |             .map_err(|_| TokenError::Damaged("it names a target this build does not read"))?;
>  246 |         let level = ReadLevel::from_byte(covered[6])
   247 |             .map_err(|_| TokenError::Damaged("it names a level this build does not read"))?;
   248 |         let body = ScanBody::from_byte(covered[7])
   249 |             .map_err(|_| TokenError::Damaged("it names a body this build does not read"))?;
```

Fns named `from_byte`:
- `shoal-proto/src/shared/protocol/read.rs::ReadLevel::from_byte` — 0 `raw` — `pub const fn from_byte(raw: u8) -> Result<Option<Self>, ProtocolError> {`
- `shoal-core/src/server/stage_profile.rs::StageDurability::from_byte` — 0 `raw` — `pub fn from_byte(raw: u8) -> Self {`
- `shoal-core/src/server/stage_profile.rs::StageOp::from_byte` — 0 `raw` — `pub fn from_byte(raw: u8) -> Self {`
- `shoal-core/src/server/wal/frame.rs::FrameKind::from_byte` — 0 `raw` — `fn from_byte(raw: u8) -> Option<Self> {`
- `shoal-proto/src/shared/aggregates.rs::AggregateOp::from_byte` — 0 `raw` — `pub const fn from_byte(raw: u8) -> Result<Self, ProtocolError> {`
- `shoal-proto/src/shared/protocol.rs::MessageType::from_byte` — 0 `raw` — `pub const fn from_byte(raw: u8) -> Result<Self, ProtocolError> {`
- `shoal-proto/src/shared/protocol/auth.rs::AuthMechanism::from_byte` — 0 `raw` — `pub const fn from_byte(raw: u8) -> Result<Self, ProtocolError> {`
- `shoal-proto/src/shared/protocol/auth.rs::AuthStatus::from_byte` — 0 `raw` — `pub const fn from_byte(raw: u8) -> Result<Self, ProtocolError> {`
- `shoal-proto/src/shared/protocol/handshake.rs::RefusalReason::from_byte` — 0 `raw` — `pub const fn from_byte(raw: u8) -> Self {`
- `shoal-proto/src/shared/protocol/object.rs::ObjectOpKind::from_byte` — 0 `raw` — `pub const fn from_byte(raw: u8) -> Result<Self, ProtocolError> {`
- `shoal-proto/src/shared/protocol/object.rs::ObjectOutcome::from_byte` — 0 `raw` — `pub const fn from_byte(raw: u8) -> Result<Self, ProtocolError> {`
- `shoal-proto/src/shared/protocol/peer/chunk.rs::ChunkKind::from_byte` — 0 `raw` — `pub const fn from_byte(raw: u8) -> Result<Self, ProtocolError> {`
- `shoal-proto/src/shared/protocol/peer/chunk.rs::StoreCode::from_byte` — 0 `raw` — `pub const fn from_byte(raw: u8) -> Result<Self, ProtocolError> {`
- `shoal-proto/src/shared/protocol/peer/control.rs::ControlKind::from_byte` — 0 `raw` — `pub const fn from_byte(raw: u8) -> Result<Self, ProtocolError> {`
- `shoal-proto/src/shared/protocol/peer/control.rs::ControlStatus::from_byte` — 0 `raw` — `pub const fn from_byte(raw: u8) -> Self {`
- `shoal-proto/src/shared/protocol/peer/forward.rs::ForwardedKind::from_byte` — 0 `raw` — `pub const fn from_byte(raw: u8) -> Result<Self, ProtocolError> {`
- `shoal-proto/src/shared/protocol/peer/mod.rs::Lane::from_byte` — 0 `raw` — `pub const fn from_byte(raw: u8) -> Result<Self, ProtocolError> {`
- `shoal-proto/src/shared/protocol/peer/mod.rs::PeerRefusal::from_byte` — 0 `raw` — `pub const fn from_byte(raw: u8) -> Self {`
- `shoal-proto/src/shared/protocol/peer/replicate.rs::ReplicateKind::from_byte` — 0 `raw` — `pub const fn from_byte(raw: u8) -> Result<Self, ProtocolError> {`
- `shoal-proto/src/shared/protocol/peer/replicate.rs::ReplicateStatus::from_byte` — 0 `raw` — `pub const fn from_byte(raw: u8) -> Self {`
- `shoal-proto/src/shared/protocol/peer/snapshot.rs::SnapshotStatus::from_byte` — 0 `raw` — `pub const fn from_byte(raw: u8) -> Self {`
- `shoal-proto/src/shared/protocol/scan/frames.rs::ScanBody::from_byte` — 0 `raw` — `pub const fn from_byte(raw: u8) -> Result<Self, ProtocolError> {`
- `shoal-proto/src/shared/protocol/scan/frames.rs::ScanEnded::from_byte` — 0 `raw` — `pub const fn from_byte(raw: u8) -> Result<Self, ProtocolError> {`
- `shoal-proto/src/shared/protocol/scan/frames.rs::ScanTarget::from_byte` — 0 `raw` — `pub const fn from_byte(raw: u8) -> Result<Self, ProtocolError> {`
- `shoal-proto/src/shared/scrub.rs::ScrubKind::from_byte` — 0 `byte` — `pub const fn from_byte(byte: u8) -> Option<Self> {`
- `shoal-spike-small/src/wire.rs::Kind::from_byte` — 0 `byte` — `pub fn from_byte(byte: u8) -> Option<Kind> {`
- `shoal-spike/src/stream/wire.rs::Kind::from_byte` — 0 `byte` — `pub fn from_byte(byte: u8) -> Option<Kind> {`
- `shoal-spike/src/stream/wire.rs::Route::from_byte` — 0 `byte` — `pub fn from_byte(byte: u8) -> Route {`

## 116 · field

`shoal-spike-checksum/src/speed.rs` line 230, in `shoal-spike-checksum/src/speed.rs::combine`. The value `plan`, bound on line 213: `pub fn combine(plan: &Plan) -> Vec<CombineCell> {`
Passed to `time` (a path call) as its argument 2, of 4 arguments

```text
   226 |                     continue;
   227 |                 }
   228 |                 // a chain of combines, each fed the last one's output
   229 |                 let mut acc = digest(0);
>  230 |                 let timed = time(ring.len(), 1024, plan.budget, |i| {
   231 |                     acc = sum
   232 |                         .combine(black_box(acc), digest(i), black_box(len_b))
   233 |                         .expect("it combined once");
   234 |                 });
   235 |                 black_box(acc);
   236 |                 // nanoseconds a combine
   237 |                 let ns = timed.elapsed.as_secs_f64() * 1e9 / timed.calls as f64;
```

Fns named `time`:
- `shoal-spike-checksum/src/speed.rs::time` — 0 `rows`, 1 `batch`, 2 `budget`, 3 `f` — `fn time<F: FnMut(usize)>(rows: usize, batch: u64, budget: Duration, mut f: F) -> Timed {`
- `shoal-spike-erasure/src/speed.rs::time` — 0 `rows`, 1 `budget`, 2 `f` — `fn time<F: FnMut(usize) -> Result<bool, String>>( rows: usize, budget: Duration, mut f: F, ) -> Result<Timed, String> {`
- `shoal-spike/src/device/codec.rs::time` — 0 `timed`, 1 `op` — `async fn time<F: AsyncFnMut(usize)>(timed: Duration, mut op: F) -> (usize, f64) {`
- `shoal-spike/src/driver/make.rs::time` — 0 `rows`, 1 `batch`, 2 `budget`, 3 `f` — `fn time<F: FnMut(usize)>(rows: usize, batch: u64, budget: Duration, mut f: F) -> Timed {`
- `shoal-spike/src/figures.rs::time` — 0 `calls`, 1 `rounds`, 2 `call` — `fn time(calls: u64, rounds: usize, mut call: impl FnMut(u64)) -> Vec<f64> {`

## 117 · field

`shoal-spike-erasure/src/record.rs` line 226, in `shoal-spike-erasure/src/record.rs::SpeedCell::median`. The value `self`, bound on line 225: `pub fn median(&self) -> Option<f64> {`
Passed to `median` (a path call) as its argument 0, of 1 arguments

```text
   222 | 
   223 | impl SpeedCell {
   224 |     /// The median of the measurements, if there were any
   225 |     pub fn median(&self) -> Option<f64> {
>  226 |         median(&self.gib_per_sec)
   227 |     }
   228 | 
   229 |     /// The median microseconds a call, if there were any
```

Fns named `median`:
- `shoal-spike-checksum/src/record.rs::median` — 0 `values` — `pub fn median(values: &[f64]) -> Option<f64> {`
- `shoal-spike-erasure/src/record.rs::SpeedCell::median` — 0 `self` — `pub fn median(&self) -> Option<f64> {`
- `shoal-spike-erasure/src/record.rs::median` — 0 `values` — `pub fn median(values: &[f64]) -> Option<f64> {`
- `shoal-spike-scan/src/exit.rs::median` — 0 `values` — `pub fn median(mut values: Vec<u64>) -> u64 {`
- `shoal-spike/src/figures.rs::median` — 0 `rounds` — `fn median(rounds: &[f64]) -> f64 {`
- `shoal/tests/scan_cpu.rs::median` — 0 `pool`, 1 `client`, 2 `way`, 3 `runs` — `async fn median<'a>( pool: &ShoalPool<ExecDb>, client: &'a Shoal<ExecDbClient>, way: &Way<'a>, runs: usize, ) -> Result<(Cost, u64), TestError> {`

## 118 · field

`shoal-loadgen/src/scans.rs` line 2325, in `shoal-loadgen/src/scans.rs::tests::a_shed_dealt_tablet_goes_back_to_the_lane_that_shed_it`. The value `taken`, bound on line 2320: `let taken = queue.take(Some(1), || true).await.expect("member 1 takes member 0's tablet");`
Passed to `put_back` (a method call) as its argument 2, of 3 arguments

```text
  2321 |         assert!(taken.from_another);
  2322 |         let mut walk = taken.walk;
  2323 |         walk.after = Some(77);
  2324 |         walk.floor = Some(9);
> 2325 |         queue.put_back(1, walk, taken.holders);
  2326 |         // back in member 1's lane, where its own streams take it, asked of it first again
  2327 |         let again = queue.take(Some(1), || true).await.expect("its lane holds it");
  2328 |         assert!(!again.from_another);
```

Fns named `put_back`:
- `shoal-client/src/client/scans/cluster.rs::ClusterState::put_back` — 0 `self`, 1 `at`, 2 `now` — `fn put_back(&mut self, at: usize, now: Instant) -> Result<(), Errors> {`
- `shoal-core/src/server/shard/outbox.rs::Outbox::put_back` — 0 `self`, 1 `stream` — `pub fn put_back(&mut self, stream: OutStream<T>) -> Option<OutStream<T>> {`
- `shoal-loadgen/src/scans.rs::Queue::put_back` — 0 `self`, 1 `asked`, 2 `walk`, 3 `holders` — `fn put_back(&self, asked: usize, walk: TabletWalk, holders: Vec<Holder>) {`
- `shoal-loadgen/src/scans.rs::TabletQueue::put_back` — 0 `self`, 1 `walk` — `fn put_back(&self, walk: TabletWalk) {`

## 119 · struct

`shoal/tests/shared_flush.rs` line 148, in `shoal/tests/shared_flush.rs::Logged::make`. The value `table`, bound on line 147: `let table = format!("0 {} log-writes {data_loop} {log_loop}", DATA_BYTES / 512);`
Passed to `sudo` (a path call) as its argument 0, of 1 arguments

```text
   144 |         let data_loop = sudo(&["losetup", "--find", "--show", &data.to_string_lossy()]).expect("a data loop");
   145 |         let log_loop = sudo(&["losetup", "--find", "--show", &log.to_string_lossy()]).expect("a log loop");
   146 |         let name = format!("shoal-flush-{}-{filesystem}", std::process::id());
   147 |         let table = format!("0 {} log-writes {data_loop} {log_loop}", DATA_BYTES / 512);
>  148 |         sudo(&["dmsetup", "create", &name, "--table", &table]).expect("the log-writes target");
   149 |         let mapped = format!("/dev/mapper/{name}");
   150 |         // no discards, so the replay starts from zeros and writes alone
   151 |         match filesystem {
```

Fns named `sudo`:
- `shoal/tests/kernel_faults.rs::sudo` — 0 `args` — `fn sudo(args: &[&str]) -> Option<String> {`
- `shoal/tests/shared_flush.rs::sudo` — 0 `args` — `fn sudo(args: &[&str]) -> Option<String> {`

## 120 · struct

`shoal-core/src/server/shard/repair.rs` line 931, in `shoal-core/src/server/shard/repair.rs::drive_group_inner`. The value `context`, bound on line 883: `) -> Result<RepairPhase, String> {`
Passed to `quarantine` (a method call) as its argument 1, of 2 arguments

```text
   926 |     // the judgement, and the quarantines it names
   927 |     let verdict = judge(&context.members, &scrub, context.source);
   928 |     for (member, reason) in &verdict.quarantine {
   929 |         event!(Level::WARN, msg = "quarantining a copy", op = %context.op, group = %context.group, member = %member, reason = reason.as_str());
   930 |         context
>  931 |             .quarantine(
   932 |                 *member,
   933 |                 QuarantineAction::Set(Quarantine {
   934 |                     reason: *reason,
   935 |                     at: scrub.boundary,
   936 |                     op: context.op,
   937 |                 }),
   938 |             )
   939 |             .await?;
   940 |     }
   941 |     let reports: Vec<(ShardAddr, Result<DigestSummary, String>)> = scrub
```

Fns named `quarantine`:
- `shoal-core/src/server/objects/store/slice.rs::Slice::quarantine#2` — 0 `self`, 1 `id`, 2 `at`, 3 `units`, 4 `found_by` — `pub(crate) async fn quarantine( &self, id: &ChunkId, at: Option<Label>, units: &[u32], found_by: &str, ) -> Result<bool, StoreError> {`
- `shoal-core/src/server/replication/network.rs::ShardPeer::quarantine` — 0 `self`, 1 `group`, 2 `action`, 3 `deadline` — `pub async fn quarantine( &self, group: GroupId, action: Vec<u8>, deadline: Duration, ) -> Result<Vec<u8>, RpcFailure> {`
- `shoal-core/src/server/shard/repair.rs::DriverContext::quarantine` — 0 `self`, 1 `member`, 2 `action` — `async fn quarantine(&self, member: ShardAddr, action: QuarantineAction) -> Result<(), String> {`
- `shoal-core/src/server/shard/restore.rs::RestoreContext::quarantine` — 0 `self`, 1 `member`, 2 `action` — `async fn quarantine(&self, member: ShardAddr, action: QuarantineAction) -> Result<(), String> {`

## 121 · struct

`shoal-spike/src/device/report.rs` line 464, in `shoal-spike/src/device/report.rs::journal`. The value `cell`, bound on line 462: `let cell = format!("record={record} stagers={stagers}");`
Passed to `ratio` (a path call) as its argument 4, of 5 arguments

```text
   460 |     for record in ["4K", "16K", "64K"] {
   461 |         for stagers in [6, 64] {
   462 |             let cell = format!("record={record} stagers={stagers}");
   463 |             let appended = ratio(groups, leg, "journal", (&cell, "appended/each", "records_s"), (&cell, "written-ahead/each", "records_s"));
>  464 |             let allocated = ratio(groups, leg, "journal", (&cell, "allocated/each", "records_s"), (&cell, "written-ahead/each", "records_s"));
   465 |             if appended.is_none() {
   466 |                 continue;
   467 |             }
```

Fns named `ratio`:
- `shoal-spike-bytes/src/report.rs::ratio` — 0 `top`, 1 `bottom` — `fn ratio(top: &Rounds, bottom: &Rounds) -> Option<Interval> {`
- `shoal-spike-rows/src/report.rs::ratio` — 0 `top`, 1 `bottom` — `fn ratio(top: &Rounds, bottom: &Rounds) -> Option<Interval> {`
- `shoal-spike/src/device/report.rs::ratio` — 0 `groups`, 1 `leg`, 2 `measurement`, 3 `top`, 4 `bottom` — `pub fn ratio( groups: &Groups, leg: &str, measurement: &str, top: (&str, &str, &str), bottom: (&str, &str, &str), ) -> Option<Interval> {`
- `shoal-spike/src/stream/report.rs::Index::ratio` — 0 `self`, 1 `leg`, 2 `section`, 3 `cell`, 4 `side`, 5 `under`, 6 `figure` — `fn ratio( &self, leg: &str, section: &str, cell: &str, side: &str, under: &str, figure: &str, ) -> Option<Interval> {`

## 122 · struct

`shoal-core/src/server/control/plane.rs` line 4930, in `shoal-core/src/server/control/plane.rs::Core::check_devices`. The value `seq`, bound on line 4845: `) {`
Passed to `propose_detached` (a method call) as its argument 0, of 1 arguments

```text
  4926 |         if reported == committed || self.devices_reported.get(&node) == Some(&reported) {
  4927 |             return;
  4928 |         }
  4929 |         self.devices_reported.insert(node, reported.clone());
> 4930 |         self.propose_detached(ControlCommand::ReportDevices {
  4931 |             node,
  4932 |             incarnation,
  4933 |             seq,
  4934 |             failed: reported.failed,
  4935 |             empty: reported.empty,
  4936 |         });
  4937 |     }
  4938 | 
  4939 |     /// The tables and buckets the cluster serves, which an admin kind names one by
```

Fns named `propose_detached`:
- `shoal-core/src/server/control/plane.rs::Core::propose_detached` — 0 `self`, 1 `command` — `fn propose_detached(&self, command: ControlCommand) {`

## 123 · struct

`shoal-spike-bytes/src/report.rs` line 538, in `shoal-spike-bytes/src/report.rs::neighbour`. The value `alone`, bound on line 526: `let alone = index.rounds(leg, &cell, "alone", "paced:small_get:p99_ms");`
Passed to `row` (a method call) as its argument 0, of 1 arguments

```text
   534 |                 .and_then(|(get, put)| {
   535 |                     let sums: Vec<f64> = get.iter().map(|(r, v)| v + put.get(r).copied().unwrap_or(0.0)).collect();
   536 |                     Interval::of(&sums)
   537 |                 });
>  538 |             table.row(vec![
   539 |                 size_name(size),
   540 |                 side.to_string(),
   541 |                 show(index.interval(leg, &cell, side, "paced:small_get:p99_ms"), 1.0),
   542 |                 show(index.interval(leg, &cell, side, "paced:small_get:worst_second_p99_ms"), 1.0),
   543 |                 show(index.interval(leg, &cell, side, "paced:small_put:p99_ms"), 1.0),
   544 |                 show(index.interval(leg, &cell, side, "paced:small_put:worst_second_p99_ms"), 1.0),
   545 |                 alone.and_then(|alone| ratio(beside, alone)).map_or_else(|| "–".to_string(), |r| r.show()),
   546 |                 show(failed, 1.0),
   547 |             ]);
   548 |         }
   549 |     }
   550 |     if table.is_empty() {
```

Fns named `row`:
- `shoal-bench/src/compare/macro_layer.rs::row` — 0 `metric`, 1 `higher_is_better`, 2 `baseline`, 3 `run`, 4 `baseline_interval`, 5 `run_interval` — `fn row( metric: &str, higher_is_better: bool, baseline: f64, run: f64, baseline_interval: Option<(f64, f64)>, run_interval: Option<(f64, f64)>, ) -> MacroRow {`
- `shoal-bench/src/render/chart/micro_delta.rs::tests::row` — 0 `name`, 1 `pct`, 2 `band` — `fn row(name: &str, pct: f64, band: f64) -> MicroRow {`
- `shoal-core/src/server/shard/objects/erasure/tests.rs::row` — 0 `width`, 1 `length`, 2 `at` — `fn row(width: usize, length: u64, at: Label) -> StripeRow {`
- `shoal-core/src/server/shard/objects/mod.rs::Meta::row` — 0 `self`, 1 `key`, 2 `level` — `async fn row( &self, key: u64, level: Option<ReadLevel>, ) -> Result<Option<ObjectRow>, (ErrorCode, String)> {`
- `shoal-proto/src/shared/queries/scan.rs::ShqlAggregate::row` — 0 `self`, 1 `total` — `pub fn row(&self, total: &Partial) -> Vec<String> {`
- `shoal-proto/src/shared/queries/scan.rs::ShqlList::row` — 0 `object` — `pub fn row(object: &crate::shared::listing::ListedObject) -> Vec<String> {`
- `shoal-spike-bytes/src/table.rs::Table::row` — 0 `self`, 1 `cells` — `pub fn row(&mut self, cells: Vec<String>) {`
- `shoal-spike-erasure/src/buffers.rs::Cut::row` — 0 `self`, 1 `data`, 2 `stored`, 3 `row` — `pub fn row<'a>( &self, data: &'a mut [u8], stored: &'a mut [u8], row: usize, ) -> (Vec<&'a mut [u8]>, Vec<&'a mut [u8]>) {`
- `shoal-spike-rows/src/table.rs::Table::row` — 0 `self`, 1 `cells` — `pub fn row(&mut self, cells: Vec<String>) {`
- `shoal-spike-small/src/paths.rs::row` — 0 `shared`, 1 `state`, 2 `tag` — `async fn row(shared: Arc<Shared>, state: Arc<tokio::sync::Mutex<KeyState>>, tag: u64) -> Outcome {`
- `shoal-spike-small/src/shape.rs::row` — 0 `key`, 1 `seed`, 2 `size` — `pub fn row(key: u64, seed: u64, size: usize) -> StripeRow {`
- `shoal-spike-small/src/table.rs::Table::row` — 0 `self`, 1 `cells` — `pub fn row(&mut self, cells: Vec<String>) {`
- `shoal-spike/src/device/table.rs::Table::row` — 0 `self`, 1 `cells` — `pub fn row(&mut self, cells: Vec<String>) {`
- `shoal/benches/partitions.rs::row` — 0 `index` — `fn row(index: usize) -> TitleByKeyword {`
- `shoal/benches/wire.rs::row` — 0 `index` — `fn row(index: usize) -> TitleByKeyword {`
- `shoaladm/src/deploy/ops.rs::tests::row` — 0 `node`, 1 `health` — `fn row(node: NodeId, health: &str) -> MemberRow {`
- `shoaladm/src/deploy/rebuild.rs::tests::row` — 0 `node`, 1 `health`, 2 `phase` — `fn row(node: &str, health: &str, phase: &str) -> MemberRow {`
- `shoaladm/src/deploy/upgrade.rs::tests::row` — 0 `node`, 1 `health` — `fn row(node: &str, health: &str) -> MemberRow {`

## 124 · struct

`shoal-core/src/server/shard/objects/mod.rs` line 856, in `shoal-core/src/server/shard/objects/mod.rs::Meta::mark_missed`. The value `consumer`, bound on line 855: `) -> Result<Marking, (ErrorCode, String)> {`
Passed to `hold_row` (a method call) as its argument 0, of 1 arguments

```text
   852 |         owner: u64,
   853 |         positions: &[usize],
   854 |         epoch: u64,
   855 |     ) -> Result<Marking, (ErrorCode, String)> {
>  856 |         let _held = self.client.hold_row((consumer, object, stripe)).await;
   857 |         self.commit_marks(consumer, object, stripe, width, length, owner, positions, epoch)
   858 |             .await
   859 |     }
```

Fns named `hold_row`:
- `shoal-core/src/server/shard/objects/mod.rs::MetaClient::hold_row` — 0 `self`, 1 `key` — `pub async fn hold_row(&self, key: StripeOf) -> RowHeld {`

## 125 · through

`shoal-core/src/server/tables/storage/fs/map.rs` line 1453, in `shoal-core/src/server/tables/storage/fs/map.rs::ArchiveMap::set_partition`. The value `entry`, bound on line 1450: `pub fn set_partition(&self, id: u64, entry: ArchiveEntry, old: Option<&ChainEntry>) {`
Passed to `apply_change` (a method call) as its argument 2, of 3 arguments

```text
  1449 |     /// * `old` - What the map held for it before
  1450 |     pub fn set_partition(&self, id: u64, entry: ArchiveEntry, old: Option<&ChainEntry>) {
  1451 |         debug_assert_eq!(id, entry.key, "an entry is set under its own key");
  1452 |         // a whole record is a chain of one
> 1453 |         self.apply_change(id, old, Change::Set(ChainEntry::single(entry)));
  1454 |     }
  1455 | 
  1456 |     /// Set a partition's whole chain: its base record and the fragments written over it
```

Fns named `apply_change`:
- `shoal-core/src/server/tables/storage/fs/map.rs::ArchiveMap::apply_change` — 0 `self`, 1 `key`, 2 `old`, 3 `change` — `fn apply_change(&self, key: u64, old: Option<&ChainEntry>, change: Change) {`

## 126 · through

`shoal/tests/scan_pages.rs` line 254, in `shoal/tests/scan_pages.rs::Scan::page`. The value `asked`, bound on line 250: `let asked = self.frame();`
Passed to `scan_page` (a method call) as its argument 0, of 1 arguments

```text
   249 |     fn page(&mut self, pool: &ShoalPool<PageDb>) -> Paged {
   250 |         let asked = self.frame();
   251 |         asked.encode(1 << 20).expect("a frame a client may send");
   252 |         assert_eq!(asked.refusal(), None);
   253 |         let read = pool
>  254 |             .scan_page(ScanAsk::of_page(&asked))
   255 |             .expect("a shard answered")
   256 |             .expect("the page was read");
   257 |         self.took(&asked, &read);
```

Fns named `scan_page`:
- `shoal-core/src/server.rs::ShoalPool::scan_page` — 0 `self`, 1 `ask` — `pub fn scan_page( &self, ask: shard::scan::ScanAsk, ) -> Result<Result<shard::scan::ScanRead, shard::walk::WalkRefusal>, ServerError> {`
- `shoal/tests/bounded_records.rs::scan_page` — 0 `pool`, 1 `doc` — `fn scan_page(pool: &ShoalPool<PiecesDb>, doc: &str) -> WalkPage {`
- `shoal/tests/scan_edges.rs::scan_page` — 0 `pool`, 1 `tablet`, 2 `after` — `fn scan_page(pool: &ShoalPool<EdgeDb>, tablet: u16, after: Option<u64>) -> Result<WalkPage, WalkRefusal> {`

## 127 · through

`shoal/tests/cluster_fixture.rs` line 4505, in `shoal/tests/cluster_fixture.rs::duplicate_node_identity_is_fenced`. The value `cluster`, bound on line 4466: `let mut cluster = Cluster::builder()`
Passed to `Cluster::wait_failure` (a path call) as its argument 0, of 2 arguments

```text
  4501 |     // the clone's own start counted, so its next run is later than the original's, and wins
  4502 |     let mut clone = cluster.spawn_clone(1, copy.path())?;
  4503 |     clone.wait_ready(Duration::from_secs(60))?;
  4504 |     assert_eq!(clone.endpoints.incarnation, Some(incarnation + 2));
> 4505 |     let fenced = Cluster::wait_failure(cluster.node(1), Duration::from_secs(60))
  4506 |         .expect("the original kept running");
  4507 |     assert!(
  4508 |         fenced.contains("fenced") || fenced.contains("incarnation"),
```

Fns named `wait_failure`:
- `shoal/tests/cluster/mod.rs::Cluster::wait_failure` — 0 `node`, 1 `timeout` — `pub fn wait_failure(node: &Node, timeout: Duration) -> Option<String> {`

## 128 · through

`shoaladm/src/bench/s3.rs` line 772, in `shoaladm/src/bench/s3.rs::tests::a_run_against_local_servers_writes_a_capture`. The value `credentials`, bound on line 768: `let credentials = Credentials {`
Passed to `LocalStore::start` (a path call) as its argument 0, of 1 arguments

```text
   768 |         let credentials = Credentials {
   769 |             access_key: "bench".to_string(),
   770 |             secret_key: "a secret of the test's".to_string(),
   771 |         };
>  772 |         let store = LocalStore::start(Arc::new(Signer::new(credentials.clone(), "us-east-1"))).await;
   773 |         let other = LocalStore::start(Arc::new(Signer::new(credentials.clone(), "us-east-1"))).await;
   774 |         // a dataset of one bucket, and the run's flags over two endpoints of one store
   775 |         let folder = tempfile::tempdir().unwrap();
```

Fns named `start`:
- `shoal-loadgen/src/objects/s3_local.rs::LocalStore::start` — 0 `signer` — `pub async fn start(signer: Arc<Signer>) -> LocalStore {`
- `shoal-bench/src/workloads/harness.rs::start` — 0 `conf`, 1 `runtime`, 2 `addr` — `fn start( conf: Option<shoal::Conf>, runtime: &tokio::runtime::Runtime, addr: &str, ) -> Result<Option<ShoalPool<Bench>>> {`
- `shoal-client/src/client.rs::ShoalTcpProxy::start` — 0 `self` — `pub async fn start(self) where for<'a> <R as Archive>::Archived: rkyv::bytecheck::CheckBytes< Strategy< rkyv::validation::Validator< rkyv::validation::archive::…`
- `shoal-client/src/client.rs::TcpProxy::start` — 0 `self` — `pub async fn start(mut self) -> Result<(), Errors> {`
- `shoal-client/src/client/scans.rs::ScanBuilder::start` — 0 `self` — `pub async fn start(self) -> Result<Scan<'a, S, T>, Errors> {`
- `shoal-client/src/client/scans/ordered.rs::OrderedBuilder::start` — 0 `self` — `pub async fn start(self) -> Result<OrderedStream<'a, S, T>, Errors> {`
- `shoal-core/src/server.rs::ShoalPool::start` — 0 `conf` — `pub fn start(mut conf: Conf) -> Result<Self, ServerError> where for<'a> <<<S as ShoalDatabase>::ClientType as QuerySupport>::QueryKinds as Archive>::Archived: C…`
- `shoal-core/src/server/control/plane.rs::ControlPlane::start` — 0 `placement`, 1 `identity`, 2 `conf`, 3 `client`, 4 `shards`, 5 `physical`, 6 `schema`, 7 `tls`, 8 `devices` — `pub fn start( placement: ControlPlacement, identity: Identity, conf: &Conf, client: String, shards: usize, physical: usize, schema: SchemaBuild, tls: PeerTlsHol…`
- `shoal-core/src/server/objects/executor.rs::ObjectStore::start` — 0 `plan` — `pub fn start(plan: ObjectPlan) -> Result<ObjectStore, ServerError> {`
- `shoal-core/src/server/objects/lane.rs::Lanes::start` — 0 `plan`, 1 `streams`, 2 `budget`, 3 `inflight`, 4 `background`, 5 `applies` — `pub fn start( plan: Option<LanePlan>, streams: Streams, budget: Arc<Budget>, inflight: Arc<InFlight>, background: Option<glommio::TaskQueueHandle>, applies: Opt…`
- `shoal-core/src/server/objects/put.rs::start` — 0 `store`, 1 `plan`, 2 `bytes` — `pub fn start( store: &ObjectStore, plan: PutPlan, bytes: kanal::AsyncReceiver<Vec<u8>>, ) -> kanal::AsyncReceiver<Result<PutDone, PutFailure>> {`
- `shoal-core/src/server/objects/store/applier.rs::Applier::start` — 0 `slice`, 1 `queue` — `pub fn start(slice: &Rc<Slice>, queue: Option<TaskQueueHandle>) -> Self {`
- `shoal-core/src/server/objects/store/sync.rs::Committer::start` — 0 `file` — `pub fn start(file: Rc<DmaFile>) -> Rc<Committer> {`
- `shoal-core/src/server/shard/objects/mod.rs::MetaClient::start` — 0 `self` — `fn start(&self) -> Running {`
- `shoal-core/src/server/step_clock.rs::CaptureClock::start` —  — `pub fn start() -> Self {`
- `shoal-core/src/server/step_clock.rs::StepClock::start` —  — `pub fn start() -> Self {`
- `shoal-core/src/server/tables/partitions.rs::SeekBytes::start#2` — 0 `self` — `fn start(&self) -> Option<&ValidatedArchive<S, AlignedVec>> {`
- `shoal-core/src/server/tables/storage/fs/compactor.rs::FileSystemCompactor::start` — 0 `self` — `pub async fn start(mut self) -> Result<(), ServerError> where <T as Archive>::Archived: rkyv::Deserialize<T, Strategy<Pool, rkyv::rancor::Error>>, for<'a> <T as…`
- `shoal-core/src/server/tables/storage/fs/loader.rs::FsLoader::start` — 0 `self` — `pub async fn start(mut self) -> Result<(), ServerError> {`
- `shoal-core/src/server/tables/storage/fs/order_index/delta.rs::DeltaTree::start` — 0 `self` — `pub fn start(&self) -> Cursor {`
- `shoal-loadgen/src/driver.rs::ArmClock::start` — 0 `until` — `pub fn start(until: Duration) -> Arc<Self> {`
- `shoal-spike-bytes/src/local.rs::start` — 0 `host`, 1 `node`, 2 `binary` — `fn start(host: &Host, node: &Node, binary: &str) -> color_eyre::Result<()> {`
- `shoal-spike-small/src/holder/journal.rs::Committer::start` — 0 `file` — `pub fn start(file: Rc<DmaFile>) -> Rc<Committer> {`
- `shoal-spike-small/src/local.rs::start` — 0 `host`, 1 `node`, 2 `binary` — `fn start(host: &Host, node: &Node, binary: &str) -> color_eyre::Result<()> {`
- `shoal-spike/src/device/foreground.rs::Fg::start` — 0 `self`, 1 `window`, 2 `seed` — `pub fn start(&self, window: Window, seed: u64) -> Running {`
- `shoal-spike/src/device/journal.rs::Committer::start` — 0 `file` — `pub fn start(file: Rc<DmaFile>) -> Rc<Committer> {`
- `shoal-spike/src/device/short.rs::Flush::start` — 0 `file` — `fn start(file: Rc<DmaFile>) -> Rc<Flush> {`
- `shoal-spike/src/stream/client.rs::Rt::start` — 0 `cpu`, 1 `name` — `pub fn start(cpu: usize, name: &str) -> Rt {`
- `shoal-spike/src/stream/server.rs::start` — 0 `conf` — `pub fn start(conf: &ServerConf) -> Vec<ExecutorJoinHandle<()>> {`
- `shoal-top/src/web.rs::start` — 0 `canvas_id` — `pub async fn start(canvas_id: String) -> Result<(), JsValue> {`
- …and 17 more named `start`

## 129 · through

`shoal-core/src/server/tables/storage/fs/map.rs` line 3343, in `shoal-core/src/server/tables/storage/fs/map.rs::tests::an_archive_written_since_the_last_commit_is_known_after_a_restart`. The value `fragmented`, bound on line 3329: `let (kept, fragmented, deleted) = (Uuid::new_v4(), Uuid::new_v4(), Uuid::new_v4());`
Passed to `framed` (a path call) as its argument 0, of 1 arguments

```text
  3339 |             // the log as the compactor writes it: entries, a chain, a repoint, then the delete
  3340 |             let mut log = Vec::new();
  3341 |             log.extend_from_slice(&framed(&MapIntent::Entry(at(1 << 52, kept, 64))));
  3342 |             log.extend_from_slice(&framed(&MapIntent::Entry(at(2 << 52, deleted, 64))));
> 3343 |             log.extend_from_slice(&framed(&MapIntent::of_chain(&ChainEntry {
  3344 |                 base: at(3 << 52, kept, 1024),
  3345 |                 pieces: Vec::new(),
  3346 |                 fragments: vec![at(3 << 52, fragmented, 64)],
  3347 |                 fields: None,
  3348 |             })));
  3349 |             log.extend_from_slice(&framed(&MapIntent::Entry(at(2 << 52, kept, 2048))));
  3350 |             log.extend_from_slice(&framed(&MapIntent::DeleteArchive(deleted)));
  3351 |             let map = ArchiveMap::new("Shard-0", "T", &conf).await.expect("a map");
```

Fns named `framed`:
- `shoal-core/src/server/objects/range.rs::tests::framed` — 0 `bytes` — `fn framed(bytes: &[u8]) -> ChunkBytes {`
- `shoal-core/src/server/tables/storage/fs/map.rs::tests::framed` — 0 `intent` — `fn framed(intent: &MapIntent) -> Vec<u8> {`
- `shoal/tests/cancel.rs::framed` — 0 `id`, 1 `queries` — `fn framed(id: Uuid, queries: Vec<<TestDbClient as QuerySupport>::QueryKinds>) -> Vec<u8> {`

## 130 · through

`shoal-bench/src/render/arms.rs` line 74, in `shoal-bench/src/render/arms.rs::Arm::width_label`. The value `self`, bound on line 71: `pub fn width_label(&self) -> String {`
Passed to `crate::fmt::bytes` (a path call) as its argument 0, of 1 arguments

```text
    70 |     /// mean alone would make a mixture look like a fixed width run that happened to land there.
    71 |     pub fn width_label(&self) -> String {
    72 |         match self.row_profile() {
    73 |             Some(profile) => profile.to_string(),
>   74 |             None => crate::fmt::bytes(self.row_bytes()),
    75 |         }
    76 |     }
    77 | 
```

Fns named `bytes`:
- `shoal-bench/src/fmt.rs::bytes` — 0 `bytes` — `pub fn bytes(bytes: u64) -> String {`
- `shoal-core/src/server/budget.rs::Permit::bytes#2` — 0 `self` — `pub fn bytes(&self) -> u64 {`
- `shoal-core/src/server/conf.rs::LinkSpeed::bytes` — 0 `self` — `pub const fn bytes(self) -> u64 {`
- `shoal-core/src/server/memory.rs::EvictionList::bytes#2` — 0 `self` — `pub fn bytes(&self) -> usize {`
- `shoal-core/src/server/objects/codec/tests.rs::SplitMix64::bytes` — 0 `self`, 1 `len` — `fn bytes(&mut self, len: usize) -> Vec<u8> {`
- `shoal-core/src/server/objects/lane/tests.rs::bytes` — 0 `len` — `fn bytes(len: usize) -> Vec<u8> {`
- `shoal-core/src/server/objects/store/slice.rs::Staged::bytes` — 0 `self` — `fn bytes(&self) -> u64 {`
- `shoal-core/src/server/objects/store/slice/tests.rs::bytes` — 0 `seed`, 1 `len` — `fn bytes(seed: u8, len: usize) -> Vec<u8> {`
- `shoal-core/src/server/tables/saved.rs::Saved::bytes` — 0 `self` — `pub fn bytes(&self) -> usize {`
- `shoal-core/src/server/tables/storage/fs/index/bloom.rs::Bloom::bytes` — 0 `self` — `pub fn bytes(&self) -> usize {`
- `shoal-core/src/server/tables/storage/fs/index/cache.rs::PageCache::bytes` — 0 `self` — `pub fn bytes(&self) -> usize {`
- `shoal-core/src/server/tables/storage/fs/map.rs::ChainEntry::bytes` — 0 `self` — `pub fn bytes(&self) -> u64 {`
- `shoal-core/src/server/tables/walk.rs::Captured::bytes` — 0 `self` — `pub fn bytes(&self) -> u64 {`
- `shoal-core/src/server/tables/walk.rs::batch_tests::bytes` — 0 `len` — `fn bytes(len: usize) -> AlignedVec {`
- `shoal-core/src/server/tables/walk/ordered.rs::OrderedChunks::bytes#2` — 0 `self` — `pub fn bytes(&self) -> u64 {`
- `shoal-core/src/server/tables/walk/reads.rs::Issue::bytes` — 0 `self`, 1 `entries`, 2 `alignment` — `fn bytes(&self, entries: &[ArchiveEntry], alignment: u64) -> u64 {`
- `shoal-core/src/server/wal/memory.rs::MemoryWal::bytes` — 0 `self` — `pub fn bytes(&self) -> usize {`
- `shoal-core/src/server/wal/mod.rs::GroupStore::bytes` — 0 `self` — `pub fn bytes(&self) -> usize {`
- `shoal-proto/src/shared/stripes.rs::PendingBytes::bytes` — 0 `self` — `pub fn bytes(&self) -> usize {`
- `shoal-spike-checksum/src/sums.rs::Digest::bytes#2` — 0 `self` — `pub fn bytes(&self) -> &[u8] {`
- `shoal-spike-rows/src/report.rs::bytes` — 0 `size` — `fn bytes(size: usize) -> String {`
- `shoal-spike/src/placement/poolmap.rs::PoolMapFrame::bytes` — 0 `self` — `pub fn bytes(&self) -> Vec<u8> {`
- `shoal-spike/src/store.rs::bytes` — 0 `seed`, 1 `len` — `fn bytes(seed: u64, len: usize) -> Vec<u8> {`
- `shoal/tests/device_store.rs::bytes` — 0 `seed`, 1 `len` — `fn bytes(seed: u8, len: usize) -> Vec<u8> {`
- `shoal/tests/fields_records.rs::bytes` — 0 `len`, 1 `seed` — `fn bytes(len: usize, seed: u64) -> Vec<u8> {`
- `shoal/tests/listings.rs::bytes` — 0 `len`, 1 `seed` — `fn bytes(len: usize, seed: u64) -> Vec<u8> {`
- `shoal/tests/objects.rs::bytes` — 0 `len`, 1 `seed` — `fn bytes(len: usize, seed: u8) -> Vec<u8> {`
- `shoal/tests/shared_flush.rs::bytes` — 0 `seed`, 1 `len` — `fn bytes(seed: u64, len: usize) -> Vec<u8> {`
- `shoaladm/src/bench/store.rs::bytes` — 0 `bytes` — `fn bytes(bytes: u64) -> String {`
- `shoaladm/src/cluster/model.rs::bytes` — 0 `bytes` — `pub(crate) fn bytes(bytes: u64) -> String {`

## 131 · computed

`shoal-bench/src/compare/macro_layer.rs` line 427, in `shoal-bench/src/compare/macro_layer.rs::compare_one`. The value `op`, bound on line 419: `for op in ops {`
Passed to `row` (a path call) as its argument 5, of 6 arguments

```text
   423 |                 (baseline.stat_ns(op, metric), run.stat_ns(op, metric))
   424 |             else {
   425 |                 continue;
   426 |             };
>  427 |             rows.push(row(
   428 |                 &format!("{id}/{op}/{metric}"),
   429 |                 false,
   430 |                 before as f64,
   431 |                 after as f64,
   432 |                 baseline
   433 |                     .stat_interval_ns(op, metric)
   434 |                     .map(|(low, high)| (low as f64, high as f64)),
   435 |                 run.stat_interval_ns(op, metric)
   436 |                     .map(|(low, high)| (low as f64, high as f64)),
   437 |             ));
   438 |         }
   439 |     }
   440 |     rows
```

Fns named `row`:
- `shoal-bench/src/compare/macro_layer.rs::row` — 0 `metric`, 1 `higher_is_better`, 2 `baseline`, 3 `run`, 4 `baseline_interval`, 5 `run_interval` — `fn row( metric: &str, higher_is_better: bool, baseline: f64, run: f64, baseline_interval: Option<(f64, f64)>, run_interval: Option<(f64, f64)>, ) -> MacroRow {`
- `shoal-bench/src/render/chart/micro_delta.rs::tests::row` — 0 `name`, 1 `pct`, 2 `band` — `fn row(name: &str, pct: f64, band: f64) -> MicroRow {`
- `shoal-core/src/server/shard/objects/erasure/tests.rs::row` — 0 `width`, 1 `length`, 2 `at` — `fn row(width: usize, length: u64, at: Label) -> StripeRow {`
- `shoal-core/src/server/shard/objects/mod.rs::Meta::row` — 0 `self`, 1 `key`, 2 `level` — `async fn row( &self, key: u64, level: Option<ReadLevel>, ) -> Result<Option<ObjectRow>, (ErrorCode, String)> {`
- `shoal-proto/src/shared/queries/scan.rs::ShqlAggregate::row` — 0 `self`, 1 `total` — `pub fn row(&self, total: &Partial) -> Vec<String> {`
- `shoal-proto/src/shared/queries/scan.rs::ShqlList::row` — 0 `object` — `pub fn row(object: &crate::shared::listing::ListedObject) -> Vec<String> {`
- `shoal-spike-bytes/src/table.rs::Table::row` — 0 `self`, 1 `cells` — `pub fn row(&mut self, cells: Vec<String>) {`
- `shoal-spike-erasure/src/buffers.rs::Cut::row` — 0 `self`, 1 `data`, 2 `stored`, 3 `row` — `pub fn row<'a>( &self, data: &'a mut [u8], stored: &'a mut [u8], row: usize, ) -> (Vec<&'a mut [u8]>, Vec<&'a mut [u8]>) {`
- `shoal-spike-rows/src/table.rs::Table::row` — 0 `self`, 1 `cells` — `pub fn row(&mut self, cells: Vec<String>) {`
- `shoal-spike-small/src/paths.rs::row` — 0 `shared`, 1 `state`, 2 `tag` — `async fn row(shared: Arc<Shared>, state: Arc<tokio::sync::Mutex<KeyState>>, tag: u64) -> Outcome {`
- `shoal-spike-small/src/shape.rs::row` — 0 `key`, 1 `seed`, 2 `size` — `pub fn row(key: u64, seed: u64, size: usize) -> StripeRow {`
- `shoal-spike-small/src/table.rs::Table::row` — 0 `self`, 1 `cells` — `pub fn row(&mut self, cells: Vec<String>) {`
- `shoal-spike/src/device/table.rs::Table::row` — 0 `self`, 1 `cells` — `pub fn row(&mut self, cells: Vec<String>) {`
- `shoal/benches/partitions.rs::row` — 0 `index` — `fn row(index: usize) -> TitleByKeyword {`
- `shoal/benches/wire.rs::row` — 0 `index` — `fn row(index: usize) -> TitleByKeyword {`
- `shoaladm/src/deploy/ops.rs::tests::row` — 0 `node`, 1 `health` — `fn row(node: NodeId, health: &str) -> MemberRow {`
- `shoaladm/src/deploy/rebuild.rs::tests::row` — 0 `node`, 1 `health`, 2 `phase` — `fn row(node: &str, health: &str, phase: &str) -> MemberRow {`
- `shoaladm/src/deploy/upgrade.rs::tests::row` — 0 `node`, 1 `health` — `fn row(node: &str, health: &str) -> MemberRow {`

## 132 · computed

`shoal/tests/cluster_fixture.rs` line 27897, in `shoal/tests/cluster_fixture.rs::stale_stager_cannot_commit`. The value `cluster`, bound on line 27873: `let mut cluster =`
Passed to `object_eventually` (a path call) as its argument 0, of 3 arguments

```text
 27893 |     assert!(writer.await.unwrap_or(false), "the held write was never acknowledged");
 27894 |     cluster.node_mut(0).command("HOLD_STAGER 0")?;
 27895 |     let expected = laid(&laid(&base, 150_000, &racing), 100_000, &held);
 27896 |     for node in 0..3 {
>27897 |         let (_, read) = object_eventually(addr(&cluster, node), "stale.bin", Duration::from_secs(30)).await?;
 27898 |         assert!(read == expected, "node {node} read a stale commit's bytes");
 27899 |     }
 27900 |     // the refused try's stages are dropped once refused, and nothing is left undecided
```

Fns named `object_eventually`:
- `shoal/tests/cluster_fixture.rs::object_eventually` — 0 `addr`, 1 `path`, 2 `wait` — `async fn object_eventually( addr: impl ToString, path: &str, wait: Duration, ) -> Result<(shoal::client::objects::ObjectInfo, Vec<u8>), FixtureError> {`

## 133 · computed

`shoal-spike/src/device/short.rs` line 490, in `shoal-spike/src/device/short.rs::run_side`. The value `devices`, bound on line 398: `) -> SideOut {`
Passed to `delta` (a method call) as its argument 0, of 1 arguments

```text
   486 |     }
   487 |     let refill_ms = refilling.elapsed().as_secs_f64() * 1e3;
   488 |     let exec_ns = sys::thread_cpu_ns() - thread_before;
   489 |     let drain_ms = drain(&dir);
>  490 |     let delta = before.delta(&devices.snap());
   491 |     // the refill and the flush stopped once counted
   492 |     if let Some(pool) = &pool {
   493 |         pool.kick.borrow_mut().take();
```

Fns named `delta`:
- `shoal-proto/src/shared/protocol/stats.rs::WriteCounters::delta` — 0 `self`, 1 `prev` — `pub fn delta(&self, prev: &WriteCounters) -> Option<WriteCounters> {`
- `shoal-spike-bytes/src/cluster.rs::Lab::delta` — 0 `self`, 1 `before`, 2 `after` — `pub fn delta(&self, before: &Counters, after: &Counters) -> CounterDelta {`
- `shoal-spike-rows/src/cluster.rs::Lab::delta` — 0 `self`, 1 `before`, 2 `after` — `pub fn delta(&self, before: &Counters, after: &Counters) -> CounterDelta {`
- `shoal-spike-small/src/cluster.rs::Lab::delta` — 0 `self`, 1 `before`, 2 `after` — `pub fn delta(&self, before: &Counters, after: &Counters) -> CounterDelta {`
- `shoal-spike/src/device/counters.rs::Snap::delta` — 0 `self`, 1 `later` — `pub fn delta(&self, later: &Snap) -> Delta {`
- `shoaladm/src/bench/devices.rs::delta` — 0 `host`, 1 `before`, 2 `after` — `pub fn delta(host: &HostRoots, before: &Snapshot, after: &Snapshot) -> HostDevices {`

## 134 · computed

`shoal-core/src/server/peer/listener.rs` line 708, in `shoal-core/src/server/peer/listener.rs::peer_tx_relay`. The value `archived`, bound on line 661: `let Reply {`
Passed to `codec::header_at` (a path call) as its argument 2, of 4 arguments

```text
   704 |             // the token a write minted rides the answer head, since the payload is sealed
   705 |             token,
   706 |         }
   707 |         .encode();
>  708 |         let header = match codec::header_at(
   709 |             negotiated.version,
   710 |             MessageType::Forwarded,
   711 |             preamble.len() + archived.len(),
   712 |             peer_max_frame_bytes,
   713 |         ) {
   714 |             Ok(header) => header,
   715 |             Err(error) => {
   716 |                 // an answer too large for the peer is answered as a failure it can carry
```

Fns named `header_at`:
- `shoal-core/src/server/peer/codec.rs::header_at` — 0 `version`, 1 `kind`, 2 `body_len`, 3 `max_frame_bytes` — `pub fn header_at( version: u8, kind: protocol::MessageType, body_len: usize, max_frame_bytes: u32, ) -> Result<[u8; HEADER_LEN], ProtocolError> {`

## 135 · computed

`shoal-bench/src/workloads/harness/background.rs` line 648, in `shoal-bench/src/workloads/harness/background.rs::migration_cut`. The value `from`, bound on line 647: `seconds: match (started_at, finished_at) {`
Passed to `millis` (a path call) as its argument 0, of 1 arguments

```text
   644 |     MigrationFacts {
   645 |         started_ms: started_at.map(millis),
   646 |         finished_ms: finished_at.map(millis),
   647 |         seconds: match (started_at, finished_at) {
>  648 |             (Some(from), Some(to)) => Some(millis(to.saturating_sub(from)) / 1000),
   649 |             _ => None,
   650 |         },
   651 |         groups: marks.groups,
```

Fns named `millis`:
- `shoal-bench/src/fmt.rs::millis` — 0 `nanos` — `pub fn millis(nanos: f64) -> String {`
- `shoal-bench/src/workloads/harness/background.rs::millis` — 0 `duration` — `fn millis(duration: Duration) -> u64 {`
- `shoal-bench/src/workloads/harness/fault.rs::millis` — 0 `duration` — `fn millis(duration: Duration) -> u64 {`
- `shoal-proto/src/shared/scrub.rs::Span::millis` — 0 `self` — `pub const fn millis(self) -> u64 {`

## 136 · computed

`shoal/tests/fields_records.rs` line 337, in `shoal/tests/fields_records.rs::a_pass_gives_old_records_fields_records_and_a_cut_reads_as_it_did`. The value `at`, bound on line 337: `put_all(&client, &mut model, fillers.iter().enumerate().map(|(at, path)| (path.clone(), INLINE, 500 + at as u64))).await?;`
Passed to `put_all` (a path call) as its argument 2, of 3 arguments

```text
   333 |     // written as a build before fields records writes them
   334 |     shoal::server::faults::hold_fields_records(true);
   335 |     let (client, pool) = utils::start_with_conf::<Media>(conf.clone()).await?;
   336 |     put_all(&client, &mut model, kept.iter().enumerate().map(|(at, path)| (path.clone(), INLINE, at as u64))).await?;
>  337 |     put_all(&client, &mut model, fillers.iter().enumerate().map(|(at, path)| (path.clone(), INLINE, 500 + at as u64))).await?;
   338 |     stop(pool).await?;
   339 |     cycle(&conf).await?;
   340 |     let before = chains_on_disk(temp_dir.path(), 1);
```

Fns named `put_all`:
- `shoal/tests/fields_records.rs::put_all` — 0 `client`, 1 `model`, 2 `paths` — `async fn put_all( client: &Shoal<MediaClient>, model: &mut BTreeMap<String, Vec<u8>>, paths: impl IntoIterator<Item = (String, usize, u64)>, ) -> Result<(), Tes…`

## 137 · receiver

`shoal-core/src/server/tables/walk/reads.rs` line 861, in `shoal-core/src/server/tables/walk/reads.rs::read_one`. The value `record`, bound on line 860: `for record in records.iter_mut().flatten() {`
Passed to `is_read` (a method call) as its receiver, of 0 arguments

```text
   857 |                     // a run its records fill little of is copied out, its buffer let go with the last
   858 |                     // of its records (F134)
   859 |                     let freed = if copy {
   860 |                         for record in records.iter_mut().flatten() {
>  861 |                             if record.is_read() {
   862 |                                 *record = RecordBytes::from(aligned(record));
   863 |                             }
   864 |                         }
```

Fns named `is_read`:
- `shoal-bench/src/workloads/grid.rs::is_read` — 0 `seed`, 1 `index`, 2 `read_pct` — `pub(crate) fn is_read(seed: u64, index: u64, read_pct: u32) -> bool {`
- `shoal-core/src/server/tables/partitions.rs::RecordBytes::is_read` — 0 `self` — `pub fn is_read(&self) -> bool {`
- `shoal-core/src/server/tables/walk/reads.rs::ReadState::is_read` — 0 `self` — `pub(super) fn is_read(&self) -> bool {`

## 138 · receiver

`shoal/tests/resident_reads.rs` line 836, in `shoal/tests/resident_reads.rs::a_divergent_read_of_a_resident_sorted_partition_is_reported`. The value `harness`, bound on line 824: `with_harness(Box::new(|harness| {`
Passed to `memory` (a method call) as its receiver, of 0 arguments

```text
   832 |                 .sorted
   833 |                 .digest()
   834 |                 .await
   835 |                 .map_err(|e| format!("{e:?}"))?;
>  836 |             let charged = harness.memory();
   837 |             // read the second partition and deliver it as though it were the first
   838 |             let mut second = harness.read_sorted(harness.second.sorted).await?;
   839 |             second.partition_id = harness.first.sorted;
```

Fns named `memory`:
- `shoal-core/src/server/conf.rs::Resources::memory#2` — 0 `self`, 1 `memory` — `pub fn memory<M: IntoStorageSize>(mut self, memory: M) -> Result<Self, ServerError> {`
- `shoal-spike-bytes/src/report.rs::memory` — 0 `index`, 1 `leg`, 2 `label` — `fn memory(index: &Index, leg: &str, label: &str) -> String {`
- `shoal-spike/src/stream/sock.rs::memory` — 0 `fd` — `pub fn memory(fd: RawFd) -> u64 {`
- `shoal/tests/resident_reads.rs::Harness::memory#2` — 0 `self` — `fn memory(&self) -> usize {`

## 139 · receiver

`shoal-client/src/client/scans.rs` line 1843, in `shoal-client/src/client/scans.rs::Scan::take_page`. The value `self`, bound on line 1835: `async fn take_page(&mut self) -> Option<Result<Vec<T>, Errors>> {`
Passed to `hand_out` (a method call) as its receiver, of 1 arguments

```text
  1839 |         let mut waited = false;
  1840 |         loop {
  1841 |             // a page answered and read is handed out before another is waited for
  1842 |             if let Some(page) = self.ready.pop_front() {
> 1843 |                 return Some(Ok(self.hand_out(page)));
  1844 |             }
  1845 |             if self.done {
  1846 |                 return None;
```

Fns named `hand_out`:
- `shoal-client/src/client/scans.rs::Scan::hand_out` — 0 `self`, 1 `page` — `fn hand_out(&mut self, page: ReadyPage<T>) -> Vec<T> {`

## 140 · receiver

`shoal/tests/buckets.rs` line 289, in `shoal/tests/buckets.rs::bucket_field_generates_its_two_tables`. The value `pool`, bound on line 281: `let mut pool = ShoalPool::<bucketed::Media>::start(conf)?;`
Passed to `exit` (a method call) as its receiver, of 0 arguments

```text
   285 |         answers_of(&client, mixed_bundle(&client)).await?,
   286 |         MIXED_ANSWERS,
   287 |         "an open server let a client reach a bucket's table"
   288 |     );
>  289 |     pool.exit()?;
   290 |     // and a principal granted everything on every table and bucket is refused the same way, by
   291 |     // the front door and not by its grants
   292 |     let temp_dir = utils::test_dir();
```

Fns named `exit`:
- `shoal-core/src/server.rs::ShoalPool::exit` — 0 `self` — `pub fn exit(self) -> Result<(), ServerError> {`
- `shoal-spike-scan/tests/m24_exit.rs::exit` — 0 `dir`, 1 `port`, 2 `user`, 3 `args` — `fn exit(dir: &Path, port: u16, user: &str, args: &[&str]) -> String {`

## 141 · receiver

`shoal-core/src/server/memory.rs` line 343, in `shoal-core/src/server/memory.rs::tests::a_nodes_rows_are_every_shards_last_published`. The value `board`, bound on line 339: `let board = NodeRows::new(3);`
Passed to `publish` (a method call) as its receiver, of 3 arguments

```text
   339 |         let board = NodeRows::new(3);
   340 |         board.publish(0, 10, 4);
   341 |         board.publish(1, 20, 20);
   342 |         board.publish(2, 30, 0);
>  343 |         board.publish(1, 5, 1);
   344 |         assert_eq!((board.rows(), board.evictable()), (45, 5));
   345 |         // a shard past the board writes nowhere
   346 |         board.publish(7, 1_000, 1_000);
```

Fns named `publish`:
- `shoal-core/src/server/control/plane.rs::Core::publish` — 0 `self` — `fn publish(&mut self) {`
- `shoal-core/src/server/memory.rs::NodeRows::publish` — 0 `self`, 1 `shard`, 2 `rows`, 3 `evictable` — `pub fn publish(&self, shard: usize, rows: usize, evictable: usize) {`

## 142 · receiver

`shoal/tests/cluster_fixture.rs` line 23204, in `shoal/tests/cluster_fixture.rs::a_write_through_a_lagging_copy_is_answered_within_two_heartbeats`. The value `client0`, bound on line 23199: `let client0 = client0.clone();`
Passed to `send_one` (a method call) as its receiver, of 1 arguments

```text
 23199 |         let client0 = client0.clone();
 23200 |         let wide = wide.clone();
 23201 |         writers.push(tokio::spawn(async move {
 23202 |             for n in 0..100u64 {
 23203 |                 client0
>23204 |                     .send_one(Note {
 23205 |                         key,
 23206 |                         text: format!("{wide}-{writer}-{n}"),
 23207 |                     })
 23208 |                     .await?;
 23209 |             }
 23210 |             Ok::<(), shoal::client::Errors>(())
```

Fns named `send_one`:
- `shoal-client/src/client.rs::Shoal::send_one` — 0 `self`, 1 `query` — `pub async fn send_one<Q: Into<S::QueryKinds>>( &self, query: Q, ) -> Result<ShoalResponse<S>, Errors> where <S::ResponseKinds as Archive>::Archived: rkyv::Deser…`

## 143 · receiver-not

`shoal/tests/cluster_fixture.rs` line 22601, in `shoal/tests/cluster_fixture.rs::a_write_to_a_silently_cut_leader_fails_fast`. The value `write_timeout`, bound on line 22591: `let write_timeout = Duration::from_secs(5);`
Passed to `start` (a method call) as its receiver, of 0 arguments

```text
 22588 | #[tokio::test(flavor = "multi_thread")]
 22589 | async fn a_write_to_a_silently_cut_leader_fails_fast() -> Result<(), FixtureError> {
 22590 |     use shoal::shared::protocol::error::ErrorCode;
 22591 |     let write_timeout = Duration::from_secs(5);
 22592 |     let mut cluster = Cluster::builder()
 22593 |         .cluster(3, CoreClaim::Count(1))
 22594 |         .replication_factor(3)
 22595 |         .lane_links(true)
 22596 |         // the default base: a lease of ten seconds, so the group cannot elect around node one
 22597 |         // within the window this test writes in
 22598 |         .primary_failover_after(Duration::from_secs(5))
 22599 |         .write_timeout(write_timeout)
 22600 |         .query_deadline(Duration::from_secs(8))
>22601 |         .start()
 22602 |         .await?;
 22603 |     cluster.wait_voters(0, 3)?;
 22604 |     let (key, _group) = key_led_by(&mut cluster, "Note", 1, 14_100)?;
```

Fns named `start`:
- `shoal-bench/src/workloads/harness.rs::start` — 0 `conf`, 1 `runtime`, 2 `addr` — `fn start( conf: Option<shoal::Conf>, runtime: &tokio::runtime::Runtime, addr: &str, ) -> Result<Option<ShoalPool<Bench>>> {`
- `shoal-client/src/client.rs::ShoalTcpProxy::start` — 0 `self` — `pub async fn start(self) where for<'a> <R as Archive>::Archived: rkyv::bytecheck::CheckBytes< Strategy< rkyv::validation::Validator< rkyv::validation::archive::…`
- `shoal-client/src/client.rs::TcpProxy::start` — 0 `self` — `pub async fn start(mut self) -> Result<(), Errors> {`
- `shoal-client/src/client/scans.rs::ScanBuilder::start` — 0 `self` — `pub async fn start(self) -> Result<Scan<'a, S, T>, Errors> {`
- `shoal-client/src/client/scans/ordered.rs::OrderedBuilder::start` — 0 `self` — `pub async fn start(self) -> Result<OrderedStream<'a, S, T>, Errors> {`
- `shoal-core/src/server.rs::ShoalPool::start` — 0 `conf` — `pub fn start(mut conf: Conf) -> Result<Self, ServerError> where for<'a> <<<S as ShoalDatabase>::ClientType as QuerySupport>::QueryKinds as Archive>::Archived: C…`
- `shoal-core/src/server/control/plane.rs::ControlPlane::start` — 0 `placement`, 1 `identity`, 2 `conf`, 3 `client`, 4 `shards`, 5 `physical`, 6 `schema`, 7 `tls`, 8 `devices` — `pub fn start( placement: ControlPlacement, identity: Identity, conf: &Conf, client: String, shards: usize, physical: usize, schema: SchemaBuild, tls: PeerTlsHol…`
- `shoal-core/src/server/objects/executor.rs::ObjectStore::start` — 0 `plan` — `pub fn start(plan: ObjectPlan) -> Result<ObjectStore, ServerError> {`
- `shoal-core/src/server/objects/lane.rs::Lanes::start` — 0 `plan`, 1 `streams`, 2 `budget`, 3 `inflight`, 4 `background`, 5 `applies` — `pub fn start( plan: Option<LanePlan>, streams: Streams, budget: Arc<Budget>, inflight: Arc<InFlight>, background: Option<glommio::TaskQueueHandle>, applies: Opt…`
- `shoal-core/src/server/objects/put.rs::start` — 0 `store`, 1 `plan`, 2 `bytes` — `pub fn start( store: &ObjectStore, plan: PutPlan, bytes: kanal::AsyncReceiver<Vec<u8>>, ) -> kanal::AsyncReceiver<Result<PutDone, PutFailure>> {`
- `shoal-core/src/server/objects/store/applier.rs::Applier::start` — 0 `slice`, 1 `queue` — `pub fn start(slice: &Rc<Slice>, queue: Option<TaskQueueHandle>) -> Self {`
- `shoal-core/src/server/objects/store/sync.rs::Committer::start` — 0 `file` — `pub fn start(file: Rc<DmaFile>) -> Rc<Committer> {`
- `shoal-core/src/server/shard/objects/mod.rs::MetaClient::start` — 0 `self` — `fn start(&self) -> Running {`
- `shoal-core/src/server/step_clock.rs::CaptureClock::start` —  — `pub fn start() -> Self {`
- `shoal-core/src/server/step_clock.rs::StepClock::start` —  — `pub fn start() -> Self {`
- `shoal-core/src/server/tables/partitions.rs::SeekBytes::start#2` — 0 `self` — `fn start(&self) -> Option<&ValidatedArchive<S, AlignedVec>> {`
- `shoal-core/src/server/tables/storage/fs/compactor.rs::FileSystemCompactor::start` — 0 `self` — `pub async fn start(mut self) -> Result<(), ServerError> where <T as Archive>::Archived: rkyv::Deserialize<T, Strategy<Pool, rkyv::rancor::Error>>, for<'a> <T as…`
- `shoal-core/src/server/tables/storage/fs/loader.rs::FsLoader::start` — 0 `self` — `pub async fn start(mut self) -> Result<(), ServerError> {`
- `shoal-core/src/server/tables/storage/fs/order_index/delta.rs::DeltaTree::start` — 0 `self` — `pub fn start(&self) -> Cursor {`
- `shoal-loadgen/src/driver.rs::ArmClock::start` — 0 `until` — `pub fn start(until: Duration) -> Arc<Self> {`
- `shoal-loadgen/src/objects/s3_local.rs::LocalStore::start` — 0 `signer` — `pub async fn start(signer: Arc<Signer>) -> LocalStore {`
- `shoal-spike-bytes/src/local.rs::start` — 0 `host`, 1 `node`, 2 `binary` — `fn start(host: &Host, node: &Node, binary: &str) -> color_eyre::Result<()> {`
- `shoal-spike-small/src/holder/journal.rs::Committer::start` — 0 `file` — `pub fn start(file: Rc<DmaFile>) -> Rc<Committer> {`
- `shoal-spike-small/src/local.rs::start` — 0 `host`, 1 `node`, 2 `binary` — `fn start(host: &Host, node: &Node, binary: &str) -> color_eyre::Result<()> {`
- `shoal-spike/src/device/foreground.rs::Fg::start` — 0 `self`, 1 `window`, 2 `seed` — `pub fn start(&self, window: Window, seed: u64) -> Running {`
- `shoal-spike/src/device/journal.rs::Committer::start` — 0 `file` — `pub fn start(file: Rc<DmaFile>) -> Rc<Committer> {`
- `shoal-spike/src/device/short.rs::Flush::start` — 0 `file` — `fn start(file: Rc<DmaFile>) -> Rc<Flush> {`
- `shoal-spike/src/stream/client.rs::Rt::start` — 0 `cpu`, 1 `name` — `pub fn start(cpu: usize, name: &str) -> Rt {`
- `shoal-spike/src/stream/server.rs::start` — 0 `conf` — `pub fn start(conf: &ServerConf) -> Vec<ExecutorJoinHandle<()>> {`
- `shoal-top/src/web.rs::start` — 0 `canvas_id` — `pub async fn start(canvas_id: String) -> Result<(), JsValue> {`
- …and 17 more named `start`

## 144 · receiver-not

`shoal/tests/cluster_fixture.rs` line 34444, in `shoal/tests/cluster_fixture.rs::fields_records_follow_wire_19`. The value `pools`, bound on line 34436: `let mut pools = PoolsConf::default();`
Passed to `retained_entries` (a method call) as its receiver, of 1 arguments

```text
 34435 |     // before F155's and no further
 34436 |     let mut pools = PoolsConf::default();
 34437 |     pools.pools.insert("fast".to_string(), three_copies());
 34438 |     pools.buckets.insert(cluster::schema::OBJECT_BUCKET.to_string(), BindingSpec { pool: "fast".to_string() });
 34439 |     let mut builder = Cluster::builder()
 34440 |         .cluster(3, CoreClaim::Count(1))
 34441 |         .replication_factor(3)
 34442 |         .pools(pools)
 34443 |         .checkpoint_entries(8)
>34444 |         .retained_entries(64);
 34445 |     for node in 0..3 {
 34446 |         builder = builder.host(node, format!("h{node}")).devices(node, &[("d0", "ssd", 1)]);
 34447 |     }
```

Fns named `retained_entries`:
- `shoal/tests/cluster/mod.rs::ClusterBuilder::retained_entries#2` — 0 `self`, 1 `entries` — `pub fn retained_entries(mut self, entries: u64) -> Self {`

## 145 · receiver-not

`shoal/tests/cluster_fixture.rs` line 38646, in `shoal/tests/cluster_fixture.rs::an_ordered_scan_reads_a_clusters_placement_value_in_order`. The value `client`, bound on line 38626: `let client = ordered_routed(&cluster.node(1).endpoints.client.to_string()).await?;`
Passed to `page` (a method call) as its receiver, of 3 arguments

```text
 38639 |         assert_eq!(got, ordered_entries_of(&model, sensor), "sensor {sensor} at {level:?}");
 38640 |         assert!(stream.stats().pages >= 17, "{:?}", stream.stats());
 38641 |     }
 38642 |     // part way, a checkpoint, and the rest on a fresh client
 38643 |     let mut stream = client
 38644 |         .ordered(ReadingScan::under(ReadingPlacement { sensor: 2 }))
 38645 |         .level(ReadLevel::Quorum)
>38646 |         .page(9, 0, 0)
 38647 |         .start()
 38648 |         .await
 38649 |         .map_err(ok)?;
```

Fns named `page`:
- `examples/tmdb_dataset/src/walk.rs::tests::page` — 0 `keys`, 1 `next`, 2 `boundary` — `fn page(keys: Vec<u64>, next: Option<u64>, boundary: Option<u64>) -> WalkAnswer {`
- `shoal-client/src/client/scans.rs::ScanBuilder::page` — 0 `self`, 1 `rows`, 2 `answer_bytes`, 3 `work` — `pub fn page(mut self, rows: u32, answer_bytes: u32, work: u32) -> Self {`
- `shoal-client/src/client/scans/ordered.rs::OrderedBuilder::page#2` — 0 `self`, 1 `rows`, 2 `answer_bytes`, 3 `work` — `pub fn page(mut self, rows: u32, answer_bytes: u32, work: u32) -> Self {`
- `shoal-core/src/server/tables/storage/fs/index/mod.rs::PagedIndex::page` — 0 `self`, 1 `run`, 2 `page` — `async fn page(&self, run: &Run, page: u32) -> Result<Rc<Page>, ServerError> {`
- `shoal-core/src/server/tables/storage/fs/order_index/mod.rs::OrderIndex::page` — 0 `self`, 1 `run`, 2 `page`, 3 `out` — `async fn page(&self, run: &OrderRun, page: u32, out: &mut RangeRead) -> Result<Rc<[u8]>, ServerError> {`
- `shoal-loadgen/src/window.rs::ScanWindow::page` — 0 `self`, 1 `member`, 2 `page` — `pub fn page(&mut self, member: &str, page: &PageFigures) {`
- `shoal-proto/src/shared/protocol/scan/frame_tests.rs::page` —  — `fn page() -> ScanPage {`
- `shoal-proto/src/shared/protocol/scan/listing.rs::tests::page` — 0 `chunks`, 1 `rows`, 2 `entries`, 3 `reached` — `fn page(chunks: &[Vec<u8>], rows: u32, entries: u32, reached: u64) -> (AlignedVec, PageExpect) {`
- `shoal/tests/scan_admission.rs::page` — 0 `class` — `fn page(class: Option<WalkClass>) -> AdminRequest {`
- `shoal/tests/scan_encodes.rs::page` — 0 `pool`, 1 `class` — `fn page(pool: &ShoalPool<EncodeDb>, class: WalkClass) -> WalkPage {`
- `shoal/tests/scan_pages.rs::Scan::page` — 0 `self`, 1 `pool` — `fn page(&mut self, pool: &ShoalPool<PageDb>) -> Paged {`
- `shoal/tests/scan_rows.rs::Scan::page` — 0 `self`, 1 `pool` — `fn page<P>(&mut self, pool: &ShoalPool<RowsDb>) -> (ScanRead, Vec<(u64, P)>) where P: Archive, ArchivedGetRows<P>: rkyv::Portable + for<'a> rkyv::bytecheck::Che…`
- `shoal/tests/tablet_walk.rs::page` — 0 `pool`, 1 `ask` — `fn page(pool: &ShoalPool<WalkDb>, ask: WalkAsk) -> Result<WalkPage, (ErrorCode, String)> {`
- `shoaladm/src/wizard/form.rs::Target::page` — 0 `self` — `pub fn page(&self) -> Page {`

## 146 · receiver-not

`shoal-core/src/server/tables/walk/reads.rs` line 1349, in `shoal-core/src/server/tables/walk/reads.rs::tests::named_page_of`. The value `named`, bound on line 1335: `fn named_page_of(map: &Arc<ArchiveMap>, named: &Arc<NamedKeys>, limit: usize) -> PendingWalk {`
Passed to `in_order` (a method call) as its receiver, of 1 arguments

```text
  1345 |             fields: false,
  1346 |             keys: Some(named.clone()),
  1347 |         };
  1348 |         // the view a table's walk of named keys takes, in their order, and a resident tombstone of 40
> 1349 |         let archived = ArchivedWalk::new(map.clone(), map.scan_walk_points(named.sorted().clone())).in_order(named.clone());
  1350 |         let resident = VecDeque::from([(40, Captured::Shadow)]);
  1351 |         let end = named.last().expect("a key");
  1352 |         PendingWalk::new(bounds, end, resident, archived, fold, |_, _, _, _| Box::pin(async { Ok(None) }))
```

Fns named `in_order`:
- `shoal-bench/src/render/pages/configuration.rs::in_order` — 0 `sweeps`, 1 `order` — `fn in_order<'a>( sweeps: &'a [(String, u32, Vec<Arm<'a>>)], order: &[&str], ) -> Vec<&'a (String, u32, Vec<Arm<'a>>)> {`
- `shoal-core/src/server/tables/walk.rs::ArchivedWalk::in_order` — 0 `self`, 1 `named` — `pub fn in_order(mut self, named: Arc<NamedKeys>) -> Self {`
- `shoal-proto/src/shared/key_names.rs::KeyEncodings::in_order` — 0 `self` — `pub fn in_order(self) -> Self {`
- `shoal-spike/src/placement/candidates.rs::View::in_order` — 0 `self`, 1 `members`, 2 `out` — `fn in_order(&self, members: &[u32; MAX_WIDTH], out: &mut [u32]) -> Flags {`

## 147 · receiver-not

`shoal-loadgen/src/scans.rs` line 1489, in `shoal-loadgen/src/scans.rs::ScanDriver::list_once_client`. The value `client`, bound on line 1479: `let Some(client) = self.page_client() else {`
Passed to `copies` (a method call) as its receiver, of 1 arguments

```text
  1483 |         let Some((_, id)) = S::bucket_ids().into_iter().find(|(name, _)| *name == bucket) else {
  1484 |             return client_end(started, false, 0, 0, Some(format!("{bucket} is not a bucket of this schema")));
  1485 |         };
  1486 |         let objects = S::object_queries(id).map_or(bucket, |ops| ops.object_table());
  1487 |         let running = match client
  1488 |             .listing(id)
> 1489 |             .copies(self.copies.client_prefer())
  1490 |             .pages_in_flight(streams.max(1))
  1491 |             .start()
  1492 |             .await
```

Fns named `copies`:
- `shoal-client/src/client/scans.rs::ScanBuilder::copies` — 0 `self`, 1 `prefer` — `pub fn copies(mut self, prefer: Prefer) -> Self {`
- `shoal-client/src/client/scans/ordered.rs::OrderedBuilder::copies` — 0 `self`, 1 `prefer` — `pub fn copies(mut self, prefer: Prefer) -> Self {`
- `shoal-loadgen/src/scans.rs::ScanDriver::copies#2` — 0 `self` — `pub fn copies(&self) -> ScanCopies {`
- `shoal-proto/src/shared/routes.rs::RouteTable::copies` — 0 `self`, 1 `tablet` — `pub fn copies(&self, tablet: usize) -> impl Iterator<Item = (u16, ShardAddr)> + '_ {`

## 148 · receiver-not

`shoal/tests/ordered_pages.rs` line 694, in `shoal/tests/ordered_pages.rs::an_ordered_page_its_device_holds_back_ends_short`. The value `temp_dir`, bound on line 677: `let temp_dir = utils::test_dir();`
Passed to `scans` (a method call) as its receiver, of 1 arguments

```text
   690 |     }
   691 |     pool.exit()?;
   692 |     tokio::time::sleep(Duration::from_secs(1)).await;
   693 |     // started again with a ceiling a page waits for, every shard loop evicting what has been compacted
>  694 |     let mut conf = utils::build_config(&temp_dir).scans(Scans::default().ceiling(32 << 10).trickle(32 << 10));
   695 |     conf.resources.memory = 1;
   696 |     let (client, pool) = utils::start_with_conf::<PageDb>(conf).await?;
   697 |     let spec = bounds(7, None, true);
```

Fns named `scans`:
- `shoal-core/src/server/conf.rs::Conf::scans#2` — 0 `self`, 1 `scans` — `pub fn scans(mut self, scans: Scans) -> Self {`
- `shoal-spike-scan/src/exit.rs::Way::scans` — 0 `self` — `pub fn scans(self) -> bool {`

## 149 · closure

`shoal-spike-bytes/src/ceiling.rs` line 97, in `shoal-spike-bytes/src/ceiling.rs::run`. The value `host`, bound on line 75: `for host in hosts {`
Passed to `label` (a method call) as its argument 1, of 2 arguments

```text
    90 |                     .run(&script(&dir, size, quick))
    91 |                     .wrap_err_with(|| format!("fio on {} in {dir}", host.target))?;
    92 |                     let rate = write_rate(&output)?;
    93 |                     let mut record = Record::new("fio", &format!("{} {root}", host.target), &format!("size={size}"), round, quick);
    94 |                     record
    95 |                         .set("size", size as f64)
    96 |                         .set("write_mib_s", rate / f64::from(1 << 20))
>   97 |                         .label("host", host.target.clone())
    98 |                         .label("role", role.clone());
    99 |                     println!("fio {} {root} {size}: {:.0} MiB/s", host.target, rate / f64::from(1 << 20));
   100 |                     records.push(record);
```

Fns named `label`:
- `shoal-bench/src/stale.rs::CodeVerdict::label` — 0 `self` — `pub fn label(&self) -> String {`
- `shoal-bench/src/stale.rs::EnvVerdict::label` — 0 `self` — `pub fn label(&self) -> String {`
- `shoal-bench/src/workloads/conf_sweep.rs::Setting::label` — 0 `self` — `pub fn label(&self) -> String {`
- `shoal-core/src/server/objects/store/cache.rs::tests::label` — 0 `sequence` — `fn label(sequence: u64) -> Label {`
- `shoal-core/src/server/objects/store/record.rs::tests::label` — 0 `sequence` — `fn label(sequence: u64) -> Label {`
- `shoal-core/src/server/objects/store/slice/tests.rs::label` — 0 `sequence` — `fn label(sequence: u64) -> Label {`
- `shoal-core/src/server/shard/objects/erasure/tests.rs::label` — 0 `sequence` — `fn label(sequence: u64) -> Label {`
- `shoal-core/src/server/tables/storage/fs/compactor.rs::order_tests::label` — 0 `job` — `fn label(job: &CompactionJob) -> String {`
- `shoal-loadgen/src/progress.rs::Phase::label` — 0 `self` — `pub fn label(&self) -> String {`
- `shoal-model/src/stripe/group.rs::RowState::label` — 0 `self`, 1 `pos` — `pub fn label(&self, pos: Pos) -> Label {`
- `shoal-model/src/stripe/holder.rs::tests::label` — 0 `seq`, 1 `op` — `fn label(seq: u32, op: u32) -> Label {`
- `shoal-proto/src/shared/placement_state/tests.rs::label` — 0 `sequence` — `fn label(sequence: u64) -> Label {`
- `shoal-proto/src/shared/protocol/peer/chunk.rs::Reader::label` — 0 `self` — `fn label(&mut self) -> Result<Label, ProtocolError> {`
- `shoal-proto/src/shared/protocol/peer/chunk.rs::tests::label` — 0 `sequence`, 1 `tag` — `fn label(sequence: u64, tag: u64) -> Label {`
- `shoal-proto/src/shared/stripes/tests.rs::label` — 0 `sequence`, 1 `tag` — `fn label(sequence: u64, tag: u64) -> Label {`
- `shoal-proto/tests/stripe_model_conformance.rs::label` — 0 `label` — `fn label(label: ModelLabel) -> Label {`
- `shoal-spike-bytes/src/record.rs::Record::label` — 0 `self`, 1 `name`, 2 `value` — `pub fn label(&mut self, name: &str, value: impl Into<String>) -> &mut Self {`
- `shoal-spike-rows/src/record.rs::Record::label` — 0 `self`, 1 `name`, 2 `value` — `pub fn label(&mut self, name: &str, value: impl Into<String>) -> &mut Self {`
- `shoal-spike-rows/src/report.rs::Index::label` — 0 `self`, 1 `measurement`, 2 `cell`, 3 `side`, 4 `label` — `fn label(&self, measurement: &str, cell: &str, side: &str, label: &str) -> String {`
- `shoal-spike-small/src/record.rs::Record::label` — 0 `self`, 1 `name`, 2 `value` — `pub fn label(&mut self, name: &str, value: impl Into<String>) -> &mut Self {`
- `shoal-spike-small/src/report.rs::Index::label` — 0 `self`, 1 `leg`, 2 `cell`, 3 `side`, 4 `label` — `pub fn label(&self, leg: &str, cell: &str, side: &str, label: &str) -> Option<&BTreeSet<String>> {`
- `shoal-spike-small/src/wire.rs::Cursor::label` — 0 `self` — `fn label(&mut self) -> Result<WireLabel, String> {`
- `shoal-spike/src/device/facts.rs::Facts::label` — 0 `self` — `pub fn label(&self) -> String {`
- `shoal-spike/src/device/mod.rs::Ctx::label` — 0 `self` — `pub fn label(&self) -> String {`
- `shoal-spike/src/driver/mod.rs::label` — 0 `leg`, 1 `quick` — `fn label(leg: &str, quick: bool) -> String {`
- `shoal-spike/src/main.rs::Timers::label` — 0 `self` — `fn label(self) -> String {`
- `shoal-spike/src/placement/candidates.rs::Candidate::label` — 0 `self` — `pub fn label(self) -> &'static str {`
- `shoal-spike/src/placement/shape.rs::Change::label` — 0 `self` — `pub fn label(self) -> &'static str {`
- `shoal-spike/src/placement/shape.rs::Layout::label` — 0 `self` — `pub fn label(self) -> String {`
- `shoal-spike/src/placement/shape.rs::Pool::label` — 0 `self` — `pub fn label(&self) -> String {`
- …and 7 more named `label`

## 150 · closure

`shoal-spike/src/device/deep.rs` line 111, in `shoal-spike/src/device/deep.rs::sides`. The value `ctx`, bound on line 89: `fn sides(ctx: &Ctx) -> Vec<Side> {`
Passed to `runs` (a method call) as its receiver, of 1 arguments

```text
   107 |         sides.push(Side { pace: Pace::Unbounded, piece: PIECE, cpu: true });
   108 |     }
   109 |     // a run that names its paces keeps those, in pieces of 1 MiB
   110 |     if ctx.x12.paces.is_some() {
>  111 |         sides.retain(|side| !side.cpu && side.piece == PIECE && ctx.x12.runs(&side.pace.name()));
   112 |     }
   113 |     sides
   114 | }
```

Fns named `runs`:
- `shoal-bench/src/render/stores.rs::Results::runs` — 0 `self`, 1 `leg`, 2 `group`, 3 `key`, 4 `arm` — `pub fn runs(&self, leg: &str, group: &str, key: &str, arm: &str) -> Vec<&Run> {`
- `shoal-client/src/client/routing.rs::Router::runs` — 0 `self`, 1 `routes`, 2 `described` — `fn runs( &self, routes: &RouteTable, described: &[QueryRoute<'_>], ) -> Vec<(Option<NodeId>, usize, usize)> {`
- `shoal-core/src/server/tables/storage/fs/index/mod.rs::Scan::runs#2` — 0 `self` — `pub fn runs(&self) -> usize {`
- `shoal-spike/src/device/mod.rs::X12Flags::runs` — 0 `self`, 1 `pace` — `pub fn runs(&self, pace: &str) -> bool {`
- `shoal-spike/src/driver/mod.rs::Ctx::runs` — 0 `self` — `pub fn runs(&self) -> usize {`
- `shoal-top/src/plot.rs::runs` — 0 `points`, 1 `log_y`, 2 `log_x` — `fn runs(points: &[(f64, Option<f64>)], log_y: bool, log_x: bool) -> Vec<Vec<[f64; 2]>> {`

## 151 · closure

`shoal-core/src/server/shard/outbox.rs` line 562, in `shoal-core/src/server/shard/outbox.rs::tests::cancel_leaves_other_ids_and_later_attempts`. The value `owner`, bound on line 562: `let cut = outbox.cancel(|(owner, attempt)| *owner == id(1) && *attempt < 9);`
Passed to `cancel` (a method call) as its argument 0, of 1 arguments

```text
   558 |         let mut outbox: Outbox<(Uuid, u64)> = Outbox::new(4, 100);
   559 |         outbox.push_whole((id(1), 3), 10);
   560 |         outbox.push_whole((id(1), 9), 10);
   561 |         outbox.push_whole((id(2), 3), 10);
>  562 |         let cut = outbox.cancel(|(owner, attempt)| *owner == id(1) && *attempt < 9);
   563 |         assert_eq!(cut.len(), 1);
   564 |         assert_eq!(cut[0].item, (id(1), 3));
   565 |         assert_eq!(outbox.unstarted(), 2);
```

Fns named `cancel`:
- `shoal-client/src/client/cancel.rs::Canceller::cancel` — 0 `self`, 1 `bundle`, 2 `conns` — `pub(crate) fn cancel(&self, bundle: Uuid, conns: &[u64]) {`
- `shoal-core/src/server/shard/outbox.rs::Outbox::cancel` — 0 `self`, 1 `doomed` — `pub fn cancel(&mut self, doomed: impl Fn(&T) -> bool) -> Vec<Cut<T>> {`

## 152 · closure

`shoal-core/src/server/objects/store/slice/tests.rs` line 297, in `shoal-core/src/server/objects/store/slice/tests.rs::a_whole_chunk_in_pieces_is_placed_or_staged`. The value `writer`, bound on line 308: `let mut writer = slice`
Passed to `on_executor` (a path call) as its argument 0, of 1 arguments

```text
   293 | /// A put's chunk, written in pieces with its sender's checksums, goes straight into place and
   294 | /// leaves no record; a staged one written the same way waits for its apply
   295 | #[test]
   296 | fn a_whole_chunk_in_pieces_is_placed_or_staged() {
>  297 |     on_executor(|| async {
   298 |         let root = dir();
   299 |         let device = device(root.path(), ApplySync::Shared);
   300 |         let slice = slice(&device).await;
   301 |         let data = bytes(21, CHUNK as usize);
   302 |         // the sender's checksums of each unit, unbound, as an object lane carries them
   303 |         let crcs: Vec<u64> = data
   304 |             .chunks(UNIT as usize)
   305 |             .map(crate::shared::checksum::crc64)
   306 |             .collect();
   307 |         // two pieces of two units each, placed: readable at once, nothing staged
   308 |         let mut writer = slice
   309 |             .begin_whole(chunk(), Label::PUT, CHUNK, UNIT, CHUNK, true)
   310 |             .await
   311 |             .expect("begun");
   312 |         let half = 2 * UNIT as usize;
   313 |         writer.piece(0, &crcs[..2], &data[..half]).await.expect("first piece");
   314 |         // a piece out of order is refused
   315 |         assert!(writer.piece(0, &crcs[..2], &data[..half]).await.is_err());
   316 |         writer.piece(half as u64, &crcs[2..], &data[half..]).await.expect("second piece");
   317 |         writer.finish(true).await.expect("placed");
   318 |         assert_eq!(slice.staged_count(), 0);
   319 |         assert_eq!(
   320 |             slice.read(chunk(), 0, CHUNK, Label::PUT).await.expect("read"),
   321 |             ReadAnswer::Bytes(data.clone())
   322 |         );
   323 |         // a whole chunk staged over it in pieces reads at its label and leaves the put's alone
   324 |         let next = bytes(22, CHUNK as usize);
   325 |         let mut writer = slice
   326 |             .begin_whole(chunk(), label(1), CHUNK, UNIT, CHUNK, true)
   327 |             .await
   328 |             .expect("begun");
   329 |         writer.piece(0, &[], &next).await.expect("piece");
   330 |         writer.finish(false).await.expect("staged");
   331 |         assert_eq!(slice.staged_count(), 1);
   332 |         assert_eq!(
   333 |             slice.read(chunk(), 0, CHUNK, label(1)).await.expect("read"),
   334 |             ReadAnswer::Bytes(next.clone())
   335 |         );
   336 |         assert_eq!(slice.chunk_label(&chunk()).await.expect("label"), Some(Label::PUT));
   337 |         // a writer given up leaves the pool as it was: its fresh file is removed, never given back
   338 |         // half written (F96)
   339 |         let free = slice.free_files();
   340 |         let writer = slice
   341 |             .begin_whole(chunk(), label(7), CHUNK, UNIT, CHUNK, true)
   342 |             .await
   343 |             .expect("begun");
   344 |         writer.abort().await;
   345 |         assert_eq!(slice.free_files(), free);
   346 |         slice.close().await;
   347 |     });
   348 | }
   349 | 
   350 | /// A stage laid over a label pending bytes fold from is taken when it names it as an alternative,
```

Fns named `on_executor`:
- `shoal-core/src/server/objects/store/slice/tests.rs::on_executor` — 0 `test` — `fn on_executor<F: std::future::Future<Output = ()> + 'static>(test: impl FnOnce() -> F + Send + 'static) {`
- `shoal-core/src/server/tables/storage/fs/sweep.rs::tests::on_executor` — 0 `body` — `fn on_executor<F: std::future::Future<Output = ()> + 'static>(body: impl FnOnce() -> F + Send + 'static) {`
- `shoal/tests/device_store.rs::on_executor` — 0 `test` — `fn on_executor<F: std::future::Future<Output = ()> + 'static>( test: impl FnOnce() -> F + Send + 'static, ) {`

## 153 · closure

`shoal-model/src/stripe/actors.rs` line 2024, in `shoal-model/src/stripe/actors.rs::StripeWorld::mover_receive`. The value `mover`, bound on line 2012: `fn mover_receive(&mut self, op: OpId, mut mover: Mover, body: &Body) {`
Through `pos`, bound on line 2015: `let pos = mover.pos;`
Passed to `arrival` (a method call) as its argument 0, of 1 arguments

```text
  2020 |                 // M16: while the group is in both generations a moving position is the copier's,
  2021 |                 // unless the unsafe setting rebuilds it on its old slice alone
  2022 |                 let moving = pg
  2023 |                     .as_ref()
> 2024 |                     .is_some_and(|view| view.state.arrival(pos).is_some());
  2025 |                 if moving && self.policy.placement.both == BothRule::BothHold {
  2026 |                     self.drivers.remove(&op);
  2027 |                     self.complete(op, StripeOutcome::Ok);
```

Fns named `arrival`:
- `shoal-model/src/stripe/group.rs::PgState::arrival` — 0 `self`, 1 `pos` — `pub fn arrival(&self, pos: Pos) -> Option<SliceId> {`

## 154 · closure

`shoal-spike-small/src/report.rs` line 483, in `shoal-spike-small/src/report.rs::parts`. The value `leg`, bound on line 468: `fn parts(index: &Index, leg: &str, sizes: &[usize]) -> Table {`
Passed to `interval` (a method call) as its argument 0, of 4 arguments

```text
   479 |     for size in sizes {
   480 |         for depth in DEPTHS {
   481 |             let cell = cell_name(*size, depth);
   482 |             let staged = |figure: &str| show(index.interval(leg, &cell, "staged", figure), 1.0);
>  483 |             let inline = |figure: &str| show(index.interval(leg, &cell, "inline", figure), 1.0);
   484 |             table.row(vec![
   485 |                 size_name(*size),
   486 |                 depth.to_string(),
```

Fns named `interval`:
- `shoal-bench/src/render/stores.rs::interval` — 0 `results`, 1 `leg`, 2 `group`, 3 `key`, 4 `arm`, 5 `figure` — `pub fn interval(results: &Results, leg: &str, group: &str, key: &str, arm: &str, figure: Figure) -> Option<Interval> {`
- `shoal-bench/src/render/tables.rs::interval` — 0 `arm`, 1 `op`, 2 `metric` — `fn interval(arm: &Arm<'_>, op: &str, metric: &str) -> String {`
- `shoal-loadgen/src/compare.rs::interval` — 0 `arm`, 1 `metric` — `fn interval(arm: &ArmResult, metric: &Metric) -> Option<Interval> {`
- `shoal-spike-bytes/src/report.rs::Index::interval` — 0 `self`, 1 `leg`, 2 `cell`, 3 `side`, 4 `figure` — `pub fn interval(&self, leg: &str, cell: &str, side: &str, figure: &str) -> Option<Interval> {`
- `shoal-spike-rows/src/report.rs::Index::interval` — 0 `self`, 1 `measurement`, 2 `cell`, 3 `side`, 4 `figure` — `fn interval(&self, measurement: &str, cell: &str, side: &str, figure: &str) -> Option<Interval> {`
- `shoal-spike-small/src/report.rs::Index::interval` — 0 `self`, 1 `leg`, 2 `cell`, 3 `side`, 4 `figure` — `pub fn interval(&self, leg: &str, cell: &str, side: &str, figure: &str) -> Option<Interval> {`
- `shoal-spike/src/device/report.rs::interval` — 0 `groups`, 1 `leg`, 2 `measurement`, 3 `cell`, 4 `side`, 5 `figure` — `pub fn interval(groups: &Groups, leg: &str, measurement: &str, cell: &str, side: &str, figure: &str) -> Option<Interval> {`
- `shoal-spike/src/driver/report.rs::Index::interval` — 0 `self`, 1 `key`, 2 `figure` — `fn interval(&self, key: (&str, &str, &str, &str), figure: &str) -> Option<Interval> {`
- `shoal-spike/src/stream/report.rs::Index::interval` — 0 `self`, 1 `key`, 2 `figure` — `fn interval(&self, key: (&str, &str, &str, &str), figure: &str) -> Option<Interval> {`

## 155 · closure-not

`shoal-core/src/server/tables/storage/fs/index/mod.rs` line 1445, in `shoal-core/src/server/tables/storage/fs/index/mod.rs::tests::a_scan_of_points_hands_out_exactly_their_chains`. The value `dir`, bound on line 1408: `let dir = test_dir();`
Through `index`, bound on line 1409: `let index = open(dir.path(), &ArchiveMapConf::builder()).await;`
Passed to `scan_points` (a method call) as its receiver, of 1 arguments

```text
  1441 |             assert!(counting.admitted.iter().all(|bytes| *bytes == super::page::PAGE_SIZE as u64), "{:?}", counting.admitted);
  1442 |             // and a points scan's start, which a capture's view takes on its shard's loop, asks the allocator for
  1443 |             // nothing once its thread has scanned before, its points shared with the walk that names them
  1444 |             let points: std::sync::Arc<[u64]> = points.into();
> 1445 |             drop(crate::server::alloc_count::allocations_of(|| index.scan_points(points.clone())));
  1446 |             let (scan, made) = crate::server::alloc_count::allocations_of(|| index.scan_points(points.clone()));
  1447 |             drop(scan);
  1448 |             assert_eq!(made, 0, "a points scan's start made {made} allocations");
```

Fns named `scan_points`:
- `shoal-core/src/server/tables/storage/fs/index/mod.rs::PagedIndex::scan_points` — 0 `self`, 1 `points` — `pub fn scan_points(&self, points: Arc<[u64]>) -> Scan {`

## 156 · closure-not

`shoal-bench/src/render/chart/sweep.rs` line 221, in `shoal-bench/src/render/chart/sweep.rs::draw_coloured`. The value `spec`, bound on line 156: `pub fn draw_coloured(spec: &Spec, series: &[Series], colours: &[RGBColor]) -> Result<String> {`
Through `spec`, bound on line 199: `let spec = spec.clone();`
Passed to `draw` (a method call) as its receiver, of 0 arguments

```text
   212 |                 Scale::new(low_y..high_y, spec.y_axis),
   213 |             )?;
   214 |         let x_unit = spec.x_unit;
   215 |         let y_unit = spec.y_unit;
   216 |         crate::themed_mesh!(chart)
   217 |             .x_desc(spec.x_desc.clone())
   218 |             .x_label_formatter(&move |value: &f64| x_unit.format(*value))
   219 |             .y_desc(spec.y_desc.clone())
   220 |             .y_label_formatter(&move |value: &f64| y_unit.format(*value))
>  221 |             .draw()?;
   222 |         for (index, line) in shown.iter().enumerate() {
   223 |             let colour = colours[index];
   224 |             chart.draw_series(LineSeries::new(
```

Fns named `draw`:
- `shoal-bench/src/render/chart.rs::draw` — 0 `id`, 1 `aria`, 2 `height`, 3 `draw` — `pub fn draw<F>(id: &str, aria: &str, height: u32, draw: F) -> Result<String> where F: for<'a> FnOnce(&DrawingArea<SVGBackend<'a>, Shift>) -> Result<()>, {`
- `shoal-bench/src/render/chart/bars.rs::draw` — 0 `spec`, 1 `groups`, 2 `series` — `pub fn draw(spec: &Spec, groups: &[String], series: &[Series]) -> Result<String> {`
- `shoal-bench/src/render/chart/hotpath_scopes.rs::draw` — 0 `profile` — `pub fn draw(profile: &HotpathProfile) -> Result<String> {`
- `shoal-bench/src/render/chart/legend.rs::draw` — 0 `area`, 1 `entries` — `pub fn draw<'a>(area: &DrawingArea<SVGBackend<'a>, Shift>, entries: &[Entry]) -> Result<()> {`
- `shoal-bench/src/render/chart/macro_wall_clock.rs::draw` — 0 `points`, 1 `reference` — `pub fn draw(points: &[Point], reference: Option<&Point>) -> Result<String> {`
- `shoal-bench/src/render/chart/micro_delta.rs::draw` — 0 `rows`, 1 `baseline` — `pub fn draw(rows: &[MicroRow], baseline: &str) -> Result<String> {`
- `shoal-bench/src/render/chart/micro_scaling.rs::draw` — 0 `families`, 1 `axis` — `pub fn draw(families: &[Family], axis: ScalingAxis) -> Result<String> {`
- `shoal-bench/src/render/chart/noise_band.rs::draw` — 0 `groups` — `pub fn draw(groups: &[Group]) -> Result<String> {`
- `shoal-bench/src/render/chart/ratio.rs::draw` — 0 `spec`, 1 `series`, 2 `rows` — `pub fn draw(spec: &Spec, series: &[Series], rows: &[Row]) -> Result<String> {`
- `shoal-bench/src/render/chart/stages_stacked.rs::draw` — 0 `report`, 1 `op` — `pub fn draw(report: &StageReport, op: &str) -> Result<String> {`
- `shoal-bench/src/render/chart/sweep.rs::draw` — 0 `spec`, 1 `series` — `pub fn draw(spec: &Spec, series: &[Series]) -> Result<String> {`
- `shoal-bench/src/workloads/harness/keys.rs::Keys::draw` — 0 `self`, 1 `index` — `fn draw(&self, index: u64) -> Seeded {`
- `shoal-core/src/server/budget.rs::Budget::draw` — 0 `_`, 1 `bytes`, 2 `wait` — `pub async fn draw(self: &Arc<Self>, bytes: u64, wait: Duration) -> Result<Permit, Shed> {`
- `shoal-core/src/server/objects/budget.rs::Budget::draw` — 0 `_`, 1 `bytes`, 2 `wait` — `pub async fn draw(self: &Arc<Self>, bytes: u64, wait: Duration) -> Result<Permit, StoreError> {`
- `shoal-core/src/server/objects/store/slice.rs::Slice::draw` — 0 `self`, 1 `bytes` — `async fn draw( &self, bytes: u64, ) -> Result<Option<crate::server::objects::budget::Permit>, StoreError> {`
- `shoal-core/src/server/tables/walk.rs::PageDraws::draw` — 0 `self`, 1 `bytes` — `async fn draw(&mut self, bytes: u64) -> Result<(), crate::server::budget::Shed> {`
- `shoal-loadgen/src/keys.rs::Keys::draw` — 0 `self`, 1 `index` — `fn draw(&self, index: u64) -> Seeded {`
- `shoal-proto/src/shared/rendezvous.rs::draw` — 0 `placed`, 1 `candidate` — `pub const fn draw(placed: u64, candidate: u64) -> u64 {`
- `shoal-spike/src/device/contend.rs::draw` — 0 `rng`, 1 `chunks`, 2 `batch` — `pub fn draw(rng: &mut Rng, chunks: usize, batch: usize) -> Vec<(usize, u64)> {`
- `shoal-spike/src/placement/score.rs::draw` — 0 `group`, 1 `item` — `pub fn draw(group: u64, item: u64) -> u64 {`
- `shoal-top/src/picker.rs::draw` — 0 `ui`, 1 `state` — `pub fn draw(ui: &mut egui::Ui, state: &mut Explorer) {`
- `shoal-top/src/plot.rs::draw` — 0 `ui`, 1 `source`, 2 `selection`, 3 `view` — `pub fn draw(ui: &mut egui::Ui, source: &dyn Source, selection: &Selection, view: View) {`
- `shoal-top/src/prose.rs::draw` — 0 `ui`, 1 `families` — `pub fn draw(ui: &mut egui::Ui, families: &[&FamilyText]) {`
- `shoal-top/src/readout.rs::draw` — 0 `ui`, 1 `palette`, 2 `unit`, 3 `header`, 4 `rows` — `pub fn draw(ui: &mut egui::Ui, palette: &Palette, unit: Unit, header: &str, rows: &[Row]) {`

## 157 · closure-not

`shoal-spike/src/device/rebuild.rs` line 711, in `shoal-spike/src/device/rebuild.rs::run_granularity`. The value `windows`, bound on line 657: `let windows = (ctx.window(Duration::from_secs(2)), ctx.window(Duration::from_secs(10)));`
Through `window`, bound on line 668: `let window = Window::new(windows.0, windows.1);`
Passed to `write` (a method call) as its argument 7, of 8 arguments

```text
   707 |                     if crcs.as_slice() != population.tables[stripe][lost].as_slice() {
   708 |                         wrong += 1;
   709 |                     }
   710 |                     let (header, pieces, piece) = out.lend();
>  711 |                     pool.write(object, lost % POOL_SLOTS, header.clone(), &pieces, 8, &mut pacer, &tally, window).await;
   712 |                     out = OutBuffers::back(header, pieces, piece);
   713 |                 }
   714 |                 let ended = Instant::now();
```

Fns named `write`:
- `shoal-bench/src/workloads/harness.rs::write` — 0 `capture`, 1 `path` — `pub fn write(capture: &MacroCaptureV2, path: &Path) -> Result<()> {`
- `shoal-bench/tests/deploy_smoke.rs::write` — 0 `client` — `async fn write(client: &Shoal<BenchClient>) {`
- `shoal-client/src/client/cancel.rs::ConnShared::write` — 0 `self`, 1 `bufs` — `pub(crate) async fn write(&self, bufs: &mut [IoSlice<'_>]) -> Result<(), Errors> {`
- `shoal-client/src/client/routing.rs::tests::write` — 0 `keys` — `fn write(keys: &[u64]) -> QueryRoute<'_> {`
- `shoal-client/src/client/scans.rs::AskFront::write` — 0 `self`, 1 `page`, 2 `wait` — `async fn write(self, page: ScanPage, wait: Duration) -> Result<Written, Errors> {`
- `shoal-core/src/server/cancel.rs::CancelBoard::write` — 0 `self` — `fn write(&self) -> RwLockWriteGuard<'_, HashMap<(Uuid, Uuid), Cancelled>> {`
- `shoal-core/src/server/hosting.rs::Hosting::write` — 0 `self`, 1 `root` — `pub fn write(&self, root: &Path) -> Result<(), ServerError> {`
- `shoal-core/src/server/meta.rs::StorageMeta::write` — 0 `self`, 1 `root` — `pub fn write(&self, root: &Path) -> Result<(), ServerError> {`
- `shoal-core/src/server/objects/archive.rs::ArchiveWriter::write` — 0 `self`, 1 `bytes`, 2 `object` — `async fn write(&mut self, bytes: RangeParts, object: bool) -> Result<(), String> {`
- `shoal-core/src/server/objects/serve.rs::Streams::write` — 0 `self`, 1 `slice`, 2 `key`, 3 `place`, 4 `pieces` — `async fn write( &self, slice: Rc<Slice>, key: StreamKey, place: bool, mut pieces: futures::channel::mpsc::UnboundedReceiver<Taken>, ) {`
- `shoal-core/src/server/rehome/manifest.rs::Manifest::write` — 0 `self`, 1 `root` — `pub fn write(&self, root: &Path) -> Result<(), ServerError> {`
- `shoal-core/src/server/replication/snapshot.rs::FileHasher::write` — 0 `self`, 1 `bytes` — `pub fn write(&mut self, mut bytes: &[u8]) {`
- `shoal-core/src/server/shard/objects/write.rs::ObjectTask::write` — 0 `self` — `pub(super) async fn write(&self) -> Outcome {`
- `shoal-core/src/server/tables/storage/fs/order_index/run.rs::Trailer::write` — 0 `self`, 1 `page` — `fn write(&self, page: &mut [u8]) {`
- `shoal-core/src/server/tables/storage/fs/stream.rs::StreamWriter::write` — 0 `self`, 1 `new_usable` — `async fn write(&mut self, new_usable: usize) {`
- `shoal-core/src/server/tables/walk/reads.rs::tests::write` — 0 `map`, 1 `records`, 2 `version` — `async fn write(map: &ArchiveMap, records: &[(Option<u64>, usize)], version: u64) -> Vec<ArchiveEntry> {`
- `shoal-core/src/server/wal/mod.rs::Checkpoint::write` — 0 `self`, 1 `dir` — `pub async fn write(&self, dir: &Path) -> io::Result<()> {`
- `shoal-core/src/server/wal/mod.rs::Retries::write` — 0 `self`, 1 `dir` — `pub async fn write(&self, dir: &Path) -> io::Result<()> {`
- `shoal-loadgen/src/results.rs::Capture::write` — 0 `self`, 1 `dir` — `pub fn write(&self, dir: &Path) -> std::io::Result<()> {`
- `shoal-model/src/bytes/mod.rs::ByteLedger::write` — 0 `self`, 1 `object`, 2 `offset`, 3 `bytes`, 4 `step` — `pub fn write( &mut self, object: &str, offset: u64, bytes: &[u8], step: u64, ) -> Result<WriteId, LedgerError> {`
- `shoal-model/src/scan.rs::tests::write` — 0 `group`, 1 `tablet`, 2 `key`, 3 `index`, 4 `value` — `fn write(group: u64, tablet: u16, key: u64, index: u64, value: Option<u64>) -> ScanWrite {`
- `shoal-model/src/schedule.rs::Builder::write` — 0 `self`, 1 `op`, 2 `tablet`, 3 `target` — `pub fn write(&mut self, op: MutationOp, tablet: TabletId, target: NodeId) -> &mut Self {`
- `shoal-model/src/stripe/group.rs::tests::write` — 0 `op`, 1 `base`, 2 `read_epoch` — `fn write(op: u32, base: u32, read_epoch: u32) -> StripeCommand {`
- `shoal-model/src/stripe/scenarios.rs::write` — 0 `op`, 1 `stripe`, 2 `units` — `fn write(op: u32, stripe: u8, units: &[u8]) -> StripeEvent {`
- `shoal-model/tests/byte_ledger.rs::write` — 0 `ledger`, 1 `offset`, 2 `granules`, 3 `invoke`, 4 `answer` — `fn write( ledger: &mut ByteLedger, offset: u64, granules: &str, invoke: u64, answer: Option<(u64, WriteOutcome)>, ) -> WriteId {`
- `shoal-proto/src/shared/aggregates.rs::AggregateTerm::write` — 0 `self`, 1 `bytes` — `pub fn write(&self, bytes: &mut Vec<u8>) {`
- `shoal-proto/src/shared/aggregates.rs::TermValue::write` — 0 `self`, 1 `bytes` — `pub fn write(&self, bytes: &mut Vec<u8>) {`
- `shoal-proto/src/shared/placement_state/tests.rs::write` — 0 `row`, 1 `missed`, 2 `first`, 3 `count` — `fn write(row: &StripeRow, missed: Option<usize>, first: u32, count: u32) -> StripeRow {`
- `shoal-proto/src/shared/protocol/scan/frames.rs::TabletSet::write` — 0 `self`, 1 `bytes` — `pub fn write(&self, bytes: &mut Vec<u8>) {`
- `shoal-spike-bytes/src/measure.rs::Memory::write` — 0 `self`, 1 `record` — `fn write(&self, record: &mut Record) {`
- …and 6 more named `write`

## 158 · closure-not

`shoal/tests/scan_edges.rs` line 487, in `shoal/tests/scan_edges.rs::two_pages_of_partitions_the_budget_holds_once_each_read_at_once`. The value `tablet`, bound on line 484: `.find(|(tablet, _)| *tablet != first_tablet)`
Through `second`, bound on line 482: `let (second_tablet, second) = (1..)`
Passed to `wide` (a path call) as its argument 0, of 2 arguments

```text
   483 |         .map(|from| groups_in_one_tablet(from, 1))
   484 |         .find(|(tablet, _)| *tablet != first_tablet)
   485 |         .expect("another tablet");
   486 |     let (client, pool) = utils::start_with_conf::<EdgeDb>(conf.clone()).await?;
>  487 |     let rows: Vec<Wide> = (0..1_400).flat_map(|seq| [wide(first[0], seq), wide(second[0], seq)]).collect();
   488 |     insert_all(&client, &rows).await?;
   489 |     pool.exit()?;
   490 |     drop(client);
```

Fns named `wide`:
- `shoal/benches/wire.rs::wide` — 0 `index`, 1 `width` — `fn wide(index: usize, width: usize) -> WideRow {`
- `shoal/tests/aligned_records.rs::wide` — 0 `key` — `fn wide(key: u64) -> WideId {`
- `shoal/tests/scan_edges.rs::wide` — 0 `group`, 1 `seq` — `fn wide(group: u64, seq: u64) -> Wide {`
- `shoal/tests/scan_pages.rs::wide` — 0 `seq` — `fn wide(seq: u64) -> Entry {`

## 159 · closure-not

`shoal-bench/src/render/chart/noise_band.rs` line 152, in `shoal-bench/src/render/chart/noise_band.rs::draw`. The value `index`, bound on line 107: `.map(|(index, group)| legend::Entry::new(group.name.clone(), palette::series(index)))`
Through `entries`, bound on line 104: `let entries: Vec<legend::Entry> = groups`
Passed to `legend::draw` (a path call) as its argument 1, of 2 arguments

```text
   148 |                     .iter()
   149 |                     .map(|point| Circle::new(*point, 3, colour.mix(0.75).filled())),
   150 |             )?;
   151 |         }
>  152 |         legend::draw(&strip, &entries)?;
   153 |         Ok(())
   154 |     })
   155 | }
```

Fns named `draw`:
- `shoal-bench/src/render/chart.rs::draw` — 0 `id`, 1 `aria`, 2 `height`, 3 `draw` — `pub fn draw<F>(id: &str, aria: &str, height: u32, draw: F) -> Result<String> where F: for<'a> FnOnce(&DrawingArea<SVGBackend<'a>, Shift>) -> Result<()>, {`
- `shoal-bench/src/render/chart/bars.rs::draw` — 0 `spec`, 1 `groups`, 2 `series` — `pub fn draw(spec: &Spec, groups: &[String], series: &[Series]) -> Result<String> {`
- `shoal-bench/src/render/chart/hotpath_scopes.rs::draw` — 0 `profile` — `pub fn draw(profile: &HotpathProfile) -> Result<String> {`
- `shoal-bench/src/render/chart/legend.rs::draw` — 0 `area`, 1 `entries` — `pub fn draw<'a>(area: &DrawingArea<SVGBackend<'a>, Shift>, entries: &[Entry]) -> Result<()> {`
- `shoal-bench/src/render/chart/macro_wall_clock.rs::draw` — 0 `points`, 1 `reference` — `pub fn draw(points: &[Point], reference: Option<&Point>) -> Result<String> {`
- `shoal-bench/src/render/chart/micro_delta.rs::draw` — 0 `rows`, 1 `baseline` — `pub fn draw(rows: &[MicroRow], baseline: &str) -> Result<String> {`
- `shoal-bench/src/render/chart/micro_scaling.rs::draw` — 0 `families`, 1 `axis` — `pub fn draw(families: &[Family], axis: ScalingAxis) -> Result<String> {`
- `shoal-bench/src/render/chart/noise_band.rs::draw` — 0 `groups` — `pub fn draw(groups: &[Group]) -> Result<String> {`
- `shoal-bench/src/render/chart/ratio.rs::draw` — 0 `spec`, 1 `series`, 2 `rows` — `pub fn draw(spec: &Spec, series: &[Series], rows: &[Row]) -> Result<String> {`
- `shoal-bench/src/render/chart/stages_stacked.rs::draw` — 0 `report`, 1 `op` — `pub fn draw(report: &StageReport, op: &str) -> Result<String> {`
- `shoal-bench/src/render/chart/sweep.rs::draw` — 0 `spec`, 1 `series` — `pub fn draw(spec: &Spec, series: &[Series]) -> Result<String> {`
- `shoal-bench/src/workloads/harness/keys.rs::Keys::draw` — 0 `self`, 1 `index` — `fn draw(&self, index: u64) -> Seeded {`
- `shoal-core/src/server/budget.rs::Budget::draw` — 0 `_`, 1 `bytes`, 2 `wait` — `pub async fn draw(self: &Arc<Self>, bytes: u64, wait: Duration) -> Result<Permit, Shed> {`
- `shoal-core/src/server/objects/budget.rs::Budget::draw` — 0 `_`, 1 `bytes`, 2 `wait` — `pub async fn draw(self: &Arc<Self>, bytes: u64, wait: Duration) -> Result<Permit, StoreError> {`
- `shoal-core/src/server/objects/store/slice.rs::Slice::draw` — 0 `self`, 1 `bytes` — `async fn draw( &self, bytes: u64, ) -> Result<Option<crate::server::objects::budget::Permit>, StoreError> {`
- `shoal-core/src/server/tables/walk.rs::PageDraws::draw` — 0 `self`, 1 `bytes` — `async fn draw(&mut self, bytes: u64) -> Result<(), crate::server::budget::Shed> {`
- `shoal-loadgen/src/keys.rs::Keys::draw` — 0 `self`, 1 `index` — `fn draw(&self, index: u64) -> Seeded {`
- `shoal-proto/src/shared/rendezvous.rs::draw` — 0 `placed`, 1 `candidate` — `pub const fn draw(placed: u64, candidate: u64) -> u64 {`
- `shoal-spike/src/device/contend.rs::draw` — 0 `rng`, 1 `chunks`, 2 `batch` — `pub fn draw(rng: &mut Rng, chunks: usize, batch: usize) -> Vec<(usize, u64)> {`
- `shoal-spike/src/placement/score.rs::draw` — 0 `group`, 1 `item` — `pub fn draw(group: u64, item: u64) -> u64 {`
- `shoal-top/src/picker.rs::draw` — 0 `ui`, 1 `state` — `pub fn draw(ui: &mut egui::Ui, state: &mut Explorer) {`
- `shoal-top/src/plot.rs::draw` — 0 `ui`, 1 `source`, 2 `selection`, 3 `view` — `pub fn draw(ui: &mut egui::Ui, source: &dyn Source, selection: &Selection, view: View) {`
- `shoal-top/src/prose.rs::draw` — 0 `ui`, 1 `families` — `pub fn draw(ui: &mut egui::Ui, families: &[&FamilyText]) {`
- `shoal-top/src/readout.rs::draw` — 0 `ui`, 1 `palette`, 2 `unit`, 3 `header`, 4 `rows` — `pub fn draw(ui: &mut egui::Ui, palette: &Palette, unit: Unit, header: &str, rows: &[Row]) {`

## 160 · closure-not

`shoal-spike/src/device/slices.rs` line 242, in `shoal-spike/src/device/slices.rs::slice`. The value `payloads`, bound on line 227: `let (w, objects, payloads, written, next) =`
Through `path`, bound on line 239: `let (path, payloads) = (path.clone(), payloads.clone());`
Passed to `io::open` (a path call) as its argument 0, of 2 arguments

```text
   238 |                         join_all((0..6).map(|position| {
   239 |                             let (path, payloads) = (path.clone(), payloads.clone());
   240 |                             async move {
   241 |                                 let name = format!("{batch:06}.{position}");
>  242 |                                 let file = io::open(&path.join(format!("{name}.7")), true).await;
   243 |                                 file.pre_allocate(size + HEADER, false).await.expect("allocated");
   244 |                                 io::write_chunk(&file, &payloads, size, 0).await;
   245 |                                 file.fdatasync().await.expect("synced");
```

Fns named `open`:
- `shoal-client/src/client/objects.rs::Objects::open` — 0 `self`, 1 `path` — `pub async fn open(&self, path: &str) -> Result<ObjectFile<'a, S>, Errors> {`
- `shoal-core/src/server/control/planner.rs::Ledger::open` — 0 `input` — `fn open(input: &PlanInput) -> Self {`
- `shoal-core/src/server/control/store.rs::ControlLog::open` — 0 `dir` — `pub async fn open(dir: &Path) -> io::Result<Self> {`
- `shoal-core/src/server/control/store.rs::ControlStateMachine::open` — 0 `dir` — `pub async fn open(dir: &Path) -> io::Result<Self> {`
- `shoal-core/src/server/control/store.rs::open` — 0 `dir` — `pub async fn open(dir: &Path) -> io::Result<(ControlLog, ControlStateMachine)> {`
- `shoal-core/src/server/objects/archive.rs::ArchiveReader::open` — 0 `path`, 1 `manifest` — `pub async fn open(path: &Path, manifest: &ObjectsManifest) -> Result<Self, String> {`
- `shoal-core/src/server/objects/store/free.rs::FreePool::open` — 0 `dir`, 1 `target`, 2 `held` — `pub fn open(dir: &Path, target: u32, held: &BTreeSet<(u64, u64)>) -> Result<Self, StoreError> {`
- `shoal-core/src/server/objects/store/journal.rs::Journal::open` — 0 `slice`, 1 `dir`, 2 `segment_bytes` — `pub async fn open( slice: SliceId, dir: &Path, segment_bytes: u64, ) -> Result<(Journal, Vec<(Record, Location)>), StoreError> {`
- `shoal-core/src/server/objects/store/mod.rs::open` — 0 `path`, 1 `create` — `pub(crate) async fn open(path: &Path, create: bool) -> Result<Rc<DmaFile>, StoreError> {`
- `shoal-core/src/server/objects/store/slice.rs::Slice::open` — 0 `device`, 1 `state`, 2 `options`, 3 `background` — `pub async fn open( device: Arc<DeviceState>, state: Arc<SliceState>, options: SliceOptions, background: Option<TaskQueueHandle>, ) -> Result<Rc<Slice>, StoreErr…`
- `shoal-core/src/server/replication/snapshot.rs::SnapshotReader::open` — 0 `path` — `pub async fn open(path: &Path) -> io::Result<Self> {`
- `shoal-core/src/server/tables/persistent.rs::open` — 0 `answered` — `pub(crate) fn open<P>( answered: Option<(Uuid, Uuid, StageStamps, Response<P>)>, ) -> Option<(Uuid, Uuid, StageStamps, Answer<Response<P>>)> {`
- `shoal-core/src/server/tables/storage/fs/index/mod.rs::PagedIndex::open` — 0 `dir`, 1 `temp_dir`, 2 `shard`, 3 `conf` — `pub async fn open( dir: &Path, temp_dir: &Path, shard: &str, conf: &ArchiveMapConf, ) -> Result<(Self, MapState), ServerError> {`
- `shoal-core/src/server/tables/storage/fs/index/mod.rs::tests::open` — 0 `dir`, 1 `conf` — `async fn open(dir: &Path, conf: &ArchiveMapConf) -> PagedIndex {`
- `shoal-core/src/server/tables/storage/fs/index/run.rs::Run::open` — 0 `path`, 1 `id` — `pub async fn open(path: PathBuf, id: u64) -> Result<Self, ServerError> {`
- `shoal-core/src/server/tables/storage/fs/order_index/merge.rs::RunSource::open` — 0 `run` — `async fn open(run: Rc<OrderRun>) -> Result<Self, ServerError> {`
- `shoal-core/src/server/tables/storage/fs/order_index/mod.rs::Deltas::open` — 0 `self` — `fn open(&self) -> u64 {`
- `shoal-core/src/server/tables/storage/fs/order_index/mod.rs::OrderIndex::open` — 0 `dir`, 1 `shard` — `pub async fn open(dir: &Path, shard: &str) -> Result<Self, ServerError> {`
- `shoal-core/src/server/tables/storage/fs/order_index/run.rs::OrderRun::open` — 0 `path`, 1 `id`, 2 `budget` — `pub async fn open(path: PathBuf, id: u64, budget: &mut Budget) -> Result<Self, ServerError> {`
- `shoal-core/src/server/wal/direct.rs::DirectSegment::open` — 0 `path`, 1 `capacity`, 2 `share` — `pub async fn open(path: &Path, capacity: u64, share: bool) -> io::Result<Self> {`
- `shoal-core/src/server/wal/mod.rs::ShardWal::open` — 0 `dir`, 1 `segment_bytes`, 2 `cache_bound` — `pub async fn open(dir: &Path, segment_bytes: u64, cache_bound: usize) -> io::Result<Self> {`
- `shoal-loadgen/src/dataset.rs::Dataset::open` — 0 `root` — `pub fn open<S: DatasetSupport>(root: &Path) -> Result<Self, Refusals> {`
- `shoal-proto/src/shared/auth.rs::CredentialStore::open` —  — `pub fn open() -> Self {`
- `shoal-proto/src/shared/protocol/stream.rs::Inbound::open#2` — 0 `self`, 1 `id`, 2 `declared`, 3 `hold`, 4 `sink` — `pub fn open( &mut self, id: Uuid, declared: u64, hold: Hold, sink: T, ) -> Result<(), StreamFault> {`
- `shoal-spike-small/src/holder/io.rs::open` — 0 `path`, 1 `create` — `pub async fn open(path: &Path, create: bool) -> std::io::Result<DmaFile> {`
- `shoal-spike-small/src/lane.rs::Lane::open` — 0 `addr`, 1 `tls` — `pub async fn open(addr: SocketAddr, tls: &LaneTls) -> color_eyre::Result<Lane> {`
- `shoal-spike-small/src/lane.rs::Pool::open` — 0 `name`, 1 `addr`, 2 `lanes`, 3 `tls` — `pub async fn open(name: &str, addr: SocketAddr, lanes: usize, tls: &LaneTls) -> color_eyre::Result<Pool> {`
- `shoal-spike/src/device/arm.rs::Arm::open` — 0 `root`, 1 `count` — `pub async fn open(root: &Path, count: usize) -> Arm {`
- `shoal-spike/src/device/foreground.rs::Fg::open` — 0 `places`, 1 `load` — `pub async fn open(places: &Places, load: Load) -> Fg {`
- `shoal-spike/src/device/io.rs::open` — 0 `path`, 1 `create` — `pub async fn open(path: &Path, create: bool) -> DmaFile {`
- …and 10 more named `open`

## 161 · let

`shoal/tests/cluster_fixture.rs` line 9554, in `shoal/tests/cluster_fixture.rs::scheduled_scrub_quarantines_without_an_operator`. The value `cluster`, bound on line 9537: `let mut cluster = Cluster::builder()`
Through `addr0`, bound on line 9553: `let addr0 = cluster.node(0).endpoints.client.to_string();`
Passed to `pinned` (a path call) as its argument 0, of 1 arguments

```text
  9550 |     // setup writes retry: on a loaded host a commit can outlast the write timeout before
  9551 |     // anything the test is about has happened (item 142)
  9552 |     let seed = || shoal::client::SendOptions::new().retry(Duration::from_secs(30));
  9553 |     let addr0 = cluster.node(0).endpoints.client.to_string();
> 9554 |     let client = pinned(&addr0).await.map_err(ok)?;
  9555 |     let hashed = |key: u64| {
  9556 |         <Note as shoal::shared::traits::PartitionKeySupport>::get_partition_key_from_values(&key)
  9557 |     };
```

Fns named `pinned`:
- `shoal-spike/src/driver/mod.rs::pinned` — 0 `cpu`, 1 `section` — `fn pinned<F: FnOnce() -> Vec<SideOut> + Send>(cpu: usize, section: F) -> Vec<SideOut> {`
- `shoal/tests/cluster_fixture.rs::pinned` — 0 `addr` — `async fn pinned(addr: impl ToString) -> Result<Shoal<TestDbClient>, shoal::Errors> {`

## 162 · let

`shoal-spike/src/device/rebuild.rs` line 545, in `shoal-spike/src/device/rebuild.rs::run`. The value `rs21`, bound on line 527: `let rs21 = Population::open(&stripes::population_dir(&paths.base, Layout::Rs21), Layout::Rs21, paths.rs21).await;`
Through `rig`, bound on line 540: `let rig = Rc::new(Rig { fg, rs42, rs21, ring, pool, codecs, queue: background::queue(goal_us), devices, rotational, goal_us });`
Passed to `side` (a path call) as its argument 0, of 5 arguments

```text
   541 |         let mut outs = Vec::new();
   542 |         let declared: Vec<(usize, Side)> = sides.into_iter().enumerate().collect();
   543 |         for (index, one) in ordered(&declared, round) {
   544 |             let window = Window::new(windows.0, windows.1);
>  545 |             outs.push(side(rig.clone(), one, window, round, index).await);
   546 |             super::settle(&paths.pool).await;
   547 |         }
   548 |         // every file closed before the executor ends
```

Fns named `side`:
- `shoal-spike/src/device/contend.rs::side` — 0 `rig`, 1 `order`, 2 `batch`, 3 `offered`, 4 `window`, 5 `devices`, 6 `seed` — `async fn side(rig: &Rig, order: Order, batch: usize, offered: f64, window: Window, devices: Devices, seed: u64) -> SideOut {`
- `shoal-spike/src/device/deep.rs::side` — 0 `rig`, 1 `side`, 2 `window`, 3 `round`, 4 `index` — `async fn side(rig: Rc<Rig>, side: Side, window: Window, round: u32, index: usize) -> SideOut {`
- `shoal-spike/src/device/rebuild.rs::side` — 0 `rig`, 1 `side`, 2 `window`, 3 `round`, 4 `index` — `async fn side(rig: Rc<Rig>, side: Side, window: Window, round: u32, index: usize) -> SideOut {`
- `shoal-spike/src/device/scrub.rs::side` — 0 `arm`, 1 `journal`, 2 `payloads`, 3 `budget`, 4 `window`, 5 `devices` — `async fn side(arm: Rc<Arm>, journal: Rc<Journal>, payloads: Rc<Payloads>, budget: Option<f64>, window: Window, devices: Devices) -> SideOut {`
- `shoal-spike/src/device/shared.rs::side` — 0 `ctx`, 1 `paths`, 2 `arrangement` — `fn side(ctx: &Ctx, paths: &Paths, arrangement: Arrangement) -> SideOut {`

## 163 · let

`shoal-core/src/server/tables/storage/fs/order_index/tests.rs` line 1210, in `shoal-core/src/server/tables/storage/fs/order_index/tests.rs::a_snapshot_reads_its_entries_as_they_stood`. The value `maps`, bound on line 1203: `let maps = dir.path().to_path_buf();`
Through `index`, bound on line 1205: `let index = OrderIndex::open(&maps, "Shard-0").await.expect("an index");`
Passed to `commit` (a method call) as its receiver, of 1 arguments

```text
  1206 |         // three thousand days, every other one removed, committed in parts
  1207 |         for day in 0..3000u32 {
  1208 |             index.put(&key_in(9, 4, day), u64::from(day), &[], 1).expect("a put");
  1209 |         }
> 1210 |         index.commit(Through::All).await.expect("a commit");
  1211 |         for day in (0..3000u32).filter(|day| day % 2 == 1) {
  1212 |             index.remove(&key_in(9, 4, day), 2).expect("a removal");
  1213 |         }
```

Fns named `commit`:
- `shoal-core/src/server/shard/backup.rs::BackupContext::commit` — 0 `self`, 1 `progress` — `async fn commit(&self, progress: GroupBackup) -> Result<(), String> {`
- `shoal-core/src/server/shard/migrate.rs::MoveContext::commit` — 0 `self`, 1 `progress` — `async fn commit(&self, progress: &GroupMove) -> Result<(), String> {`
- `shoal-core/src/server/shard/objects/recover.rs::Recovery::commit` — 0 `self`, 1 `meta`, 2 `row`, 3 `position`, 4 `corrupt`, 5 `epoch` — `async fn commit(&self, meta: &Meta<D>, row: &StripeRow, position: usize, corrupt: &[usize], epoch: u64) -> Result<Rebuilt, String> {`
- `shoal-core/src/server/shard/repair.rs::DriverContext::commit` — 0 `self`, 1 `progress` — `async fn commit(&self, progress: GroupRepair) -> Result<(), String> {`
- `shoal-core/src/server/shard/restore.rs::RestoreContext::commit` — 0 `self`, 1 `progress` — `async fn commit(&self, progress: GroupRestore) -> Result<(), String> {`
- `shoal-core/src/server/tables/storage.rs::StorageSupport::commit` — 0 `self`, 1 `data` — `async fn commit<D: RkyvSupport>(&mut self, data: &D) -> Result<u64, ServerError>;`
- `shoal-core/src/server/tables/storage/fs.rs::<FileSystem as StorageSupport>::commit` — 0 `self`, 1 `data` — `async fn commit<I: RkyvSupport>(&mut self, data: &I) -> Result<u64, ServerError> {`
- `shoal-core/src/server/tables/storage/fs/index/mod.rs::PagedIndex::commit` — 0 `self`, 1 `state` — `pub async fn commit(&self, state: MapState) -> Result<(), ServerError> {`
- `shoal-core/src/server/tables/storage/fs/map.rs::ArchiveMap::commit` — 0 `self` — `pub async fn commit(&self) -> Result<(), ServerError> {`
- `shoal-core/src/server/tables/storage/fs/order_index/mod.rs::OrderIndex::commit` — 0 `self`, 1 `through` — `pub async fn commit(&self, through: Through) -> Result<CommitReport, ServerError> {`
- `shoal-core/src/server/tables/storage/none.rs::<NoStorage as StorageSupport>::commit` — 0 `self`, 1 `_data` — `async fn commit<I: RkyvSupport>(&mut self, _data: &I) -> Result<u64, ServerError> {`
- `shoal-core/src/server/tables/storage/none.rs::Watermark::commit` — 0 `self` — `fn commit(&mut self) -> u64 {`
- `shoal-model/src/stripe/world.rs::StripeWorld::commit` — 0 `self`, 1 `stripe`, 2 `cmd` — `pub fn commit( &mut self, stripe: StripeIx, cmd: &crate::stripe::group::StripeCommand, ) -> crate::stripe::group::Decision {`
- `shoal-proto/src/shared/stripes.rs::StripeRow::commit` — 0 `self`, 1 `write` — `pub fn commit(&self, write: &WriteCommit) -> Self {`
- `shoal-spike-rows/src/measure/mod.rs::commit` — 0 `kind`, 1 `key`, 2 `read` — `pub fn commit(kind: Kind, key: &Key, read: u64) -> Query {`

## 164 · let

`shoal-bench/src/run.rs` line 146, in `shoal-bench/src/run.rs::run_capture`. The value `conf`, bound on line 88: `let conf = if args.conf.is_absolute() {`
Through `inputs`, bound on line 101: `let inputs = PlanInputs {`
Passed to `execute` (a path call) as its argument 1, of 4 arguments

```text
   142 |     std::fs::create_dir_all(&scratch).with_context(|| format!("creating {}", scratch.display()))?;
   143 |     // anything criterion wrote before this instant is left over from an earlier capture
   144 |     let started = SystemTime::now();
   145 |     // execute, keeping the restore for afterwards whatever happens
>  146 |     let outcome = execute(&plan, &inputs, args, started);
   147 |     if let Some(restore) = &plan.restore {
   148 |         println!("\n=== restoring the uninstrumented build ===");
   149 |         // a restore that fails is reported and does not mask the failure that got us here
```

Fns named `execute`:
- `shoal-bench/src/run.rs::execute` — 0 `plan`, 1 `inputs`, 2 `args`, 3 `started` — `fn execute( plan: &Plan, inputs: &PlanInputs, args: &RunArgs, started: SystemTime, ) -> Result<BTreeMap<Layer, LayerRecord>> {`
- `shoal-core/src/server/shard/objects/mod.rs::ObjectTask::execute` — 0 `self` — `pub(crate) async fn execute(&self) -> Outcome {`

## 165 · let

`shoal-core/src/server/control/plane.rs` line 1830, in `shoal-core/src/server/control/plane.rs::serve`. The value `startup`, bound on line 1741: `async fn serve(startup: Startup) -> Result<(), ServerError> {`
Through `dial`, bound on line 1742: `let Startup {`
Passed to `PeerNetwork::new` (a path call) as its argument 1, of 4 arguments

```text
  1826 |             .into(),
  1827 |         );
  1828 |     }
  1829 |     // the network the group drives its peers with, dialling committed records
> 1830 |     let network = PeerNetwork::new(local.clone(), dial, tls.clone(), transport.clone());
  1831 |     let raft = Raft::<ControlConfig, ControlStateMachine>::new(
  1832 |         node,
  1833 |         Arc::new(config),
```

Fns named `new`:
- `shoal-core/src/server/control/network.rs::PeerNetwork::new` — 0 `local`, 1 `dial`, 2 `tls`, 3 `transport` — `pub fn new( local: Rc<RefCell<Local>>, dial: BTreeMap<NodeId, DialOverride>, tls: PeerTlsHolder, transport: Transport, ) -> Self {`
- `examples/tmdb_dataset/src/bench.rs::KindStats::new` —  — `fn new() -> Self {`
- `examples/tmdb_dataset/src/bench.rs::Window::new` —  — `fn new() -> Self {`
- `examples/tmdb_dataset/src/load.rs::Pipeline::new` — 0 `queries_tx`, 1 `capacity` — `fn new(queries_tx: ShoalQueryStream<TmdbClient>, capacity: usize) -> Self {`
- `examples/tmdb_dataset/src/walk.rs::PageCheck::new` — 0 `tablet` — `pub fn new(tablet: u16) -> Self {`
- `shoal-bench/src/fingerprint.rs::RealFacts::new` — 0 `root` — `pub fn new<P: Into<PathBuf>>(root: P) -> Self {`
- `shoal-bench/src/model/macro_layer.rs::MacroCaptureV2::new` — 0 `label` — `pub fn new(label: Option<String>) -> Self {`
- `shoal-bench/src/model/micro.rs::MicroCapture::new` — 0 `captured` — `pub fn new<S: Into<String>>(captured: S) -> Self {`
- `shoal-bench/src/model/stages.rs::StageReports::new` — 0 `reports` — `pub fn new(reports: BTreeMap<String, StageReport>) -> Self {`
- `shoal-bench/src/registry.rs::BenchId::new` — 0 `layer`, 1 `id` — `pub fn new<S: Into<String>>(layer: Layer, id: S) -> Self {`
- `shoal-bench/src/render/chart/legend.rs::Entry::new` — 0 `name`, 1 `colour` — `pub fn new<N: Into<String>>(name: N, colour: RGBColor) -> Self {`
- `shoal-bench/src/render/chart/sweep.rs::Scale::new` — 0 `range`, 1 `axis` — `pub(super) fn new(range: std::ops::Range<f64>, axis: Axis) -> Self {`
- `shoal-bench/src/store.rs::Store::new` — 0 `root` — `pub fn new<P: Into<PathBuf>>(root: P) -> Self {`
- `shoal-bench/src/workloads/cluster_background.rs::Background::new` —  — `pub fn new() -> Self {`
- `shoal-bench/src/workloads/cluster_backup.rs::Backup::new` —  — `pub fn new() -> Self {`
- `shoal-bench/src/workloads/cluster_failover.rs::Failover::new` —  — `pub fn new() -> Self {`
- `shoal-bench/src/workloads/cluster_migration.rs::Migration::new` —  — `pub fn new() -> Self {`
- `shoal-bench/src/workloads/cluster_rebalance.rs::Rebalance::new` — 0 `kind` — `pub fn new(kind: RebalanceKind) -> Self {`
- `shoal-bench/src/workloads/encryption.rs::Encryption::new` — 0 `axis`, 1 `wire`, 2 `row_bytes`, 3 `depth`, 4 `clients` — `fn new(axis: Axis, wire: Wire, row_bytes: u64, depth: u32, clients: u32) -> Self {`
- `shoal-bench/src/workloads/harness/keys.rs::Keys::new` — 0 `distribution`, 1 `count`, 2 `seed`, 3 `stream` — `pub fn new(distribution: KeyDistribution, count: u64, seed: u64, stream: &str) -> Self {`
- `shoal-bench/src/workloads/harness/seed.rs::Seeded::new` — 0 `seed` — `pub fn new(seed: u64) -> Self {`
- `shoal-bench/src/workloads/stage_log.rs::StageLog::new` —  — `pub fn new() -> Self {`
- `shoal-bench/src/workloads/stage_log.rs::StageLog::new#2` —  — `pub fn new() -> Self {`
- `shoal-client/src/client.rs::ClientOptions::new` —  — `pub fn new() -> Self {`
- `shoal-client/src/client.rs::Parts::new` — 0 `endpoints`, 1 `options` — `pub(crate) fn new(endpoints: Vec<SocketAddr>, options: ClientOptions) -> Self {`
- `shoal-client/src/client.rs::Shoal::new` — 0 `addr` — `pub async fn new<A: ToSocketAddrs>(addr: A) -> Result<Self, Errors> where for<'a> <<S as QuerySupport>::ResponseKinds as Archive>::Archived: rkyv::bytecheck::Ch…`
- `shoal-client/src/client.rs::ShoalConnectionManager::new` — 0 `endpoints`, 1 `handshake_timeout`, 2 `proxy_tx`, 3 `dead_conns`, 4 `writers`, 5 `peer_max_frame_bytes`, 6 `peer_max_body`, 7 `schema_fingerprint`, 8 `options`, 9 `streams`, 10 `shutting_down` — `pub fn new( endpoints: Vec<SocketAddr>, handshake_timeout: std::time::Duration, proxy_tx: AsyncSender<(u64, Option<NodeId>, OwnedReadHalf)>, dead_conns: &Arc<Ha…`
- `shoal-client/src/client.rs::ShoalResponse::new` — 0 `buff`, 1 `stamps`, 2 `token`, 3 `bundle`, 4 `framing` — `pub(super) fn new( buff: AlignedVec, stamps: ClientStamps, token: Option<SessionToken>, bundle: Uuid, framing: Framing, ) -> Result<Self, Errors> where for<'a> …`
- `shoal-client/src/client.rs::ShoalTcpProxy::new` — 0 `proxy_rx`, 1 `channel_map`, 2 `dead_conns`, 3 `is_shutting_down`, 4 `topology`, 5 `suspects`, 6 `hints`, 7 `streams` — `pub fn new( proxy_rx: AsyncReceiver<(u64, Option<NodeId>, OwnedReadHalf)>, channel_map: &Arc<HashMap<Uuid, Waiter>>, dead_conns: &Arc<HashMap<u64, ()>>, is_shut…`
- `shoal-client/src/client.rs::TcpProxy::new` — 0 `reader`, 1 `conn_id`, 2 `channel_map`, 3 `dead_conns`, 4 `is_shutting_down`, 5 `topology` — `pub fn new( reader: OwnedReadHalf, conn_id: u64, channel_map: &Arc<HashMap<Uuid, Waiter>>, dead_conns: &Arc<HashMap<u64, ()>>, is_shutting_down: &Arc<AtomicBool…`
- …and 259 more named `new`

## 166 · let

`shoal-proto/src/shared/pool_placement/tests.rs` line 421, in `shoal-proto/src/shared/pool_placement/tests.rs::exceptions_keep_the_domain_rule_and_even_the_fill`. The value `map`, bound on line 415: `let map = generated(11, 6, 2, None);`
Through `balanced`, bound on line 419: `let mut balanced = map.clone();`
Passed to `View::new` (a path call) as its argument 0, of 4 arguments

```text
   417 |     let view = View::new(&map, "p", &pool, map.generation);
   418 |     let found = exceptions_for(&view, 3, 1, 0.05, 100_000);
   419 |     let mut balanced = map.clone();
   420 |     balanced.set_exceptions("p", 3, &found);
>  421 |     let after = View::new(&balanced, "p", &pool, balanced.generation);
   422 |     let mut loads: BTreeMap<DeviceId, u64> = BTreeMap::new();
   423 |     for answer in answers(&after, 3, 1) {
   424 |         // still never two slices of one host
```

Fns named `new`:
- `shoal-proto/src/shared/pool_placement.rs::View::new` — 0 `map`, 1 `name`, 2 `pool`, 3 `generation` — `pub fn new(map: &PoolMap, name: &str, pool: &PoolSpec, generation: u64) -> Self {`
- `shoal-spike/src/placement/candidates.rs::View::new` — 0 `shape`, 1 `pool` — `pub fn new(shape: &Shape, pool: &Pool) -> Self {`
- `examples/tmdb_dataset/src/bench.rs::KindStats::new` —  — `fn new() -> Self {`
- `examples/tmdb_dataset/src/bench.rs::Window::new` —  — `fn new() -> Self {`
- `examples/tmdb_dataset/src/load.rs::Pipeline::new` — 0 `queries_tx`, 1 `capacity` — `fn new(queries_tx: ShoalQueryStream<TmdbClient>, capacity: usize) -> Self {`
- `examples/tmdb_dataset/src/walk.rs::PageCheck::new` — 0 `tablet` — `pub fn new(tablet: u16) -> Self {`
- `shoal-bench/src/fingerprint.rs::RealFacts::new` — 0 `root` — `pub fn new<P: Into<PathBuf>>(root: P) -> Self {`
- `shoal-bench/src/model/macro_layer.rs::MacroCaptureV2::new` — 0 `label` — `pub fn new(label: Option<String>) -> Self {`
- `shoal-bench/src/model/micro.rs::MicroCapture::new` — 0 `captured` — `pub fn new<S: Into<String>>(captured: S) -> Self {`
- `shoal-bench/src/model/stages.rs::StageReports::new` — 0 `reports` — `pub fn new(reports: BTreeMap<String, StageReport>) -> Self {`
- `shoal-bench/src/registry.rs::BenchId::new` — 0 `layer`, 1 `id` — `pub fn new<S: Into<String>>(layer: Layer, id: S) -> Self {`
- `shoal-bench/src/render/chart/legend.rs::Entry::new` — 0 `name`, 1 `colour` — `pub fn new<N: Into<String>>(name: N, colour: RGBColor) -> Self {`
- `shoal-bench/src/render/chart/sweep.rs::Scale::new` — 0 `range`, 1 `axis` — `pub(super) fn new(range: std::ops::Range<f64>, axis: Axis) -> Self {`
- `shoal-bench/src/store.rs::Store::new` — 0 `root` — `pub fn new<P: Into<PathBuf>>(root: P) -> Self {`
- `shoal-bench/src/workloads/cluster_background.rs::Background::new` —  — `pub fn new() -> Self {`
- `shoal-bench/src/workloads/cluster_backup.rs::Backup::new` —  — `pub fn new() -> Self {`
- `shoal-bench/src/workloads/cluster_failover.rs::Failover::new` —  — `pub fn new() -> Self {`
- `shoal-bench/src/workloads/cluster_migration.rs::Migration::new` —  — `pub fn new() -> Self {`
- `shoal-bench/src/workloads/cluster_rebalance.rs::Rebalance::new` — 0 `kind` — `pub fn new(kind: RebalanceKind) -> Self {`
- `shoal-bench/src/workloads/encryption.rs::Encryption::new` — 0 `axis`, 1 `wire`, 2 `row_bytes`, 3 `depth`, 4 `clients` — `fn new(axis: Axis, wire: Wire, row_bytes: u64, depth: u32, clients: u32) -> Self {`
- `shoal-bench/src/workloads/harness/keys.rs::Keys::new` — 0 `distribution`, 1 `count`, 2 `seed`, 3 `stream` — `pub fn new(distribution: KeyDistribution, count: u64, seed: u64, stream: &str) -> Self {`
- `shoal-bench/src/workloads/harness/seed.rs::Seeded::new` — 0 `seed` — `pub fn new(seed: u64) -> Self {`
- `shoal-bench/src/workloads/stage_log.rs::StageLog::new` —  — `pub fn new() -> Self {`
- `shoal-bench/src/workloads/stage_log.rs::StageLog::new#2` —  — `pub fn new() -> Self {`
- `shoal-client/src/client.rs::ClientOptions::new` —  — `pub fn new() -> Self {`
- `shoal-client/src/client.rs::Parts::new` — 0 `endpoints`, 1 `options` — `pub(crate) fn new(endpoints: Vec<SocketAddr>, options: ClientOptions) -> Self {`
- `shoal-client/src/client.rs::Shoal::new` — 0 `addr` — `pub async fn new<A: ToSocketAddrs>(addr: A) -> Result<Self, Errors> where for<'a> <<S as QuerySupport>::ResponseKinds as Archive>::Archived: rkyv::bytecheck::Ch…`
- `shoal-client/src/client.rs::ShoalConnectionManager::new` — 0 `endpoints`, 1 `handshake_timeout`, 2 `proxy_tx`, 3 `dead_conns`, 4 `writers`, 5 `peer_max_frame_bytes`, 6 `peer_max_body`, 7 `schema_fingerprint`, 8 `options`, 9 `streams`, 10 `shutting_down` — `pub fn new( endpoints: Vec<SocketAddr>, handshake_timeout: std::time::Duration, proxy_tx: AsyncSender<(u64, Option<NodeId>, OwnedReadHalf)>, dead_conns: &Arc<Ha…`
- `shoal-client/src/client.rs::ShoalResponse::new` — 0 `buff`, 1 `stamps`, 2 `token`, 3 `bundle`, 4 `framing` — `pub(super) fn new( buff: AlignedVec, stamps: ClientStamps, token: Option<SessionToken>, bundle: Uuid, framing: Framing, ) -> Result<Self, Errors> where for<'a> …`
- `shoal-client/src/client.rs::ShoalTcpProxy::new` — 0 `proxy_rx`, 1 `channel_map`, 2 `dead_conns`, 3 `is_shutting_down`, 4 `topology`, 5 `suspects`, 6 `hints`, 7 `streams` — `pub fn new( proxy_rx: AsyncReceiver<(u64, Option<NodeId>, OwnedReadHalf)>, channel_map: &Arc<HashMap<Uuid, Waiter>>, dead_conns: &Arc<HashMap<u64, ()>>, is_shut…`
- …and 259 more named `new`

## 167 · let-not

`shoal/tests/cluster_fixture.rs` line 13755, in `shoal/tests/cluster_fixture.rs::a_crash_mid_compaction_leaves_every_note_readable`. The value `keys`, bound on line 13753: `let keys: Vec<u64> = (1..=8_000).collect();`
Through `chunk`, bound on line 13754: `for chunk in keys.chunks(500) {`
Passed to `write_notes_batch` (a path call) as its argument 1, of 3 arguments

```text
 13751 |     assert!(armed.get("ok").is_some(), "{armed}");
 13752 |     let text = "n".to_string();
 13753 |     let keys: Vec<u64> = (1..=8_000).collect();
 13754 |     for chunk in keys.chunks(500) {
>13755 |         write_notes_batch(&addr, chunk, &text).await?;
 13756 |     }
 13757 |     // seal the segment and compact it, until the node dies inside the pass
 13758 |     let deadline = std::time::Instant::now() + Duration::from_secs(120);
```

Fns named `write_notes_batch`:
- `shoal/tests/cluster_fixture.rs::write_notes_batch` — 0 `addr`, 1 `keys`, 2 `text` — `async fn write_notes_batch(addr: &str, keys: &[u64], text: &str) -> Result<(), FixtureError> {`

## 168 · let-not

`shoal-spike-small/src/wire.rs` line 348, in `shoal-spike-small/src/wire.rs::Request::frame`. The value `seed`, bound on line 322: `let (kind, body) = match self {`
Through `kind`, bound on line 322: `let (kind, body) = match self {`
Passed to `frame` (a path call) as its argument 0, of 2 arguments

```text
   344 |             } => (Kind::Verify, range_body(*slot, *offset, *len, *seed, *object)),
   345 |             Request::Stats => (Kind::Stats, Vec::new()),
   346 |             Request::Probe { count } => (Kind::Probe, count.to_le_bytes().to_vec()),
   347 |         };
>  348 |         frame(kind, &body)
   349 |     }
   350 | 
   351 |     /// A request from its kind and body; a stage is read apart, since its bytes go straight to
```

Fns named `frame`:
- `shoal-client/src/client/routing.rs::tests::frame` — 0 `members`, 1 `rf`, 2 `weights` — `fn frame(members: u64, rf: u32, weights: &[u32]) -> TopologyFrame {`
- `shoal-client/src/client/scans/cluster/tests.rs::frame` —  — `fn frame() -> TopologyFrame {`
- `shoal-core/src/server/map.rs::TabletMap::frame` — 0 `self` — `pub fn frame(&self) -> TopologyFrame {`
- `shoal-core/src/server/tables/storage/fs/stream_tests.rs::frame` — 0 `data` — `fn frame(data: &[u8]) -> Vec<u8> {`
- `shoal-proto/src/shared/protocol/handshake.rs::Hello::frame` — 0 `self`, 1 `max_frame_bytes` — `pub const fn frame( &self, max_frame_bytes: u32, ) -> Result<[u8; HANDSHAKE_FRAME_LEN], ProtocolError> {`
- `shoal-proto/src/shared/protocol/handshake.rs::HelloAck::frame` — 0 `self`, 1 `max_frame_bytes` — `pub const fn frame( &self, max_frame_bytes: u32, ) -> Result<[u8; HANDSHAKE_FRAME_LEN], ProtocolError> {`
- `shoal-proto/src/shared/protocol/peer/hello.rs::PeerHello::frame` — 0 `self`, 1 `lineage`, 2 `max_frame_bytes` — `pub fn frame(&self, lineage: &[u64], max_frame_bytes: u32) -> Result<Vec<u8>, ProtocolError> {`
- `shoal-proto/src/shared/protocol/peer/hello.rs::PeerHelloAck::frame` — 0 `self`, 1 `lineage`, 2 `max_frame_bytes` — `pub fn frame(&self, lineage: &[u64], max_frame_bytes: u32) -> Result<Vec<u8>, ProtocolError> {`
- `shoal-proto/src/shared/routes.rs::tests::frame` —  — `fn frame() -> TopologyFrame {`
- `shoal-spike-small/src/wire.rs::Request::frame` — 0 `self` — `pub fn frame(&self) -> Vec<u8> {`
- `shoal-spike-small/src/wire.rs::frame` — 0 `kind`, 1 `body` — `pub fn frame(kind: Kind, body: &[u8]) -> Vec<u8> {`
- `shoal-spike/src/stream/server.rs::frame` — 0 `kind`, 1 `flags`, 2 `body` — `pub fn frame(kind: Kind, flags: u16, body: &[u8]) -> Vec<u8> {`
- `shoal/tests/scan_pages.rs::Scan::frame` — 0 `self` — `fn frame(&self) -> ScanPage {`
- `shoal/tests/scan_rows.rs::Scan::frame` — 0 `self` — `fn frame(&self) -> ScanPage {`
- `shoaladm/src/cluster/stats.rs::tests::frame` —  — `fn frame() -> shoal::serde_json::Value {`

## 169 · let-not

`shoal-client/src/client/scans.rs` line 2258, in `shoal-client/src/client/scans.rs::Scan::settle_cluster`. The value `body`, bound on line 2202: `let (answer, body, longest) = match outcome {`
Through `bytes`, bound on line 2231: `let bytes = body.len() as u64;`
Passed to `count_page` (a method call) as its argument 2, of 4 arguments

```text
  2254 |             .refusals
  2255 |             .iter()
  2256 |             .filter(|refusal| refusal.code == ErrorCode::HostedElsewhere)
  2257 |             .count() as u64;
> 2258 |         self.count_page(&answer, rows.len(), bytes, longest);
  2259 |         if moved {
  2260 |             // a page that moved the scan on is progress
  2261 |             self.progressed = now;
```

Fns named `count_page`:
- `shoal-client/src/client/scans.rs::Scan::count_page` — 0 `self`, 1 `answer`, 2 `rows`, 3 `bytes`, 4 `longest` — `fn count_page(&mut self, answer: &ScanAnswer, rows: usize, bytes: u64, longest: u32) {`

## 170 · let-not

`shoal/tests/cluster_fixture.rs` line 1708, in `shoal/tests/cluster_fixture.rs::cluster_server_child`. The value `request`, bound on line 1449: `let request = child_request();`
Through `conf`, bound on line 1489: `let mut conf = utils::build_crash_config(&request.dir, 0)`
Passed to `auth` (a method call) as its receiver, of 1 arguments

```text
  1704 |                 }
  1705 |                 for (user, table, privileges) in &staged.grants {
  1706 |                     auth = auth.grant(user, table, *privileges);
  1707 |                 }
> 1708 |                 conf = conf.auth(auth);
  1709 |             }
  1710 |         }
  1711 |         conf = conf.cluster(block);
```

Fns named `auth`:
- `shoal-core/src/server/conf.rs::Conf::auth#2` — 0 `self`, 1 `auth` — `pub fn auth(mut self, auth: Auth) -> Self {`
- `shoal/tests/cluster/mod.rs::ClusterBuilder::auth#2` — 0 `self`, 1 `user`, 2 `password` — `pub fn auth(mut self, user: &str, password: &str) -> Self {`

## 171 · let-not

`shoal-core/src/server/shard/migrate.rs` line 250, in `shoal-core/src/server/shard/migrate.rs::MoveContext::committed_nodes`. The value `self`, bound on line 248: `fn committed_nodes(&self) -> BTreeSet<ShardAddr> {`
Through `watch`, bound on line 249: `let watch = self.raft.metrics();`
Passed to `borrow_watched` (a method call) as its receiver, of 0 arguments

```text
   246 | 
   247 |     /// Every member the committed configuration names, voter or learner
   248 |     fn committed_nodes(&self) -> BTreeSet<ShardAddr> {
   249 |         let watch = self.raft.metrics();
>  250 |         let metrics = watch.borrow_watched();
   251 |         metrics
   252 |             .committed_membership_config
   253 |             .membership()
```

Fns named `borrow_watched`:
- `shoal-core/src/server/control/runtime/watch.rs::<Receiver as WatchReceiver<GlommioWatch, T>>::borrow_watched` — 0 `self` — `fn borrow_watched(&self) -> Ref<'_, T> {`
- `shoal-core/src/server/control/runtime/watch.rs::<Sender as WatchSender<GlommioWatch, T>>::borrow_watched` — 0 `self` — `fn borrow_watched(&self) -> Ref<'_, T> {`

## 172 · let-not

`shoal-spike-small/src/wire.rs` line 348, in `shoal-spike-small/src/wire.rs::Request::frame`. The value `slot`, bound on line 322: `let (kind, body) = match self {`
Through `kind`, bound on line 322: `let (kind, body) = match self {`
Passed to `frame` (a path call) as its argument 0, of 2 arguments

```text
   344 |             } => (Kind::Verify, range_body(*slot, *offset, *len, *seed, *object)),
   345 |             Request::Stats => (Kind::Stats, Vec::new()),
   346 |             Request::Probe { count } => (Kind::Probe, count.to_le_bytes().to_vec()),
   347 |         };
>  348 |         frame(kind, &body)
   349 |     }
   350 | 
   351 |     /// A request from its kind and body; a stage is read apart, since its bytes go straight to
```

Fns named `frame`:
- `shoal-client/src/client/routing.rs::tests::frame` — 0 `members`, 1 `rf`, 2 `weights` — `fn frame(members: u64, rf: u32, weights: &[u32]) -> TopologyFrame {`
- `shoal-client/src/client/scans/cluster/tests.rs::frame` —  — `fn frame() -> TopologyFrame {`
- `shoal-core/src/server/map.rs::TabletMap::frame` — 0 `self` — `pub fn frame(&self) -> TopologyFrame {`
- `shoal-core/src/server/tables/storage/fs/stream_tests.rs::frame` — 0 `data` — `fn frame(data: &[u8]) -> Vec<u8> {`
- `shoal-proto/src/shared/protocol/handshake.rs::Hello::frame` — 0 `self`, 1 `max_frame_bytes` — `pub const fn frame( &self, max_frame_bytes: u32, ) -> Result<[u8; HANDSHAKE_FRAME_LEN], ProtocolError> {`
- `shoal-proto/src/shared/protocol/handshake.rs::HelloAck::frame` — 0 `self`, 1 `max_frame_bytes` — `pub const fn frame( &self, max_frame_bytes: u32, ) -> Result<[u8; HANDSHAKE_FRAME_LEN], ProtocolError> {`
- `shoal-proto/src/shared/protocol/peer/hello.rs::PeerHello::frame` — 0 `self`, 1 `lineage`, 2 `max_frame_bytes` — `pub fn frame(&self, lineage: &[u64], max_frame_bytes: u32) -> Result<Vec<u8>, ProtocolError> {`
- `shoal-proto/src/shared/protocol/peer/hello.rs::PeerHelloAck::frame` — 0 `self`, 1 `lineage`, 2 `max_frame_bytes` — `pub fn frame(&self, lineage: &[u64], max_frame_bytes: u32) -> Result<Vec<u8>, ProtocolError> {`
- `shoal-proto/src/shared/routes.rs::tests::frame` —  — `fn frame() -> TopologyFrame {`
- `shoal-spike-small/src/wire.rs::Request::frame` — 0 `self` — `pub fn frame(&self) -> Vec<u8> {`
- `shoal-spike-small/src/wire.rs::frame` — 0 `kind`, 1 `body` — `pub fn frame(kind: Kind, body: &[u8]) -> Vec<u8> {`
- `shoal-spike/src/stream/server.rs::frame` — 0 `kind`, 1 `flags`, 2 `body` — `pub fn frame(kind: Kind, flags: u16, body: &[u8]) -> Vec<u8> {`
- `shoal/tests/scan_pages.rs::Scan::frame` — 0 `self` — `fn frame(&self) -> ScanPage {`
- `shoal/tests/scan_rows.rs::Scan::frame` — 0 `self` — `fn frame(&self) -> ScanPage {`
- `shoaladm/src/cluster/stats.rs::tests::frame` —  — `fn frame() -> shoal::serde_json::Value {`

## 173 · macro

`shoal-core/src/server/scans.rs` line 1060, in `shoal-core/src/server/scans.rs::tests::a_devices_pace_is_shared_by_its_shards`. The value `pace`, bound on line 1051: `let pace = TablePace::new(7, 2, 2 * CREDIT, CREDIT, Duration::from_millis(75), 4);`
Passed to `foreground_reads` (a call among a macro's tokens) as its receiver, of 0 arguments

```text
  1056 |         assert_eq!(pace.idle_bytes(), CREDIT);
  1057 |         // shard one's read makes the device busy for shard zero's scans too
  1058 |         let read = pace.foreground(1);
  1059 |         assert!(pace.busy());
> 1060 |         assert_eq!(pace.foreground_reads(), 1);
  1061 |         // the ceiling holds none, so nothing is trickled
  1062 |         assert!(pace.take(CREDIT, 0).is_err());
  1063 |         assert_eq!(pace.trickled_bytes(), 0);
```

Fns named `foreground_reads`:
- `shoal-core/src/server/scans.rs::TablePace::foreground_reads` — 0 `self` — `pub fn foreground_reads(&self) -> u64 {`

## 174 · macro

`shoaladm/src/cluster/stats/history.rs` line 237, in `shoaladm/src/cluster/stats/history.rs::tests::history_dedupes_skips_stale_and_trims`. The value `history`, bound on line 214: `let mut history = History::default();`
Passed to `series` (a call among a macro's tokens) as its receiver, of 3 arguments

```text
   233 |             .find(|(series, _)| *series == Series::Kind("insert"))
   234 |             .expect("the insert line");
   235 |         assert_eq!(insert.1, vec![(-4.0, 10.0), (-2.0, 20.0)]);
   236 |         // and a wait nobody timed draws no line at all
>  237 |         assert!(history.series(index_of("p99").expect("p99"), Duration::from_secs(60), now).is_empty());
   238 |         // a window of three seconds holds only the later point
   239 |         let recent = history.series(inserts, Duration::from_secs(3), now);
   240 |         assert_eq!(recent[0].1, vec![(-2.0, 20.0)]);
```

Fns named `series`:
- `shoal-bench/src/render/chart/palette.rs::series` — 0 `index` — `pub fn series(index: usize) -> RGBColor {`
- `shoal-bench/src/render/chart/sweep.rs::tests::series` — 0 `name`, 1 `points` — `fn series(name: &str, points: &[(f64, f64)]) -> Series {`
- `shoal-top/src/index.rs::<Index as Source>::series` — 0 `self`, 1 `selection` — `fn series(&self, selection: &Selection) -> Vec<Series> {`
- `shoal-top/src/index.rs::Source::series` — 0 `self`, 1 `selection` — `fn series(&self, selection: &Selection) -> Vec<Series>;`
- `shoal-top/src/theme.rs::series` — 0 `palette`, 1 `at` — `pub fn series(palette: &Palette, at: usize) -> Color32 {`
- `shoaladm/src/cluster/stats/history.rs::History::series` — 0 `self`, 1 `metric`, 2 `window`, 3 `now` — `pub fn series(&self, metric: usize, window: Duration, now: Instant) -> Vec<(Series, Vec<(f64, f64)>)> {`

## 175 · macro

`shoal-proto/src/shared/aggregates/tests.rs` line 237, in `shoal-proto/src/shared/aggregates/tests.rs::partials_fold_their_rows_and_each_term`. The value `first`, bound on line 222: `let mut first = Partial::empty(&terms());`
Passed to `term` (a call among a macro's tokens) as its receiver, of 2 arguments

```text
   233 |     assert_eq!(sum.value, Some(Number::Int(13)));
   234 |     assert_eq!(sum.counted, 3);
   235 |     assert_eq!(first.term(AggregateOp::Max, 3).unwrap().value, Some(Number::Int(11)));
   236 |     // the term over a field no row had a value for counted nothing
>  237 |     assert_eq!(first.term(AggregateOp::Min, 700).unwrap(), &TermValue::default());
   238 |     // partials of other terms never fold
   239 |     let other = Partial::empty(&terms()[..1]);
   240 |     assert!(first.fold(&other).is_err());
```

Fns named `term`:
- `shoal-proto/src/shared/aggregates.rs::Partial::term` — 0 `self`, 1 `op`, 2 `field` — `pub fn term(&self, op: AggregateOp, field: u16) -> Option<&TermValue> {`

## 176 · macro

`shoal-loadgen/src/spec.rs` line 1463, in `shoal-loadgen/src/spec.rs::tests::a_listing_by_the_scan_event_takes_no_default_object_mix`. The value `no_scan`, bound on line 1462: `let no_scan = BenchSpec { events: vec![EventKind::None], ..bucket.clone() };`
Passed to `takes_default_objects` (a call among a macro's tokens) as its receiver, of 2 arguments

```text
  1459 |         let bucket = BenchSpec { event_table: Some("Posters".to_string()), ..spec.clone() };
  1460 |         assert!(!bucket.takes_default_objects(true, is_bucket));
  1461 |         // a bucket named for an event the run does not ask is not listed, so the defaults stay
  1462 |         let no_scan = BenchSpec { events: vec![EventKind::None], ..bucket.clone() };
> 1463 |         assert!(no_scan.takes_default_objects(true, is_bucket));
  1464 |         // and a bucket listed by an arm of its own drops them, as a mix named does
  1465 |         let listed = BenchSpec { list_buckets: vec!["Posters".to_string()], ..spec.clone() };
  1466 |         assert!(!listed.takes_default_objects(true, is_bucket));
```

Fns named `takes_default_objects`:
- `shoal-loadgen/src/spec.rs::BenchSpec::takes_default_objects` — 0 `self`, 1 `describes_objects`, 2 `is_bucket` — `pub fn takes_default_objects(&self, describes_objects: bool, is_bucket: impl Fn(&str) -> bool) -> bool {`

## 177 · macro

`shoal-proto/src/shared/aggregates/tests.rs` line 345, in `shoal-proto/src/shared/aggregates/tests.rs::an_aggregate_asks_each_term_once_and_an_average_by_its_sum`. The value `asked`, bound on line 341: `let asked = Aggregates::new()`
Passed to `terms` (a call among a macro's tokens) as its receiver, of 0 arguments

```text
   341 |     let asked = Aggregates::new()
   342 |         .sum(TestFields::Count)
   343 |         .avg(TestFields::Count)
   344 |         .max(TestFields::Count);
>  345 |     assert_eq!(asked.terms().len(), 2);
   346 |     assert!(asked.check().is_ok());
   347 |     // an average is its sum over the rows that had a value
   348 |     let mut total = Partial::empty(asked.terms());
```

Fns named `terms`:
- `shoal-client/src/client/scans.rs::Scan::terms#2` — 0 `self` — `pub fn terms(&self) -> &[AggregateTerm] {`
- `shoal-proto/src/shared/aggregates.rs::Aggregates::terms#2` — 0 `self` — `pub fn terms(&self) -> &[AggregateTerm] {`
- `shoal-proto/src/shared/aggregates/tests.rs::terms` —  — `fn terms() -> Vec<AggregateTerm> {`

## 178 · macro

`shoal-proto/src/shared/routes.rs` line 493, in `shoal-proto/src/shared/routes.rs::tests::holders_skip_what_cannot_serve`. The value `routes`, bound on line 489: `let routes = RouteTable::from_frame(&frame).expect("a placed frame routes");`
Passed to `holders` (a call among a macro's tokens) as its receiver, of 1 arguments

```text
   489 |         let routes = RouteTable::from_frame(&frame).expect("a placed frame routes");
   490 |         assert_eq!(routes.replicas(0), moved.as_slice());
   491 |         // a tablet of the same rule set the configuration does not cover keeps the rule's members
   492 |         assert_eq!(routes.replicas(6)[0].shard, 0);
>  493 |         assert_eq!(routes.holders(0).collect::<Vec<_>>(), vec![0, 2]);
   494 |         assert_eq!(routes.holders(3).collect::<Vec<_>>(), vec![0]);
   495 |         assert!(routes.is_quarantined(2, 3));
   496 |         assert!(!routes.is_quarantined(2, 0));
```

Fns named `holders`:
- `shoal-client/src/client/scans/cluster.rs::<LaneTablet as Dealt>::holders` — 0 `self` — `fn holders(&self) -> &[Holder] {`
- `shoal-loadgen/src/scans.rs::<Dealt as shoal::shared::scan_lanes::Dealt>::holders` — 0 `self` — `fn holders(&self) -> &[Holder] {`
- `shoal-proto/src/shared/pool_placement.rs::holders` — 0 `answer`, 1 `positions` — `pub fn holders(answer: &[SliceRef], positions: Option<&[u8]>) -> Vec<SliceRef> {`
- `shoal-proto/src/shared/routes.rs::RouteTable::holders` — 0 `self`, 1 `tablet` — `pub fn holders(&self, tablet: usize) -> impl Iterator<Item = u16> + '_ {`
- `shoal-proto/src/shared/scan_lanes.rs::<tests::Tablet as Dealt>::holders` — 0 `self` — `fn holders(&self) -> &[Holder] {`
- `shoal-proto/src/shared/scan_lanes.rs::Dealt::holders` — 0 `self` — `fn holders(&self) -> &[Holder];`
- `shoaladm/src/deploy/ship.rs::holders` — 0 `inventory` — `fn holders(inventory: &Inventory) -> color_eyre::Result<Vec<Holder>> {`

## 179 · macro-not

`shoaladm/src/bench/orchestrate.rs` line 1953, in `shoaladm/src/bench/orchestrate.rs::event_plan`. The value `cluster`, bound on line 1878: `{`
Through `deployment`, bound on line 1880: `let deployment = cluster`
Passed to `remote_dir` (a call among a macro's tokens) as its receiver, of 0 arguments

```text
  1949 |         target,
  1950 |         unit,
  1951 |         table,
  1952 |         devices,
> 1953 |         backup_dir: format!("{}/bench-backups", deployment.inventory.remote_dir()),
  1954 |         at,
  1955 |         restart_at,
  1956 |         timeout: Duration::from_secs(spec.event_timeout),
```

Fns named `remote_dir`:
- `shoaladm/src/deploy/inventory.rs::Inventory::remote_dir#2` — 0 `self` — `pub fn remote_dir(&self) -> String {`

## 180 · macro-not

`shoal-spike/src/device/listing.rs` line 423, in `shoal-spike/src/device/listing.rs::run_with`. The value `warm_written`, bound on line 410: `let (_, warm_s, _, warm_written, _) = timed(ctx, &pg, walk, &ctx.facts.devices, cap);`
Through `warm_s`, bound on line 407: `let (warm_s, warm_written) = if capped {`
Passed to `fmt` (a call among a macro's tokens) as its argument 0, of 1 arguments

```text
   419 |                 if cold_ok { fmt(cold_s) } else { format!("{} (not cold: not root)", fmt(cold_s)) },
   420 |                 fmt(per(cold_s)),
   421 |                 fmt(cold_read / count.max(1) as f64),
   422 |                 fmt(warm_s),
>  423 |                 fmt(per(warm_s)),
   424 |                 fmt(warm_written),
   425 |                 fmt(hours(f64::from(1 << 20))),
   426 |                 fmt(hours(f64::from(4 << 20))),
```

Fns named `fmt`:
- `shoal-bench/src/registry.rs::<BenchId as fmt::Display>::fmt` — 0 `self`, 1 `f` — `fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {`
- `shoal-bench/src/registry.rs::<Layer as fmt::Display>::fmt` — 0 `self`, 1 `f` — `fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {`
- `shoal-client/src/client.rs::<ShoalResponse as std::fmt::Debug>::fmt` — 0 `self`, 1 `f` — `fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {`
- `shoal-core/src/server/conf.rs::<LinkSpeed as std::fmt::Display>::fmt` — 0 `self`, 1 `f` — `fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {`
- `shoal-core/src/server/conf.rs::<Share as std::fmt::Display>::fmt` — 0 `self`, 1 `f` — `fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {`
- `shoal-core/src/server/conf/cluster.rs::<DurationSpec as std::fmt::Display>::fmt` — 0 `self`, 1 `f` — `fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {`
- `shoal-core/src/server/control/network.rs::<LinkFailed as std::fmt::Display>::fmt` — 0 `self`, 1 `f` — `fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {`
- `shoal-core/src/server/control/network.rs::<RpcFailure as std::fmt::Display>::fmt` — 0 `self`, 1 `f` — `fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {`
- `shoal-core/src/server/control/plane.rs::<ProposeError as std::fmt::Display>::fmt` — 0 `self`, 1 `f` — `fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {`
- `shoal-core/src/server/control/runtime/mod.rs::<GlommioRuntime as std::fmt::Debug>::fmt` — 0 `self`, 1 `f` — `fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {`
- `shoal-core/src/server/control/runtime/task.rs::<JoinError as fmt::Display>::fmt` — 0 `self`, 1 `f` — `fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {`
- `shoal-core/src/server/control/runtime/timer.rs::<TimeoutError as fmt::Display>::fmt` — 0 `self`, 1 `f` — `fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {`
- `shoal-core/src/server/control/types.rs::<ControlCommand as fmt::Display>::fmt` — 0 `self`, 1 `f` — `fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {`
- `shoal-core/src/server/control/types.rs::<MemberRecord as fmt::Display>::fmt` — 0 `self`, 1 `f` — `fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {`
- `shoal-core/src/server/errors.rs::<ServerError as std::fmt::Display>::fmt` — 0 `self`, 1 `f` — `fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {`
- `shoal-core/src/server/errors.rs::<ShoalError as std::fmt::Display>::fmt` — 0 `self`, 1 `f` — `fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {`
- `shoal-core/src/server/objects/codec.rs::<CodecError as std::fmt::Display>::fmt` — 0 `self`, 1 `f` — `fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {`
- `shoal-core/src/server/objects/executor.rs::<ObjectStore as std::fmt::Debug>::fmt` — 0 `self`, 1 `f` — `fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {`
- `shoal-core/src/server/objects/put.rs::<PutFailure as std::fmt::Display>::fmt` — 0 `self`, 1 `f` — `fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {`
- `shoal-core/src/server/objects/store/mod.rs::<StoreError as std::fmt::Display>::fmt` — 0 `self`, 1 `f` — `fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {`
- `shoal-core/src/server/replication/network.rs::<LinkFailed as std::fmt::Display>::fmt` — 0 `self`, 1 `f` — `fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {`
- `shoal-core/src/server/replication/network.rs::<RpcFailure as std::fmt::Display>::fmt` — 0 `self`, 1 `f` — `fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {`
- `shoal-core/src/server/request_body.rs::<BodyAssembly as std::fmt::Debug>::fmt` — 0 `self`, 1 `f` — `fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {`
- `shoal-core/src/server/request_body.rs::<RequestBody as std::fmt::Debug>::fmt` — 0 `self`, 1 `f` — `fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {`
- `shoal-core/src/server/scan_shares.rs::<ScanPrincipal as std::fmt::Display>::fmt` — 0 `self`, 1 `f` — `fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {`
- `shoal-core/src/server/shard/gather.rs::<Arrival as std::fmt::Debug>::fmt` — 0 `self`, 1 `f` — `fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {`
- `shoal-core/src/server/shard/objects/recover.rs::<CopyError as std::fmt::Display>::fmt` — 0 `self`, 1 `f` — `fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {`
- `shoal-core/src/server/shard/objects/write.rs::<RoundTally as std::fmt::Display>::fmt` — 0 `self`, 1 `f` — `fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {`
- `shoal-core/src/server/shard/scan.rs::<ScanCall as std::fmt::Debug>::fmt` — 0 `self`, 1 `f` — `fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {`
- `shoal-core/src/server/shard/walk.rs::<WalkCall as std::fmt::Debug>::fmt` — 0 `self`, 1 `f` — `fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {`
- …and 98 more named `fmt`

## 181 · macro-not

`shoal-bench/src/render/pages/row_size.rs` line 338, in `shoal-bench/src/render/pages/row_size.rs::by_stage`. The value `report`, bound on line 314: `.filter_map(|(workload, report)| {`
Through `widths`, bound on line 311: `let mut widths: Vec<(u64, &crate::model::stages::StageReport)> = reports`
Passed to `fmt::thousands` (a call among a macro's tokens) as its argument 0, of 1 arguments

```text
   334 |          latency anybody should quote** - what they are for is the ratio between them, and how each \
   335 |          moves along the axis. Read a flat line as a fixed cost the payload never reaches and a \
   336 |          rising one as a cost that walks the bytes.\n\n",
   337 |         snapshot.label,
>  338 |         fmt::thousands(widths.len() as u128)
   339 |     ));
   340 |     out.push_str(&stage_chart(&widths)?);
   341 |     Ok(out)
```

Fns named `thousands`:
- `shoal-bench/src/fmt.rs::thousands` — 0 `value` — `pub fn thousands(value: u128) -> String {`
- `shoal-top/src/fmt.rs::thousands` — 0 `value` — `pub fn thousands(value: u128) -> String {`

## 182 · macro-not

`shoal-spike/src/device/deep.rs` line 458, in `shoal-spike/src/device/deep.rs::run`. The value `paths`, bound on line 387: `let paths = Paths::of(ctx);`
Through `span`, bound on line 395: `let (outs, span, kernels) = on_core(ctx.core, ctx.sibling, move || async move {`
Passed to `show` (a call among a macro's tokens) as its receiver, of 0 arguments

```text
   454 |     }
   455 |     print!(
   456 |         "{}",
   457 |         table.render(
>  458 |             &format!("X12 · A deep scrub beside the foreground, round {round} (4+2 stripes of 4 MiB chunks, CRC-64/NVME a 64 KiB unit, summaries encoded by {kernels}; {})", span.show()),
   459 |             &ctx.label()
   460 |         )
   461 |     );
```

Fns named `show`:
- `shoal-model/examples/stripe_search.rs::show` — 0 `args` — `fn show(args: &[String]) {`
- `shoal-spike-bytes/src/report.rs::show` — 0 `interval`, 1 `scale` — `fn show(interval: Option<Interval>, scale: f64) -> String {`
- `shoal-spike-bytes/src/stats.rs::Interval::show` — 0 `self` — `pub fn show(&self) -> String {`
- `shoal-spike-rows/src/report.rs::Index::show` — 0 `self`, 1 `measurement`, 2 `cell`, 3 `side`, 4 `figure` — `fn show(&self, measurement: &str, cell: &str, side: &str, figure: &str) -> String {`
- `shoal-spike-rows/src/stats.rs::Interval::show` — 0 `self` — `pub fn show(&self) -> String {`
- `shoal-spike-small/src/report.rs::show` — 0 `interval`, 1 `scale` — `fn show(interval: Option<Interval>, scale: f64) -> String {`
- `shoal-spike-small/src/stats.rs::Interval::show` — 0 `self` — `pub fn show(&self) -> String {`
- `shoal-spike/src/device/arm.rs::Span::show` — 0 `self` — `pub fn show(&self) -> String {`
- `shoal-spike/src/device/report.rs::show` — 0 `interval` — `pub fn show(interval: Option<Interval>) -> String {`
- `shoal-spike/src/device/stats.rs::Interval::show` — 0 `self` — `pub fn show(&self) -> String {`
- `shoal-spike/src/driver/report.rs::Index::show` — 0 `self`, 1 `key`, 2 `figure` — `fn show(&self, key: (&str, &str, &str, &str), figure: &str) -> String {`
- `shoal-spike/src/stream/report.rs::show` — 0 `interval` — `fn show(interval: Option<Interval>) -> String {`

## 183 · macro-not

`shoal-spike/src/device/read.rs` line 250, in `shoal-spike/src/device/read.rs::run`. The value `root`, bound on line 241: `let (root, devices) = (root.clone(), ctx.facts.devices.clone());`
Through `out`, bound on line 242: `let mut out = on_core(ctx.core, ctx.sibling, move || sample(root, devices, count, unit, level, samples));`
Passed to `fmt` (a call among a macro's tokens) as its argument 0, of 1 arguments

```text
   246 |             let cold = level != Level::Cold || out.get("cold") > 0.0;
   247 |             table.row(vec![
   248 |                 size_name(unit),
   249 |                 if cold { out.side.clone() } else { format!("{} (not cold: not root)", out.side) },
>  250 |                 fmt(out.get("n")),
   251 |                 fmt(out.get("open_p50")),
   252 |                 fmt(out.get("open_p99")),
   253 |                 fmt(out.get("read_p50")),
```

Fns named `fmt`:
- `shoal-bench/src/registry.rs::<BenchId as fmt::Display>::fmt` — 0 `self`, 1 `f` — `fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {`
- `shoal-bench/src/registry.rs::<Layer as fmt::Display>::fmt` — 0 `self`, 1 `f` — `fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {`
- `shoal-client/src/client.rs::<ShoalResponse as std::fmt::Debug>::fmt` — 0 `self`, 1 `f` — `fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {`
- `shoal-core/src/server/conf.rs::<LinkSpeed as std::fmt::Display>::fmt` — 0 `self`, 1 `f` — `fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {`
- `shoal-core/src/server/conf.rs::<Share as std::fmt::Display>::fmt` — 0 `self`, 1 `f` — `fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {`
- `shoal-core/src/server/conf/cluster.rs::<DurationSpec as std::fmt::Display>::fmt` — 0 `self`, 1 `f` — `fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {`
- `shoal-core/src/server/control/network.rs::<LinkFailed as std::fmt::Display>::fmt` — 0 `self`, 1 `f` — `fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {`
- `shoal-core/src/server/control/network.rs::<RpcFailure as std::fmt::Display>::fmt` — 0 `self`, 1 `f` — `fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {`
- `shoal-core/src/server/control/plane.rs::<ProposeError as std::fmt::Display>::fmt` — 0 `self`, 1 `f` — `fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {`
- `shoal-core/src/server/control/runtime/mod.rs::<GlommioRuntime as std::fmt::Debug>::fmt` — 0 `self`, 1 `f` — `fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {`
- `shoal-core/src/server/control/runtime/task.rs::<JoinError as fmt::Display>::fmt` — 0 `self`, 1 `f` — `fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {`
- `shoal-core/src/server/control/runtime/timer.rs::<TimeoutError as fmt::Display>::fmt` — 0 `self`, 1 `f` — `fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {`
- `shoal-core/src/server/control/types.rs::<ControlCommand as fmt::Display>::fmt` — 0 `self`, 1 `f` — `fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {`
- `shoal-core/src/server/control/types.rs::<MemberRecord as fmt::Display>::fmt` — 0 `self`, 1 `f` — `fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {`
- `shoal-core/src/server/errors.rs::<ServerError as std::fmt::Display>::fmt` — 0 `self`, 1 `f` — `fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {`
- `shoal-core/src/server/errors.rs::<ShoalError as std::fmt::Display>::fmt` — 0 `self`, 1 `f` — `fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {`
- `shoal-core/src/server/objects/codec.rs::<CodecError as std::fmt::Display>::fmt` — 0 `self`, 1 `f` — `fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {`
- `shoal-core/src/server/objects/executor.rs::<ObjectStore as std::fmt::Debug>::fmt` — 0 `self`, 1 `f` — `fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {`
- `shoal-core/src/server/objects/put.rs::<PutFailure as std::fmt::Display>::fmt` — 0 `self`, 1 `f` — `fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {`
- `shoal-core/src/server/objects/store/mod.rs::<StoreError as std::fmt::Display>::fmt` — 0 `self`, 1 `f` — `fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {`
- `shoal-core/src/server/replication/network.rs::<LinkFailed as std::fmt::Display>::fmt` — 0 `self`, 1 `f` — `fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {`
- `shoal-core/src/server/replication/network.rs::<RpcFailure as std::fmt::Display>::fmt` — 0 `self`, 1 `f` — `fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {`
- `shoal-core/src/server/request_body.rs::<BodyAssembly as std::fmt::Debug>::fmt` — 0 `self`, 1 `f` — `fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {`
- `shoal-core/src/server/request_body.rs::<RequestBody as std::fmt::Debug>::fmt` — 0 `self`, 1 `f` — `fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {`
- `shoal-core/src/server/scan_shares.rs::<ScanPrincipal as std::fmt::Display>::fmt` — 0 `self`, 1 `f` — `fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {`
- `shoal-core/src/server/shard/gather.rs::<Arrival as std::fmt::Debug>::fmt` — 0 `self`, 1 `f` — `fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {`
- `shoal-core/src/server/shard/objects/recover.rs::<CopyError as std::fmt::Display>::fmt` — 0 `self`, 1 `f` — `fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {`
- `shoal-core/src/server/shard/objects/write.rs::<RoundTally as std::fmt::Display>::fmt` — 0 `self`, 1 `f` — `fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {`
- `shoal-core/src/server/shard/scan.rs::<ScanCall as std::fmt::Debug>::fmt` — 0 `self`, 1 `f` — `fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {`
- `shoal-core/src/server/shard/walk.rs::<WalkCall as std::fmt::Debug>::fmt` — 0 `self`, 1 `f` — `fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {`
- …and 98 more named `fmt`

## 184 · macro-not

`shoal-spike/src/device/partial.rs` line 487, in `shoal-spike/src/device/partial.rs::run_with`. The value `outs`, bound on line 380: `let outs = on_core(ctx.core, ctx.sibling, move || async move {`
Through `out`, bound on line 477: `for out in outs {`
Passed to `fmt` (a call among a macro's tokens) as its argument 0, of 1 arguments

```text
   483 |             fmt(out.get("stage_p50")),
   484 |             fmt(out.get("stage_p99")),
   485 |             fmt(out.get("apply_p50")),
   486 |             fmt(out.get("apply_p99")),
>  487 |             fmt(out.get("apply_sync_p50")),
   488 |             fmt(out.get("apply_sync_p99")),
   489 |             fmt(out.get("clone_p50")),
   490 |             fmt(out.get("clone_wait_p50")),
```

Fns named `fmt`:
- `shoal-bench/src/registry.rs::<BenchId as fmt::Display>::fmt` — 0 `self`, 1 `f` — `fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {`
- `shoal-bench/src/registry.rs::<Layer as fmt::Display>::fmt` — 0 `self`, 1 `f` — `fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {`
- `shoal-client/src/client.rs::<ShoalResponse as std::fmt::Debug>::fmt` — 0 `self`, 1 `f` — `fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {`
- `shoal-core/src/server/conf.rs::<LinkSpeed as std::fmt::Display>::fmt` — 0 `self`, 1 `f` — `fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {`
- `shoal-core/src/server/conf.rs::<Share as std::fmt::Display>::fmt` — 0 `self`, 1 `f` — `fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {`
- `shoal-core/src/server/conf/cluster.rs::<DurationSpec as std::fmt::Display>::fmt` — 0 `self`, 1 `f` — `fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {`
- `shoal-core/src/server/control/network.rs::<LinkFailed as std::fmt::Display>::fmt` — 0 `self`, 1 `f` — `fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {`
- `shoal-core/src/server/control/network.rs::<RpcFailure as std::fmt::Display>::fmt` — 0 `self`, 1 `f` — `fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {`
- `shoal-core/src/server/control/plane.rs::<ProposeError as std::fmt::Display>::fmt` — 0 `self`, 1 `f` — `fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {`
- `shoal-core/src/server/control/runtime/mod.rs::<GlommioRuntime as std::fmt::Debug>::fmt` — 0 `self`, 1 `f` — `fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {`
- `shoal-core/src/server/control/runtime/task.rs::<JoinError as fmt::Display>::fmt` — 0 `self`, 1 `f` — `fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {`
- `shoal-core/src/server/control/runtime/timer.rs::<TimeoutError as fmt::Display>::fmt` — 0 `self`, 1 `f` — `fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {`
- `shoal-core/src/server/control/types.rs::<ControlCommand as fmt::Display>::fmt` — 0 `self`, 1 `f` — `fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {`
- `shoal-core/src/server/control/types.rs::<MemberRecord as fmt::Display>::fmt` — 0 `self`, 1 `f` — `fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {`
- `shoal-core/src/server/errors.rs::<ServerError as std::fmt::Display>::fmt` — 0 `self`, 1 `f` — `fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {`
- `shoal-core/src/server/errors.rs::<ShoalError as std::fmt::Display>::fmt` — 0 `self`, 1 `f` — `fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {`
- `shoal-core/src/server/objects/codec.rs::<CodecError as std::fmt::Display>::fmt` — 0 `self`, 1 `f` — `fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {`
- `shoal-core/src/server/objects/executor.rs::<ObjectStore as std::fmt::Debug>::fmt` — 0 `self`, 1 `f` — `fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {`
- `shoal-core/src/server/objects/put.rs::<PutFailure as std::fmt::Display>::fmt` — 0 `self`, 1 `f` — `fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {`
- `shoal-core/src/server/objects/store/mod.rs::<StoreError as std::fmt::Display>::fmt` — 0 `self`, 1 `f` — `fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {`
- `shoal-core/src/server/replication/network.rs::<LinkFailed as std::fmt::Display>::fmt` — 0 `self`, 1 `f` — `fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {`
- `shoal-core/src/server/replication/network.rs::<RpcFailure as std::fmt::Display>::fmt` — 0 `self`, 1 `f` — `fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {`
- `shoal-core/src/server/request_body.rs::<BodyAssembly as std::fmt::Debug>::fmt` — 0 `self`, 1 `f` — `fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {`
- `shoal-core/src/server/request_body.rs::<RequestBody as std::fmt::Debug>::fmt` — 0 `self`, 1 `f` — `fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {`
- `shoal-core/src/server/scan_shares.rs::<ScanPrincipal as std::fmt::Display>::fmt` — 0 `self`, 1 `f` — `fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {`
- `shoal-core/src/server/shard/gather.rs::<Arrival as std::fmt::Debug>::fmt` — 0 `self`, 1 `f` — `fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {`
- `shoal-core/src/server/shard/objects/recover.rs::<CopyError as std::fmt::Display>::fmt` — 0 `self`, 1 `f` — `fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {`
- `shoal-core/src/server/shard/objects/write.rs::<RoundTally as std::fmt::Display>::fmt` — 0 `self`, 1 `f` — `fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {`
- `shoal-core/src/server/shard/scan.rs::<ScanCall as std::fmt::Debug>::fmt` — 0 `self`, 1 `f` — `fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {`
- `shoal-core/src/server/shard/walk.rs::<WalkCall as std::fmt::Debug>::fmt` — 0 `self`, 1 `f` — `fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {`
- …and 98 more named `fmt`

## 185 · returns-kept

`shoal-model/src/scan.rs::tests::write`, param 2 `key`: does what it returns hold this param's value?

```text
   409 |     fn write(group: u64, tablet: u16, key: u64, index: u64, value: Option<u64>) -> ScanWrite {
>  410 |         ScanWrite {
   411 |             group,
   412 |             tablet,
   413 |             key,
   414 |             index,
   415 |             value,
   416 |         }
   417 |     }
```

## 186 · returns-kept

`shoal-spike/src/device/background.rs::DestPool::make`, param 3 `form`: does what it returns hold this param's value?

```text
   183 |     pub async fn make(root: &Path, objects: usize, slots: usize, form: DirSync) -> DestPool {
   184 |         io::wipe(root);
   185 |         let mut dirs = Vec::with_capacity(objects);
   186 |         for object in 0..objects {
   187 |             let dir = root.join(format!("{object:016x}"));
   188 |             std::fs::create_dir_all(&dir).expect("made");
   189 |             for slot in 0..slots {
   190 |                 let file = io::open(&dir.join(format!("{slot}.a")), true).await;
   191 |                 io::zero_fill(&file, HEADER + CHUNK).await;
   192 |                 file.close().await.expect("closed");
   193 |             }
   194 |             dirs.push(Directory::open(&dir).await.expect("opened"));
   195 |         }
   196 |         let named_a = (0..objects).map(|_| (0..slots).map(|_| Cell::new(true)).collect()).collect();
   197 |         let _ = sys::syncfs(root);
>  198 |         DestPool { root: root.to_path_buf(), slots, dirs, named_a, form }
   199 |     }
```

## 187 · returns-kept

`shoal-client/src/client.rs::TcpProxy::new`, param 3 `dead_conns`: does what it returns hold this param's value?

```text
  3590 |     pub fn new(
  3591 |         reader: OwnedReadHalf,
  3592 |         conn_id: u64,
  3593 |         channel_map: &Arc<HashMap<Uuid, Waiter>>,
  3594 |         dead_conns: &Arc<HashMap<u64, ()>>,
  3595 |         is_shutting_down: &Arc<AtomicBool>,
  3596 |         topology: &Arc<TopologyState>,
  3597 |     ) -> Self {
  3598 |         // Create a new tcp proxy
> 3599 |         TcpProxy {
  3600 |             reader,
  3601 |             conn_id,
  3602 |             node: None,
  3603 |             suspects: Arc::new(Suspects::default()),
  3604 |             hints: Arc::new(LeaderHints::default()),
  3605 |             channel_map: channel_map.clone(),
  3606 |             dead_conns: dead_conns.clone(),
  3607 |             is_shutting_down: is_shutting_down.clone(),
  3608 |             topology: topology.clone(),
  3609 |             max_frame_bytes: protocol::DEFAULT_MAX_FRAME_BYTES,
  3610 |             inbound: Inbound::new(0),
  3611 |             recent: Arc::new(RecentCancels::default()),
  3612 |         }
  3613 |     }
```

## 188 · returns-kept

`shoal-loadgen/src/objects.rs::ObjectDriver::new`, param 2 `preload`: does what it returns hold this param's value?

```text
   723 |     pub fn new(clients: Vec<Arc<E>>, datasets: Vec<ObjectDataset>, preload: impl Into<ObjectPreload>) -> Self {
   724 |         assert!(!clients.is_empty(), "a driver needs a client");
   725 |         assert!(
   726 |             !datasets.is_empty(),
   727 |             "an object driver needs a described bucket"
   728 |         );
>  729 |         ObjectDriver {
   730 |             clients,
   731 |             datasets,
   732 |             preload: preload.into(),
   733 |             preloads: BTreeMap::new(),
   734 |             level: ReadLevel::Default,
   735 |             spaces: Mutex::new(HashMap::new()),
   736 |         }
   737 |     }
```

## 189 · returns-kept

`shoal-spike-small/src/stats.rs::Interval::of`, param 0 `values`: does what it returns hold this param's value?

```text
   115 |     pub fn of(values: &[f64]) -> Option<Interval> {
   116 |         // no rounds, no interval
   117 |         if values.is_empty() {
>  118 |             return None;
   119 |         }
   120 |         // sorted, so the ends and the middle can be read
   121 |         let mut sorted = values.to_vec();
   122 |         sorted.sort_by(f64::total_cmp);
   123 |         let middle = sorted.len() / 2;
   124 |         let median = if sorted.len() % 2 == 0 {
   125 |             (sorted[middle - 1] + sorted[middle]) / 2.0
   126 |         } else {
   127 |             sorted[middle]
   128 |         };
>  129 |         Some(Interval {
   130 |             min: sorted[0],
   131 |             median,
   132 |             max: sorted[sorted.len() - 1],
   133 |             rounds: sorted.len(),
   134 |         })
   135 |     }
```

## 190 · returns-kept

`shoal-bench/src/workloads/harness/conf.rs::storage_dirs`, param 0 `conf`: does what it returns hold this param's value?

```text
   419 | pub fn storage_dirs(conf: &Conf) -> Vec<PathBuf> {
   420 |     // usually one directory named twice, so dedupe rather than wiping the same path twice
   421 |     let mut dirs = vec![
   422 |         conf.storage
   423 |             .default
   424 |             .filesystem
   425 |             .latency_sensitive
   426 |             .path
   427 |             .clone(),
   428 |         conf.storage
   429 |             .default
   430 |             .filesystem
   431 |             .throughput_sensitive
   432 |             .path
   433 |             .clone(),
   434 |     ];
   435 |     dirs.sort();
   436 |     dirs.dedup();
>  437 |     dirs
   438 | }
```

## 191 · returns-computed

`shoal-core/src/server/trace.rs::tests::RecordingExporter::attribute`, param 1 `key`: does what it returns hold this param's value?

```text
   586 |         fn attribute(&self, key: &str) -> Option<String> {
   587 |             // the provider hands the resource over once, before anything is exported
   588 |             let resource = self
   589 |                 .resource
   590 |                 .lock()
   591 |                 .expect("the recording exporter was poisoned");
>  592 |             resource
   593 |                 .as_ref()?
   594 |                 .get(&opentelemetry::Key::from(key.to_owned()))
   595 |                 .map(|value| value.to_string())
   596 |         }
```

## 192 · returns-computed

`shoal-spike-rows/src/report.rs::bytes`, param 0 `size`: does what it returns hold this param's value?

```text
   525 | fn bytes(size: usize) -> String {
>  526 |     if size >= 1 << 20 {
   527 |         format!("{} MiB", size >> 20)
   528 |     } else {
   529 |         format!("{} KiB", size >> 10)
   530 |     }
   531 | }
```

## 193 · returns-computed

`shoal-core/src/server/tables/partitions.rs::MaybeLoaded::collect_archived`, param 2 `found`: does what it returns hold this param's value?

```text
  2042 |     fn collect_archived<'a, P, I>(params: &SortedGet<R>, rows: I, found: &mut RowSink<'a, P>)
  2043 |     where
  2044 |         P: ShoalProjection<Row = R>,
  2045 |         I: Iterator<Item = &'a <R as Archive>::Archived>,
  2046 |         <R as Archive>::Archived: 'a,
  2047 |     {
> 2048 |         hotpath::measure_block!("MaybeLoaded::collect_archived", {
  2049 |             // ask once whether this projection is the row itself, instead of once per row
  2050 |             let identity = P::ARCHIVED_IDENTITY;
  2051 |             // visit the rows this get selected until we hold as many as it asked for
  2052 |             for row in rows {
  2053 |                 // stop scanning once we hold every row this get asked for
  2054 |                 if params.limit_reached(found.len()) {
  2055 |                     break;
  2056 |                 }
  2057 |                 // skip any rows that don't match our filter
  2058 |                 if let Some(filter) = &params.filters {
  2059 |                     // check if this row should be filtered out
  2060 |                     if !R::is_filtered_archived(filter, row) {
  2061 |                         // skip this row since it doesn't match our filter
  2062 |                         continue;
  2063 |                     }
  2064 |                 }
  2065 |                 // answer with the fields this get asked for, straight out of the archive
  2066 |                 //
  2067 |                 // an unprojected get asks for the whole row, which is already in the layout the
  2068 |                 // wire wants, so point at it rather than materializing a copy to serialize back
  2069 |                 // into the same bytes. A projection is a strict subset of the rows fields, so
  2070 |                 // there is no archive of it to point at and it is built the way it always was
  2071 |                 match identity {
  2072 |                     Some(_) => found.push_archived(row),
  2073 |                     None => found.push_built(P::from_archived(row)),
  2074 |                 }
  2075 |             }
  2076 |         })
  2077 |     }
```

## 194 · returns-computed

`shoal-proto/src/shared/placement_state.rs::pairs::serialize`, param 0 `map`: does what it returns hold this param's value?

```text
    58 |     pub fn serialize<S, K, V>(map: &BTreeMap<K, V>, serializer: S) -> Result<S::Ok, S::Error>
    59 |     where
    60 |         S: Serializer,
    61 |         K: Serialize,
    62 |         V: Serialize,
    63 |     {
>   64 |         serializer.collect_seq(map.iter())
    65 |     }
```

## 195 · returns-computed

`shoaladm/src/deploy/state.rs::State::read_secret`, param 0 `self`: does what it returns hold this param's value?

```text
   218 |     pub fn read_secret(&self, name: &str) -> color_eyre::Result<Option<String>> {
   219 |         // a secret that is not there has not been minted yet
   220 |         let path = self.dir.join(name);
   221 |         if !path.is_file() {
>  222 |             return Ok(None);
   223 |         }
>  224 |         Ok(Some(std::fs::read_to_string(path)?))
   225 |     }
```

## 196 · returns-computed

`shoal/tests/scans.rs::Meddler::start`, param 0 `server`: does what it returns hold this param's value?

```text
   209 |     async fn start(server: &str, meddle: Meddle) -> Result<Self, TestError> {
   210 |         let listener = TcpListener::bind("127.0.0.1:0").await?;
   211 |         let addr = listener.local_addr()?.to_string();
   212 |         let done = Arc::new(AtomicBool::new(false));
   213 |         let (server, done_by) = (server.to_owned(), done.clone());
   214 |         let acceptor = tokio::spawn(async move {
   215 |             while let Ok((inbound, _)) = listener.accept().await {
   216 |                 let (server, done) = (server.clone(), done_by.clone());
   217 |                 tokio::spawn(async move {
   218 |                     let Ok(outbound) = TcpStream::connect(&server).await else {
   219 |                         return;
   220 |                     };
   221 |                     let (mut from_client, mut to_client) = inbound.into_split();
   222 |                     let (mut from_server, mut to_server) = outbound.into_split();
   223 |                     // what the client sends goes on as it is
   224 |                     let up = tokio::spawn(async move {
   225 |                         let _ = tokio::io::copy(&mut from_client, &mut to_server).await;
   226 |                     });
   227 |                     // what the node sends is read a frame at a time
   228 |                     let _ = relay(&mut from_server, &mut to_client, meddle, &done).await;
   229 |                     // either end ending ends both
   230 |                     up.abort();
   231 |                 });
   232 |             }
   233 |         });
>  234 |         Ok(Meddler { addr, done, acceptor })
   235 |     }
```

