# reef's sample at `2587252147492104715aa8e86efcf74c02d453b2`

Each unit asks where a value goes. An into unit's truth is the repo fn and the param the value becomes there (`<link>@<index>`, `self` being 0 where a fn takes it), `external`, or `none` where the slot holds something computed from it. A returns unit's is `yes` if what the fn returns holds the param's value, else `no`. A param or a return holds the value if it is the value, a borrow of it or of a part, a clone or conversion of it, or a struct, tuple, collection or closure holding it.

## 1 · plain

`central/reef-service/src/store/note.rs` line 624, in `central/reef-service/src/store/note.rs::Store::edit_notes_checked`. The value `stored`, bound on line 617: `let stored = rows.iter().find(|row| row.name == name).cloned();`
Passed to `land_note` (a method call) as its argument 2, of 6 arguments

```text
   619 |                 NoteEdit::Fork { from, .. } => Some(*from),
   620 |                 _ => None,
   621 |             };
   622 |             let removing = matches!(edit, NoteEdit::Remove { .. });
   623 |             let edited = self
>  624 |                 .land_note(&home, edit, stored, &before, author, None)
   625 |                 .await?;
   626 |             // 7. a fork keeps the version it was forked from, and a note taken out drops what its
   627 |             // promotion kept, so one of its name added later is new (C174)
```

Fns named `land_note`:
- `central/reef-service/src/store/note.rs::Store::land_note` — 0 `self`, 1 `home`, 2 `edit`, 3 `stored`, 4 `before`, 5 `author`, 6 `promoted` — `async fn land_note( &self, home: &NoteHome, edit: NoteEdit, stored: Option<NoteRow>, before: &[NoteSpec], author: &Author, promoted: Option<Edited>, ) -> anyhow…`

## 2 · plain

`central/reef-app/src/canvas/mod.rs` line 505, in `central/reef-app/src/canvas/mod.rs::View::goto`. The value `id`, bound on line 499: `pub fn goto(mut self, id: &str) {`
Passed to `index_of` (a method call) as its argument 0, of 1 arguments

```text
   501 |             return;
   502 |         };
   503 |         // with the diagram in neither pane, it is left be
   504 |         if !self.board_now() {
>  505 |             if g.index_of(id).is_some() {
   506 |                 self.results.set(false);
   507 |                 self.select(Some(id.to_string()));
   508 |             }
```

Fns named `index_of`:
- `central/reef-app/src/code_graph/mod.rs::<CodeBoxes as Boxes>::index_of` — 0 `self`, 1 `id` — `fn index_of(&self, id: &str) -> Option<usize> {`
- `central/reef-app/tests/diagram.rs::<Code as Boxes>::index_of` — 0 `self`, 1 `id` — `fn index_of(&self, id: &str) -> Option<usize> {`
- `crates/reef-draw/src/boxes.rs::<Graph as Boxes>::index_of` — 0 `self`, 1 `id` — `fn index_of(&self, id: &str) -> Option<usize> {`
- `crates/reef-draw/src/boxes.rs::<tests::Code as Boxes>::index_of` — 0 `self`, 1 `id` — `fn index_of(&self, id: &str) -> Option<usize> {`
- `crates/reef-draw/src/boxes.rs::Boxes::index_of` — 0 `self`, 1 `id` — `fn index_of(&self, id: &str) -> Option<usize>;`
- `crates/reef-model/src/graph.rs::Graph::index_of` — 0 `self`, 1 `id` — `pub fn index_of(&self, id: &str) -> Option<usize> {`
- `spikes/x9-ties/src/sample.rs::index_of` — 0 `replay`, 1 `event` — `fn index_of(replay: &Replay, event: &Event) -> usize {`

## 3 · plain

`spikes/x3-capture/src/scenario.rs` line 79, in `spikes/x3-capture/src/scenario.rs::Expect::added_bytes`. The value `new`, bound on line 74: `pub fn added_bytes(mut self, path: &str, new: &[u8]) -> Self {`
Passed to `blob` (a path call) as its argument 0, of 1 arguments

```text
    75 |         self.sides.insert(
    76 |             path.to_owned(),
    77 |             Sides {
    78 |                 old: None,
>   79 |                 new: Some(blob(new)),
    80 |             },
    81 |         );
    82 |         self
```

Fns named `blob`:
- `central/reef-service/src/store/follow.rs::tests::blob` — 0 `lines` — `fn blob(lines: &[&str]) -> String {`
- `central/reef-service/src/tree.rs::TreeSource::blob` — 0 `self`, 1 `path` — `fn blob(&self, path: &str) -> Option<ObjectId> {`
- `central/reef-service/tests/common/code_cases.rs::blob` — 0 `id`, 1 `name` — `fn blob(id: &str, name: &str) -> CodeBlob {`
- `crates/reef/src/git.rs::Checkout::blob` — 0 `self`, 1 `object` — `pub fn blob(&self, object: &str) -> anyhow::Result<Vec<u8>> {`
- `crates/reef/src/outline/rust/edges.rs::tests::Repo::blob` — 0 `text` — `fn blob(text: &str) -> String {`
- `spikes/x3-capture/src/scenario.rs::blob` — 0 `data` — `pub fn blob(data: &[u8]) -> String {`
- `spikes/x9-ties/src/git.rs::Repo::blob` — 0 `self`, 1 `id` — `pub fn blob(&mut self, id: &str) -> anyhow::Result<Vec<u8>> {`

## 4 · plain

`central/reef-service/src/api.rs` line 1310, in `central/reef-service/src/api.rs::ChangesQuery::follows`. The value `wanted`, bound on line 1304: `match (&self.plan, change.plan()) {`
Passed to `reaches` (a method call) as its argument 0, of 1 arguments

```text
  1306 |             (None, _) => true,
  1307 |             // or one plan of it
  1308 |             (Some(wanted), Some(plan)) => &plan.plan == wanted,
  1309 |             // and a project's own change is no plan's, unless it concerns that one
> 1310 |             (Some(wanted), None) => change.reaches(wanted),
  1311 |         }
  1312 |     }
  1313 | }
```

Fns named `reaches`:
- `central/reef-service/src/service/tokens.rs::reaches` — 0 `url`, 1 `credential` — `async fn reaches(url: &str, credential: &Credential) -> anyhow::Result<()> {`
- `crates/reef-api/src/change.rs::Change::reaches` — 0 `self`, 1 `plan` — `pub fn reaches(&self, plan: &str) -> bool {`
- `crates/reef/src/outline/rust/resolve.rs::Index::reaches` — 0 `self`, 1 `file`, 2 `id` — `fn reaches(&self, file: usize, id: ItemId) -> bool {`

## 5 · plain

`crates/reef/src/outline/rust/resolve.rs` line 1121, in `crates/reef/src/outline/rust/resolve.rs::Resolver::type_of`. The value `path`, bound on line 1085: `match recv {`
Passed to `resolve` (a method call) as its argument 1, of 2 arguments

```text
  1117 |                     .and_then(|at| elements.get(at).cloned())
  1118 |                     .unwrap_or(Ty::Unknown),
  1119 |                 _ => Ty::Unknown,
  1120 |             },
> 1121 |             Recv::PathCall(path) => match self.resolve(&self.ctx_of(caller), path) {
  1122 |                 Resolved::Items(found) => match found.as_slice() {
  1123 |                     [one] if index.raw(*one).kind == ItemKind::Fn => self.ret_ty(*one),
  1124 |                     [one] if index.raw(*one).kind_is_type() => Ty::Item(*one),
```

Fns named `resolve`:
- `crates/reef-api/src/code.rs::resolve` — 0 `items`, 1 `link` — `pub fn resolve<'a>(items: &'a [CodeItem], link: &CodeLink) -> Result<&'a CodeItem, Unresolved> {`
- `crates/reef-model/src/kind.rs::NodeKind::resolve` — 0 `self`, 1 `id`, 2 `title` — `pub fn resolve(mut self, id: &str, title: &str) -> NodeKind {`
- `crates/reef-model/src/name.rs::NodeName::resolve` — 0 `text`, 1 `within` — `pub fn resolve(text: &str, within: &PlanName) -> Result<Self, NameError> {`
- `crates/reef-render/src/paths.rs::resolve` — 0 `from`, 1 `link` — `pub fn resolve(from: &str, link: &str) -> Target {`
- `crates/reef/src/comment.rs::resolve` — 0 `client`, 1 `cwd`, 2 `thread`, 3 `node`, 4 `revision`, 5 `reply`, 6 `by`, 7 `pick`, 8 `out` — `pub async fn resolve<W: Write>( client: &Client, cwd: &Path, thread: u32, node: Answering<'_>, revision: Option<u32>, reply: Option<&str>, by: Writer, pick: &Pl…`
- `crates/reef/src/mcp.rs::Tools::resolve` — 0 `self`, 1 `args` — `async fn resolve(&self, Parameters(args): Parameters<ResolveArgs>) -> Result<String, String> {`
- `crates/reef/src/outline/rust/resolve.rs::Resolver::resolve` — 0 `self`, 1 `ctx`, 2 `path` — `pub fn resolve(&self, ctx: &Ctx, path: &[String]) -> Resolved {`
- `crates/reef/src/tie.rs::Resolver::resolve` — 0 `self`, 1 `link` — `pub fn resolve(&mut self, link: &CodeLink) -> anyhow::Result<Result<Tie, Unresolved>> {`
- `crates/reef/src/worktree.rs::resolve` — 0 `client`, 1 `project`, 2 `name` — `pub async fn resolve( client: &Client, project: &str, name: &str, ) -> anyhow::Result<Option<NodeName>> {`
- `crates/reef/tests/edges_history.rs::resolve` — 0 `checkout`, 1 `commit`, 2 `cache` — `fn resolve(checkout: &Checkout, commit: &str, cache: Option<&Path>) -> (Edges, f64) {`
- `crates/reef/tests/x10_sample.rs::resolve` — 0 `root` — `fn resolve(root: &Path) -> HashMap<(String, u32, u32), Site> {`
- `spikes/x10-edges/src/resolve.rs::Resolver::resolve` — 0 `self`, 1 `ctx`, 2 `path` — `pub fn resolve(&self, ctx: &Ctx, path: &[String]) -> Resolved {`
- `spikes/x9-ties/src/candidates.rs::resolve` — 0 `name`, 1 `index`, 2 `files` — `pub fn resolve(name: &str, index: &[Indexed], files: &BTreeSet<String>) -> Resolved {`

## 6 · plain

`central/reef-service/src/store/removing.rs` line 936, in `central/reef-service/src/store/removing.rs::Store::wide_keys`. The value `home`, bound on line 885: `) -> anyhow::Result<(Vec<RowKey>, Vec<RowKey>)> {`
Passed to `history::note_subject_in` (a path call) as its argument 0, of 2 arguments

```text
   932 |         }
   933 |         // each note's and page's history, which goes first
   934 |         let mut gone = Vec::new();
   935 |         for name in &names {
>  936 |             let subject = history::note_subject_in(home, name);
   937 |             self.edit_rows(&home.project, &subject, &mut gone).await?;
   938 |         }
   939 |         for path in &pages {
```

Fns named `note_subject_in`:
- `central/reef-service/src/store/history.rs::note_subject_in` — 0 `home`, 1 `name` — `pub fn note_subject_in(home: &NoteHome, name: &str) -> String {`

## 7 · ref-clone

`central/reef-service/src/store/comment.rs` line 1269, in `central/reef-service/src/store/comment.rs::threads_of`. The value `kept`, bound on line 1267: `for (number, version, kept) in rows {`
Passed to `standing_in` (a path call) as its argument 1, of 2 arguments

```text
  1265 |     let mut threads: BTreeMap<u32, Thread> = BTreeMap::new();
  1266 |     let mut left_out: HashSet<u32> = HashSet::new();
  1267 |     for (number, version, kept) in rows {
  1268 |         // a review is no comment, and a comment left out leaves out a thread it starts
> 1269 |         let standing = standing_in(&states, &kept);
  1270 |         let review = match (standing, pending) {
  1271 |             (Standing::Published, _) => None,
  1272 |             (Standing::Pending(review), Pending::Include) => Some(review),
```

Fns named `standing_in`:
- `central/reef-service/src/store/comment.rs::standing_in` — 0 `states`, 1 `kept` — `fn standing_in(states: &HashMap<u32, ReviewState>, kept: &Kept) -> Standing {`

## 8 · ref-clone

`central/reef-service/src/service/knowledge.rs` line 312, in `central/reef-service/src/service/knowledge.rs::Service::judge_hits`. The value `at`, bound on line 311: `Some(at) => match PlanName::new(project, at) {`
Passed to `docs` (a method call) as its argument 0, of 1 arguments

```text
   308 |                 }
   309 |             };
   310 |             let docs = match at {
   311 |                 Some(at) => match PlanName::new(project, at) {
>  312 |                     Ok(at) => self.docs(&at).await,
   313 |                     Err(error) => Err(error.into()),
   314 |                 },
   315 |                 None => self
```

Fns named `docs`:
- `central/reef-service/src/index/code.rs::docs` — 0 `lines` — `pub fn docs(lines: &[&str]) -> String {`
- `central/reef-service/src/service.rs::Service::docs` — 0 `self`, 1 `plan` — `async fn docs(&self, plan: &PlanName) -> anyhow::Result<Docs> {`
- `crates/reef-api/src/paths.rs::docs` — 0 `plan` — `pub fn docs(plan: &PlanName) -> String {`
- `crates/reef-render/src/links.rs::tests::docs` — 0 `dest` — `fn docs(dest: &str) -> Option<String> {`
- `spikes/x11-code/src/corpus.rs::docs` — 0 `lines` — `pub fn docs(lines: &[&str]) -> String {`

## 9 · ref-clone

`central/reef-service/tests/common/history_cases.rs` line 546, in `central/reef-service/tests/common/history_cases.rs::a_history_pages_past_its_newest`. The value `ada`, bound on line 542: `let ada = by("ada", Writer::User);`
Passed to `put` (a path call) as its argument 3, of 4 arguments

```text
   542 |     let ada = by("ada", Writer::User);
   543 |     // 205 edits of C1: its addition, then 204 of its body
   544 |     let total = HISTORY_MAX as u64 + 5;
   545 |     let mut c1 = work("C1", 0);
>  546 |     put(&fx, c1.clone(), None, &ada).await?;
   547 |     for version in 1..total {
   548 |         c1.body = format!("# C1\n\nEdit {version}.\n");
   549 |         put(&fx, c1.clone(), Some(version), &ada).await?;
```

Fns named `put`:
- `central/reef-app/src/queue.rs::QueueActions::put` — 0 `self`, 1 `at` — `pub fn put(&self, at: Place) {`
- `central/reef-app/src/search/tokens.rs::put` — 0 `tokens`, 1 `token` — `pub fn put(tokens: &mut Vec<Token>, token: Token) {`
- `central/reef-service/src/api.rs::put` — 0 `serves`, 1 `caller`, 2 `segments`, 3 `batch` — `async fn put<S: Serves>( State(serves): State<S>, caller: Caller, Segments(segments): Segments<PlanSegments>, Body(batch): Body<Puts>, ) -> Result<(StatusCode, …`
- `central/reef-service/src/service.rs::Service::put` — 0 `self`, 1 `plan`, 2 `puts`, 3 `author` — `pub async fn put( &self, plan: &PlanName, puts: Vec<NodePut>, author: &Author, ) -> anyhow::Result<Checked> {`
- `central/reef-service/src/store.rs::Store::put` — 0 `self`, 1 `plan`, 2 `node`, 3 `read` — `pub async fn put( &self, plan: &PlanName, node: NodeWrite, read: Option<u64>, ) -> anyhow::Result<Put> {`
- `central/reef-service/tests/cli.rs::Cx::put` — 0 `self`, 1 `name`, 2 `text` — `async fn put(&self, name: &str, text: &str) -> anyhow::Result<String> {`
- `central/reef-service/tests/common/author_cases.rs::put` — 0 `client`, 1 `plan`, 2 `node`, 3 `read` — `async fn put( client: &Client, plan: &PlanName, node: NodeWrite, read: Option<u64>, ) -> anyhow::Result<()> {`
- `central/reef-service/tests/common/history_cases.rs::put` — 0 `fx`, 1 `node`, 2 `read`, 3 `author` — `async fn put<B: Reopen>( fx: &Fx<B>, node: NodeWrite, read: Option<u64>, author: &Author, ) -> anyhow::Result<()> {`
- `central/reef-service/tests/common/http.rs::Client::put` — 0 `self`, 1 `path`, 2 `body` — `pub async fn put<Q: Serialize, T: DeserializeOwned>( &self, path: &str, body: &Q, ) -> anyhow::Result<(StatusCode, T)> {`
- `central/reef-service/tests/common/note_cases.rs::put` — 0 `store`, 1 `plan`, 2 `note`, 3 `read`, 4 `author` — `async fn put<B: Backend>( store: &Store<Faulty<B>>, plan: &PlanName, note: NoteSpec, read: Option<u64>, author: &Author, ) -> anyhow::Result<NoteEdited> {`
- `central/reef-service/tests/common/remove_cases.rs::put` — 0 `ax`, 1 `plan`, 2 `id` — `async fn put<B: Backend + 'static>(ax: &Ax<B>, plan: &PlanName, id: &str) -> anyhow::Result<u64> {`
- `crates/reef/src/attachment.rs::put` — 0 `client`, 1 `plan`, 2 `id`, 3 `upload`, 4 `out` — `pub async fn put<W: Write>( client: &Client, plan: &PlanName, id: &str, upload: Upload, out: &mut W, ) -> anyhow::Result<()> {`
- `crates/reef/src/mcp.rs::Tools::put` — 0 `self`, 1 `args` — `async fn put(&self, Parameters(args): Parameters<PutArgs>) -> Result<String, String> {`
- `crates/reef/src/node.rs::put` — 0 `client`, 1 `plan`, 2 `text`, 3 `out` — `pub async fn put<W: Write>( client: &Client, plan: &PlanName, text: &str, out: &mut W, ) -> anyhow::Result<()> {`
- `crates/reef/src/note.rs::put` — 0 `client`, 1 `of`, 2 `text`, 3 `fork`, 4 `dir`, 5 `out` — `pub async fn put<W: Write>( client: &Client, of: NotesOf<'_>, text: &str, fork: bool, dir: &Path, out: &mut W, ) -> anyhow::Result<()> {`
- `crates/reef/src/page.rs::put` — 0 `client`, 1 `of`, 2 `put`, 3 `cwd`, 4 `out` — `pub async fn put<W: Write>( client: &Client, of: PagesOf<'_>, put: Put<'_>, cwd: &Path, out: &mut W, ) -> anyhow::Result<()> {`
- `crates/reef/src/test_run/nextest.rs::Rows::put` — 0 `self`, 1 `c`, 2 `width`, 3 `lines` — `fn put(&mut self, c: char, width: usize, lines: &mut Vec<String>) {`
- `crates/reef/src/update.rs::put` — 0 `client`, 1 `temp`, 2 `target`, 3 `commit` — `async fn put(client: &Client, temp: &Path, target: &Path, commit: &str) -> anyhow::Result<()> {`
- `spikes/x5-headless/src/host.rs::Log::put` — 0 `self`, 1 `from`, 2 `msg` — `fn put(&self, from: &str, msg: Value) {`

## 10 · ref-clone

`central/reef-service/tests/cli.rs` line 3788, in `central/reef-service/tests/cli.rs::export_refuses`. The value `repo`, bound on line 3784: `let repo = cx.ax.repo.clone();`
Passed to `failing` (a method call) as its argument 0, of 2 arguments

```text
  3784 |     let repo = cx.ax.repo.clone();
  3785 |     cx.put("a.yml", &work("A", &[])).await?;
  3786 |     // a directory with anything in it
  3787 |     write_files(&repo, &[("full/notes.md", "# Notes\n")])?;
> 3788 |     let (_, error) = cx.failing(&repo, &["export", "full"]).await?;
  3789 |     assert_eq!(
  3790 |         error,
  3791 |         "full isn't empty: export writes a new book, or over a reef book with `--replace`"
```

Fns named `failing`:
- `central/reef-service/tests/cli.rs::Cx::failing` — 0 `self`, 1 `cwd`, 2 `args` — `async fn failing(&self, cwd: &Path, args: &[&str]) -> anyhow::Result<(String, String)> {`

## 11 · ref-clone

`crates/reef/src/cli.rs` line 4029, in `crates/reef/src/cli.rs::merged_into`. The value `old`, bound on line 3977: `let Some(old) = followed(project, info, here.main_branch.as_deref()).map(str::to_string) else {`
Passed to `pick_merged` (a path call) as its argument 1, of 6 arguments

```text
  4025 |     let own = match &project.remote {
  4026 |         Some(remote) => Some(remote.branch.as_str()),
  4027 |         None => here.main_branch.as_deref(),
  4028 |     };
> 4029 |     pick_merged(
  4030 |         &info.name.plan,
  4031 |         &old,
  4032 |         &tip,
  4033 |         &holding,
  4034 |         own,
  4035 |         here.branch.as_deref(),
  4036 |     )
  4037 | }
  4038 | 
  4039 | /// The branch to follow of those that hold an old branch's last commit: the project's own,
```

Fns named `pick_merged`:
- `crates/reef/src/cli.rs::pick_merged` — 0 `plan`, 1 `old`, 2 `tip`, 3 `holding`, 4 `own`, 5 `current` — `pub(crate) fn pick_merged( plan: &str, old: &str, tip: &str, holding: &[String], own: Option<&str>, current: Option<&str>, ) -> anyhow::Result<String> {`

## 12 · ref-clone

`central/reef-service/tests/common/remove_cases.rs` line 455, in `central/reef-service/tests/common/remove_cases.rs::fill`. The value `note`, bound on line 439: `let note = reef_api::NoteEdit::Put {`
Passed to `post` (a method call) as its argument 1, of 2 arguments

```text
   451 |     assert_eq!(status, StatusCode::OK, "{noted:?}");
   452 |     // and a note of the project's, which every plan of it reads (C168)
   453 |     let project = reef_api::NotesOf::Project("reef");
   454 |     let (status, noted): (_, reef_api::NoteEdited) =
>  455 |         ax.client.post(&paths::notes_of(project), &note).await?;
   456 |     assert_eq!(status, StatusCode::OK, "{noted:?}");
   457 |     // and a page of the project's, which every plan of it reads under its own (C169)
   458 |     let page = PageEdit::Put {
```

Fns named `post`:
- `central/reef-service/tests/common/http.rs::Client::post` — 0 `self`, 1 `path`, 2 `body` — `pub async fn post<Q: Serialize, T: DeserializeOwned>( &self, path: &str, body: &Q, ) -> anyhow::Result<(StatusCode, T)> {`
- `crates/reef/src/follow.rs::post` — 0 `inbox`, 1 `event` — `pub fn post(inbox: &Path, event: &Event) -> anyhow::Result<()> {`

## 13 · field

`spikes/x2-rows/src/main.rs` line 112, in `spikes/x2-rows/src/main.rs::Session::open`. The value `pool`, bound on line 111: `let pool = Pool::start(dir).await?;`
Passed to `pool::connect` (a path call) as its argument 0, of 1 arguments

```text
   108 |     /// * `plan` - The plan's name within the example project
   109 |     pub async fn open(dir: &Path, locking: bool, plan: &str) -> anyhow::Result<Session> {
   110 |         // start the pool and connect to it
   111 |         let pool = Pool::start(dir).await?;
>  112 |         let client = pool::connect(pool.addr).await?;
   113 |         let store = Store::new(client, locking);
   114 |         // list the project and its plan, which a run before this one may already have done
   115 |         let repo = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..").canonicalize()?;
```

Fns named `connect`:
- `central/reef-service/src/client.rs::connect` — 0 `build`, 1 `said` — `async fn connect<F>(build: F, said: &str) -> anyhow::Result<Shoal<ReefClient>> where F: Fn() -> ShoalBuilder<ReefClient>, {`
- `spikes/x1-shoal/app/src/store.rs::connect` — 0 `addr` — `async fn connect(addr: SocketAddr) -> anyhow::Result<Shoal<X1Client>> {`
- `spikes/x2-rows/src/pool.rs::connect` — 0 `addr` — `pub async fn connect(addr: SocketAddr) -> anyhow::Result<Shoal<X2Client>> {`

## 14 · field

`central/reef-service/src/memory.rs` line 1249, in `central/reef-service/src/memory.rs::<MemoryBackend as Backend>::delete_rows`. The value `tables`, bound on line 1183: `let mut tables = self.tables();`
Passed to `remove_from` (a path call) as its argument 0, of 3 arguments

```text
  1245 |                 RowKey::Activity { project, plan, key } => {
  1246 |                     remove_from(&mut tables.activity, &(project, plan), &key);
  1247 |                 }
  1248 |                 RowKey::PlanBranch { project, plan } => {
> 1249 |                     remove_from(&mut tables.plan_branches, &project, &plan);
  1250 |                 }
  1251 |                 RowKey::PlanDocs { project, plan } => {
  1252 |                     remove_from(&mut tables.plan_docs, &project, &plan);
```

Fns named `remove_from`:
- `central/reef-service/src/memory.rs::remove_from` — 0 `table`, 1 `partition`, 2 `sort` — `fn remove_from<P: Ord + Clone, R>( table: &mut BTreeMap<P, BTreeMap<String, R>>, partition: &P, sort: &str, ) {`

## 15 · field

`central/reef-app/tests/diagram.rs` line 910, in `central/reef-app/tests/diagram.rs::a_queued_box_draws_its_place`. The value `d`, bound on line 909: `let (d, _) = drawing(&g, &spec, None);`
Passed to `markup::diagram` (a path call) as its argument 1, of 7 arguments

```text
   906 |         ("every group open", open),
   907 |     ];
   908 |     for (what, spec) in views {
   909 |         let (d, _) = drawing(&g, &spec, None);
>  910 |         let reference = markup::diagram(
   911 |             &*g,
   912 |             &d.scene.vis,
   913 |             &d.scene.out,
   914 |             &d.scene.sizes,
   915 |             d.dir,
   916 |             UID,
   917 |             None,
   918 |         );
   919 |         // x next in the queue and the group g1 queued whole twelfth of the work not done
   920 |         let queued = [("x", QueueSpot::Next), ("g1", QueueSpot::Place(12))];
   921 |         let drawn = with_badges(d.clone(), &queued, &[]);
```

Fns named `diagram`:
- `crates/reef-draw/src/markup.rs::diagram` — 0 `g`, 1 `vis`, 2 `out`, 3 `sizes`, 4 `dir`, 5 `uid`, 6 `selected` — `pub fn diagram<G: Boxes + ?Sized>(g: &G, vis: &Visible, out: &Output, sizes: &[BoxSize], dir: Dir, uid: &str, selected: Option<usize>) -> String {`

## 16 · field

`central/reef-service/src/service/knowledge.rs` line 638, in `central/reef-service/src/service/knowledge.rs::Service::touched`. The value `plan`, bound on line 619: `match touched {`
Passed to `update` (a method call) as its argument 0, of 3 arguments

```text
   634 |             | Touched::PlanGone(plan)
   635 |             | Touched::Page { plan, .. }
   636 |             | Touched::Note { plan, .. } => {
   637 |                 if let Some(slot) = self.knowledge.slot(&plan.project) {
>  638 |                     self.update(&plan.project, &slot, touched).await;
   639 |                 }
   640 |             }
   641 |             Touched::Decisions(node) => {
```

Fns named `update`:
- `central/reef-service/examples/semantic_bench.rs::update` — 0 `bge`, 1 `docs`, 2 `vectors`, 3 `index`, 4 `rounds`, 5 `project` — `fn update( bge: &Bge, docs: &[Document], vectors: &Vectors, index: &Bm25, rounds: usize, project: &str, ) -> anyhow::Result<()> {`
- `central/reef-service/src/service/knowledge.rs::Service::update` — 0 `self`, 1 `project`, 2 `slot`, 3 `touched` — `async fn update(&self, project: &str, slot: &Slot, touched: Touched<'_>) {`
- `crates/reef/src/update.rs::update` — 0 `client`, 1 `asked`, 2 `out` — `pub async fn update<W: Write>(client: &Client, asked: &Asked, out: &mut W) -> anyhow::Result<()> {`
- `spikes/x3-capture/src/store.rs::Store::update` — 0 `self`, 1 `change` — `pub fn update<T, F: FnOnce(&mut State) -> T>(&self, change: F) -> anyhow::Result<T> {`
- `spikes/x4-loop/src/state.rs::Store::update` — 0 `self`, 1 `change` — `pub fn update<T, F: FnOnce(&mut State) -> T>(&self, change: F) -> Result<T, Error> {`

## 17 · field

`central/reef-service/tests/common/note_cases.rs` line 732, in `central/reef-service/tests/common/note_cases.rs::project_notes_are_read_under_every_plan`. The value `fx`, bound on line 731: `let check = |fx: Fx<B>| async move {`
Passed to `notes_under` (a method call) as its argument 0, of 2 arguments

```text
   728 |     put(&fx.store, &fx.plan, note("b-run", "recipe", ""), None, &ada).await?;
   729 |     let mine =
   730 |         |name: &str, note_type: &str| (name.to_string(), note_type.to_string(), NoteScope::Plan);
   731 |     let check = |fx: Fx<B>| async move {
>  732 |         let central = fx.store.notes_under(&fx.plan, None).await?;
   733 |         assert_eq!(
   734 |             seen(&central),
   735 |             [mine("a-trap", "finding"), mine("b-run", "recipe")]
```

Fns named `notes_under`:
- `central/reef-service/src/store/note.rs::Store::notes_under` — 0 `self`, 1 `plan`, 2 `user` — `pub async fn notes_under( &self, plan: &PlanName, user: Option<&str>, ) -> anyhow::Result<Vec<StoredNote>> {`

## 18 · field

`crates/reef/src/mcp.rs` line 815, in `crates/reef/src/mcp.rs::Tools::resolve`. The value `self`, bound on line 811: `async fn resolve(&self, Parameters(args): Parameters<ResolveArgs>) -> Result<String, String> {`
Passed to `comment::resolve` (a path call) as its argument 0, of 9 arguments

```text
   811 |     async fn resolve(&self, Parameters(args): Parameters<ResolveArgs>) -> Result<String, String> {
   812 |         // as `reef comment resolve` does, over the thread's own node
   813 |         let mut out = Vec::new();
   814 |         let pick = self.pick_of(args.plan);
>  815 |         let done = comment::resolve(
   816 |             &self.client,
   817 |             &self.cwd,
   818 |             args.thread,
   819 |             Answering::Own,
   820 |             None,
   821 |             args.reply.as_deref(),
   822 |             Writer::Claude,
   823 |             &pick,
   824 |             &mut out,
   825 |         )
   826 |         .await;
   827 |         said(out, done)
   828 |     }
```

Fns named `resolve`:
- `crates/reef-api/src/code.rs::resolve` — 0 `items`, 1 `link` — `pub fn resolve<'a>(items: &'a [CodeItem], link: &CodeLink) -> Result<&'a CodeItem, Unresolved> {`
- `crates/reef-model/src/kind.rs::NodeKind::resolve` — 0 `self`, 1 `id`, 2 `title` — `pub fn resolve(mut self, id: &str, title: &str) -> NodeKind {`
- `crates/reef-model/src/name.rs::NodeName::resolve` — 0 `text`, 1 `within` — `pub fn resolve(text: &str, within: &PlanName) -> Result<Self, NameError> {`
- `crates/reef-render/src/paths.rs::resolve` — 0 `from`, 1 `link` — `pub fn resolve(from: &str, link: &str) -> Target {`
- `crates/reef/src/comment.rs::resolve` — 0 `client`, 1 `cwd`, 2 `thread`, 3 `node`, 4 `revision`, 5 `reply`, 6 `by`, 7 `pick`, 8 `out` — `pub async fn resolve<W: Write>( client: &Client, cwd: &Path, thread: u32, node: Answering<'_>, revision: Option<u32>, reply: Option<&str>, by: Writer, pick: &Pl…`
- `crates/reef/src/mcp.rs::Tools::resolve` — 0 `self`, 1 `args` — `async fn resolve(&self, Parameters(args): Parameters<ResolveArgs>) -> Result<String, String> {`
- `crates/reef/src/outline/rust/resolve.rs::Resolver::resolve` — 0 `self`, 1 `ctx`, 2 `path` — `pub fn resolve(&self, ctx: &Ctx, path: &[String]) -> Resolved {`
- `crates/reef/src/tie.rs::Resolver::resolve` — 0 `self`, 1 `link` — `pub fn resolve(&mut self, link: &CodeLink) -> anyhow::Result<Result<Tie, Unresolved>> {`
- `crates/reef/src/worktree.rs::resolve` — 0 `client`, 1 `project`, 2 `name` — `pub async fn resolve( client: &Client, project: &str, name: &str, ) -> anyhow::Result<Option<NodeName>> {`
- `crates/reef/tests/edges_history.rs::resolve` — 0 `checkout`, 1 `commit`, 2 `cache` — `fn resolve(checkout: &Checkout, commit: &str, cache: Option<&Path>) -> (Edges, f64) {`
- `crates/reef/tests/x10_sample.rs::resolve` — 0 `root` — `fn resolve(root: &Path) -> HashMap<(String, u32, u32), Site> {`
- `spikes/x10-edges/src/resolve.rs::Resolver::resolve` — 0 `self`, 1 `ctx`, 2 `path` — `pub fn resolve(&self, ctx: &Ctx, path: &[String]) -> Resolved {`
- `spikes/x9-ties/src/candidates.rs::resolve` — 0 `name`, 1 `index`, 2 `files` — `pub fn resolve(name: &str, index: &[Indexed], files: &BTreeSet<String>) -> Resolved {`

## 19 · struct

`central/reef-service/tests/common/summary_cases.rs` line 411, in `central/reef-service/tests/common/summary_cases.rs::a_plans_state_is_testing_sessions_or_no_sessions`. The value `side`, bound on line 390: `let side = listed(&ax, "side").await?;`
Passed to `attaching` (a path call) as its argument 2, of 3 arguments

```text
   407 |         .await?;
   408 |     assert_eq!(status, StatusCode::OK);
   409 |     let runner = attach(
   410 |         &ax.client,
>  411 |         &attaching(None, "reef:k3x9-7".parse()?, Some(side.plan.as_str())),
   412 |     )
   413 |     .await?;
   414 |     let summaries = summed_up(&ax.client, "reef").await?;
```

Fns named `attaching`:
- `central/reef-service/tests/common/summary_cases.rs::attaching` — 0 `id`, 1 `pane`, 2 `plan` — `fn attaching(id: Option<&str>, pane: Pane, plan: Option<&str>) -> Attach {`

## 20 · struct

`crates/reefadm/src/exec.rs` line 715, in `crates/reefadm/src/exec.rs::<Real as Runner>::write`. The value `user`, bound on line 714: `if let Some((user, group)) = &file.owner {`
Passed to `args` (a method call) as its argument 0, of 1 arguments

```text
   711 |                 let mut install = Cmd::new("install")
   712 |                     .args(["-D", "-m", &format!("{:o}", file.mode)])
   713 |                     .root();
   714 |                 if let Some((user, group)) = &file.owner {
>  715 |                     install = install.args(["-o", user, "-g", group]);
   716 |                 }
   717 |                 let install = install.arg(&staged).arg(&file.path);
   718 |                 let done = self.run(&install);
```

Fns named `args`:
- `central/reef-service/examples/code_search_bench.rs::args` — 0 `args` — `fn args(mut args: impl Iterator<Item = String>) -> anyhow::Result<Args> {`
- `central/reef-service/examples/index_bench.rs::args` — 0 `args` — `fn args(mut args: impl Iterator<Item = String>) -> anyhow::Result<(usize, String)> {`
- `central/reef-service/examples/semantic_bench.rs::args` — 0 `args` — `fn args(mut args: impl Iterator<Item = String>) -> anyhow::Result<Args> {`
- `crates/reef/examples/diff_bench.rs::args` —  — `fn args() -> anyhow::Result<Args> {`
- `crates/reef/src/clear.rs::Clear::args` — 0 `self` — `pub fn args(&self) -> Vec<String> {`
- `crates/reef/src/follow.rs::Follow::args` — 0 `self` — `pub fn args(&self) -> Vec<String> {`
- `crates/reef/src/run/drive.rs::Spawn::args#2` — 0 `self` — `pub fn args(&self) -> Vec<String> {`
- `crates/reef/src/test_run/cargo.rs::tests::args` — 0 `typed` — `fn args(typed: &[&str]) -> Args {`
- `crates/reefadm/src/exec.rs::Cmd::args#2` — 0 `self`, 1 `args` — `pub fn args<I, S>(mut self, args: I) -> Self where I: IntoIterator<Item = S>, S: AsRef<std::ffi::OsStr>, {`
- `crates/reefadm/src/remote.rs::tests::args` — 0 `words` — `fn args(words: &[&str]) -> Vec<String> {`

## 21 · struct

`central/reef-service/tests/hooks.rs` line 4597, in `central/reef-service/tests/hooks.rs::a_wide_loops_lead_is_put_in_its_nodes_mode`. The value `mode`, bound on line 4528: `for mode in ["plan", "auto"] {`
Passed to `tool_asked` (a method call) as its argument 3, of 4 arguments

```text
  4593 |             allowed_in(mode),
  4594 |             "{mode} again"
  4595 |         );
  4596 |         // in the node's mode already, nothing is asked, and no record is left
> 4597 |         let said = hx.tool_asked(&a, lead, take, Some(mode)).await?;
  4598 |         assert_eq!(said, "", "{mode} in it");
  4599 |         assert!(!left.exists(), "{mode}: a record left with nothing asked");
  4600 |     }
```

Fns named `tool_asked`:
- `central/reef-service/tests/hooks.rs::Hx::tool_asked` — 0 `self`, 1 `cwd`, 2 `pane`, 3 `tool`, 4 `mode` — `async fn tool_asked( &self, cwd: &Path, pane: &str, tool: &str, mode: Option<&str>, ) -> anyhow::Result<String> {`

## 22 · struct

`central/reef-service/tests/common/test_run_cases.rs` line 122, in `central/reef-service/tests/common/test_run_cases.rs::put_node`. The value `id`, bound on line 121: `) -> anyhow::Result<()> {`
Passed to `Puts::new` (a path call) as its argument 0, of 1 arguments

```text
   118 |     ax: &Ax<B>,
   119 |     plan: &PlanName,
   120 |     id: &str,
   121 | ) -> anyhow::Result<()> {
>  122 |     let puts = Puts::new(vec![NodePut::new(work(id, 0), None)]);
   123 |     let (status, checked): (_, Checked) = ax.client.post(&paths::nodes(plan), &puts).await?;
   124 |     assert_eq!(status, StatusCode::OK, "{checked:?}");
   125 |     Ok(())
```

Fns named `new`:
- `crates/reef-api/src/node.rs::Puts::new` — 0 `puts` — `pub fn new(puts: Vec<NodePut>) -> Puts {`
- `central/reef-app/src/canvas/dom.rs::server::Measure::new` — 0 `_el` — `pub fn new(_el: &El) -> Measure {`
- `central/reef-app/src/canvas/dom.rs::web::Measure::new` — 0 `el` — `pub fn new(el: &El) -> Measure {`
- `central/reef-app/src/code_graph/mod.rs::CodeBoxes::new` — 0 `graph` — `pub fn new(graph: CodeGraph) -> CodeBoxes {`
- `central/reef-app/tests/diagram.rs::Code::new` —  — `fn new() -> Code {`
- `central/reef-service/src/api.rs::Failure::new` — 0 `code`, 1 `message` — `fn new<T: Into<String>>(code: ErrorCode, message: T) -> Failure {`
- `central/reef-service/src/backend.rs::RevisionKey::new` — 0 `plan`, 1 `revision` — `pub fn new(plan: &PlanName, revision: u64) -> RevisionKey {`
- `central/reef-service/src/index/bm25.rs::Bm25::new` —  — `pub fn new() -> Self {`
- `central/reef-service/src/index/vectors.rs::Vectors::new` — 0 `dims` — `pub fn new(dims: usize) -> Self {`
- `central/reef-service/src/memory.rs::MemoryBackend::new` —  — `pub fn new() -> MemoryBackend {`
- `central/reef-service/src/service.rs::PlanNotes::new` — 0 `own`, 1 `wider` — `fn new(own: &'a [NoteSpec], wider: &'a BTreeSet<String>) -> PlanNotes<'a> {`
- `central/reef-service/src/service.rs::Service::new` — 0 `store` — `pub fn new(store: Store<B>) -> Service<B> {`
- `central/reef-service/src/service/throttle.rs::Counts::new` — 0 `free` — `fn new(free: u32) -> Self {`
- `central/reef-service/src/store.rs::Store::new` — 0 `backend` — `pub fn new(backend: B) -> Store<B> {`
- `central/reef-service/src/store/activity.rs::Told::new` — 0 `subject`, 1 `key`, 2 `logged`, 3 `went_done` — `fn new(subject: &str, key: String, logged: Logged, went_done: bool) -> Told {`
- `central/reef-service/src/store/counts.rs::Window::new` — 0 `query`, 1 `now` — `pub(super) fn new(query: &CountsQuery, now: u64) -> Result<Window, BadCounts> {`
- `central/reef-service/src/tied.rs::Places::new` — 0 `files` — `pub fn new(files: Vec<(String, Vec<CodeItem>)>) -> Places {`
- `central/reef-service/src/tls.rs::TlsListener::new` — 0 `tcp`, 1 `config` — `pub fn new(tcp: TcpListener, config: ServerConfig) -> TlsListener {`
- `central/reef-service/tests/cli.rs::Cx::new` — 0 `case` — `async fn new(case: &str) -> anyhow::Result<Cx> {`
- `central/reef-service/tests/common/faulty.rs::Faulty::new` — 0 `inner`, 1 `faults` — `pub fn new(inner: B, faults: Arc<Faults>) -> Faulty<B> {`
- `central/reef-service/tests/common/http.rs::Client::new` — 0 `base` — `pub fn new(base: String) -> Client {`
- `central/reef-service/tests/common/http.rs::Events::new` — 0 `response` — `pub fn new(response: reqwest::Response) -> Events {`
- `central/reef-service/tests/common/service_cases.rs::new` — 0 `nodes` — `fn new(nodes: Vec<NodeWrite>) -> Vec<NodePut> {`
- `central/reef-service/tests/hooks.rs::Hx::new` — 0 `case`, 1 `ids` — `async fn new(case: &str, ids: &[&str]) -> anyhow::Result<Hx> {`
- `central/reef-service/tests/sessions.rs::Sx::new` — 0 `case`, 1 `ids`, 2 `play` — `async fn new(case: &str, ids: &[&str], play: &str) -> anyhow::Result<Sx> {`
- `central/reef-service/tests/sessions.rs::Terminal::new` — 0 `sx`, 1 `claude`, 2 `pid` — `fn new(sx: &Sx, claude: &str, pid: u32) -> anyhow::Result<Terminal> {`
- `central/reef-service/tests/test_runs.rs::Tx::new` — 0 `case` — `async fn new(case: &str) -> anyhow::Result<Tx> {`
- `crates/reef-api/src/code.rs::CodeCalls::new` — 0 `from` — `pub fn new<T: Into<String>>(from: T) -> Self {`
- `crates/reef-api/src/code.rs::Param::new` — 0 `pattern`, 1 `ty` — `pub fn new<P: Into<String>>(pattern: P, ty: Option<&str>) -> Self {`
- `crates/reef-api/src/error.rs::ApiError::new` — 0 `code`, 1 `message` — `pub fn new<T: Into<String>>(code: ErrorCode, message: T) -> ApiError {`
- …and 58 more named `new`

## 23 · struct

`central/reef-service/src/service/remotes.rs` line 308, in `central/reef-service/src/service/remotes.rs::Service::fetch`. The value `branch`, bound on line 307: `if let BranchFetched::Moved { branch, to, .. } = outcome {`
Passed to `publish` (a method call) as its argument 0, of 1 arguments

```text
   304 |             });
   305 |         }
   306 |         for outcome in &outcomes {
   307 |             if let BranchFetched::Moved { branch, to, .. } = outcome {
>  308 |                 self.publish(Change::ProjectFetched {
   309 |                     project: name.to_string(),
   310 |                     commit: to.clone(),
   311 |                     branch: Some(branch.clone()),
   312 |                     plans: Some(following(&plans, &registered, Some(branch))),
   313 |                 });
   314 |             }
   315 |         }
   316 |         Ok(match commit == from {
```

Fns named `publish`:
- `central/reef-service/src/service.rs::Service::publish` — 0 `self`, 1 `change` — `fn publish(&self, change: Change) {`

## 24 · struct

`central/reef-service/tests/cli.rs` line 222, in `central/reef-service/tests/cli.rs::Cx::put`. The value `file`, bound on line 221: `let file = self.yaml(name, text)?;`
Passed to `reef` (a method call) as its argument 1, of 2 arguments

```text
   218 |     /// * `name` - The file to write the YAML to
   219 |     /// * `text` - The YAML
   220 |     async fn put(&self, name: &str, text: &str) -> anyhow::Result<String> {
   221 |         let file = self.yaml(name, text)?;
>  222 |         self.reef(&self.ax.repo, &["node", "put", &file]).await
   223 |     }
   224 | }
   225 | 
```

Fns named `reef`:
- `central/reef-app/tests/app.rs::Fx::reef` — 0 `self`, 1 `cwd`, 2 `args` — `async fn reef(&self, cwd: &Path, args: &[&str]) -> anyhow::Result<String> {`
- `central/reef-app/tests/embedding.rs::reef` — 0 `source` — `fn reef(source: Source) -> Queue {`
- `central/reef-service/src/service/embedding.rs::tests::reef` — 0 `source` — `fn reef(source: Source) -> Queue {`
- `central/reef-service/tests/cli.rs::Cx::reef` — 0 `self`, 1 `cwd`, 2 `args` — `async fn reef(&self, cwd: &Path, args: &[&str]) -> anyhow::Result<String> {`
- `central/reef-service/tests/hooks.rs::Hx::reef` — 0 `self`, 1 `cwd`, 2 `args` — `async fn reef(&self, cwd: &Path, args: &[&str]) -> anyhow::Result<String> {`
- `central/reef-service/tests/sessions.rs::reef` — 0 `cwd`, 1 `args` — `async fn reef(cwd: &Path, args: &[&str]) -> anyhow::Result<String> {`
- `central/reef-service/tests/test_runs.rs::Tx::reef` — 0 `self`, 1 `args` — `async fn reef(&self, args: &[&str]) -> anyhow::Result<String> {`

## 25 · through

`central/reef-service/src/api.rs` line 2370, in `central/reef-service/src/api.rs::notes`. The value `caller`, bound on line 2367: `) -> Result<Json<NoteListing>, Failure> {`
Passed to `notes` (a method call) as its argument 1, of 2 arguments

```text
  2366 |     Segments(segments): Segments<PlanSegments>,
  2367 | ) -> Result<Json<NoteListing>, Failure> {
  2368 |     let plan = segments.name()?;
  2369 |     // every note as it stands, each at the version an edit of it names
> 2370 |     let notes = serves.service().notes(&plan, caller.asker()).await?;
  2371 |     Ok(Json(NoteListing { notes }))
  2372 | }
  2373 | 
```

Fns named `notes`:
- `central/reef-app/src/calls.rs::notes` — 0 `project`, 1 `plan` — `pub async fn notes(project: String, plan: String) -> Result<Vec<StoredNote>, ServerFnError> {`
- `central/reef-service/src/api.rs::notes` — 0 `serves`, 1 `caller`, 2 `segments` — `async fn notes<S: Serves>( State(serves): State<S>, caller: Caller, Segments(segments): Segments<PlanSegments>, ) -> Result<Json<NoteListing>, Failure> {`
- `central/reef-service/src/backend.rs::Backend::notes` — 0 `self`, 1 `project`, 2 `plan`, 3 `name` — `fn notes( &self, project: &str, plan: &str, name: Option<&str>, ) -> impl Future<Output = anyhow::Result<Vec<NoteRow>>> + Send;`
- `central/reef-service/src/client.rs::<ShoalBackend as Backend>::notes` — 0 `self`, 1 `project`, 2 `plan`, 3 `name` — `async fn notes( &self, project: &str, plan: &str, name: Option<&str>, ) -> anyhow::Result<Vec<NoteRow>> {`
- `central/reef-service/src/memory.rs::<MemoryBackend as Backend>::notes` — 0 `self`, 1 `project`, 2 `plan`, 3 `name` — `async fn notes( &self, project: &str, plan: &str, name: Option<&str>, ) -> anyhow::Result<Vec<NoteRow>> {`
- `central/reef-service/src/service/notes.rs::Service::notes` — 0 `self`, 1 `plan`, 2 `asker` — `pub async fn notes( &self, plan: &PlanName, asker: Asker<'_>, ) -> anyhow::Result<Vec<StoredNote>> {`
- `central/reef-service/src/store/note.rs::Store::notes` — 0 `self`, 1 `plan` — `pub async fn notes(&self, plan: &PlanName) -> anyhow::Result<Vec<StoredNote>> {`
- `central/reef-service/tests/common/faulty.rs::<Faulty as Backend>::notes` — 0 `self`, 1 `project`, 2 `plan`, 3 `name` — `async fn notes( &self, project: &str, plan: &str, name: Option<&str>, ) -> anyhow::Result<Vec<NoteRow>> {`
- `crates/reef-api/src/paths.rs::notes` — 0 `plan` — `pub fn notes(plan: &PlanName) -> String {`
- `crates/reef-render/src/docs.rs::Renderer::notes#2` — 0 `self` — `pub fn notes(&self) -> Option<&BTreeSet<String>> {`
- `crates/reef/src/client.rs::Client::notes` — 0 `self`, 1 `of` — `pub async fn notes(&self, of: NotesOf<'_>) -> anyhow::Result<Option<NoteListing>> {`
- `crates/reef/src/mcp.rs::Tools::notes` — 0 `self`, 1 `args` — `async fn notes(&self, Parameters(args): Parameters<NotesArgs>) -> Result<String, String> {`
- `crates/reef/src/memories.rs::notes` — 0 `count` — `fn notes(count: usize) -> &'static str {`
- `crates/reefadm/src/commands/adopt.rs::notes` — 0 `cx`, 1 `layout`, 2 `found`, 3 `plain`, 4 `saved` — `fn notes(cx: &mut Cx, layout: &Layout, found: &Found, plain: bool, saved: Option<&Path>) {`
- `spikes/x3-capture/src/matrix.rs::notes` — 0 `outcomes` — `pub fn notes(outcomes: &[Outcome]) -> String {`

## 26 · through

`central/reef-service/src/api.rs` line 1947, in `central/reef-service/src/api.rs::put`. The value `caller`, bound on line 1942: `) -> Result<(StatusCode, Json<Checked>), Failure> {`
Passed to `batch` (a method call) as its argument 2, of 3 arguments

```text
  1941 |     Body(batch): Body<Puts>,
  1942 | ) -> Result<(StatusCode, Json<Checked>), Failure> {
  1943 |     let plan = segments.name()?;
  1944 |     // checked against the whole plan, under its write lock
  1945 |     let checked = serves
  1946 |         .service()
> 1947 |         .batch(&plan, batch, &caller.author())
  1948 |         .await?;
  1949 |     let status = match checked {
  1950 |         Checked::Applied { .. } => StatusCode::OK,
```

Fns named `batch`:
- `central/reef-service/src/service.rs::Service::batch` — 0 `self`, 1 `plan`, 2 `batch`, 3 `author` — `pub async fn batch( &self, plan: &PlanName, batch: Puts, author: &Author, ) -> anyhow::Result<Checked> {`
- `crates/reef/src/client.rs::Client::batch` — 0 `self`, 1 `plan`, 2 `batch` — `pub async fn batch(&self, plan: &PlanName, batch: &Puts) -> anyhow::Result<Checked> {`

## 27 · through

`crates/reef/src/tie.rs` line 1076, in `crates/reef/src/tie.rs::changed`. The value `checkout`, bound on line 1075: `let (checkout, project) = checkout_in(client, cwd, pick, "list the ties of").await?;`
Passed to `cli::worktree_record` (a path call) as its argument 2, of 3 arguments

```text
  1072 |     out: &mut W,
  1073 | ) -> anyhow::Result<()> {
  1074 |     // the checkout, and the node started last in it
  1075 |     let (checkout, project) = checkout_in(client, cwd, pick, "list the ties of").await?;
> 1076 |     let record = cli::worktree_record(client, &project, checkout.root())
  1077 |         .await?
  1078 |         .ok_or_else(|| {
  1079 |             anyhow::anyhow!(
```

Fns named `worktree_record`:
- `crates/reef/src/cli.rs::worktree_record` — 0 `client`, 1 `project`, 2 `worktree` — `pub(crate) async fn worktree_record( client: &Client, project: &Project, worktree: &Path, ) -> anyhow::Result<Option<WorkRecord>> {`

## 28 · through

`central/reef-app/src/calls.rs` line 1121, in `central/reef-app/src/calls.rs::history_pages`. The value `older`, bound on line 1118: `&& let Some(older) = page.older.take()`
Passed to `node_history` (a method call) as its argument 1, of 2 arguments

```text
  1116 |     // then each older page in turn, until it holds as many as asked or none is left
  1117 |     while page.edits.len() < count
  1118 |         && let Some(older) = page.older.take()
  1119 |     {
  1120 |         let next = service
> 1121 |             .node_history(node, &HistoryQuery::older(older))
  1122 |             .await?;
  1123 |         page.edits.extend(next.edits);
  1124 |         page.older = next.older;
```

Fns named `node_history`:
- `central/reef-app/src/calls.rs::node_history` — 0 `project`, 1 `plan`, 2 `id`, 3 `count` — `pub async fn node_history( project: String, plan: String, id: String, count: usize, ) -> Result<HistoryPage, ServerFnError> {`
- `central/reef-service/src/api.rs::node_history` — 0 `serves`, 1 `segments`, 2 `query` — `async fn node_history<S: Serves>( State(serves): State<S>, Segments(segments): Segments<NodeSegments>, Params(query): Params<HistoryQuery>, ) -> Result<Json<His…`
- `central/reef-service/src/service/history.rs::Service::node_history` — 0 `self`, 1 `node`, 2 `query` — `pub async fn node_history( &self, node: &NodeName, query: &HistoryQuery, ) -> anyhow::Result<HistoryPage> {`
- `central/reef-service/src/store/history.rs::Store::node_history` — 0 `self`, 1 `node`, 2 `query` — `pub async fn node_history( &self, node: &NodeName, query: &HistoryQuery, ) -> anyhow::Result<HistoryPage> {`
- `crates/reef-api/src/paths.rs::node_history` — 0 `node` — `pub fn node_history(node: &NodeName) -> String {`
- `crates/reef/src/client.rs::Client::node_history` — 0 `self`, 1 `node`, 2 `older` — `pub async fn node_history( &self, node: &NodeName, older: Option<&str>, ) -> anyhow::Result<HistoryPage> {`

## 29 · through

`spikes/x11-code/src/corpus.rs` line 156, in `spikes/x11-code/src/corpus.rs::file_items`. The value `lines`, bound on line 143: `let lines: Vec<&str> = text.lines().collect();`
Passed to `docs` (a path call) as its argument 0, of 1 arguments

```text
   152 |         // the searched items inside it, outermost first, each left as its head
   153 |         let inner = inside(&kept, at);
   154 |         let own = own_lines(&lines, item, &inner, &kept, &heads);
   155 |         let source = own.join("\n");
>  156 |         let docs = docs(span_lines(&lines, item));
   157 |         let link = if item.name.is_empty() {
   158 |             path.to_string()
   159 |         } else {
```

Fns named `docs`:
- `central/reef-service/src/index/code.rs::docs` — 0 `lines` — `pub fn docs(lines: &[&str]) -> String {`
- `central/reef-service/src/service.rs::Service::docs` — 0 `self`, 1 `plan` — `async fn docs(&self, plan: &PlanName) -> anyhow::Result<Docs> {`
- `crates/reef-api/src/paths.rs::docs` — 0 `plan` — `pub fn docs(plan: &PlanName) -> String {`
- `crates/reef-render/src/links.rs::tests::docs` — 0 `dest` — `fn docs(dest: &str) -> Option<String> {`
- `spikes/x11-code/src/corpus.rs::docs` — 0 `lines` — `pub fn docs(lines: &[&str]) -> String {`

## 30 · through

`crates/reefadm/src/commands/adopt.rs` line 813, in `crates/reefadm/src/commands/adopt.rs::preflight`. The value `found`, bound on line 801: `) -> Result<Vec<String>> {`
Passed to `port_of` (a path call) as its argument 0, of 1 arguments

```text
   809 |     }
   810 |     // the ports are the install's own while it runs, and else must be free
   811 |     if !found.active {
   812 |         let listening = deploy::listening(runner)?;
>  813 |         let ports = port_of(&found.served.loopback())
   814 |             .into_iter()
   815 |             .chain(found.served.tls_port());
   816 |         for port in ports {
```

Fns named `port_of`:
- `crates/reefadm/src/served.rs::port_of` — 0 `address` — `pub fn port_of(address: &str) -> Option<u16> {`

## 31 · computed

`central/reef-app/src/notes.rs` line 70, in `central/reef-app/src/notes.rs::open_note`. The value `name`, bound on line 68: `pub fn open_note(panes: Panes, name: &str) {`
Passed to `open_docs` (a method call) as its argument 0, of 1 arguments

```text
    66 | /// * `panes` - The plan's panes
    67 | /// * `name` - The note's name
    68 | pub fn open_note(panes: Panes, name: &str) {
    69 |     // the note's page opened in the docs, wherever they show beside what shows now
>   70 |     panes.open_docs(Open {
    71 |         path: note_path(name),
    72 |         anchor: String::new(),
    73 |     });
    74 | }
    75 | 
    76 | /// Whether one of a note's links names a node
```

Fns named `open_docs`:
- `central/reef-app/src/panes.rs::Kept::open_docs` — 0 `self`, 1 `at` — `pub fn open_docs(&mut self, at: Open) -> bool {`
- `central/reef-app/src/panes.rs::Panes::open_docs` — 0 `self`, 1 `at` — `pub fn open_docs(self, at: Open) {`

## 32 · computed

`crates/reefadm/src/release.rs` line 191, in `crates/reefadm/src/release.rs::stage_in`. The value `staged`, bound on line 168: `let staged = releases.join(format!("{name}.new"));`
Passed to `run` (a method call) as its argument 0, of 1 arguments

```text
   187 |                 .by(owner),
   188 |         )?;
   189 |     }
   190 |     if let Some(web) = &built.web {
>  191 |         runner.run(
   192 |             &Cmd::new("install")
   193 |                 .args(["-d", "-m", "0755"])
   194 |                 .arg(staged.join("app"))
   195 |                 .by(owner),
   196 |         )?;
   197 |         runner.run(
   198 |             &Cmd::new("cp")
   199 |                 .arg("-R")
```

Fns named `run`:
- `central/reef-app/tests/timeline.rs::run` — 0 `id`, 1 `state`, 2 `elapsed_ms` — `fn run(id: &str, state: RunState, elapsed_ms: u64) -> TestRun {`
- `central/reef-service/examples/code_search_bench.rs::run` — 0 `root`, 1 `project`, 2 `repo`, 3 `commit`, 4 `bge`, 5 `queries`, 6 `rounds` — `fn run( root: &Path, project: &str, repo: &Path, commit: &str, bge: &Bge, queries: &Queries, rounds: usize, ) -> anyhow::Result<Vec<(String, Placed)>> {`
- `central/reef-service/examples/semantic_bench.rs::run` — 0 `root`, 1 `project`, 2 `bge`, 3 `queries`, 4 `rounds` — `fn run( root: &Path, project: &str, bge: &Bge, queries: &Queries, rounds: usize, ) -> anyhow::Result<(usize, usize, usize)> {`
- `central/reef-service/src/bin/reef-serve.rs::run` — 0 `conf` — `async fn run(conf: Option<PathBuf>) -> anyhow::Result<()> {`
- `central/reef-service/src/service/test_runs.rs::tests::run` — 0 `id`, 1 `command`, 2 `started_at`, 3 `state` — `fn run(id: &str, command: &str, started_at: u64, state: RunState) -> TestRun {`
- `central/reef-service/tests/common/git.rs::run` — 0 `dir`, 1 `args` — `pub fn run(dir: &Path, args: &[&str]) -> anyhow::Result<String> {`
- `central/reef-service/tests/common/test_run_store_cases.rs::run` — 0 `id`, 1 `on`, 2 `started_at`, 3 `state` — `fn run(id: &str, on: Option<(&str, &str)>, started_at: u64, state: RunState) -> TestRun {`
- `central/reef-service/tests/test_runs.rs::Tx::run` — 0 `self`, 1 `id` — `async fn run(&self, id: &str) -> anyhow::Result<TestRun> {`
- `crates/mdbook-reef/src/import.rs::run` — 0 `args` — `pub fn run(args: Args) -> Result<()> {`
- `crates/mdbook-reef/src/preprocess.rs::<Reef as Preprocessor>::run` — 0 `self`, 1 `ctx`, 2 `book` — `fn run(&self, ctx: &PreprocessorContext, mut book: Book) -> mdbook_preprocessor::errors::Result<Book> {`
- `crates/reef-api/src/test_run.rs::tests::run` — 0 `seen_at`, 1 `state` — `fn run(seen_at: u64, state: RunState) -> TestRun {`
- `crates/reef/src/clear.rs::run` — 0 `client`, 1 `order`, 2 `log` — `pub async fn run<W: Write>(client: &Client, order: &Clear, log: &mut W) -> anyhow::Result<()> {`
- `crates/reef/src/cli.rs::run` — 0 `cli`, 1 `cwd`, 2 `out` — `pub async fn run<W: Write>(cli: Cli, cwd: &Path, out: &mut W) -> anyhow::Result<()> {`
- `crates/reef/src/follow.rs::run` — 0 `client`, 1 `follow`, 2 `out` — `pub async fn run<W: Write>(client: &Client, follow: &Follow, out: &mut W) -> anyhow::Result<Ended> {`
- `crates/reef/src/run/mod.rs::run` — 0 `client`, 1 `cwd`, 2 `runs`, 3 `pick`, 4 `out` — `pub async fn run<W: Write>( client: &Client, cwd: &Path, runs: &Runs, pick: &PlanPick, out: &mut W, ) -> anyhow::Result<()> {`
- `crates/reef/src/test_run/cargo.rs::Quieted::run` — 0 `finished` — `pub fn run(finished: Vec<u8>) -> Quieted {`
- `crates/reef/src/test_run/mod.rs::run` — 0 `tests`, 1 `out`, 2 `err` — `pub async fn run<W: Write, E: Write>(tests: Tests, out: &mut W, err: &mut E) -> anyhow::Result<()> {`
- `crates/reefadm/src/exec.rs::<Dry as Runner>::run` — 0 `self`, 1 `cmd` — `fn run(&mut self, cmd: &Cmd) -> Result<()> {`
- `crates/reefadm/src/exec.rs::<Real as Runner>::run` — 0 `self`, 1 `cmd` — `fn run(&mut self, cmd: &Cmd) -> Result<()> {`
- `crates/reefadm/src/exec.rs::<Script as Runner>::run` — 0 `self`, 1 `cmd` — `fn run(&mut self, cmd: &Cmd) -> Result<()> {`
- `crates/reefadm/src/exec.rs::Runner::run` — 0 `self`, 1 `cmd` — `fn run(&mut self, cmd: &Cmd) -> Result<()>;`
- `crates/reefadm/src/lib.rs::run` — 0 `cli`, 1 `runner`, 2 `env`, 3 `now` — `pub fn run(cli: Cli, runner: &mut dyn Runner, env: Env, now: SystemTime) -> Result<()> {`
- `crates/reefadm/src/remote.rs::run` — 0 `cx`, 1 `host`, 2 `args`, 3 `compiled` — `pub fn run(cx: &mut Cx, host: &str, args: &[String], compiled: &[&str]) -> Result<()> {`
- `crates/reefadm/tests/common/mod.rs::run` — 0 `script`, 1 `line` — `pub fn run(script: &mut Script, line: &[&str]) -> anyhow::Result<()> {`
- `crates/reefadm/tests/remote.rs::run` — 0 `script`, 1 `line` — `fn run(script: &mut Script, line: &[&str]) -> anyhow::Result<()> {`
- `spikes/x10-edges/src/edges.rs::run` — 0 `repo`, 1 `name`, 2 `inputs`, 3 `out` — `pub fn run(repo: &mut Repo, name: &str, inputs: &Inputs, out: &Path) -> anyhow::Result<()> {`
- `spikes/x10-edges/src/sample.rs::run` — 0 `root`, 1 `name`, 2 `out`, 3 `seed`, 4 `first` — `pub fn run(root: &Path, name: &str, out: &Path, seed: u64, first: usize) -> anyhow::Result<()> {`
- `spikes/x10-edges/src/score.rs::run` — 0 `out`, 1 `judged` — `pub fn run(out: &Path, judged: &Path) -> anyhow::Result<()> {`
- `spikes/x10-edges/src/update.rs::run` — 0 `repo`, 1 `name`, 2 `prefixes`, 3 `count`, 4 `std_methods`, 5 `out` — `pub fn run( repo: &mut Repo, name: &str, prefixes: &[String], count: usize, std_methods: HashSet<String>, out: &Path, ) -> anyhow::Result<()> {`
- `spikes/x11-code/src/bench.rs::run` — 0 `corpus`, 1 `queries`, 2 `name`, 3 `dir`, 4 `settings` — `pub fn run( corpus: &Corpus, queries: &[String], name: ModelName, dir: &Path, settings: &Settings, ) -> anyhow::Result<Figures> {`
- …and 15 more named `run`

## 33 · computed

`crates/reefadm/src/commands/hosted.rs` line 376, in `crates/reefadm/src/commands/hosted.rs::facts`. The value `there`, bound on line 345: `fn facts(cx: &mut Cx, there: &There, asked: &[String]) -> Result<Facts> {`
Passed to `say` (a method call) as its argument 0, of 1 arguments

```text
   372 |             std::env::consts::ARCH
   373 |         );
   374 |     }
   375 |     if !facts.ubuntu {
>  376 |         cx.runner.say(&format!(
   377 |             "reefadm is made for Ubuntu {}, and {} runs {}: it goes on, untested there",
   378 |             deploy::UBUNTU,
   379 |             there.host,
   380 |             facts.os.as_deref().unwrap_or("another system")
   381 |         ));
   382 |     }
   383 |     Ok(facts)
   384 | }
```

Fns named `say`:
- `central/reef-service/tests/sessions.rs::Stub::say` — 0 `self`, 1 `value` — `fn say(&self, value: Value) {`
- `crates/reef/src/claude.rs::say` — 0 `installed`, 1 `out` — `fn say<W: Write>(installed: &Installed, out: &mut W) -> anyhow::Result<()> {`
- `crates/reef/src/test_run/mod.rs::<Building as Sink>::say` — 0 `self`, 1 `text` — `fn say(&mut self, text: &str) {`
- `crates/reef/src/test_run/mod.rs::<Shown as Sink>::say` — 0 `self`, 1 `text` — `fn say(&mut self, text: &str) {`
- `crates/reef/src/test_run/mod.rs::Shared::say` — 0 `self`, 1 `text` — `fn say(&self, text: String) {`
- `crates/reef/src/test_run/mod.rs::Sink::say` — 0 `self`, 1 `text` — `fn say(&mut self, text: &str);`
- `crates/reefadm/src/exec.rs::<Dry as Runner>::say` — 0 `self`, 1 `line` — `fn say(&mut self, line: &str) {`
- `crates/reefadm/src/exec.rs::<Real as Runner>::say` — 0 `self`, 1 `line` — `fn say(&mut self, line: &str) {`
- `crates/reefadm/src/exec.rs::<Script as Runner>::say` — 0 `self`, 1 `line` — `fn say(&mut self, line: &str) {`
- `crates/reefadm/src/exec.rs::Runner::say` — 0 `self`, 1 `line` — `fn say(&mut self, line: &str);`
- `crates/reefadm/src/ship.rs::Facts::say` — 0 `self`, 1 `runner` — `pub fn say(&self, runner: &mut dyn Runner) -> Result<()> {`
- `spikes/x5-headless/src/host.rs::say` — 0 `msg` — `fn say(msg: &Value) {`

## 34 · computed

`crates/reef-render/src/source.rs` line 842, in `crates/reef-render/src/source.rs::tests::layered_reads_over_first_and_places_from_under`. The value `dir`, bound on line 802: `let dir = std::env::temp_dir().join(format!("reef-layered-source-{}", std::process::id()));`
Passed to `Layered::new` (a path call) as its argument 1, of 2 arguments

```text
   838 |         let pages = MemSource::new()
   839 |             .with("design/a.md", "# Page\n")
   840 |             .with("design/new/n.md", "# N\n")
   841 |             .with("design/b.md/odd.md", "# Odd\n");
>  842 |         let docs = Layered::new(&pages, RepoSource::new(&dir));
   843 |         // check the folder lists each name from both sources once, the pages' kind winning
   844 |         assert_eq!(
   845 |             docs.list("design"),
```

Fns named `new`:
- `crates/reef-render/src/source.rs::Layered::new` — 0 `over`, 1 `under` — `pub fn new(over: A, under: B) -> Self {`
- `central/reef-app/src/canvas/dom.rs::server::Measure::new` — 0 `_el` — `pub fn new(_el: &El) -> Measure {`
- `central/reef-app/src/canvas/dom.rs::web::Measure::new` — 0 `el` — `pub fn new(el: &El) -> Measure {`
- `central/reef-app/src/code_graph/mod.rs::CodeBoxes::new` — 0 `graph` — `pub fn new(graph: CodeGraph) -> CodeBoxes {`
- `central/reef-app/tests/diagram.rs::Code::new` —  — `fn new() -> Code {`
- `central/reef-service/src/api.rs::Failure::new` — 0 `code`, 1 `message` — `fn new<T: Into<String>>(code: ErrorCode, message: T) -> Failure {`
- `central/reef-service/src/backend.rs::RevisionKey::new` — 0 `plan`, 1 `revision` — `pub fn new(plan: &PlanName, revision: u64) -> RevisionKey {`
- `central/reef-service/src/index/bm25.rs::Bm25::new` —  — `pub fn new() -> Self {`
- `central/reef-service/src/index/vectors.rs::Vectors::new` — 0 `dims` — `pub fn new(dims: usize) -> Self {`
- `central/reef-service/src/memory.rs::MemoryBackend::new` —  — `pub fn new() -> MemoryBackend {`
- `central/reef-service/src/service.rs::PlanNotes::new` — 0 `own`, 1 `wider` — `fn new(own: &'a [NoteSpec], wider: &'a BTreeSet<String>) -> PlanNotes<'a> {`
- `central/reef-service/src/service.rs::Service::new` — 0 `store` — `pub fn new(store: Store<B>) -> Service<B> {`
- `central/reef-service/src/service/throttle.rs::Counts::new` — 0 `free` — `fn new(free: u32) -> Self {`
- `central/reef-service/src/store.rs::Store::new` — 0 `backend` — `pub fn new(backend: B) -> Store<B> {`
- `central/reef-service/src/store/activity.rs::Told::new` — 0 `subject`, 1 `key`, 2 `logged`, 3 `went_done` — `fn new(subject: &str, key: String, logged: Logged, went_done: bool) -> Told {`
- `central/reef-service/src/store/counts.rs::Window::new` — 0 `query`, 1 `now` — `pub(super) fn new(query: &CountsQuery, now: u64) -> Result<Window, BadCounts> {`
- `central/reef-service/src/tied.rs::Places::new` — 0 `files` — `pub fn new(files: Vec<(String, Vec<CodeItem>)>) -> Places {`
- `central/reef-service/src/tls.rs::TlsListener::new` — 0 `tcp`, 1 `config` — `pub fn new(tcp: TcpListener, config: ServerConfig) -> TlsListener {`
- `central/reef-service/tests/cli.rs::Cx::new` — 0 `case` — `async fn new(case: &str) -> anyhow::Result<Cx> {`
- `central/reef-service/tests/common/faulty.rs::Faulty::new` — 0 `inner`, 1 `faults` — `pub fn new(inner: B, faults: Arc<Faults>) -> Faulty<B> {`
- `central/reef-service/tests/common/http.rs::Client::new` — 0 `base` — `pub fn new(base: String) -> Client {`
- `central/reef-service/tests/common/http.rs::Events::new` — 0 `response` — `pub fn new(response: reqwest::Response) -> Events {`
- `central/reef-service/tests/common/service_cases.rs::new` — 0 `nodes` — `fn new(nodes: Vec<NodeWrite>) -> Vec<NodePut> {`
- `central/reef-service/tests/hooks.rs::Hx::new` — 0 `case`, 1 `ids` — `async fn new(case: &str, ids: &[&str]) -> anyhow::Result<Hx> {`
- `central/reef-service/tests/sessions.rs::Sx::new` — 0 `case`, 1 `ids`, 2 `play` — `async fn new(case: &str, ids: &[&str], play: &str) -> anyhow::Result<Sx> {`
- `central/reef-service/tests/sessions.rs::Terminal::new` — 0 `sx`, 1 `claude`, 2 `pid` — `fn new(sx: &Sx, claude: &str, pid: u32) -> anyhow::Result<Terminal> {`
- `central/reef-service/tests/test_runs.rs::Tx::new` — 0 `case` — `async fn new(case: &str) -> anyhow::Result<Tx> {`
- `crates/reef-api/src/code.rs::CodeCalls::new` — 0 `from` — `pub fn new<T: Into<String>>(from: T) -> Self {`
- `crates/reef-api/src/code.rs::Param::new` — 0 `pattern`, 1 `ty` — `pub fn new<P: Into<String>>(pattern: P, ty: Option<&str>) -> Self {`
- `crates/reef-api/src/error.rs::ApiError::new` — 0 `code`, 1 `message` — `pub fn new<T: Into<String>>(code: ErrorCode, message: T) -> ApiError {`
- …and 58 more named `new`

## 35 · computed

`crates/reef/src/outline/rust/edges.rs` line 634, in `crates/reef/src/outline/rust/edges.rs::edges`. The value `one`, bound on line 637: `.map(|one| IndexFile {`
Passed to `Index::build` (a path call) as its argument 0, of 2 arguments

```text
   630 |         .first()
   631 |         .and_then(|parent| cache.resolution(parent))
   632 |         .filter(|before| before.manifests == manifest_keys && before.chain < CHAIN_MAX);
   633 |     // the index and the resolver over every file
>  634 |     let index = Index::build(
   635 |         loaded
   636 |             .iter()
   637 |             .map(|one| IndexFile {
   638 |                 path: one.file.path.clone(),
   639 |                 module: one.file.module.clone(),
   640 |                 krate: crates.of.get(&one.file.path).copied().unwrap_or(0),
   641 |                 facts: one.facts.clone(),
   642 |             })
   643 |             .collect(),
   644 |         crates.reach,
   645 |     );
   646 |     let resolver = Resolver::new(&index);
   647 |     // what changed since the parent, and the names it changed
   648 |     let plan = before
```

Fns named `build`:
- `central/reef-service/src/code_graph.rs::Index::build` — 0 `files`, 1 `blobs`, 2 `edges` — `pub fn build<'a>( files: &[CodeFile], blobs: &HashMap<String, CodeBlob>, edges: impl IntoIterator<Item = EdgeRef<'a>>, ) -> Index {`
- `central/reef-service/src/index/project.rs::Index::build` — 0 `docs` — `pub fn build(docs: Vec<Document>) -> Self {`
- `crates/reef/src/outline/rust/resolve.rs::Index::build` — 0 `files`, 1 `reach` — `pub fn build(files: Vec<IndexFile>, reach: Reach) -> Index {`
- `spikes/x10-edges/src/index.rs::Index::build` — 0 `root`, 1 `files`, 2 `cache`, 3 `read` — `pub fn build( root: &Path, files: &[(String, String)], cache: &mut Cache, read: &mut dyn FnMut(&str) -> anyhow::Result<Option<String>>, ) -> anyhow::Result<(Ind…`
- `central/reef-service/src/index/bm25.rs::Bm25::build` — 0 `docs` — `pub fn build<I: IntoIterator<Item = Document>>(docs: I) -> Self {`
- `central/reef-service/src/service.rs::build` — 0 `renderer`, 1 `records` — `fn build<S: DocSource>(renderer: &Renderer<S>, records: Vec<Record>) -> (Graph, Vec<Diagnostic>) {`
- `crates/reef-api/src/build.rs::tests::build` — 0 `commit`, 1 `committed` — `fn build(commit: Option<&str>, committed: Option<i64>) -> Build {`
- `crates/reef-draw/src/view.rs::Scene::build` — 0 `g`, 1 `root`, 2 `ghosts`, 3 `expanded`, 4 `filter`, 5 `dir`, 6 `measure` — `pub fn build( g: &Graph, root: Option<usize>, ghosts: bool, expanded: &HashSet<usize>, filter: &Filter, dir: Dir, measure: &dyn Fn(&str) -> f64, ) -> Scene {`
- `crates/reef-model/src/graph.rs::Graph::build` — 0 `nodes` — `pub fn build(nodes: Vec<Node>) -> (Graph, Vec<Diagnostic>) {`
- `crates/reef/src/test_run/cargo.rs::Quieted::build` —  — `pub fn build() -> Quieted {`
- `crates/reefadm/src/compile.rs::build` — 0 `runner`, 1 `src`, 2 `toolchain`, 3 `kind`, 4 `class`, 5 `stamp` — `pub fn build( runner: &mut dyn Runner, src: &Path, toolchain: &str, kind: Kind, class: &Class, stamp: &Stamp, ) -> Result<Built> {`
- `spikes/x11-code/src/bm25.rs::Words::build` — 0 `items` — `pub fn build(items: &[Item]) -> anyhow::Result<Words> {`
- `spikes/x11-code/src/vectors.rs::Vectors::build` — 0 `name`, 1 `model`, 2 `chunker`, 3 `commit`, 4 `items` — `pub fn build( name: ModelName, model: &dyn Embedder, chunker: &Chunker, commit: &str, items: &[Item], ) -> anyhow::Result<Vectors> {`
- `spikes/x7-search/src/inhouse.rs::<InHouse as Engine>::build` — 0 `docs` — `fn build(docs: &[Document]) -> anyhow::Result<Self> {`
- `spikes/x7-search/src/lib.rs::Engine::build` — 0 `docs` — `fn build(docs: &[Document]) -> anyhow::Result<Self>;`
- `spikes/x7-search/src/tantivy_engine.rs::<Tantivy as Engine>::build` — 0 `docs` — `fn build(docs: &[Document]) -> anyhow::Result<Self> {`
- `spikes/x8-semantic/src/vectors.rs::Vectors::build` — 0 `name`, 1 `model`, 2 `chunker`, 3 `docs` — `pub fn build( name: ModelName, model: &dyn Embedder, chunker: &Chunker, docs: &[Document], ) -> anyhow::Result<Vectors> {`

## 36 · computed

`crates/reef-draw/src/series.rs` line 707, in `crates/reef-draw/src/series.rs::tests::a_zoom_draws_its_range_and_a_reset`. The value `r`, bound on line 705: `let (l, _, r, _) = plot_area(&c, &full);`
Passed to `x_at` (a path call) as its argument 2, of 3 arguments

```text
   703 |         // the reader's drag, from one minute in to two
   704 |         let full = ChartView::default();
   705 |         let (l, _, r, _) = plot_area(&c, &full);
   706 |         let a = x_at(&c, &full, l + (r - l) * 0.2).round();
>  707 |         let b = x_at(&c, &full, l + (r - l) * 0.4).round();
   708 |         assert_eq!((a, b), (NOON + 60_000.0, NOON + 120_000.0));
   709 |         // the ends of the plot are the ends of its range, held there past them
   710 |         assert_eq!(x_at(&c, &full, l - 50.0), NOON);
```

Fns named `x_at`:
- `crates/reef-draw/src/perf.rs::x_at` — 0 `g`, 1 `i`, 2 `r`, 3 `v`, 4 `px` — `pub fn x_at(g: &Graph, i: usize, r: &ChartRef, v: &ChartView, px: f64) -> Option<f64> {`
- `crates/reef-draw/src/series.rs::x_at` — 0 `c`, 1 `v`, 2 `px` — `pub fn x_at(c: &TimeChart, v: &ChartView, px: f64) -> f64 {`

## 37 · receiver

`crates/reef-api/src/preference.rs` line 659, in `crates/reef-api/src/preference.rs::tests::everyones_sit_beneath_a_users_overrides`. The value `prefs`, bound on line 654: `let mut prefs = Preferences {`
Passed to `value` (a method call) as its receiver, of 2 arguments

```text
   655 |             set: vec![mode("auto", Scope::Own)],
   656 |             everyone: vec![mode("plan", reef.clone()), mode("auto", in_central.clone())],
   657 |         };
   658 |         // everyone's for the plan wins in it, and everyone's for the project in another plan
>  659 |         let found = prefs.value(MODE, &in_central);
   660 |         assert_eq!(
   661 |             (found.value.as_str(), found.from, found.everyone),
   662 |             ("auto", Some(in_central.clone()), true)
```

Fns named `value`:
- `central/reef-app/src/queue.rs::QueueSpot::value` — 0 `self` — `pub fn value(self) -> String {`
- `crates/reef-api/src/preference.rs::Preferences::value` — 0 `self`, 1 `key`, 2 `place` — `pub fn value(&self, key: &str, place: &Scope) -> Resolved {`
- `crates/reef-model/src/perf.rs::value` — 0 `v` — `pub fn value(v: Value) -> String {`
- `crates/reef/src/test_run/cargo.rs::Args::value` — 0 `self`, 1 `flag` — `pub fn value(&self, flag: &str) -> Option<OsString> {`
- `crates/reefadm/src/remote.rs::value` — 0 `args`, 1 `flag` — `fn value<'a>(args: &'a [String], flag: &str) -> Option<&'a str> {`

## 38 · receiver

`central/reef-service/tests/hooks.rs` line 2642, in `central/reef-service/tests/hooks.rs::a_member_let_go_of_is_waited_on_no_more`. The value `hx`, bound on line 2636: `let hx = Hx::new("release", &["A", "B", "C"]).await?;`
Passed to `taken_in` (a method call) as its receiver, of 2 arguments

```text
  2638 |     // a loop two wide in a zellij pane takes A, with B beside it whose session never comes
  2639 |     let lead = "zellij:work:3";
  2640 |     let a = git::worktree(&hx.repo, &hx.ax.dir.join("cli-a"))?;
  2641 |     hx.started_wide(&a, lead, 2, true).await?;
> 2642 |     let (took, _) = hx.taken_in(&a, lead).await?;
  2643 |     assert!(
  2644 |         took.contains("with 1 more of its group beside it"),
  2645 |         "{took}"
```

Fns named `taken_in`:
- `central/reef-service/tests/hooks.rs::Hx::taken_in` — 0 `self`, 1 `cwd`, 2 `pane` — `async fn taken_in( &self, cwd: &Path, pane: &str, ) -> anyhow::Result<(String, Vec<reef::open::Open>)> {`

## 39 · receiver

`central/reef-service/tests/common/cases.rs` line 410, in `central/reef-service/tests/common/cases.rs::killed_write_leaves_old_revision_whole`. The value `fx`, bound on line 393: `pub async fn killed_write_leaves_old_revision_whole<B: Reopen>(fx: Fx<B>) -> anyhow::Result<()> {`
Passed to `plan` (a method call) as its receiver, of 1 arguments

```text
   403 |     assert!(format!("{error:#}").contains("killed"), "{error:#}");
   404 |     // the first is still current, every node as it was
   405 |     assert_eq!(fx.store.list(&fx.plan).await?, before);
   406 |     // and the killed one is named pending, holding the one row it wrote
   407 |     let row = fx
   408 |         .store
   409 |         .backend()
>  410 |         .plan(&fx.plan)
   411 |         .await?
   412 |         .expect("the plan is listed");
   413 |     assert_eq!(row.current, before.revision);
```

Fns named `plan`:
- `central/reef-app/src/session.rs::tests::plan` — 0 `id`, 1 `plan` — `fn plan(id: &str, plan: &str) -> Prompt {`
- `central/reef-app/tests/diagram.rs::plan` —  — `fn plan() -> Graph {`
- `central/reef-service/src/api.rs::plan` — 0 `serves`, 1 `segments` — `async fn plan<S: Serves>( State(serves): State<S>, Segments(segments): Segments<PlanSegments>, ) -> Result<Json<PlanInfo>, Failure> {`
- `central/reef-service/src/backend.rs::Backend::plan` — 0 `self`, 1 `plan` — `fn plan(&self, plan: &PlanName) -> impl Future<Output = anyhow::Result<Option<PlanRow>>> + Send;`
- `central/reef-service/src/client.rs::<ShoalBackend as Backend>::plan` — 0 `self`, 1 `plan` — `async fn plan(&self, plan: &PlanName) -> anyhow::Result<Option<PlanRow>> {`
- `central/reef-service/src/index/query.rs::tests::plan` — 0 `plan` — `fn plan(plan: &str) -> Scope {`
- `central/reef-service/src/memory.rs::<MemoryBackend as Backend>::plan` — 0 `self`, 1 `plan` — `async fn plan(&self, plan: &PlanName) -> anyhow::Result<Option<PlanRow>> {`
- `central/reef-service/tests/common/decision_cases.rs::plan` — 0 `call`, 1 `outcome` — `fn plan(call: &str, outcome: Option<Outcome>) -> Decided {`
- `central/reef-service/tests/common/faulty.rs::<Faulty as Backend>::plan` — 0 `self`, 1 `plan` — `async fn plan(&self, plan: &PlanName) -> anyhow::Result<Option<PlanRow>> {`
- `crates/reef-api/src/change.rs::Change::plan` — 0 `self` — `pub fn plan(&self) -> Option<&PlanName> {`
- `crates/reef-api/src/paths.rs::plan` — 0 `plan` — `pub fn plan(plan: &PlanName) -> String {`
- `crates/reef-api/src/preference.rs::Scope::plan` — 0 `plan` — `pub fn plan(plan: &PlanName) -> Scope {`
- `crates/reef-draw/src/accept.rs::tests::plan` —  — `fn plan() -> Graph {`
- `crates/reef-draw/src/kinds.rs::tests::plan` —  — `fn plan() -> Graph {`
- `crates/reef-model/src/queue.rs::tests::plan` — 0 `plan`, 1 `nodes` — `fn plan(plan: &str, nodes: Vec<Node>) -> PlanGraph {`
- `crates/reef/src/history.rs::plan` — 0 `client`, 1 `plan`, 2 `older`, 3 `all`, 4 `out` — `pub async fn plan<W: Write>( client: &Client, plan: &PlanName, older: Option<&str>, all: bool, out: &mut W, ) -> anyhow::Result<()> {`
- `crates/reef/src/mcp.rs::Tools::plan` — 0 `self`, 1 `plan` — `async fn plan(&self, plan: Option<String>) -> anyhow::Result<PlanName> {`
- `crates/reef/src/run/transcript.rs::tests::plan` — 0 `id`, 1 `plan` — `fn plan(id: &str, plan: &str) -> EntryKind {`
- `crates/reef/src/test_run/cargo.rs::plan` — 0 `built`, 1 `doc_tests` — `pub fn plan(mut built: Vec<(Built, Option<Listed>)>, doc_tests: bool) -> Vec<Planned> {`
- `crates/reef/src/test_run/libtest.rs::Tally::plan` — 0 `self`, 1 `planned` — `pub fn plan(&mut self, planned: Vec<Planned>) {`
- `crates/reef/src/test_run/mod.rs::Reader::plan` — 0 `self`, 1 `planned` — `pub fn plan(&mut self, planned: Vec<Planned>) {`
- `spikes/x6-view/src/book.rs::Book::plan` —  — `pub fn plan() -> Self {`

## 40 · receiver

`central/reef-service/tests/hooks.rs` line 3512, in `central/reef-service/tests/hooks.rs::submitted`. The value `hx`, bound on line 3502: `async fn submitted(hx: &Hx, id: &str) -> anyhow::Result<()> {`
Passed to `put` (a method call) as its receiver, of 2 arguments

```text
  3508 |     let submit = reef_api::MarkReview {
  3509 |         state: reef_api::ReviewState::Submitted,
  3510 |         read: review.version,
  3511 |     };
> 3512 |     let (_, reviewed): (_, reef_api::Reviewed) = hx.ax.client.put(&path, &submit).await?;
  3513 |     assert!(
  3514 |         matches!(reviewed, reef_api::Reviewed::Marked { .. }),
  3515 |         "{reviewed:?}"
```

Fns named `put`:
- `central/reef-app/src/queue.rs::QueueActions::put` — 0 `self`, 1 `at` — `pub fn put(&self, at: Place) {`
- `central/reef-app/src/search/tokens.rs::put` — 0 `tokens`, 1 `token` — `pub fn put(tokens: &mut Vec<Token>, token: Token) {`
- `central/reef-service/src/api.rs::put` — 0 `serves`, 1 `caller`, 2 `segments`, 3 `batch` — `async fn put<S: Serves>( State(serves): State<S>, caller: Caller, Segments(segments): Segments<PlanSegments>, Body(batch): Body<Puts>, ) -> Result<(StatusCode, …`
- `central/reef-service/src/service.rs::Service::put` — 0 `self`, 1 `plan`, 2 `puts`, 3 `author` — `pub async fn put( &self, plan: &PlanName, puts: Vec<NodePut>, author: &Author, ) -> anyhow::Result<Checked> {`
- `central/reef-service/src/store.rs::Store::put` — 0 `self`, 1 `plan`, 2 `node`, 3 `read` — `pub async fn put( &self, plan: &PlanName, node: NodeWrite, read: Option<u64>, ) -> anyhow::Result<Put> {`
- `central/reef-service/tests/cli.rs::Cx::put` — 0 `self`, 1 `name`, 2 `text` — `async fn put(&self, name: &str, text: &str) -> anyhow::Result<String> {`
- `central/reef-service/tests/common/author_cases.rs::put` — 0 `client`, 1 `plan`, 2 `node`, 3 `read` — `async fn put( client: &Client, plan: &PlanName, node: NodeWrite, read: Option<u64>, ) -> anyhow::Result<()> {`
- `central/reef-service/tests/common/history_cases.rs::put` — 0 `fx`, 1 `node`, 2 `read`, 3 `author` — `async fn put<B: Reopen>( fx: &Fx<B>, node: NodeWrite, read: Option<u64>, author: &Author, ) -> anyhow::Result<()> {`
- `central/reef-service/tests/common/http.rs::Client::put` — 0 `self`, 1 `path`, 2 `body` — `pub async fn put<Q: Serialize, T: DeserializeOwned>( &self, path: &str, body: &Q, ) -> anyhow::Result<(StatusCode, T)> {`
- `central/reef-service/tests/common/note_cases.rs::put` — 0 `store`, 1 `plan`, 2 `note`, 3 `read`, 4 `author` — `async fn put<B: Backend>( store: &Store<Faulty<B>>, plan: &PlanName, note: NoteSpec, read: Option<u64>, author: &Author, ) -> anyhow::Result<NoteEdited> {`
- `central/reef-service/tests/common/remove_cases.rs::put` — 0 `ax`, 1 `plan`, 2 `id` — `async fn put<B: Backend + 'static>(ax: &Ax<B>, plan: &PlanName, id: &str) -> anyhow::Result<u64> {`
- `crates/reef/src/attachment.rs::put` — 0 `client`, 1 `plan`, 2 `id`, 3 `upload`, 4 `out` — `pub async fn put<W: Write>( client: &Client, plan: &PlanName, id: &str, upload: Upload, out: &mut W, ) -> anyhow::Result<()> {`
- `crates/reef/src/mcp.rs::Tools::put` — 0 `self`, 1 `args` — `async fn put(&self, Parameters(args): Parameters<PutArgs>) -> Result<String, String> {`
- `crates/reef/src/node.rs::put` — 0 `client`, 1 `plan`, 2 `text`, 3 `out` — `pub async fn put<W: Write>( client: &Client, plan: &PlanName, text: &str, out: &mut W, ) -> anyhow::Result<()> {`
- `crates/reef/src/note.rs::put` — 0 `client`, 1 `of`, 2 `text`, 3 `fork`, 4 `dir`, 5 `out` — `pub async fn put<W: Write>( client: &Client, of: NotesOf<'_>, text: &str, fork: bool, dir: &Path, out: &mut W, ) -> anyhow::Result<()> {`
- `crates/reef/src/page.rs::put` — 0 `client`, 1 `of`, 2 `put`, 3 `cwd`, 4 `out` — `pub async fn put<W: Write>( client: &Client, of: PagesOf<'_>, put: Put<'_>, cwd: &Path, out: &mut W, ) -> anyhow::Result<()> {`
- `crates/reef/src/test_run/nextest.rs::Rows::put` — 0 `self`, 1 `c`, 2 `width`, 3 `lines` — `fn put(&mut self, c: char, width: usize, lines: &mut Vec<String>) {`
- `crates/reef/src/update.rs::put` — 0 `client`, 1 `temp`, 2 `target`, 3 `commit` — `async fn put(client: &Client, temp: &Path, target: &Path, commit: &str) -> anyhow::Result<()> {`
- `spikes/x5-headless/src/host.rs::Log::put` — 0 `self`, 1 `from`, 2 `msg` — `fn put(&self, from: &str, msg: Value) {`

## 41 · receiver

`central/reef-service/tests/hooks.rs` line 3777, in `central/reef-service/tests/hooks.rs::three_queued_nodes_run_end_to_end`. The value `hx`, bound on line 3554: `let hx = Hx::new("end-to-end", &["A", "B", "C"]).await?;`
Passed to `stopped_as` (a method call) as its receiver, of 4 arguments

```text
  3773 |     )
  3774 |     .await?;
  3775 |     assert!(!thread_of(&hx, review).await?.is_open());
  3776 |     squashed(&a, &format!("{first_a}~1")).await?;
> 3777 |     let (said, spawned) = hx.stopped_as(&a, pane, "s4", 4242).await?;
  3778 |     let said = told(&said);
  3779 |     assert!(
  3780 |         said.starts_with("reef: sealed `A` as revision 2, 1 file +1 -1"),
```

Fns named `stopped_as`:
- `central/reef-service/tests/hooks.rs::Hx::stopped_as` — 0 `self`, 1 `cwd`, 2 `pane`, 3 `session`, 4 `pid` — `async fn stopped_as( &self, cwd: &Path, pane: &str, session: &str, pid: u32, ) -> anyhow::Result<(String, Vec<reef::clear::Clear>)> {`

## 42 · receiver

`central/reef-service/src/store/removing.rs` line 819, in `central/reef-service/src/store/removing.rs::Store::node_rows`. The value `self`, bound on line 760: `async fn node_rows(&self, node: &NodeName, gone: &mut Vec<RowKey>) -> anyhow::Result<()> {`
Passed to `test_runs` (a method call) as its receiver, of 2 arguments

```text
   815 |                     node: key.clone(),
   816 |                     number: row.number,
   817 |                 }),
   818 |         );
>  819 |         let runs = self.backend.test_runs(project, &key).await?;
   820 |         gone.extend(
   821 |             runs.into_iter()
   822 |                 .filter(|row| row.project == project && row.node == key)
```

Fns named `test_runs`:
- `central/reef-app/src/calls.rs::test_runs` — 0 `project` — `pub async fn test_runs(project: String) -> Result<Vec<TestRun>, ServerFnError> {`
- `central/reef-service/src/backend.rs::Backend::test_runs` — 0 `self`, 1 `project`, 2 `node` — `fn test_runs( &self, project: &str, node: &str, ) -> impl Future<Output = anyhow::Result<Vec<TestRunRow>>> + Send;`
- `central/reef-service/src/client.rs::<ShoalBackend as Backend>::test_runs` — 0 `self`, 1 `project`, 2 `node` — `async fn test_runs(&self, project: &str, node: &str) -> anyhow::Result<Vec<TestRunRow>> {`
- `central/reef-service/src/memory.rs::<MemoryBackend as Backend>::test_runs` — 0 `self`, 1 `project`, 2 `node` — `async fn test_runs(&self, project: &str, node: &str) -> anyhow::Result<Vec<TestRunRow>> {`
- `central/reef-service/tests/common/faulty.rs::<Faulty as Backend>::test_runs` — 0 `self`, 1 `project`, 2 `node` — `async fn test_runs(&self, project: &str, node: &str) -> anyhow::Result<Vec<TestRunRow>> {`

## 43 · receiver-not

`crates/reef-draw/src/boxes.rs` line 1059, in `crates/reef-draw/src/boxes.rs::tests::two_calls_on_two_lines_draw_two_arrows`. The value `parse`, bound on line 1000: `let (parse, items, draw, layout) = (`
Passed to `head_port` (a method call) as its receiver, of 0 arguments

```text
  1055 |         // and enters `parse` level with the line declaring it, as does `items`' arrow, which
  1056 |         // leaves `items` from its bottom as before
  1057 |         let (target, head) = (
  1058 |             scene.out.rects[item(parse)],
> 1059 |             inlined.code[item(parse)].head_port().unwrap(),
  1060 |         );
  1061 |         let from_items = arrows(items, parse);
  1062 |         assert_eq!(
```

Fns named `head_port`:
- `crates/reef-draw/src/markup.rs::BoxCode::head_port` — 0 `self` — `pub fn head_port(&self) -> Option<f64> {`

## 44 · receiver-not

`central/reef-app/src/code_graph/mod.rs` line 1319, in `central/reef-app/src/code_graph/mod.rs::CodeView::settle`. The value `self`, bound on line 1280: `fn settle(mut self, d: &Drawing) {`
Passed to `initial` (a method call) as its receiver, of 3 arguments

```text
  1315 |         // the first answer drawn is fitted, unless the camera the plan kept was restored
  1316 |         if !*self.fitted.peek() {
  1317 |             self.fitted.set(true);
  1318 |             self.seen.set((w, h));
> 1319 |             self.camera.write().initial(&d.scene.out, w, h);
  1320 |             moved = true;
  1321 |         }
  1322 |         // a box opened or closed stays where it was, once the answer it asked for is drawn
```

Fns named `initial`:
- `crates/reef-draw/src/view.rs::Camera::initial` — 0 `self`, 1 `out`, 2 `w`, 3 `h` — `pub fn initial(&mut self, out: &Output, w: f64, h: f64) {`
- `spikes/x3-capture/src/scenario.rs::initial` —  — `pub fn initial() -> Vec<(&'static str, String)> {`

## 45 · receiver-not

`crates/reefadm/src/toolchain.rs` line 148, in `crates/reefadm/src/toolchain.rs::packages`. The value `runner`, bound on line 143: `fn packages(runner: &mut dyn Runner, needed: &[Needed], yes: bool) -> Result<()> {`
Passed to `ok` (a method call) as its receiver, of 0 arguments

```text
   144 |     // each thing whose probe fails
   145 |     let mut missing = Vec::new();
   146 |     for needed in needed {
   147 |         let probe = Cmd::new(needed.probe[0]).args(&needed.probe[1..]);
>  148 |         if !runner.probe(&probe)?.ok() {
   149 |             missing.push(needed);
   150 |         }
   151 |     }
```

Fns named `ok`:
- `crates/reefadm/src/exec.rs::Output::ok` — 0 `self` — `pub fn ok(&self) -> bool {`

## 46 · receiver-not

`crates/reef/src/git.rs` line 776, in `crates/reef/src/git.rs::Checkout::files_at`. The value `tree`, bound on line 775: `let tree = self.repo.find_object(id(commit)?)?.peel_to_tree()?;`
Passed to `files` (a method call) as its receiver, of 0 arguments

```text
   772 |     /// * `commit` - The commit's or the tree's full id
   773 |     pub fn files_at(&self, commit: &str) -> anyhow::Result<Vec<(String, String)>> {
   774 |         // every entry of its tree, recursively, then the blobs among them
   775 |         let tree = self.repo.find_object(id(commit)?)?.peel_to_tree()?;
>  776 |         let entries = tree.traverse().breadthfirst.files()?;
   777 |         Ok(entries
   778 |             .into_iter()
   779 |             .filter(|entry| entry.mode.is_blob())
```

Fns named `files`:
- `crates/reef/src/export.rs::Registers::files` — 0 `self` — `fn files(&self) -> Vec<(String, String)> {`
- `crates/reef/src/export.rs::files` — 0 `nodes`, 1 `pages`, 2 `to_dir` — `pub fn files( nodes: &[StoredNode], pages: &[StoredPage], to_dir: &str, ) -> anyhow::Result<Vec<(String, String)>> {`
- `spikes/x11-code/src/model.rs::ModelName::files` — 0 `self` — `pub fn files(self) -> anyhow::Result<Vec<PathBuf>> {`
- `spikes/x8-semantic/src/model.rs::ModelName::files` — 0 `self` — `pub fn files(self) -> anyhow::Result<Vec<PathBuf>> {`

## 47 · receiver-not

`central/reef-service/tests/cli.rs` line 7784, in `central/reef-service/tests/cli.rs::knowledge_searches_list_no_code`. The value `cx`, bound on line 7758: `let cx = Cx::new("code-search-apart").await?;`
Passed to `search` (a method call) as its receiver, of 2 arguments

```text
  7778 |     // and code's search lists code alone
  7779 |     let plan = PlanName::new("apart", "central")?;
  7780 |     let mut query = SearchQuery::new("kumquat trees rows");
  7781 |     query.within = Some(Within::Code);
  7782 |     let hits = cx
  7783 |         .client()?
> 7784 |         .search(SearchOf::Plan(&plan), &query)
  7785 |         .await?
  7786 |         .unwrap()
  7787 |         .hits;
```

Fns named `search`:
- `central/reef-app/src/calls.rs::search` — 0 `project`, 1 `plan`, 2 `query` — `pub async fn search( project: String, plan: Option<String>, query: SearchQuery, ) -> Result<Vec<SearchHit>, ServerFnError> {`
- `central/reef-app/src/search.rs::Filters::search` — 0 `self`, 1 `q` — `pub fn search(&self, q: String) -> SearchQuery {`
- `central/reef-service/src/api.rs::search` — 0 `serves`, 1 `caller`, 2 `segments`, 3 `query` — `async fn search<S: Serves>( State(serves): State<S>, caller: Caller, Segments(segments): Segments<PlanSegments>, Params(query): Params<SearchQuery>, ) -> Result…`
- `central/reef-service/src/index/bm25.rs::Bm25::search` — 0 `self`, 1 `query`, 2 `limit`, 3 `keep` — `pub fn search<F: Fn(&Document) -> bool>(&self, query: &str, limit: usize, keep: F) -> Vec<Hit> {`
- `central/reef-service/src/service/knowledge.rs::Service::search` — 0 `self`, 1 `project`, 2 `plan`, 3 `query`, 4 `user` — `pub async fn search( &self, project: &str, plan: Option<&str>, query: &SearchQuery, user: Option<&str>, ) -> anyhow::Result<Vec<SearchHit>> {`
- `crates/reef-draw/src/view.rs::search` — 0 `g`, 1 `root`, 2 `text` — `pub fn search<G: Boxes + ?Sized>(g: &G, root: Option<usize>, text: &str) -> Vec<usize> {`
- `crates/reef/src/client.rs::Client::search` — 0 `self`, 1 `of`, 2 `query` — `pub async fn search( &self, of: SearchOf<'_>, query: &SearchQuery, ) -> anyhow::Result<Option<SearchHits>> {`
- `crates/reef/src/mcp.rs::Tools::search` — 0 `self`, 1 `args` — `async fn search(&self, Parameters(args): Parameters<SearchArgs>) -> Result<String, String> {`
- `crates/reef/src/search.rs::search` — 0 `client`, 1 `of`, 2 `query`, 3 `out` — `pub async fn search<W: Write>( client: &Client, of: SearchOf<'_>, query: &SearchQuery, out: &mut W, ) -> anyhow::Result<()> {`
- `spikes/x11-code/src/bm25.rs::Words::search` — 0 `self`, 1 `query`, 2 `limit` — `pub fn search(&self, query: &str, limit: usize) -> anyhow::Result<Vec<Hit>> {`
- `spikes/x11-code/src/vectors.rs::Vectors::search` — 0 `self`, 1 `query`, 2 `limit` — `pub fn search(&self, query: &[f32], limit: usize) -> Vec<Hit> {`
- `spikes/x7-search/src/inhouse.rs::<InHouse as Engine>::search` — 0 `self`, 1 `query`, 2 `limit` — `fn search(&self, query: &str, limit: usize) -> anyhow::Result<Vec<Hit>> {`
- `spikes/x7-search/src/lib.rs::Engine::search` — 0 `self`, 1 `query`, 2 `limit` — `fn search(&self, query: &str, limit: usize) -> anyhow::Result<Vec<Hit>>;`
- `spikes/x7-search/src/tantivy_engine.rs::<Tantivy as Engine>::search` — 0 `self`, 1 `query`, 2 `limit` — `fn search(&self, query: &str, limit: usize) -> anyhow::Result<Vec<Hit>> {`
- `spikes/x8-semantic/src/vectors.rs::Vectors::search` — 0 `self`, 1 `query`, 2 `limit` — `pub fn search(&self, query: &[f32], limit: usize) -> Vec<Hit> {`

## 48 · receiver-not

`crates/reefadm/src/compile.rs` line 196, in `crates/reefadm/src/compile.rs::build`. The value `class`, bound on line 145: `) -> Result<Built> {`
Passed to `args` (a method call) as its receiver, of 1 arguments

```text
   190 |     // reef-app's server and client, `--release` before `@server` so both are release builds
   191 |     let web = match kind {
   192 |         Kind::App => {
   193 |             runner.run(
   194 |                 &for_class(clean(Cmd::new("dx"), src), class, &target)
   195 |                     .env("RUSTUP_TOOLCHAIN", toolchain)
>  196 |                     .args([
   197 |                         "build",
   198 |                         "--release",
   199 |                         "@server",
   200 |                         "--platform",
   201 |                         "server",
   202 |                         "--features",
   203 |                         "embedded",
   204 |                     ])
   205 |                     .cwd(central.join("reef-app")),
   206 |             )?;
   207 |             // dx takes no --locked, so a lockfile it moved stops the deploy instead
```

Fns named `args`:
- `central/reef-service/examples/code_search_bench.rs::args` — 0 `args` — `fn args(mut args: impl Iterator<Item = String>) -> anyhow::Result<Args> {`
- `central/reef-service/examples/index_bench.rs::args` — 0 `args` — `fn args(mut args: impl Iterator<Item = String>) -> anyhow::Result<(usize, String)> {`
- `central/reef-service/examples/semantic_bench.rs::args` — 0 `args` — `fn args(mut args: impl Iterator<Item = String>) -> anyhow::Result<Args> {`
- `crates/reef/examples/diff_bench.rs::args` —  — `fn args() -> anyhow::Result<Args> {`
- `crates/reef/src/clear.rs::Clear::args` — 0 `self` — `pub fn args(&self) -> Vec<String> {`
- `crates/reef/src/follow.rs::Follow::args` — 0 `self` — `pub fn args(&self) -> Vec<String> {`
- `crates/reef/src/run/drive.rs::Spawn::args#2` — 0 `self` — `pub fn args(&self) -> Vec<String> {`
- `crates/reef/src/test_run/cargo.rs::tests::args` — 0 `typed` — `fn args(typed: &[&str]) -> Args {`
- `crates/reefadm/src/exec.rs::Cmd::args#2` — 0 `self`, 1 `args` — `pub fn args<I, S>(mut self, args: I) -> Self where I: IntoIterator<Item = S>, S: AsRef<std::ffi::OsStr>, {`
- `crates/reefadm/src/remote.rs::tests::args` — 0 `words` — `fn args(words: &[&str]) -> Vec<String> {`

## 49 · closure

`crates/reef-view/src/viewer.rs` line 1103, in `crates/reef-view/src/viewer.rs::Viewer::attach`. The value `t`, bound on line 1106: `let t = v.last_press.clone().filter(|t| t.is_connected());`
Passed to `with` (a path call) as its argument 1, of 2 arguments

```text
  1099 |         let vc = v.clone();
  1100 |         w.listen(&svg, "pointerleave", false, true, move |_: PointerEvent| with(&vc, |v| v.light(None)));
  1101 |         let vc = v.clone();
  1102 |         w.listen(&svg, "dblclick", false, true, move |_: Event| {
> 1103 |             with(&vc, |v| {
  1104 |                 // the SVG holds the pointer from a press, so the event's own target is the SVG:
  1105 |                 // look at what the last press landed on, if it is still drawn
  1106 |                 let t = v.last_press.clone().filter(|t| t.is_connected());
  1107 |                 // a toggle opened or closed its group on each press already
  1108 |                 if closest_item(&t, "[data-toggle]", "data-toggle").is_some() {
  1109 |                     return;
  1110 |                 }
  1111 |                 // a collapsed group opens
  1112 |                 if let Some(item) = closest_item(&t, ".reef-node.collapsed", "data-item") {
  1113 |                     v.toggle(item);
  1114 |                 }
  1115 |             });
  1116 |         });
  1117 |         let vc = v.clone();
  1118 |         w.listen(&svg, "wheel", false, false, move |e: WheelEvent| {
```

Fns named `with`:
- `central/reef-service/src/service/code_search.rs::CodeSearch::with` — 0 `self`, 1 `with` — `fn with<T, F: FnOnce(&mut HashMap<(String, String), CodeSlot>) -> T>(&self, with: F) -> T {`
- `central/reef-service/src/service/embedding.rs::Progress::with` — 0 `self`, 1 `f` — `fn with<T>(&self, f: impl FnOnce(&mut Held) -> T) -> T {`
- `central/reef-service/src/service/knowledge.rs::Knowledge::with` — 0 `self`, 1 `with` — `fn with<T, F: FnOnce(&mut HashMap<String, Slot>) -> T>(&self, with: F) -> T {`
- `central/reef-service/src/service/sessions.rs::Sessions::with` — 0 `self`, 1 `f` — `fn with<T>(&self, f: impl FnOnce(&mut BTreeMap<String, Kept>) -> T) -> T {`
- `central/reef-service/src/service/test_runs.rs::TestRuns::with` — 0 `self`, 1 `f` — `fn with<T>(&self, f: impl FnOnce(&mut Held) -> T) -> T {`
- `crates/reef-render/src/source.rs::MemSource::with` — 0 `self`, 1 `path`, 2 `text` — `pub fn with<P: Into<String>, T: Into<String>>(mut self, path: P, text: T) -> Self {`
- `crates/reef-view/src/viewer.rs::with` — 0 `v`, 1 `f` — `fn with(v: &Rc<RefCell<Viewer>>, f: impl FnOnce(&mut Viewer)) {`
- `crates/reef/src/outline/rust/edges.rs::tests::Repo::with` — 0 `self`, 1 `path`, 2 `text` — `fn with(&self, path: &str, text: &str) -> Self {`

## 50 · closure

`crates/reef/examples/diff_bench.rs` line 162, in `crates/reef/examples/diff_bench.rs::main`. The value `head`, bound on line 138: `let head = full(&checkout, &args.commit)?;`
Passed to `diff` (a method call) as its argument 1, of 2 arguments

```text
   158 |     let cold = time(args.rounds, || {
   159 |         Checkout::open(&repo)?.diff(&base, &head).map(|_| ())
   160 |     })?;
   161 |     report("gix", &cold);
>  162 |     let warm = time(args.rounds, || checkout.diff(&base, &head).map(|_| ()))?;
   163 |     report("gix, open", &warm);
   164 |     let cli = time(args.rounds, || {
   165 |         oracle::git_diff(&repo, &base, &head);
```

Fns named `diff`:
- `central/reef-service/src/store/follow.rs::tests::diff` — 0 `base`, 1 `worktree`, 2 `context` — `fn diff(base: Option<&[&str]>, worktree: &[&str], context: usize) -> FileDiff {`
- `crates/reef/src/git.rs::Checkout::diff` — 0 `self`, 1 `base`, 2 `head` — `pub fn diff(&self, base: &str, head: &str) -> anyhow::Result<Vec<FileDiff>> {`
- `spikes/x3-capture/src/bench.rs::diff` — 0 `repo`, 1 `commit`, 2 `warmup`, 3 `rounds` — `pub fn diff(repo: &Path, commit: &str, warmup: usize, rounds: usize) -> anyhow::Result<Vec<Timed>> {`
- `spikes/x3-capture/src/git.rs::Git::diff` — 0 `self`, 1 `base`, 2 `head` — `pub fn diff(&self, base: &str, head: &str) -> anyhow::Result<Diff> {`
- `spikes/x3-capture/src/gix.rs::diff` — 0 `repo`, 1 `base`, 2 `head` — `pub fn diff(repo: &gix::Repository, base: &str, head: &str) -> anyhow::Result<Diff> {`
- `spikes/x9-ties/src/sample.rs::diff` — 0 `old`, 1 `new` — `pub fn diff<'a>(old: &[&'a str], new: &[&'a str]) -> Vec<(char, &'a str)> {`

## 51 · closure

`spikes/x11-code/src/bench.rs` line 202, in `spikes/x11-code/src/bench.rs::run`. The value `words`, bound on line 186: `let words = Words::build(&corpus.items)?;`
Passed to `time_queries` (a path call) as its argument 2, of 3 arguments

```text
   198 |         let vector = model.embed(&one(query), Role::Query)?;
   199 |         black_box(vectors.search(&vector, LIMIT));
   200 |         Ok(())
   201 |     })?;
>  202 |     let (hybrid_p50_ms, hybrid_p99_ms) = time_queries(queries, settings, |query| {
   203 |         let lexical = words.search(query, DEPTH)?;
   204 |         let vector = model.embed(&one(query), Role::Query)?;
   205 |         let semantic = vectors.search(&vector, DEPTH);
   206 |         black_box(fuse(&[&lexical, &semantic], K, LIMIT));
   207 |         Ok(())
   208 |     })?;
   209 |     Ok(Figures {
   210 |         project: corpus.project.clone(),
   211 |         commit: corpus.commit.clone(),
```

Fns named `time_queries`:
- `spikes/x11-code/src/bench.rs::time_queries` — 0 `queries`, 1 `settings`, 2 `run` — `fn time_queries<F: FnMut(&str) -> anyhow::Result<()>>( queries: &[String], settings: &Settings, mut run: F, ) -> anyhow::Result<(f64, f64)> {`
- `spikes/x8-semantic/src/bench.rs::time_queries` — 0 `queries`, 1 `settings`, 2 `run` — `fn time_queries<F: FnMut(&str) -> anyhow::Result<()>>( queries: &[String], settings: &Settings, mut run: F, ) -> anyhow::Result<(f64, f64)> {`

## 52 · closure

`crates/mdbook-reef/src/check.rs` line 29, in `crates/mdbook-reef/src/check.rs::check`. The value `p`, bound on line 29: `for (line, e) in plan::check_fences_together(&found, &rel, |p| src.join(p).is_file()) {`
Passed to `plan::check_fences_together` (a path call) as its argument 2, of 3 arguments

```text
    25 |         let Ok(text) = std::fs::read_to_string(src.join(&rel)) else { continue };
    26 |         let body_off = reef_model::spec::frontmatter_is_yaml(&text).map_or(0, |fm| fm.body_offset);
    27 |         let body_line = text[..body_off].matches('\n').count();
    28 |         let found = plan::find_fences(&text[body_off..]);
>   29 |         for (line, e) in plan::check_fences_together(&found, &rel, |p| src.join(p).is_file()) {
    30 |             problems.push(format!("{rel}:{}: {e}", line + body_line));
    31 |         }
    32 |         for f in found {
```

Fns named `check_fences_together`:
- `crates/mdbook-reef/src/plan.rs::check_fences_together` — 0 `fences`, 1 `from`, 2 `is_chapter` — `pub fn check_fences_together(fences: &[Fence], from: &str, is_chapter: impl Fn(&str) -> bool) -> Vec<(usize, String)> {`

## 53 · closure

`central/reef-app/src/calendar.rs` line 442, in `central/reef-app/src/calendar.rs::Calendar`. The value `counts`, bound on line 434: `) -> Element {`
Through `cells`, bound on line 437: `let cells = &counts.cells;`
Passed to `place` (a path call) as its argument 1, of 3 arguments

```text
   438 |     let steps = Steps::of(cells.iter().map(|cell| cell.count));
   439 |     let cols = cells
   440 |         .len()
   441 |         .checked_sub(1)
>  442 |         .map_or(0, |last| place(by, cells, last).0 + 1);
   443 |     let rows = match by {
   444 |         CountBy::Day => 7,
   445 |         CountBy::Hour => 24,
```

Fns named `place`:
- `central/reef-app/src/calendar.rs::place` — 0 `by`, 1 `cells`, 2 `i` — `pub fn place(by: CountBy, cells: &[ActivityCell], i: usize) -> (usize, usize) {`
- `central/reef-service/src/tree.rs::<RepoDocs as DocSource>::place` — 0 `self`, 1 `path` — `fn place(&self, path: &str) -> Result<String, String> {`
- `central/reef-service/src/tree.rs::<TreeSource as DocSource>::place` — 0 `self`, 1 `path` — `fn place(&self, path: &str) -> Result<String, String> {`
- `crates/reef-api/src/queue.rs::QueueEdit::place` — 0 `self` — `pub fn place(&self) -> Option<&Place> {`
- `crates/reef-api/src/test_result.rs::NamedTest::place` — 0 `self` — `fn place(&self) -> Option<Place> {`
- `crates/reef-render/src/note_pages.rs::<WithNotes as DocSource>::place` — 0 `self`, 1 `path` — `fn place(&self, path: &str) -> Result<String, String> {`
- `crates/reef-render/src/registers.rs::<WithRegisters as DocSource>::place` — 0 `self`, 1 `path` — `fn place(&self, path: &str) -> Result<String, String> {`
- `crates/reef-render/src/source.rs::<Box as DocSource>::place` — 0 `self`, 1 `path` — `fn place(&self, path: &str) -> Result<String, String> {`
- `crates/reef-render/src/source.rs::<Cached as DocSource>::place` — 0 `self`, 1 `path` — `fn place(&self, path: &str) -> Result<String, String> {`
- `crates/reef-render/src/source.rs::<Layered as DocSource>::place` — 0 `self`, 1 `path` — `fn place(&self, path: &str) -> Result<String, String> {`
- `crates/reef-render/src/source.rs::<RepoSource as DocSource>::place` — 0 `self`, 1 `path` — `fn place(&self, path: &str) -> Result<String, String> {`
- `crates/reef-render/src/source.rs::<T as DocSource>::place` — 0 `self`, 1 `path` — `fn place(&self, path: &str) -> Result<String, String> {`
- `crates/reef-render/src/source.rs::DocSource::place` — 0 `self`, 1 `path` — `fn place(&self, path: &str) -> Result<String, String> {`
- `crates/reef/src/comment.rs::place` — 0 `thread` — `pub fn place(thread: &Thread) -> String {`
- `crates/reef/src/outline/rust/reach.rs::place` — 0 `dir`, 1 `key`, 2 `value`, 3 `workspace`, 4 `read` — `fn place( dir: &str, key: &str, value: &toml::Value, workspace: Option<&str>, read: &BTreeMap<&str, toml::Table>, ) -> Placed {`
- `crates/reef/src/queue.rs::place` — 0 `at`, 1 `within` — `fn place(at: &At, within: &PlanName) -> anyhow::Result<Option<Place>> {`
- `crates/reef/src/skill.rs::place` — 0 `dir` — `pub fn place(dir: &Path) -> PathBuf {`
- `crates/reef/src/test_run/map.rs::Items::place` — 0 `self`, 1 `function` — `fn place(&mut self, function: &Function) -> Option<CoveredItem> {`
- `spikes/x11-code/src/rank.rs::place` — 0 `query`, 1 `hits` — `pub fn place(query: &Query, hits: &[Hit]) -> Option<usize> {`

## 54 · closure

`central/reef-service/src/service/tied_code.rs` line 450, in `central/reef-service/src/service/tied_code.rs::Service::tied_source`. The value `to`, bound on line 448: `let to = CodeLink::parse(to)?;`
Passed to `resolve` (a path call) as its argument 1, of 2 arguments

```text
   446 |         let today = match &stamped.change {
   447 |             Some(TieChange::Moved { to }) => {
   448 |                 let to = CodeLink::parse(to)?;
   449 |                 self.found_at(project, &sha, &to.path, |items| {
>  450 |                     resolve(items, &to).ok().cloned()
   451 |                 })
   452 |                 .await?
   453 |             }
```

Fns named `resolve`:
- `crates/reef-api/src/code.rs::resolve` — 0 `items`, 1 `link` — `pub fn resolve<'a>(items: &'a [CodeItem], link: &CodeLink) -> Result<&'a CodeItem, Unresolved> {`
- `crates/reef-model/src/kind.rs::NodeKind::resolve` — 0 `self`, 1 `id`, 2 `title` — `pub fn resolve(mut self, id: &str, title: &str) -> NodeKind {`
- `crates/reef-model/src/name.rs::NodeName::resolve` — 0 `text`, 1 `within` — `pub fn resolve(text: &str, within: &PlanName) -> Result<Self, NameError> {`
- `crates/reef-render/src/paths.rs::resolve` — 0 `from`, 1 `link` — `pub fn resolve(from: &str, link: &str) -> Target {`
- `crates/reef/src/comment.rs::resolve` — 0 `client`, 1 `cwd`, 2 `thread`, 3 `node`, 4 `revision`, 5 `reply`, 6 `by`, 7 `pick`, 8 `out` — `pub async fn resolve<W: Write>( client: &Client, cwd: &Path, thread: u32, node: Answering<'_>, revision: Option<u32>, reply: Option<&str>, by: Writer, pick: &Pl…`
- `crates/reef/src/mcp.rs::Tools::resolve` — 0 `self`, 1 `args` — `async fn resolve(&self, Parameters(args): Parameters<ResolveArgs>) -> Result<String, String> {`
- `crates/reef/src/outline/rust/resolve.rs::Resolver::resolve` — 0 `self`, 1 `ctx`, 2 `path` — `pub fn resolve(&self, ctx: &Ctx, path: &[String]) -> Resolved {`
- `crates/reef/src/tie.rs::Resolver::resolve` — 0 `self`, 1 `link` — `pub fn resolve(&mut self, link: &CodeLink) -> anyhow::Result<Result<Tie, Unresolved>> {`
- `crates/reef/src/worktree.rs::resolve` — 0 `client`, 1 `project`, 2 `name` — `pub async fn resolve( client: &Client, project: &str, name: &str, ) -> anyhow::Result<Option<NodeName>> {`
- `crates/reef/tests/edges_history.rs::resolve` — 0 `checkout`, 1 `commit`, 2 `cache` — `fn resolve(checkout: &Checkout, commit: &str, cache: Option<&Path>) -> (Edges, f64) {`
- `crates/reef/tests/x10_sample.rs::resolve` — 0 `root` — `fn resolve(root: &Path) -> HashMap<(String, u32, u32), Site> {`
- `spikes/x10-edges/src/resolve.rs::Resolver::resolve` — 0 `self`, 1 `ctx`, 2 `path` — `pub fn resolve(&self, ctx: &Ctx, path: &[String]) -> Resolved {`
- `spikes/x9-ties/src/candidates.rs::resolve` — 0 `name`, 1 `index`, 2 `files` — `pub fn resolve(name: &str, index: &[Indexed], files: &BTreeSet<String>) -> Resolved {`

## 55 · closure-not

`central/reef-service/src/service.rs` line 1781, in `central/reef-service/src/service.rs::added`. The value `attachments`, bound on line 1746: `let Proposal {`
Through `renderer`, bound on line 1777: `let renderer = Renderer::new(Layered::new(&seen, &repo), sections)`
Passed to `checked` (a path call) as its argument 0, of 5 arguments

```text
  1777 |                 let renderer = Renderer::new(Layered::new(&seen, &repo), sections)
  1778 |                     .with_attachments(attachments)
  1779 |                     .with_notes(stood_notes.names());
  1780 |                 (
> 1781 |                     checked(&renderer, before, &own, Some(stood_notes), named.as_deref()).1,
  1782 |                     checked(&renderer, after, &own, Some(stood_notes), named.as_deref()).1,
  1783 |                 )
  1784 |             }
```

Fns named `checked`:
- `central/reef-service/src/remote.rs::checked` — 0 `url` — `pub fn checked(url: &str) -> Result<gix::Url, BadRemote> {`
- `central/reef-service/src/service.rs::checked` — 0 `renderer`, 1 `records`, 2 `pages`, 3 `notes`, 4 `docs` — `fn checked<S: DocSource>( renderer: &Renderer<S>, records: Vec<Record>, pages: &MemSource, notes: Option<PlanNotes<'_>>, docs: Option<&str>, ) -> (Graph, Vec<Di…`
- `crates/reef-api/src/grep.rs::GrepQuery::checked` — 0 `self` — `pub fn checked(&self) -> Result<Wanted, String> {`
- `crates/reef-api/src/search.rs::SearchQuery::checked` — 0 `self` — `pub fn checked(&self) -> Result<Wanted, String> {`

## 56 · closure-not

`central/reef-app/src/side/details.rs` line 90, in `central/reef-app/src/side/details.rs::Details`. The value `view`, bound on line 60: `let view = use_context::<View>();`
Through `g`, bound on line 61: `let Some(g) = view.graph() else {`
Passed to `Entry::of` (a path call) as its argument 0, of 3 arguments

```text
    86 |         .collect();
    87 |     let deps: Vec<Entry> = g
    88 |         .dependents(i)
    89 |         .into_iter()
>   90 |         .map(|(j, k)| Entry::of(&g, j, if k == EdgeKind::Helps { "helped" } else { "" }))
    91 |         .collect();
    92 |     let is_group = g.is_group(i);
    93 |     let design_head = format!("Design choices{}", from_note(n.design_from.as_deref()));
```

Fns named `of`:
- `central/reef-app/src/side/details.rs::Entry::of` — 0 `g`, 1 `j`, 2 `note` — `fn of(g: &Graph, j: usize, note: impl Into<String>) -> Entry {`
- `central/reef-app/src/calendar.rs::Picked::of` — 0 `cell` — `pub fn of(cell: &ActivityCell) -> Picked {`
- `central/reef-app/src/calendar.rs::Steps::of` — 0 `counts` — `pub fn of(counts: impl IntoIterator<Item = u64>) -> Steps {`
- `central/reef-app/src/docs.rs::Target::of` — 0 `chapter` — `fn of(chapter: &Chapter) -> Option<Target> {`
- `central/reef-app/src/live.rs::ExplorerChanges::of` — 0 `self`, 1 `project` — `pub fn of(&self, project: &str) -> u64 {`
- `central/reef-app/src/search.rs::Filters::of` — 0 `tokens` — `pub fn of(tokens: &[Token]) -> Filters {`
- `central/reef-app/src/search.rs::Opens::of` — 0 `link`, 1 `kind` — `pub fn of(link: &str, kind: HitKind) -> Option<Opens> {`
- `central/reef-app/src/search/tokens.rs::Token::of` — 0 `word` — `pub fn of(word: &str) -> Option<Token> {`
- `central/reef-app/src/side/tests.rs::BinaryRow::of` — 0 `index`, 1 `binary`, 2 `elapsed_ms` — `fn of(index: usize, binary: &Binary, elapsed_ms: u64) -> BinaryRow {`
- `central/reef-app/src/side/threads.rs::Threads::of` — 0 `self`, 1 `id` — `pub fn of(&self, id: &str) -> Vec<Thread> {`
- `central/reef-app/src/test_runs.rs::BoxRun::of` — 0 `run` — `pub fn of(run: &TestRun) -> BoxRun {`
- `central/reef-service/src/code_graph/reach.rs::Reach::of` — 0 `index`, 1 `tests` — `fn of(index: &Index, tests: BTreeMap<usize, Vec<(usize, u32)>>) -> Reach {`
- `central/reef-service/src/index/snippet.rs::tests::of` — 0 `doc`, 1 `query` — `fn of(doc: &Document, query: &str) -> Snippet {`
- `central/reef-service/src/tree.rs::Docs::of` — 0 `project`, 1 `branch` — `pub fn of(project: &Project, branch: Option<&str>) -> anyhow::Result<Docs> {`
- `central/reef-service/tests/common/queue_cases.rs::of` — 0 `plan`, 1 `id` — `fn of(plan: &str, id: &str) -> NodeName {`
- `central/reef-service/tests/common/summary_cases.rs::of` — 0 `summaries`, 1 `plan` — `fn of<'a>(summaries: &'a [PlanSummary], plan: &str) -> &'a PlanSummary {`
- `crates/reef-api/src/preference.rs::WorkMode::of` — 0 `value` — `pub fn of(value: &str) -> WorkMode {`
- `crates/reef-api/src/project.rs::PlanState::of` — 0 `testing`, 1 `sessions` — `pub fn of(testing: bool, sessions: bool) -> PlanState {`
- `crates/reef-api/src/revision.rs::Anchor::of` — 0 `revision`, 1 `path`, 2 `line` — `pub fn of(revision: u32, path: &str, line: &Line) -> Option<Anchor> {`
- `crates/reef-draw/src/markup.rs::KindBadge::of` — 0 `key`, 1 `label`, 2 `number`, 3 `measure` — `pub fn of(key: &'static str, label: &'static str, number: Option<u32>, measure: &dyn Fn(&str) -> f64) -> KindBadge {`
- `crates/reef-draw/src/view.rs::Scene::of` — 0 `g`, 1 `root`, 2 `ghosts`, 3 `expanded`, 4 `pills`, 5 `dir`, 6 `measure` — `pub fn of<G: Boxes + ?Sized>( g: &G, root: Option<usize>, ghosts: bool, expanded: &HashSet<usize>, pills: &dyn Fn(usize, bool) -> Vec<Pill>, dir: Dir, measure: …`
- `crates/reef-model/src/next.rs::Next::of` — 0 `graph`, 1 `problems` — `pub fn of(graph: &Graph, problems: usize) -> Next {`
- `crates/reef-model/src/note.rs::NoteLink::of` — 0 `link` — `pub fn of(link: &'a str) -> NoteLink<'a> {`
- `crates/reef-render/src/highlight.rs::tests::of` — 0 `line`, 1 `kind` — `fn of(line: &Line, kind: Option<Hl>) -> Vec<&str> {`
- `crates/reef/src/note.rs::Picked::of` — 0 `self` — `pub fn of(&self) -> NotesOf<'_> {`
- `crates/reef/src/outline/rust/edges.rs::tests::Repo::of` — 0 `files` — `fn of(files: &[(&str, &str)]) -> Self {`
- `crates/reef/src/page.rs::Picked::of` — 0 `self` — `pub fn of(&self) -> PagesOf<'_> {`
- `crates/reef/src/search.rs::Knowledge::of` — 0 `self` — `pub fn of(&self) -> SearchOf<'_> {`
- `crates/reef/src/task.rs::Round::of` — 0 `client`, 1 `checkout`, 2 `node` — `async fn of( client: &Client, checkout: &Checkout, node: &NodeName, ) -> anyhow::Result<Option<Round>> {`
- `crates/reef/src/test_run/affected.rs::CoverageKnown::of` — 0 `kept`, 1 `changes` — `pub fn of(kept: &KeptCoverage, changes: &Changes) -> CoverageKnown {`
- …and 10 more named `of`

## 57 · closure-not

`central/reef-service/tests/store.rs` line 259, in ``. The value `written`, bound on line 254: `) -> anyhow::Result<()> {`
Through `id`, bound on line 255: `let id = format!("C{}", written.len() + 1);`
Passed to `node` (a path call) as its argument 0, of 2 arguments

```text
   255 |         let id = format!("C{}", written.len() + 1);
   256 |         let order = written.len() as u64;
   257 |         // a put retried after an outcome it never heard may find its node there already
   258 |         retried(&format!("putting {id}"), || {
>  259 |             fx.store.put(&fx.plan, node(&id, order), None)
   260 |         })
   261 |         .await?;
   262 |         let got = retried(&format!("getting {id}"), || fx.store.get(&fx.plan, &id)).await?;
```

Fns named `node`:
- `central/reef-app/src/code_graph/mod.rs::CodeBoxes::node` — 0 `self`, 1 `i` — `pub fn node(&self, i: usize) -> &CodeNode {`
- `central/reef-app/src/side/threads.rs::Compose::node` — 0 `self` — `pub fn node(&self) -> &str {`
- `central/reef-app/tests/diagram.rs::node` — 0 `id`, 1 `parent`, 2 `needs` — `fn node(id: &str, parent: Option<&str>, needs: &[&str]) -> Node {`
- `central/reef-app/tests/timeline.rs::node` —  — `fn node() -> NodeName {`
- `central/reef-service/src/api.rs::node` — 0 `serves`, 1 `segments` — `async fn node<S: Serves>( State(serves): State<S>, Segments(segments): Segments<NodeSegments>, ) -> Result<Json<StoredNode>, Failure> {`
- `central/reef-service/src/index/documents.rs::node` — 0 `scope`, 1 `stored` — `pub fn node(scope: &Scope, stored: &StoredNode) -> Document {`
- `central/reef-service/src/index/grep.rs::tests::node` — 0 `id`, 1 `body` — `fn node(id: &str, body: &str) -> Document {`
- `central/reef-service/src/store/history.rs::tests::node` — 0 `spec`, 1 `body` — `fn node(spec: NodeSpec, body: &str) -> NodeWrite {`
- `central/reef-service/tests/common/mod.rs::node` — 0 `id`, 1 `order` — `pub fn node(id: &str, order: u64) -> NodeWrite {`
- `central/reef-service/tests/common/summary_cases.rs::node` — 0 `id`, 1 `group`, 2 `status`, 3 `order` — `fn node(id: &str, group: Option<&str>, status: Option<Status>, order: u64) -> NodeWrite {`
- `crates/reef-api/src/paths.rs::node` — 0 `plan`, 1 `id` — `pub fn node(plan: &PlanName, id: &str) -> String {`
- `crates/reef-draw/src/perf.rs::tests::node` — 0 `id`, 1 `parent`, 2 `needs`, 3 `perf` — `fn node(id: &str, parent: Option<&str>, needs: &[&str], perf: Option<Performance>) -> Node {`
- `crates/reef-model/src/graph.rs::Graph::node` — 0 `self`, 1 `i` — `pub fn node(&self, i: usize) -> &Node {`
- `crates/reef-model/src/graph.rs::tests::node` — 0 `id`, 1 `parent`, 2 `needs`, 3 `status` — `pub(crate) fn node(id: &str, parent: Option<&str>, needs: &[&str], status: Option<Status>) -> Node {`
- `crates/reef-model/src/name.rs::PlanName::node` — 0 `self`, 1 `id` — `pub fn node<T: Into<String>>(&self, id: T) -> Result<NodeName, NameError> {`
- `crates/reef-model/src/next.rs::tests::node` — 0 `id`, 1 `title`, 2 `parent`, 3 `needs`, 4 `status` — `fn node( id: &str, title: &str, parent: Option<&str>, needs: &[&str], status: Option<Status>, ) -> Node {`
- `crates/reef-model/src/queue.rs::tests::node` — 0 `id`, 1 `parent`, 2 `needs`, 3 `status` — `fn node(id: &str, parent: Option<&str>, needs: &[&str], status: Option<Status>) -> Node {`
- `crates/reef-model/src/view.rs::tests::node` — 0 `id`, 1 `parent`, 2 `needs` — `fn node(id: &str, parent: Option<&str>, needs: &[&str]) -> Node {`
- `crates/reef-render/src/registers.rs::tests::node` — 0 `id`, 1 `title`, 2 `kind`, 3 `status` — `fn node(id: &str, title: &str, kind: &str, status: Option<Status>) -> Node {`
- `crates/reef/src/client.rs::Client::node` — 0 `self`, 1 `plan`, 2 `id` — `pub async fn node(&self, plan: &PlanName, id: &str) -> anyhow::Result<StoredNode> {`
- `crates/reef/src/history.rs::node` — 0 `client`, 1 `node`, 2 `older`, 3 `all`, 4 `out` — `pub async fn node<W: Write>( client: &Client, node: &NodeName, older: Option<&str>, all: bool, out: &mut W, ) -> anyhow::Result<()> {`
- `spikes/x4-loop/src/state.rs::State::node` — 0 `self`, 1 `id` — `pub fn node(&self, id: &str) -> Option<&Node> {`
- `spikes/x7-search/src/docs.rs::node` — 0 `node` — `pub fn node(node: &NodeText) -> Document {`
- `spikes/x7-search/src/fetch.rs::node` — 0 `stored` — `fn node(stored: &StoredNode) -> Document {`

## 58 · closure-not

`central/reef-service/src/service.rs` line 830, in `central/reef-service/src/service.rs::Service::check`. The value `seen`, bound on line 785: `let Snapshot {`
Through `renderer`, bound on line 826: `let renderer = Renderer::new(Layered::new(&seen, docs.source()?), sections)`
Passed to `checked` (a path call) as its argument 0, of 5 arguments

```text
   826 |             let renderer = Renderer::new(Layered::new(&seen, docs.source()?), sections)
   827 |                 .with_attachments(attachments)
   828 |                 .with_notes(plan_notes.names());
   829 |             let mut problems =
>  830 |                 checked(&renderer, records, &own, Some(plan_notes), named.as_deref()).1;
   831 |             // then each of its own notes whose linked paths changed since it was written, which
   832 |             // a repo that can't be read leaves unsaid (C177), and each tie whose code did (C188)
   833 |             problems.extend(stale_notes(&docs, &notes));
```

Fns named `checked`:
- `central/reef-service/src/remote.rs::checked` — 0 `url` — `pub fn checked(url: &str) -> Result<gix::Url, BadRemote> {`
- `central/reef-service/src/service.rs::checked` — 0 `renderer`, 1 `records`, 2 `pages`, 3 `notes`, 4 `docs` — `fn checked<S: DocSource>( renderer: &Renderer<S>, records: Vec<Record>, pages: &MemSource, notes: Option<PlanNotes<'_>>, docs: Option<&str>, ) -> (Graph, Vec<Di…`
- `crates/reef-api/src/grep.rs::GrepQuery::checked` — 0 `self` — `pub fn checked(&self) -> Result<Wanted, String> {`
- `crates/reef-api/src/search.rs::SearchQuery::checked` — 0 `self` — `pub fn checked(&self) -> Result<Wanted, String> {`

## 59 · closure-not

`central/reef-app/src/search.rs` line 784, in `central/reef-app/src/search.rs::SearchField`. The value `search`, bound on line 762: `pub fn SearchField(search: Search) -> Element {`
Through `tokens`, bound on line 763: `let Search {`
Passed to `tokens::offered` (a path call) as its argument 1, of 3 arguments

```text
   780 |             let dynamic = Dynamic {
   781 |                 users: users.read().clone().unwrap_or_default(),
   782 |                 spans: dom::day_spans(),
   783 |             };
>  784 |             tokens::offered(&text.read(), &tokens.read(), &dynamic)
   785 |         }
   786 |         false => Vec::new(),
   787 |     });
```

Fns named `offered`:
- `central/reef-app/src/search/tokens.rs::offered` — 0 `text`, 1 `tokens`, 2 `dynamic` — `pub fn offered(text: &str, tokens: &[Token], dynamic: &Dynamic) -> Vec<Offer> {`
- `crates/reef/src/tie/suggest.rs::tests::offered` — 0 `md`, 1 `changed` — `fn offered(md: &str, changed: Option<&Names>) -> Vec<String> {`

## 60 · closure-not

`crates/reef-draw/src/boxes.rs` line 1016, in `crates/reef-draw/src/boxes.rs::tests::two_calls_on_two_lines_draw_two_arrows`. The value `code`, bound on line 999: `let mut code = Code::new();`
Through `scene`, bound on line 1012: `let (scene, _, inlined) =`
Passed to `own_item` (a method call) as its receiver, of 1 arguments

```text
  1012 |         let (scene, _, inlined) =
  1013 |             Scene::with_code(&code, None, false, &open, &pills, Dir::TB, &measure, false);
  1014 |         assert_eq!(inlined.lines.len(), scene.vis.edges.len());
  1015 |         assert_eq!(scene.out.edges.len(), scene.vis.edges.len());
> 1016 |         let item = |i: usize| scene.own_item(i).unwrap();
  1017 |         // each arrow by its ends, with the line it leaves from
  1018 |         let arrows = |from: usize, to: usize| -> Vec<(usize, Option<(u32, usize)>)> {
  1019 |             scene
```

Fns named `own_item`:
- `crates/reef-draw/src/view.rs::Scene::own_item` — 0 `self`, 1 `node` — `pub fn own_item(&self, node: usize) -> Option<usize> {`

## 61 · let

`crates/reef/src/outline/rust/facts.rs` line 1520, in `crates/reef/src/outline/rust/facts.rs::Walk::visit_call`. The value `function`, bound on line 1502: `let (function, args) = match function.kind() {`
Through `path`, bound on line 1519: `let path = path_segments(function, src);`
Passed to `push_ref` (a method call) as its argument 1, of 5 arguments

```text
  1516 |                 }
  1517 |                 "scoped_identifier" => {
  1518 |                     if let Some(name) = function.child_by_field_name("name") {
  1519 |                         let path = path_segments(function, src);
> 1520 |                         self.push_ref(RefKind::Path, path, None, name, scope.from);
  1521 |                     }
  1522 |                     // a `<T as Tr>::m` path's types are used
  1523 |                     if let Some(path) = function.child_by_field_name("path")
```

Fns named `push_ref`:
- `crates/reef/src/outline/rust/facts.rs::Walk::push_ref` — 0 `self`, 1 `kind`, 2 `path`, 3 `recv`, 4 `name`, 5 `from` — `fn push_ref( &mut self, kind: RefKind, path: Vec<String>, recv: Option<Recv>, name: Node, from: Option<u32>, ) {`

## 62 · let

`crates/reef/src/cli.rs` line 2316, in `crates/reef/src/cli.rs::run`. The value `cli`, bound on line 2157: `pub async fn run<W: Write>(cli: Cli, cwd: &Path, out: &mut W) -> anyhow::Result<()> {`
Through `pick`, bound on line 2204: `match cli.command {`
Passed to `picked_plan` (a path call) as its argument 2, of 3 arguments

```text
  2312 |             let plan = picked_plan(&client, cwd, &pick).await?;
  2313 |             node::rm(&client, &plan, &ids, out).await
  2314 |         }
  2315 |         Command::Node(NodeCommand::Kinds { apply, pick }) => {
> 2316 |             let plan = picked_plan(&client, cwd, &pick).await?;
  2317 |             node::kinds(&client, &plan, apply, out).await
  2318 |         }
  2319 |         Command::Node(NodeCommand::Capture { id, pick }) => {
```

Fns named `picked_plan`:
- `crates/reef/src/cli.rs::picked_plan` — 0 `client`, 1 `cwd`, 2 `pick` — `pub async fn picked_plan(client: &Client, cwd: &Path, pick: &PlanPick) -> anyhow::Result<PlanName> {`

## 63 · let

`central/reef-service/tests/common/author_cases.rs` line 356, in `central/reef-service/tests/common/author_cases.rs::marks_starts_and_captures_name_their_authors`. The value `resolved`, bound on line 349: `let (_, resolved): (_, Resolved) = bob`
Through `thread`, bound on line 353: `let Resolved::Resolved { thread } = resolved else {`
Passed to `resolved_by` (a method call) as its receiver, of 0 arguments

```text
   352 |         .await?;
   353 |     let Resolved::Resolved { thread } = resolved else {
   354 |         anyhow::bail!("the thread wasn't resolved: {resolved:?}");
   355 |     };
>  356 |     let linked = thread.resolved_by().expect("Claude linked a revision");
   357 |     assert_eq!(linked.author.describe().as_deref(), Some("Claude, for bob"));
   358 |     // ada's capture whose trailer names the third resolves it as hers
   359 |     let commit = ResolvingCommit {
```

Fns named `resolved_by`:
- `crates/reef-api/src/comment.rs::Thread::resolved_by` — 0 `self` — `pub fn resolved_by(&self) -> Option<&Resolution> {`

## 64 · let

`spikes/x3-capture/src/capture.rs` line 307, in `spikes/x3-capture/src/capture.rs::capture`. The value `options`, bound on line 296: `pub fn capture(store: &Store, node: &str, options: &Options) -> anyhow::Result<Option<Capture>> {`
Through `trigger`, bound on line 305: `let trigger = options.trigger.clone();`
Passed to `update` (a method call) as its argument 0, of 1 arguments

```text
   303 |     };
   304 |     let rule = options.rule.name().to_owned();
   305 |     let trigger = options.trigger.clone();
   306 |     let seal = options.seal;
>  307 |     let (stored, latest) = store.update(move |state| {
   308 |         let worktree = state
   309 |             .work
   310 |             .get(node)
   311 |             .map(|work| work.worktree.clone())
   312 |             .unwrap_or_default();
   313 |         // a seal covers the node's latest done mark, so Stop takes each done mark once
   314 |         let done_at = state
   315 |             .nodes
   316 |             .get(node)
   317 |             .filter(|entry| entry.status == Status::Done)
   318 |             .and_then(|entry| entry.done_at);
   319 |         let captures = state.captures.entry(node.to_owned()).or_default();
   320 |         let same = captures
   321 |             .last()
   322 |             .is_some_and(|last| last.base == taken.base.base && last.tree == taken.tree);
   323 |         let draft = captures.last().is_some_and(|last| !last.sealed);
   324 |         let stored = match (same, draft, seal) {
   325 |             // the same as the latest revision: seal it if asked, else leave it
   326 |             (true, true, true) => Stored::Sealed,
   327 |             (true, _, _) => Stored::Unchanged,
   328 |             // changed, over a draft that this takes the place of
   329 |             (false, true, _) => Stored::Replaced,
   330 |             // changed, after a sealed revision or none
   331 |             (false, false, _) => Stored::Added,
   332 |         };
   333 |         // a draft whose tree a commit now holds names that commit, as the SHAs it was read at
   334 |         if same
   335 |             && draft
   336 |             && let Some(last) = captures.last_mut()
   337 |         {
   338 |             last.head = taken.head.clone();
   339 |             last.head_patch_id = head_patch_id.clone();
   340 |         }
   341 |         match stored {
   342 |             Stored::Sealed => {
   343 |                 if let Some(last) = captures.last_mut() {
   344 |                     last.sealed = true;
   345 |                     last.sealed_by = Some(trigger.clone());
   346 |                 }
   347 |             }
   348 |             Stored::Unchanged => {}
   349 |             Stored::Added | Stored::Replaced => {
   350 |                 // a replaced draft keeps its revision number
   351 |                 if stored == Stored::Replaced {
   352 |                     captures.pop();
   353 |                 }
   354 |                 let capture = Capture {
   355 |                     node: node.to_owned(),
   356 |                     revision: captures.len() as u32 + 1,
   357 |                     trigger: trigger.clone(),
   358 |                     rule,
   359 |                     at: now_ms(),
   360 |                     worktree,
   361 |                     head: taken.head,
   362 |                     head_patch_id,
   363 |                     tree: taken.tree,
   364 |                     base: taken.base.base,
   365 |                     how: taken.base.how,
   366 |                     conflicts: taken.base.conflicts,
   367 |                     sealed: seal,
   368 |                     sealed_by: seal.then(|| trigger.clone()),
   369 |                     diff: taken.diff,
   370 |                 };
   371 |                 captures.push(capture);
   372 |             }
   373 |         }
   374 |         let latest = captures.last().cloned();
   375 |         // the node's done mark is taken once it is sealed
   376 |         if seal && let Some(entry) = state.nodes.get_mut(node) {
   377 |             entry.sealed_for = done_at;
   378 |         }
   379 |         (stored, latest)
   380 |     })?;
   381 |     // log what was done to the revisions
   382 |     let (added, removed) = latest
   383 |         .as_ref()
```

Fns named `update`:
- `central/reef-service/examples/semantic_bench.rs::update` — 0 `bge`, 1 `docs`, 2 `vectors`, 3 `index`, 4 `rounds`, 5 `project` — `fn update( bge: &Bge, docs: &[Document], vectors: &Vectors, index: &Bm25, rounds: usize, project: &str, ) -> anyhow::Result<()> {`
- `central/reef-service/src/service/knowledge.rs::Service::update` — 0 `self`, 1 `project`, 2 `slot`, 3 `touched` — `async fn update(&self, project: &str, slot: &Slot, touched: Touched<'_>) {`
- `crates/reef/src/update.rs::update` — 0 `client`, 1 `asked`, 2 `out` — `pub async fn update<W: Write>(client: &Client, asked: &Asked, out: &mut W) -> anyhow::Result<()> {`
- `spikes/x3-capture/src/store.rs::Store::update` — 0 `self`, 1 `change` — `pub fn update<T, F: FnOnce(&mut State) -> T>(&self, change: F) -> anyhow::Result<T> {`
- `spikes/x4-loop/src/state.rs::Store::update` — 0 `self`, 1 `change` — `pub fn update<T, F: FnOnce(&mut State) -> T>(&self, change: F) -> Result<T, Error> {`

## 65 · let

`central/reef-service/tests/common/loop_cases.rs` line 728, in `central/reef-service/tests/common/loop_cases.rs::a_loop_marks_the_plans_put_up_for_approval`. The value `fx`, bound on line 722: `let fx = fx.reopen().await?;`
Through `release`, bound on line 725: `let release = LoopEdit::Release {`
Passed to `edited` (a path call) as its argument 2, of 3 arguments

```text
   724 |     // a member let go of loses its mark
   725 |     let release = LoopEdit::Release {
   726 |         node: node_of(&fx, "C40"),
   727 |     };
>  728 |     let released = edited(&fx, &here, release).await?;
   729 |     assert_eq!(released.planned, Some(vec![node_of(&fx, "C39")]));
   730 |     // and a hold of the same node again, as a round of its comments takes it, empties them
   731 |     let round = edited(&fx, &here, group(&fx, &["C39"])).await?;
```

Fns named `edited`:
- `central/reef-app/tests/changes.rs::edited` —  — `fn edited() -> FileDiff {`
- `central/reef-service/tests/common/loop_cases.rs::edited` — 0 `fx`, 1 `pane`, 2 `edit` — `async fn edited<B: Backend>(fx: &Fx<B>, pane: &Pane, edit: LoopEdit) -> anyhow::Result<Loop> {`
- `crates/reef/src/loops.rs::edited` — 0 `client`, 1 `pane`, 2 `edit` — `async fn edited(client: &Client, pane: &Pane, edit: LoopEdit) -> anyhow::Result<LoopEdited> {`
- `crates/reef/src/task.rs::edited` — 0 `client`, 1 `pane`, 2 `edit` — `async fn edited(client: &Client, pane: &Pane, edit: LoopEdit) -> anyhow::Result<LoopEdited> {`

## 66 · let

`central/reef-service/tests/common/loop_cases.rs` line 592, in `central/reef-service/tests/common/loop_cases.rs::a_loop_lets_go_of_a_member`. The value `lead`, bound on line 583: `let (lead, other) = (pane(1), pane(2));`
Through `released`, bound on line 591: `let released = edited(&fx, &lead, release("C40")).await?;`
Passed to `group` (a method call) as its receiver, of 0 arguments

```text
   588 |     let release = |id: &str| LoopEdit::Release {
   589 |         node: node_of(&fx, id),
   590 |     };
   591 |     let released = edited(&fx, &lead, release("C40")).await?;
>  592 |     let ids: Vec<&str> = released.group().map(|node| node.id.as_str()).collect();
   593 |     assert_eq!(ids, ["C39", "C41"]);
   594 |     assert_eq!(released.version, held.version + 1);
   595 |     // so the other loop holds it
```

Fns named `group`:
- `central/reef-service/tests/common/loop_cases.rs::group` — 0 `fx`, 1 `ids` — `fn group<B>(fx: &Fx<B>, ids: &[&str]) -> LoopEdit {`
- `central/reef-service/tests/common/mod.rs::group` — 0 `id`, 1 `order` — `pub fn group(id: &str, order: u64) -> NodeWrite {`
- `crates/reef-api/src/loops.rs::Loop::group` — 0 `self` — `pub fn group(&self) -> impl Iterator<Item = &NodeName> {`
- `crates/reef-draw/src/perf.rs::tests::group` —  — `fn group() -> Graph {`

## 67 · let-not

`crates/reef/src/client.rs` line 1579, in `crates/reef/src/client.rs::Client::thread`. The value `self`, bound on line 1574: `pub async fn thread(&self, plan: &PlanName, thread: u32) -> anyhow::Result<Option<Thread>> {`
Through `error`, bound on line 1577: `match self.send(self.http.get(self.url(&path)), &path).await {`
Passed to `is_code` (a path call) as its argument 0, of 2 arguments

```text
  1575 |         let path = paths::thread(plan, thread);
  1576 |         // a thread that isn't there is an answer here, not an error
  1577 |         match self.send(self.http.get(self.url(&path)), &path).await {
  1578 |             Ok(thread) => Ok(Some(thread)),
> 1579 |             Err(error) if is_code(&error, ErrorCode::NotFound) => Ok(None),
  1580 |             Err(error) => Err(error),
  1581 |         }
  1582 |     }
```

Fns named `is_code`:
- `crates/reef/src/client.rs::is_code` — 0 `error`, 1 `code` — `pub fn is_code(error: &anyhow::Error, code: ErrorCode) -> bool {`

## 68 · let-not

`crates/reef/src/export.rs` line 1123, in `crates/reef/src/export.rs::kept_files`. The value `page_files`, bound on line 1061: `let page_files = render_pages(pages, &known, &placed, src_dir)?;`
Through `listing`, bound on line 1114: `let listing = Listing {`
Passed to `kept_summary` (a path call) as its argument 2, of 3 arguments

```text
  1119 |                 new_pages,
  1120 |                 registers: &registers,
  1121 |                 new_registers,
  1122 |             };
> 1123 |             kept_summary(old, &layout.titles, &listing)
  1124 |         }
  1125 |         None => fresh_summary(&placing, nodes, pages, &registers),
  1126 |     };
```

Fns named `kept_summary`:
- `crates/reef/src/export.rs::kept_summary` — 0 `old`, 1 `titles`, 2 `listing` — `fn kept_summary(old: &str, titles: &HashMap<String, String>, listing: &Listing) -> String {`

## 69 · let-not

`central/reef-service/src/service/knowledge.rs` line 271, in `central/reef-service/src/service/knowledge.rs::Service::search`. The value `query`, bound on line 240: `) -> anyhow::Result<Vec<SearchHit>> {`
Through `hits`, bound on line 258: `let mut hits = self`
Passed to `flag_section_hits` (a method call) as its argument 2, of 3 arguments

```text
   267 |             .await?;
   268 |         // each note hit flagged if its paths changed since it was written (C177), and each note's
   269 |         // or section's if its ties' code did (C188)
   270 |         self.judge_hits(project, plan, user, &mut hits).await;
>  271 |         self.flag_section_hits(project, plan, &mut hits).await;
   272 |         Ok(hits)
   273 |     }
   274 | 
```

Fns named `flag_section_hits`:
- `central/reef-service/src/service/knowledge.rs::Service::flag_section_hits` — 0 `self`, 1 `project`, 2 `plan`, 3 `hits` — `async fn flag_section_hits(&self, project: &str, plan: Option<&str>, hits: &mut [SearchHit]) {`

## 70 · let-not

`crates/reef-draw/src/accept.rs` line 355, in `crates/reef-draw/src/accept.rs::tests::a_sweep_criterion_zooms_and_draws_its_target`. The value `n`, bound on line 349: `let n = Node { id: "n".into(), title: "N".into(), acceptance: vec![c], ..Node::default() };`
Through `g`, bound on line 350: `let (g, d) = Graph::build(vec![owner, n]);`
Passed to `perf::chart` (a path call) as its argument 0, of 4 arguments

```text
   351 |         assert!(d.is_empty(), "{d:?}");
   352 |         let i = g.index_of("n").unwrap();
   353 |         assert_eq!(g.acceptance(i)[0].status, Met::Met, "every after point is under 3");
   354 |         let r = ChartRef::Accept(0);
>  355 |         let svg = perf::chart(&g, i, &r, &ChartView::default());
   356 |         assert!(svg.contains("reef-perf-zoomable") && svg.contains("target 3"), "{svg}");
   357 |         assert!(perf::zoomable(&g, i, &r));
   358 |         assert!(perf::plot_area(&g, i, &r, &ChartView::default()).is_some());
```

Fns named `chart`:
- `central/reef-app/src/embedding.rs::chart` — 0 `progress`, 1 `title`, 2 `unit`, 3 `pick` — `fn chart( progress: &Progress, title: &str, unit: &str, pick: fn(&Point) -> Option<f64>, ) -> TimeChart {`
- `crates/reef-draw/src/perf.rs::Parts::chart` — 0 `self`, 1 `r` — `fn chart(&mut self, r: ChartRef) {`
- `crates/reef-draw/src/perf.rs::chart` — 0 `g`, 1 `i`, 2 `r`, 3 `v` — `pub fn chart(g: &Graph, i: usize, r: &ChartRef, v: &ChartView) -> String {`
- `crates/reef-draw/src/series.rs::chart` — 0 `c`, 1 `v` — `pub fn chart(c: &TimeChart, v: &ChartView) -> String {`

## 71 · let-not

`crates/reef/src/task.rs` line 574, in `crates/reef/src/task.rs::ended`. The value `feeding`, bound on line 563: `let (feeding, mine, member) = match loops.iter().find(|feeding| feeding.pane == *pane) {`
Through `mine`, bound on line 563: `let (feeding, mine, member) = match loops.iter().find(|feeding| feeding.pane == *pane) {`
Passed to `act_on_end` (a path call) as its argument 2, of 5 arguments

```text
   570 |             None => return Ok(Ended::nothing()),
   571 |         },
   572 |     };
   573 |     // what the end of the pane's node is for its loop's group
>  574 |     let ending = act_on_end(client, feeding, &mine, member.is_some(), &loops).await?;
   575 |     Ok(Ended {
   576 |         ending,
   577 |         feeding: Some(feeding.clone()),
```

Fns named `act_on_end`:
- `crates/reef/src/task.rs::act_on_end` — 0 `client`, 1 `feeding`, 2 `mine`, 3 `member`, 4 `loops` — `pub async fn act_on_end( client: &Client, feeding: &Loop, mine: &NodeName, member: bool, loops: &[Loop], ) -> anyhow::Result<Ending> {`

## 72 · let-not

`central/reef-service/tests/cli.rs` line 2692, in `central/reef-service/tests/cli.rs::export_writes_notes_and_import_reads_them_back`. The value `unlinked`, bound on line 2688: `let unlinked = got`
Through `trap`, bound on line 2691: `let trap = cx.yaml("trap2.md", &unlinked)?;`
Passed to `reef` (a method call) as its argument 1, of 2 arguments

```text
  2688 |     let unlinked = got
  2689 |         .replace("- note:b-run\n", "")
  2690 |         .replace("\n\nSee [the run](note:b-run).\n", "\n");
  2691 |     let trap = cx.yaml("trap2.md", &unlinked)?;
> 2692 |     cx.reef(
  2693 |         &repo,
  2694 |         &[&with(&["note", "put"])[..], &[trap.as_str()]].concat(),
  2695 |     )
  2696 |     .await?;
  2697 |     let got = cx.reef(&repo, &with(&["note", "get", "b-run"])).await?;
  2698 |     let run = cx.yaml("run2.md", &got.replace("links:\n- note:a-trap\n", ""))?;
```

Fns named `reef`:
- `central/reef-app/tests/app.rs::Fx::reef` — 0 `self`, 1 `cwd`, 2 `args` — `async fn reef(&self, cwd: &Path, args: &[&str]) -> anyhow::Result<String> {`
- `central/reef-app/tests/embedding.rs::reef` — 0 `source` — `fn reef(source: Source) -> Queue {`
- `central/reef-service/src/service/embedding.rs::tests::reef` — 0 `source` — `fn reef(source: Source) -> Queue {`
- `central/reef-service/tests/cli.rs::Cx::reef` — 0 `self`, 1 `cwd`, 2 `args` — `async fn reef(&self, cwd: &Path, args: &[&str]) -> anyhow::Result<String> {`
- `central/reef-service/tests/hooks.rs::Hx::reef` — 0 `self`, 1 `cwd`, 2 `args` — `async fn reef(&self, cwd: &Path, args: &[&str]) -> anyhow::Result<String> {`
- `central/reef-service/tests/sessions.rs::reef` — 0 `cwd`, 1 `args` — `async fn reef(cwd: &Path, args: &[&str]) -> anyhow::Result<String> {`
- `central/reef-service/tests/test_runs.rs::Tx::reef` — 0 `self`, 1 `args` — `async fn reef(&self, args: &[&str]) -> anyhow::Result<String> {`

## 73 · macro

`central/reef-service/tests/common/page_cases.rs` line 612, in `central/reef-service/tests/common/page_cases.rs::project_pages_are_kept_under_the_project`. The value `fx`, bound on line 597: `pub async fn project_pages_are_kept_under_the_project<B: Reopen>(fx: Fx<B>) -> anyhow::Result<()> {`
Passed to `project_pages` (a call among a macro's tokens) as its argument 0, of 1 arguments

```text
   608 |             "# Knowledge\n\n## Rows\n".to_string(),
   609 |             2,
   610 |         )]
   611 |     };
>  612 |     assert_eq!(project_pages(&fx).await?, kept());
   613 |     // kept under the empty plan's name at its own revision, and no plan's own
   614 |     let key = RevisionKey {
   615 |         project: fx.plan.project.clone(),
```

Fns named `project_pages`:
- `central/reef-service/src/api.rs::project_pages` — 0 `serves`, 1 `segments` — `async fn project_pages<S: Serves>( State(serves): State<S>, Segments(segments): Segments<ProjectSegments>, ) -> Result<Json<PageListing>, Failure> {`
- `central/reef-service/src/service/pages.rs::Service::project_pages` — 0 `self`, 1 `project` — `pub async fn project_pages(&self, project: &str) -> anyhow::Result<Vec<StoredPage>> {`
- `central/reef-service/src/store/project_page.rs::Store::project_pages` — 0 `self`, 1 `project` — `pub async fn project_pages(&self, project: &str) -> anyhow::Result<Vec<StoredPage>> {`
- `central/reef-service/tests/common/page_cases.rs::project_pages` — 0 `fx` — `async fn project_pages<B: Backend>(fx: &Fx<B>) -> anyhow::Result<Vec<(String, String, u64)>> {`
- `crates/reef/src/client.rs::Client::project_pages` — 0 `self`, 1 `project` — `pub async fn project_pages(&self, project: &str) -> anyhow::Result<Option<PageListing>> {`

## 74 · macro

`central/reef-service/tests/cli.rs` line 9536, in `central/reef-service/tests/cli.rs::an_ingest_keeps_a_fns_signature_and_serves_it`. The value `client`, bound on line 9451: `let client = cx.client()?;`
Passed to `add_code_commit` (a call among a macro's tokens) as its receiver, of 2 arguments

```text
  9532 |     let add = AddCodeCommit {
  9533 |         commit,
  9534 |         branch: Some("main".to_string()),
  9535 |     };
> 9536 |     assert!(client.add_code_commit("signed", &add).await.is_err());
  9537 |     Ok(())
  9538 | }
  9539 | 
```

Fns named `add_code_commit`:
- `central/reef-service/src/api.rs::add_code_commit` — 0 `serves`, 1 `caller`, 2 `segments`, 3 `add` — `async fn add_code_commit<S: Serves>( State(serves): State<S>, caller: Caller, Segments(segments): Segments<ProjectSegments>, Body(add): Body<AddCodeCommit>, ) -…`
- `central/reef-service/src/service/code.rs::Service::add_code_commit` — 0 `self`, 1 `project`, 2 `add`, 3 `author` — `pub async fn add_code_commit( &self, project: &str, add: AddCodeCommit, author: &Author, ) -> anyhow::Result<CodeCommitAdded> {`
- `central/reef-service/src/store/code.rs::Store::add_code_commit` — 0 `self`, 1 `project`, 2 `add`, 3 `author` — `pub async fn add_code_commit( &self, project: &str, add: AddCodeCommit, author: Author, ) -> anyhow::Result<CodeCommitAdded> {`
- `crates/reef/src/client.rs::Client::add_code_commit` — 0 `self`, 1 `project`, 2 `add` — `pub async fn add_code_commit( &self, project: &str, add: &AddCodeCommit, ) -> anyhow::Result<CodeCommitAdded> {`

## 75 · macro

`central/reef-service/tests/common/sign_in_cases.rs` line 291, in `central/reef-service/tests/common/sign_in_cases.rs::unauthenticated_reads_are_refused_and_pages_ask_for_sign_in`. The value `response`, bound on line 282: `let response = ax.client.raw(request).await?;`
Passed to `text` (a call among a macro's tokens) as its receiver, of 0 arguments

```text
   287 |         .unwrap()
   288 |         .to_str()?
   289 |         .to_string();
   290 |     assert!(policy.contains("default-src 'none'"), "{policy}");
>  291 |     assert!(response.text().await?.contains("Sign in to reef"));
   292 |     // and anyone may ask who they are taken for
   293 |     let (status, me): (_, Me) = ax.client.get(paths::ME).await?;
   294 |     assert_eq!(status, StatusCode::OK);
```

Fns named `text`:
- `central/reef-app/tests/activity.rs::text` — 0 `node` — `fn text(node: roxmltree::Node) -> String {`
- `central/reef-app/tests/changes.rs::text` — 0 `node` — `fn text(node: roxmltree::Node) -> String {`
- `central/reef-app/tests/code.rs::text` — 0 `node` — `fn text(node: roxmltree::Node<'_, '_>) -> String {`
- `central/reef-app/tests/history.rs::text` — 0 `node` — `fn text(node: roxmltree::Node) -> String {`
- `central/reef-app/tests/outline.rs::text` — 0 `node` — `fn text(node: roxmltree::Node) -> String {`
- `central/reef-app/tests/sessions.rs::text` — 0 `node` — `fn text(node: roxmltree::Node) -> String {`
- `central/reef-app/tests/test_runs.rs::text` — 0 `node` — `fn text(node: roxmltree::Node) -> String {`
- `central/reef-service/src/code_graph/inlined.rs::tests::text` — 0 `line` — `fn text(line: &[CodeRun]) -> String {`
- `central/reef-service/src/semantic/windows.rs::text` — 0 `doc` — `pub fn text(doc: &Document) -> String {`
- `central/reef-service/tests/sessions.rs::Stub::text` — 0 `self`, 1 `text` — `fn text(&self, text: &str) {`
- `crates/reef-render/src/chapters.rs::SummaryReader::text` — 0 `self`, 1 `text` — `fn text(&mut self, text: &str) {`
- `crates/reef-render/src/extract.rs::Section::text` — 0 `self` — `pub fn text(&self) -> &'a str {`
- `crates/reef/src/clear.rs::Typist::text` — 0 `self`, 1 `text` — `pub async fn text(&self, text: &str) -> anyhow::Result<()> {`
- `crates/reef/src/outline/rust.rs::text` — 0 `node`, 1 `src` — `fn text(node: Node, src: &[u8]) -> String {`
- `crates/reef/src/outline/rust/facts.rs::text` — 0 `node`, 1 `src` — `fn text(node: Node, src: &[u8]) -> String {`
- `crates/reefadm/src/served.rs::Served::text` — 0 `self` — `pub fn text(&self) -> Result<String> {`
- `crates/reefadm/src/unit.rs::text` — 0 `layout`, 1 `kind`, 2 `low_port` — `pub fn text(layout: &Layout, kind: Kind, low_port: bool) -> String {`
- `spikes/x10-edges/src/facts.rs::text` — 0 `node`, 1 `src` — `fn text(node: Node, src: &[u8]) -> String {`
- `spikes/x11-code/src/chunk.rs::text` — 0 `item` — `pub fn text(item: &Item) -> String {`
- `spikes/x4-loop/src/report.rs::text` — 0 `value`, 1 `pointer` — `fn text<'a>(value: &'a Value, pointer: &str) -> &'a str {`
- `spikes/x8-semantic/src/chunk.rs::text` — 0 `doc` — `pub fn text(doc: &Document) -> String {`
- `spikes/x9-ties/src/git.rs::Repo::text` — 0 `self`, 1 `id` — `pub fn text(&mut self, id: &str) -> anyhow::Result<Option<String>> {`
- `spikes/x9-ties/src/items.rs::text` — 0 `node`, 1 `src` — `fn text(node: Node, src: &[u8]) -> String {`

## 76 · macro

`crates/reef-render/src/source.rs` line 787, in `crates/reef-render/src/source.rs::tests::link_leaving_the_repo_is_refused`. The value `dir`, bound on line 786: `for dir in ["..", "docs/../..", "/etc", "docs/in.md", "gone"] {`
Passed to `list` (a call among a macro's tokens) as its argument 0, of 1 arguments

```text
   783 |         // check the root lists its one folder
   784 |         assert_eq!(docs.list(""), [Entry::folder("docs")]);
   785 |         // check a path that climbs out, a file, and a missing folder all list nothing
   786 |         for dir in ["..", "docs/../..", "/etc", "docs/in.md", "gone"] {
>  787 |             assert!(docs.list(dir).is_empty(), "{dir} was listed");
   788 |         }
   789 |         // add a symlink at the root that leads out of the repo
   790 |         std::os::unix::fs::symlink(&dir, repo.join("up")).unwrap();
```

Fns named `list`:
- `central/reef-service/src/api.rs::list` — 0 `serves`, 1 `segments` — `async fn list<S: Serves>( State(serves): State<S>, Segments(segments): Segments<PlanSegments>, ) -> Result<Json<Listing>, Failure> {`
- `central/reef-service/src/service.rs::Service::list` — 0 `self`, 1 `plan` — `pub async fn list(&self, plan: &PlanName) -> anyhow::Result<Listing> {`
- `central/reef-service/src/store.rs::Store::list` — 0 `self`, 1 `plan` — `pub async fn list(&self, plan: &PlanName) -> anyhow::Result<Listing> {`
- `central/reef-service/src/tree.rs::<RepoDocs as DocSource>::list` — 0 `self`, 1 `dir` — `fn list(&self, dir: &str) -> Vec<Entry> {`
- `central/reef-service/src/tree.rs::<TreeSource as DocSource>::list` — 0 `self`, 1 `dir` — `fn list(&self, dir: &str) -> Vec<Entry> {`
- `crates/reef-render/src/note_pages.rs::<WithNotes as DocSource>::list` — 0 `self`, 1 `dir` — `fn list(&self, dir: &str) -> Vec<Entry> {`
- `crates/reef-render/src/registers.rs::<WithRegisters as DocSource>::list` — 0 `self`, 1 `dir` — `fn list(&self, dir: &str) -> Vec<Entry> {`
- `crates/reef-render/src/source.rs::<Box as DocSource>::list` — 0 `self`, 1 `dir` — `fn list(&self, dir: &str) -> Vec<Entry> {`
- `crates/reef-render/src/source.rs::<Cached as DocSource>::list` — 0 `self`, 1 `dir` — `fn list(&self, dir: &str) -> Vec<Entry> {`
- `crates/reef-render/src/source.rs::<FsSource as DocSource>::list` — 0 `self`, 1 `dir` — `fn list(&self, dir: &str) -> Vec<Entry> {`
- `crates/reef-render/src/source.rs::<Layered as DocSource>::list` — 0 `self`, 1 `dir` — `fn list(&self, dir: &str) -> Vec<Entry> {`
- `crates/reef-render/src/source.rs::<MemSource as DocSource>::list` — 0 `self`, 1 `dir` — `fn list(&self, dir: &str) -> Vec<Entry> {`
- `crates/reef-render/src/source.rs::<RepoSource as DocSource>::list` — 0 `self`, 1 `dir` — `fn list(&self, dir: &str) -> Vec<Entry> {`
- `crates/reef-render/src/source.rs::<T as DocSource>::list` — 0 `self`, 1 `dir` — `fn list(&self, dir: &str) -> Vec<Entry> {`
- `crates/reef-render/src/source.rs::DocSource::list` — 0 `self`, 1 `dir` — `fn list(&self, dir: &str) -> Vec<Entry> {`
- `crates/reef/src/client.rs::Client::list` — 0 `self`, 1 `plan` — `pub async fn list(&self, plan: &PlanName) -> anyhow::Result<Listing> {`
- `crates/reef/src/test_run/affected.rs::Listing::list` — 0 `args`, 1 `cwd` — `pub async fn list(args: &Args, cwd: &Path) -> anyhow::Result<Listing> {`
- `crates/reef/src/test_run/cargo.rs::list` — 0 `built`, 1 `args`, 2 `ignored` — `pub async fn list( built: &Built, args: &[OsString], ignored: Option<&[OsString]>, ) -> Option<Listed> {`

## 77 · macro

`central/reef-service/src/store/activity.rs` line 1684, in `central/reef-service/src/store/activity.rs::tests::a_plans_authors_are_named_newest_first`. The value `plan`, bound on line 1669: `let plan = PlanName::new("reef", "central")?;`
Passed to `plan_authors` (a call among a macro's tokens) as its argument 0, of 1 arguments

```text
  1680 |                 ..Activity::default()
  1681 |             };
  1682 |             plant_entry(&store, &plan, &entry)?;
  1683 |         }
> 1684 |         assert_eq!(store.plan_authors(&plan).await?, ["bob", "ada"]);
  1685 |         Ok(())
  1686 |     }
  1687 | }
```

Fns named `plan_authors`:
- `central/reef-app/src/calls.rs::plan_authors` — 0 `project`, 1 `plan` — `pub async fn plan_authors(project: String, plan: String) -> Result<Vec<String>, ServerFnError> {`
- `central/reef-service/src/service/history.rs::Service::plan_authors` — 0 `self`, 1 `plan` — `pub async fn plan_authors(&self, plan: &PlanName) -> anyhow::Result<Vec<String>> {`
- `central/reef-service/src/store/activity.rs::Store::plan_authors` — 0 `self`, 1 `plan` — `pub async fn plan_authors(&self, plan: &PlanName) -> anyhow::Result<Vec<String>> {`

## 78 · macro

`central/reef-service/tests/common/cases.rs` line 644, in `central/reef-service/tests/common/cases.rs::unregistered_directory_finds_none`. The value `other`, bound on line 643: `let other = git::repo(&fx.dir.join("other"))?;`
Passed to `find_project` (a call among a macro's tokens) as its argument 0, of 2 arguments

```text
   640 | /// * `fx` - The store and its plan
   641 | pub async fn unregistered_directory_finds_none<B: Reopen>(fx: Fx<B>) -> anyhow::Result<()> {
   642 |     // a repo beside the registered one, never registered
   643 |     let other = git::repo(&fx.dir.join("other"))?;
>  644 |     assert_eq!(fx.store.find_project(&other, &[]).await?, None);
   645 |     // and the case's directory itself, which is in this checkout's repo, not the fixture's
   646 |     assert_eq!(fx.store.find_project(&fx.dir, &[]).await?, None);
   647 |     Ok(())
```

Fns named `find_project`:
- `central/reef-service/src/api.rs::find_project` — 0 `serves`, 1 `pairs` — `async fn find_project<S: Serves>( State(serves): State<S>, Params(pairs): Params<Vec<(String, String)>>, ) -> Result<Json<Project>, Failure> {`
- `central/reef-service/src/service.rs::Service::find_project` — 0 `self`, 1 `dir`, 2 `remotes` — `pub async fn find_project( &self, dir: &Path, remotes: &[String], ) -> anyhow::Result<Option<Project>> {`
- `central/reef-service/src/store.rs::Store::find_project` — 0 `self`, 1 `dir`, 2 `remotes` — `pub async fn find_project( &self, dir: &Path, remotes: &[String], ) -> anyhow::Result<Option<Project>> {`
- `crates/reef-api/src/paths.rs::find_project` — 0 `dir`, 1 `remotes` — `pub fn find_project(dir: &str, remotes: &[String]) -> String {`
- `crates/reef/src/client.rs::Client::find_project` — 0 `self`, 1 `dir` — `pub async fn find_project(&self, dir: &Path) -> anyhow::Result<Option<Project>> {`

## 79 · macro-not

`spikes/x10-edges/tests/edges.rs` line 191, in `spikes/x10-edges/tests/edges.rs::a_typed_receiver_narrows_a_method_to_its_type`. The value `index`, bound on line 184: `let index = demo.index();`
Through `resolver`, bound on line 185: `let resolver = Resolver::new(&index, HashSet::from(["iter".to_string()]));`
Passed to `said` (a call among a macro's tokens) as its argument 1, of 2 arguments

```text
   187 |     let disk_load = "src/disk.rs::Disk::load";
   188 |     // a param's type, a field's type and a let's constructor each pick one `load`
   189 |     for (nth, want) in [(0, cache_load), (1, cache_load), (2, disk_load)] {
   190 |         let (file, found) = site(&index, "src/store.rs", "load", nth);
>  191 |         assert_eq!(said(&index, resolver.site(file, found, true, Mode::Unique)), [want]);
   192 |         // the names way can't tell the two apart
   193 |         assert_eq!(said(&index, resolver.site(file, found, false, Mode::Unique)), ["None"]);
   194 |         assert_eq!(
```

Fns named `said`:
- `central/reef-app/src/search.rs::said` — 0 `error` — `fn said(error: &ServerFnError) -> String {`
- `central/reef-app/src/side/threads.rs::tests::said` — 0 `number`, 1 `by`, 2 `review` — `fn said(number: u32, by: Writer, review: Option<u32>) -> Comment {`
- `central/reef-service/tests/hooks.rs::said` — 0 `second`, 1 `block`, 2 `record` — `fn said(second: u32, block: serde_json::Value, record: Option<serde_json::Value>) -> String {`
- `central/reef-service/tests/sessions.rs::said` — 0 `uuid`, 1 `text` — `fn said(uuid: &str, text: &str) -> String {`
- `crates/reef/src/background.rs::said` — 0 `part` — `fn said(part: &Value) -> String {`
- `crates/reef/src/clear.rs::Waiting::said` — 0 `self` — `pub fn said(&self) -> String {`
- `crates/reef/src/export.rs::AttachmentsWritten::said` — 0 `self` — `fn said(&self) -> String {`
- `crates/reef/src/export.rs::NotesWritten::said` — 0 `self` — `fn said(&self) -> String {`
- `crates/reef/src/mcp.rs::said` — 0 `out`, 1 `done` — `fn said(out: Vec<u8>, done: anyhow::Result<()>) -> Result<String, String> {`
- `crates/reef/src/run/transcript.rs::Recorder::said` — 0 `self`, 1 `record` — `fn said(&mut self, record: &Value) -> Vec<EntryKind> {`
- `crates/reef/src/run/transcript.rs::said` — 0 `msg` — `fn said(msg: &Value) -> Vec<EntryKind> {`
- `crates/reefadm/src/schema.rs::Verdict::said` — 0 `self` — `pub fn said(&self) -> String {`
- `spikes/x10-edges/tests/edges.rs::said` — 0 `index`, 1 `outcome` — `fn said(index: &Index, outcome: Outcome) -> Vec<String> {`

## 80 · macro-not

`crates/reef/src/clear.rs` line 1841, in `crates/reef/src/clear.rs::tests::only_a_next_node_in_a_typed_pane_is_cleared_after`. The value `zellij`, bound on line 1816: `let zellij: Pane = "zellij:work:3".parse().unwrap();`
Passed to `order` (a call among a macro's tokens) as its argument 1, of 4 arguments

```text
  1837 |         assert_eq!(order(&next, None, session(), Some(4242)), None);
  1838 |         // as is a session or a process Claude Code didn't name
  1839 |         assert_eq!(order(&next, Some(&zellij), None, Some(4242)), None);
  1840 |         assert_eq!(
> 1841 |             order(&next, Some(&zellij), Some(" ".to_string()), Some(4242)),
  1842 |             None
  1843 |         );
  1844 |         assert_eq!(order(&next, Some(&zellij), session(), None), None);
```

Fns named `order`:
- `central/reef-service/src/service/sessions.rs::Service::order` — 0 `self`, 1 `id`, 2 `order`, 3 `by`, 4 `takes` — `fn order( &self, id: &str, order: Order, by: &Author, takes: impl FnOnce(&mut Kept) -> bool, ) -> anyhow::Result<Option<Session>> {`
- `central/reef-service/tests/common/queue_cases.rs::order` — 0 `fx` — `async fn order<B: Backend>(fx: &Fx<B>) -> anyhow::Result<Vec<String>> {`
- `crates/reef/src/clear.rs::order` — 0 `ending`, 1 `pane`, 2 `session`, 3 `pid` — `pub fn order( ending: &Ending, pane: Option<&Pane>, session: Option<String>, pid: Option<u32>, ) -> Option<Clear> {`

## 81 · macro-not

`crates/reef-draw/src/series.rs` line 679, in `crates/reef-draw/src/series.rs::tests::hovering_snaps_a_crosshair_and_names_every_series`. The value `c`, bound on line 663: `let c = queues();`
Through `l`, bound on line 665: `let (l, t, r, b) = plot_area(&c, &v);`
Passed to `super::hover` (a call among a macro's tokens) as its argument 2, of 4 arguments

```text
   675 |         let hover = super::hover(&c, &v, r, (t + b) / 2.0).expect("a hover at the end");
   676 |         assert_eq!(count(&hover.overlay, "reef-series-ring"), 1);
   677 |         assert!(hover.tip.contains(">—<"), "{}", hover.tip);
   678 |         // off the plot nothing shows
>  679 |         assert!(super::hover(&c, &v, l - 30.0, t).is_none());
   680 |     }
   681 | 
   682 |     #[test]
```

Fns named `hover`:
- `crates/reef-draw/src/perf.rs::hover` — 0 `g`, 1 `i`, 2 `r`, 3 `v`, 4 `x`, 5 `y` — `pub fn hover(g: &Graph, i: usize, r: &ChartRef, v: &ChartView, x: f64, y: f64) -> Option<Hover> {`
- `crates/reef-draw/src/series.rs::hover` — 0 `c`, 1 `v`, 2 `x`, 3 `y` — `pub fn hover(c: &TimeChart, v: &ChartView, x: f64, y: f64) -> Option<Hover> {`

## 82 · macro-not

`central/reef-service/tests/common/loop_cases.rs` line 1009, in `central/reef-service/tests/common/loop_cases.rs::a_hold_works_each_node_by_everyones_preference`. The value `fx`, bound on line 967: `) -> anyhow::Result<()> {`
Passed to `mode_of` (a call among a macro's tokens) as its argument 0, of 1 arguments

```text
  1005 |     // auto mode for everyone working central holds for bob, who set none
  1006 |     for_everyone(Some("auto"), central.clone()).await?;
  1007 |     let held = hold("C1", &bob).await?;
  1008 |     assert_eq!(held.auto, vec![node_of(&fx, "C1")]);
> 1009 |     assert_eq!(held.mode_of(&node_of(&fx, "C1")), WorkMode::Auto);
  1010 |     assert!(!held.unplanned(&node_of(&fx, "C1")));
  1011 |     // his own override for central wins over it
  1012 |     prefer(Some("plan"), central.clone()).await?;
```

Fns named `mode_of`:
- `crates/reef-api/src/loops.rs::Loop::mode_of` — 0 `self`, 1 `node` — `pub fn mode_of(&self, node: &NodeName) -> WorkMode {`

## 83 · macro-not

`central/reef-service/tests/cli.rs` line 10196, in `central/reef-service/tests/cli.rs::the_last_100_commits_replayed`. The value `row`, bound on line 10175: `.map(|row| share(row.repo.0, row.repo.1))`
Through `repo`, bound on line 10173: `let repo: Vec<f64> = replayed`
Passed to `median` (a call among a macro's tokens) as its argument 0, of 1 arguments

```text
 10192 |         replayed.iter().map(|row| row.truth).sum::<usize>(),
 10193 |         median(api.clone()),
 10194 |         mean(&api),
 10195 |         median(api_reach),
>10196 |         median(repo.clone()),
 10197 |         mean(&repo),
 10198 |         whole.len(),
 10199 |         started.elapsed().as_secs()
```

Fns named `median`:
- `central/reef-service/tests/cli.rs::median` — 0 `shares` — `fn median(mut shares: Vec<f64>) -> f64 {`

## 84 · macro-not

`central/reef-app/tests/timeline.rs` line 298, in `central/reef-app/tests/timeline.rs::the_timeline_merges_newest_first`. The value `runs`, bound on line 285: `let runs = vec![`
Through `timeline`, bound on line 289: `let timeline = merge(`
Passed to `told` (a call among a macro's tokens) as its argument 0, of 1 arguments

```text
   294 |         runs,
   295 |     );
   296 |     assert!(!timeline.older);
   297 |     assert_eq!(
>  298 |         told(&timeline.moments),
   299 |         vec![
   300 |             (
   301 |                 90,
```

Fns named `told`:
- `central/reef-app/tests/timeline.rs::told` — 0 `moments` — `fn told(moments: &[reef_app::side::timeline::Moment]) -> Vec<(u64, &'static str, String)> {`
- `central/reef-service/src/store/counts.rs::tests::told` — 0 `cells` — `fn told(cells: &[ActivityCell]) -> Vec<(&str, u64)> {`
- `central/reef-service/tests/common/author_cases.rs::told` — 0 `page` — `fn told(page: &HistoryPage) -> Vec<(Option<String>, String)> {`
- `central/reef-service/tests/common/history_cases.rs::told` — 0 `wrote` — `fn told(wrote: &Wrote) -> Told {`
- `central/reef-service/tests/hooks.rs::told` — 0 `said` — `fn told(said: &str) -> String {`
- `crates/reef-api/src/loops.rs::Aside::told` — 0 `self` — `pub fn told(&self) -> String {`
- `crates/reef/src/test_run/libtest.rs::tests::told` — 0 `tally` — `fn told(tally: &Tally) -> Vec<(usize, &str, TestOutcome)> {`

## 85 · returns-kept

`crates/reef-render/src/paths.rs::resolve`, param 0 `from`: does what it returns hold this param's value?

```text
    23 | pub fn resolve(from: &str, link: &str) -> Target {
    24 |     let link = link.trim();
    25 |     // a link naming a node, one of its attachments, a note or an item of code names no file
    26 |     // the book holds, so it leads the same place from anywhere
    27 |     if link.contains("://")
    28 |         || link.starts_with("mailto:")
    29 |         || link.starts_with('/')
    30 |         || link.starts_with("data:")
    31 |         || link.starts_with(NODE_SCHEME)
    32 |         || link.starts_with(reef_model::ATTACH_SCHEME)
    33 |         || link.starts_with(reef_model::NOTE_SCHEME)
    34 |         || link.starts_with(reef_model::CODE_SCHEME)
    35 |     {
>   36 |         return Target::External(link.to_string());
    37 |     }
    38 |     let (path, anchor) = match link.split_once('#') {
    39 |         Some((p, a)) => (p, Some(a.to_string()).filter(|a| !a.is_empty())),
    40 |         None => (link, None),
    41 |     };
    42 |     if path.is_empty() {
>   43 |         return Target::Internal { path: from.to_string(), anchor };
    44 |     }
>   45 |     Target::Internal { path: join(parent(from), path), anchor }
    46 | }
```

## 86 · returns-kept

`crates/reef-api/src/page.rs::PageEdit::path`, param 0 `self`: does what it returns hold this param's value?

```text
   251 |     pub fn path(&self) -> &str {
>  252 |         match self {
   253 |             PageEdit::Put { page, .. } | PageEdit::Fork { page, .. } => &page.path,
   254 |             PageEdit::Remove { path, .. } | PageEdit::Flag { path, .. } => path,
   255 |         }
   256 |     }
```

## 87 · returns-kept

`central/reef-service/tests/common/knowledge_cases.rs::about`, param 1 `order`: does what it returns hold this param's value?

```text
   141 | fn about(id: &str, order: u64, said: &str) -> NodeWrite {
   142 |     let mut node = work(id, order);
   143 |     node.body = format!("# {id}\n\n{said}\n");
>  144 |     node
   145 | }
```

## 88 · returns-kept

`crates/reef/src/update.rs::stamped`, param 2 `target`: does what it returns hold this param's value?

```text
    93 | pub fn stamped(commit: Option<&str>, committed: Option<&str>, target: &str) -> Build {
    94 |     // a variable set to nothing is as good as unset
    95 |     let commit = commit
    96 |         .map(str::trim)
    97 |         .filter(|commit| !commit.is_empty())
    98 |         .map(str::to_string);
    99 |     // and a time that isn't whole seconds is no time at all
   100 |     let committed = committed.and_then(|seconds| seconds.trim().parse().ok());
>  101 |     Build {
   102 |         version: env!("CARGO_PKG_VERSION").to_string(),
   103 |         commit,
   104 |         committed,
   105 |         target: target.to_string(),
   106 |     }
   107 | }
```

## 89 · returns-kept

`spikes/x9-ties/src/docs.rs::sections`, param 0 `doc`: does what it returns hold this param's value?

```text
   108 | pub fn sections(doc: &str, text: &str) -> Vec<Section> {
   109 |     // a note is one section; its frontmatter's description is part of it
   110 |     if doc.starts_with("note:") {
   …
   155 |     }
   156 |     found.push(current);
   157 |     // an empty lead before the first heading isn't a section
   158 |     found.retain(|section| section.lines.iter().any(|line| !line.trim().is_empty()));
>  159 |     found
   160 | }
   161 | 
   …
   107 | /// * `text` - Its text
   108 | pub fn sections(doc: &str, text: &str) -> Vec<Section> {
   109 |     // a note is one section; its frontmatter's description is part of it
   110 |     if doc.starts_with("note:") {
>  111 |         return vec![Section {
   112 |             doc: doc.to_string(),
   113 |             heading: doc.to_string(),
```

## 90 · returns-kept

`crates/reef/src/test_run/libtest.rs::Tally::failures#2`, param 0 `self`: does what it returns hold this param's value?

```text
   550 |     pub fn failures(&self) -> &[FailedTest] {
>  551 |         &self.failures
   552 |     }
```

## 91 · returns-computed

`crates/reef/src/clear.rs::counts_background`, param 0 `part`: does what it returns hold this param's value?

```text
   690 | fn counts_background(part: &str) -> bool {
   691 |     // each piece a count and the kind of work it counts
   692 |     let counts = |piece: &str| {
   693 |         let words: Vec<&str> = piece.split_whitespace().collect();
   694 |         matches!(
   695 |             words.as_slice(),
   696 |             [count, "shell" | "shells" | "monitor" | "monitors"]
   697 |                 if !count.is_empty() && count.chars().all(|c| c.is_ascii_digit())
   698 |         )
   699 |     };
>  700 |     !part.is_empty() && part.split(',').all(counts)
   701 | }
```

## 92 · returns-computed

`crates/reefadm/src/commands/hosted.rs::admin_there`, param 0 `cx`: does what it returns hold this param's value?

```text
   112 | fn admin_there(
   113 |     cx: &mut Cx,
   114 |     host: &str,
   115 |     told: &Told,
   116 |     users: Option<bool>,
   117 |     admin: Option<String>,
   118 | ) -> Result<Option<Admin>> {
   119 |     // none asked for, or none needed
   120 |     if told.none || users == Some(true) {
>  121 |         return Ok(None);
   122 |     }
   123 |     let Some(name) = told.name.map(String::from).or(admin) else {
   124 |         bail!("{host} didn't say who its admin is: name the first admin with --first-admin");
   125 |     };
   126 |     let prompt = format!("{name}'s password, as reef's first admin on {host}");
   127 |     let password = first_admin::password(cx.runner, &prompt, told.password_file)?;
>  128 |     Ok(Some(Admin { name, password }))
   129 | }
```

## 93 · returns-computed

`crates/reef/src/test_run/cargo.rs::built`, param 0 `line`: does what it returns hold this param's value?

```text
   721 | pub fn built(line: &[u8], manifests: &mut Manifests) -> Option<Built> {
   722 |     // a unit built as a test, with an executable to run
   723 |     let message: Message = serde_json::from_slice(line).ok()?;
   …
   763 |         .clone()
   764 |         .unwrap_or_else(|| package_name(&message.package_id));
   765 |     let libtest = manifest.libtest(section, &target.name);
   766 |     let doc_crate = (rank == 0 && target.doctest).then(|| target.name.replace('-', "_"));
>  767 |     Some(Built {
   768 |         package,
   769 |         rank,
   …
   721 | pub fn built(line: &[u8], manifests: &mut Manifests) -> Option<Built> {
   722 |     // a unit built as a test, with an executable to run
   723 |     let message: Message = serde_json::from_slice(line).ok()?;
   724 |     if message.reason != "compiler-artifact" || !message.profile?.test {
>  725 |         return None;
   726 |     }
   727 |     let executable = message.executable?;
```

## 94 · returns-computed

`crates/reef-draw/src/boxes.rs::<tests::Code as Boxes>::count`, param 0 `self`: does what it returns hold this param's value?

```text
   497 |         fn count(&self, i: usize) -> (usize, usize) {
   498 |             let fns: Vec<usize> = self
   499 |                 .descendants(i)
   500 |                 .into_iter()
   501 |                 .filter(|&d| self.kinds[d] == "fn")
   502 |                 .collect();
   503 |             let tied = fns.iter().filter(|&&f| self.ties[f] > 0).count();
>  504 |             (tied, fns.len())
   505 |         }
```

## 95 · returns-computed

`crates/reef/src/code.rs::read_at`, param 0 `client`: does what it returns hold this param's value?

```text
   543 | async fn read_at(
   544 |     client: &Client,
   545 |     cwd: &Path,
   546 |     plan: &PlanName,
   547 |     commit: Option<&str>,
   548 | ) -> anyhow::Result<(String, Option<String>)> {
   549 |     // a commit named is read as it is
   550 |     if let Some(rev) = commit {
>  551 |         return Ok((commit_named(cwd, rev), None));
   552 |     }
   553 |     // else the plan's branch's newest
>  554 |     match client.plan_code(plan).await? {
   555 |         Some(head) => Ok((head.commit.commit.sha, Some(head.branch))),
   556 |         None => anyhow::bail!(
   557 |             "no commit is ingested on the branch plan `{plan}` follows yet: `reef code ingest` in \
   558 |              a checkout of it sends its HEAD"
   559 |         ),
   560 |     }
   561 | }
```

## 96 · returns-computed

`central/reef-service/src/api.rs::code_source`, param 2 `query`: does what it returns hold this param's value?

```text
  4041 | async fn code_source<S: Serves>(
  4042 |     State(serves): State<S>,
  4043 |     Segments(segments): Segments<CommitSegments>,
  4044 |     Params(query): Params<CodeSourceQuery>,
  4045 | ) -> Result<Json<CodeSource>, Failure> {
  4046 |     let source = serves
  4047 |         .service()
  4048 |         .code_source(
  4049 |             &segments.project,
  4050 |             &segments.commit,
  4051 |             &query.path,
  4052 |             query.name.as_deref(),
  4053 |         )
  4054 |         .await?;
> 4055 |     Ok(Json(source))
  4056 | }
```

