# reef's sample, blind

Each site's truth is one of: the link of the repo's fn it calls (an impl's method where the receiver's type is known, the trait's own fn where it is generic or `dyn`), `external`, `local` (a closure or fn value), `ctor` (a tuple struct or variant built) or `none` (not a call).

## 81. `into_owned` (method), crates/reefadm/src/exec.rs:554:61

Caller: `crates/reefadm/src/exec.rs::Real::exec`

```rust
    549             .wait_with_output()
    550             .with_context(|| format!("running `{}`", cmd.shown()))?;
    551         Ok(Output {
    552             code: output.status.code(),
    553             stdout: String::from_utf8_lossy(&output.stdout).into_owned(),
>   554             stderr: String::from_utf8_lossy(&output.stderr).into_owned(),
    555         })
    556     }
```

No fn of the repo is named `into_owned`.

## 60. `pick` (path), central/reef-service/src/store/history.rs:370:42

Caller: `central/reef-service/src/store/history.rs::spec_keys`

```rust
    365             // a description by its parts, why first
    366             "description" => {
    367                 let part = |spec: &NodeSpec, pick: Part| {
    368                     spec.description
    369                         .as_ref()
>   370                         .and_then(|text| pick(text).clone())
    371                 };
    372                 let parts: [(&str, Part); 3] = [
```

The repo's fns named `pick` (4):

- `central/reef-app/src/search.rs::Search::pick`
- `central/reef-app/src/search/tokens.rs::pick`
- `central/reef-app/src/test_runs.rs::TestRuns::pick`
- `crates/reef/src/credentials.rs::pick`

## 47. `route` (method), central/reef-app/src/server.rs:65:10

Caller: `central/reef-app/src/server.rs::router`

```rust
     60     let app = dioxus::server::router(crate::App)
     61         .route(
     62             "/reef.css",
     63             get(|| async { ([(header::CONTENT_TYPE, "text/css")], REEF_CSS) }),
     64         )
>    65         .route(
     66             "/asciinema-player.min.js",
     67             get(|| async { ([(header::CONTENT_TYPE, "text/javascript")], PLAYER_JS) }),
```

The repo's fns named `route` (2):

- `central/reef-app/src/docs.rs::Target::route`
- `crates/reef/src/note.rs::Whose::route`

## 32. `edit_queue` (method), crates/reef/src/loops.rs:516:50

Caller: `crates/reef/src/loops.rs::take`

```rust
    511     if mid || !feeding.members.is_empty() {
    512         let edit = QueueEdit::Add {
    513             node: node.clone(),
    514             at: Place::Top,
    515         };
>   516         if let Queued::NotInPlan { .. } = client.edit_queue(&project, &edit).await? {
    517             anyhow::bail!("`{node}` isn't in its plan, so it wasn't queued");
    518         }
```

The repo's fns named `edit_queue` (5):

- `central/reef-app/src/calls.rs::edit_queue`
- `central/reef-service/src/api.rs::edit_queue`
- `central/reef-service/src/service.rs::Service::edit_queue`
- `central/reef-service/src/store.rs::Store::edit_queue`
- `crates/reef/src/client.rs::Client::edit_queue`

## 31. `service` (method), central/reef-service/src/api.rs:1657:26

Caller: `central/reef-service/src/api.rs::plan_queue`

```rust
   1652     State(serves): State<S>,
   1653     Segments(segments): Segments<PlanSegments>,
   1654 ) -> Result<Json<QueueListing>, Failure> {
   1655     let plan = segments.name()?;
   1656     // the plan's entries alone, refused if it isn't listed
>  1657     let listing = serves.service().plan_queue(&plan).await?;
   1658     Ok(Json(listing))
   1659 }
```

The repo's fns named `service` (4):

- `central/reef-app/src/server.rs::service`
- `central/reef-service/src/api.rs::Serves::service`
- `central/reef-service/src/api.rs::<Arc as Serves>::service`
- `central/reef-service/src/api.rs::<Service as Serves>::service`

## 18. `put` (method), central/reef-service/tests/cli.rs:1168:8

Caller: `central/reef-service/tests/cli.rs::kinds_are_listed_then_put_from_numbered_titles`

```rust
   1163         .await?;
   1164     cx.put("c12.yml", &titled("C12", "'Item 346: Paced reads'"))
   1165         .await?;
   1166     cx.put("x17.yml", &work("X17", &[])).await?;
   1167     // and numbered by nothing, or writing a kind already
>  1168     cx.put("c13.yml", &work("C13", &[])).await?;
   1169     cx.put("o5.yml", &titled("O5", "O5 Rows\nkind: refactor"))
   1170         .await?;
```

The repo's fns named `put` (18):

- `central/reef-app/src/queue.rs::QueueActions::put`
- `central/reef-app/src/search/tokens.rs::put`
- `central/reef-service/src/api.rs::put`
- `central/reef-service/src/service.rs::Service::put`
- `central/reef-service/src/store.rs::Store::put`
- `central/reef-service/tests/cli.rs::Cx::put`
- `central/reef-service/tests/common/author_cases.rs::put`
- `central/reef-service/tests/common/history_cases.rs::put`
- `central/reef-service/tests/common/http.rs::Client::put`
- `central/reef-service/tests/common/note_cases.rs::put`
- `central/reef-service/tests/common/remove_cases.rs::put`
- `crates/reef/src/attachment.rs::put`
- `crates/reef/src/mcp.rs::Tools::put`
- `crates/reef/src/node.rs::put`
- `crates/reef/src/note.rs::put`
- `crates/reef/src/page.rs::put`
- `crates/reef/src/test_run/nextest.rs::Rows::put`
- `crates/reef/src/update.rs::put`

## 82. `trim` (method), crates/reef/src/test_run/nextest.rs:410:24

Caller: `crates/reef/src/test_run/nextest.rs::header`

```rust
    405 ///
    406 /// # Arguments
    407 ///
    408 /// * `line` - The line, as a terminal shows it
    409 fn header(line: &str) -> bool {
>   410     let trimmed = line.trim();
    411     ["stdout ─", "stderr ─", "output ─"]
    412         .iter()
```

No fn of the repo is named `trim`.

## 64. `iter` (method), central/reef-app/tests/diagram.rs:1018:17

Caller: `central/reef-app/tests/diagram.rs::a_box_draws_its_comment_badges`

```rust
   1013                 .iter()
   1014                 .filter(|badge| badge.label.contains(label))
   1015                 .collect()
   1016         };
   1017         let said = |row: &[&Found]| -> Vec<(String, String)> {
>  1018             row.iter()
   1019                 .map(|b| (b.badge.clone(), b.value.clone()))
   1020                 .collect()
```

The repo's fns named `iter` (1):

- `crates/reef-render/src/source.rs::MemSource::iter`

## 23. `next` (method), central/reef-service/tests/common/api_cases.rs:1717:28

Caller: `central/reef-service/tests/common/api_cases.rs::comment_routes_answer_with_their_status`

```rust
   1712             state: ThreadState::Resolved,
   1713             version: 2,
   1714         },
   1715     ];
   1716     for expected in expected {
>  1717         let event = events.next().await?.expect("the stream sent the write");
   1718         assert_eq!(event.event, expected.kind());
   1719         let change: Change = serde_json::from_str(&event.data)?;
```

The repo's fns named `next` (13):

- `central/reef-app/src/panes.rs::Main::next`
- `central/reef-service/src/api.rs::next`
- `central/reef-service/src/service.rs::Service::next`
- `central/reef-service/tests/common/cluster.rs::Ports::next`
- `central/reef-service/tests/common/http.rs::Events::next`
- `crates/mdbook-reef/src/next.rs::next`
- `crates/reef-api/src/paths.rs::next`
- `crates/reef-layout/src/tests.rs::Lcg::next`
- `crates/reef/src/client.rs::Client::next`
- `crates/reef/src/mcp.rs::Tools::next`
- `crates/reef/src/run/drive.rs::Claude::next`
- `crates/reef/src/task.rs::Ending::next`
- `crates/reef/src/work.rs::next`

## 68. `write_str` (method), central/reef-service/src/served.rs:54:11

Caller: `central/reef-service/src/served.rs::<NoClient as std::fmt::Display>::fmt`

```rust
     49     ///
     50     /// # Arguments
     51     ///
     52     /// * `f` - Where to say it
     53     fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
>    54         f.write_str(&self.0)
     55     }
     56 }
```

The repo's fns named `write_str` (1):

- `crates/reef-draw/src/perf.rs::<Parts as std::fmt::Write>::write_str`

## 62. `Kept::default` (path), central/reef-service/src/store/everyone.rs:156:27

Caller: `central/reef-service/src/store/everyone.rs::Store::set_everyones_preference`

```rust
    151             .await?
    152             .into_iter()
    153             .find(|row| row.project == project && row.plan == plan);
    154         let kept = match &stored {
    155             Some(row) => kept_of(row)?,
>   156             None => Kept::default(),
    157         };
    158         // set or cleared among everyone's, and a set to what it holds, or a clear of one never
```

The repo's fns named `default` (19):

- `central/reef-app/src/panes.rs::<Kept as Default>::default`
- `central/reef-service/src/conf.rs::<ShoalSettings as Default>::default`
- `central/reef-service/src/conf.rs::<SearchSettings as Default>::default`
- `central/reef-service/src/conf.rs::<ClientSettings as Default>::default`
- `central/reef-service/src/conf.rs::<RemoteSettings as Default>::default`
- `central/reef-service/src/conf.rs::<ApiSettings as Default>::default`
- `central/reef-service/src/index/analyze.rs::<Analyzer as Default>::default`
- `central/reef-service/src/index/bm25.rs::<Bm25 as Default>::default`
- `central/reef-service/src/service/throttle.rs::<Throttle as Default>::default`
- `crates/reef-draw/src/accept.rs::<Filter as Default>::default`
- `crates/reef-draw/src/kinds.rs::<KindFilter as Default>::default`
- `crates/reef-draw/src/view.rs::<Camera as Default>::default`
- `crates/reef-layout/src/level.rs::<Spacing as Default>::default`
- `crates/reef-model/src/record.rs::<Origin as Default>::default`
- `crates/reef-model/src/view.rs::<Expand as Default>::default`
- `crates/reef-render/src/docs.rs::<Sections as Default>::default`
- `crates/reef/src/conf.rs::<ClientSettings as Default>::default`
- `crates/reef/src/conf.rs::<ApiSettings as Default>::default`
- `crates/reef/src/test_run/nextest.rs::<Tally as Default>::default`

## 11. `git::run` (path), central/reef-service/tests/remote.rs:195:10

Caller: `central/reef-service/tests/remote.rs::tree_source_lists_a_directory_as_a_working_tree_would`

```rust
    190     link("design.md", "docs/link.md")?;
    191     link("guide", "docs/also")?;
    192     link("../../outside.md", "docs/out.md")?;
    193     link("missing.md", "docs/dangling.md")?;
    194     // stage it all, then add a submodule's gitlink at the commit it started from
>   195     git::run(&work, &["add", "."])?;
    196     let start = git::run(&work, &["rev-parse", "HEAD"])?;
    197     let gitlink = format!("160000,{start},docs/vendor");
```

The repo's fns named `run` (25):

- `central/reef-app/tests/timeline.rs::run`
- `central/reef-service/examples/semantic_bench.rs::run`
- `central/reef-service/src/bin/reef-serve.rs::run`
- `central/reef-service/src/service/test_runs.rs::tests::run`
- `central/reef-service/tests/common/git.rs::run`
- `central/reef-service/tests/common/test_run_store_cases.rs::run`
- `central/reef-service/tests/test_runs.rs::Tx::run`
- `crates/mdbook-reef/src/import.rs::run`
- `crates/mdbook-reef/src/preprocess.rs::<Reef as Preprocessor>::run`
- `crates/reef-api/src/test_run.rs::tests::run`
- `crates/reef/src/clear.rs::run`
- `crates/reef/src/cli.rs::run`
- `crates/reef/src/follow.rs::run`
- `crates/reef/src/run/mod.rs::run`
- `crates/reef/src/test_run/cargo.rs::Quieted::run`
- `crates/reef/src/test_run/mod.rs::run`
- `crates/reefadm/src/exec.rs::Runner::run`
- `crates/reefadm/src/exec.rs::<Real as Runner>::run`
- `crates/reefadm/src/exec.rs::<Dry as Runner>::run`
- `crates/reefadm/src/exec.rs::<Script as Runner>::run`
- `crates/reefadm/src/lib.rs::run`
- `crates/reefadm/src/remote.rs::run`
- `crates/reefadm/tests/common/mod.rs::run`
- `crates/reefadm/tests/remote.rs::run`
- `xtask/src/main.rs::run`

## 48. `unchecked_ref` (method), central/reef-app/src/canvas/dom.rs:307:71

Caller: `central/reef-app/src/canvas/dom.rs::web::later`

```rust
    302     /// * `f` - What to run
    303     pub fn later(ms: i32, f: impl FnOnce() + 'static) -> Option<i32> {
    304         // the browser frees the closure once it has run
    305         let cb = Closure::once_into_js(f);
    306         window()?
>   307             .set_timeout_with_callback_and_timeout_and_arguments_0(cb.unchecked_ref(), ms)
    308             .ok()
    309     }
```

No fn of the repo is named `unchecked_ref`.

## 20. `token` (method), central/reef-service/tests/common/api_cases.rs:4583:10

Caller: `central/reef-service/tests/common/api_cases.rs::a_token_that_doesnt_reach_its_repo_is_refused`

```rust
   4578     // a forge's repo, which takes one token
   4579     let (bare, _) = git::published(&ax.dir.join("up"), &[("README.md", "# Up\n")])?;
   4580     let forge = super::forge::Forge::serve(&bare, FORGE_TOKEN).await?;
   4581     // a wrong token registers nothing, says what git said, and leaves no clone
   4582     let wrong = NewProject::remote("up", forge.url.clone(), None)
>  4583         .token(NewToken::new("glpat-wrong-guess", None));
   4584     let (status, error): (_, ApiError) = ax.client.post(paths::PROJECTS, &wrong).await?;
   4585     assert_eq!(
```

The repo's fns named `token` (8):

- `central/reef-service/src/backend.rs::Backend::token`
- `central/reef-service/src/client.rs::<ShoalBackend as Backend>::token`
- `central/reef-service/src/memory.rs::<MemoryBackend as Backend>::token`
- `central/reef-service/src/store/users.rs::Store::token`
- `central/reef-service/tests/common/faulty.rs::<Faulty as Backend>::token`
- `crates/reef-api/src/paths.rs::token`
- `crates/reef-api/src/project.rs::NewProject::token`
- `crates/reef/src/client.rs::Client::token`

## 12. `is_reef` (path), crates/reef-render/src/markdown.rs:692:74

Caller: `crates/reef-render/src/markdown.rs::render_runs_with`

```rust
    687             events.extend(event);
    688             continue;
    689         }
    690         let ev = match ev {
    691             // a plan drawn on the doc ends the run before it, and is read whole
>   692             Event::Start(Tag::CodeBlock(CodeBlockKind::Fenced(info))) if is_reef(&info) => {
    693                 html_run(&mut runs, &mut events);
    694                 fence = Some(String::new());
```

The repo's fns named `is_reef` (1):

- `crates/reef-render/src/markdown.rs::is_reef`

## 6. `names` (path), crates/reef-render/src/extract.rs:525:45

Caller: `crates/reef-render/src/extract.rs::tests::an_anchored_entry_skips_its_table`

```rust
    520         let hs = heading_spans(md);
    521         let sec = section(md, &hs, Some("o1-first")).unwrap();
    522         // the entry's own paragraph is never taken
    523         assert!(brief_part(sec, &names(&["What it does"]), "a.md").is_none());
    524         // a row of the register table, named
>   525         let (from, html) = brief_part(sec, &names(&["What it does", "Rank"]), "a.md").unwrap();
    526         assert_eq!((from.as_str(), html.trim()), ("Rank", "<p>high</p>"));
    527         assert!(brief_part(sec, &names(&["Impact"]), "a.md").is_none());
```

The repo's fns named `names` (8):

- `central/reef-service/src/certs.rs::names`
- `central/reef-service/src/service.rs::PlanNotes::names`
- `central/reef-service/tests/cli.rs::names`
- `central/reef-service/tests/common/history_cases.rs::names`
- `crates/reef-model/src/accept.rs::Evidence::names`
- `crates/reef-model/src/queue.rs::tests::names`
- `crates/reef-render/src/extract.rs::tests::names`
- `crates/reef/src/note.rs::Whose::names`

## 43. `plan_name` (path), central/reef-app/src/calls.rs:1077:16

Caller: `central/reef-app/src/calls.rs::plan_authors`

```rust
   1072     feature = "server",
   1073     tracing::instrument(name = "calls::plan_authors", skip_all, err(Debug))
   1074 )]
   1075 pub async fn plan_authors(project: String, plan: String) -> Result<Vec<String>, ServerFnError> {
   1076     // a name that breaks the naming rule is refused before the store is read
>  1077     let plan = plan_name(project, plan)?;
   1078     crate::server::service()
   1079         .plan_authors(&plan)
```

The repo's fns named `plan_name` (1):

- `central/reef-app/src/calls.rs::plan_name`

## 58. `Kept::default` (path), crates/reefadm/src/commands/adopt.rs:327:26

Caller: `crates/reefadm/src/commands/adopt.rs::adopt`

```rust
    322             ));
    323             None
    324         }
    325     };
    326     // the install kept, then reefadm's in its place, or the install back as it was
>   327     let mut kept = Kept::default();
    328     let served = match take_over(cx, &layout, &systemd, &found, &dir, &hostname, &mut kept) {
    329         Ok(served) => served,
```

The repo's fns named `default` (19):

- `central/reef-app/src/panes.rs::<Kept as Default>::default`
- `central/reef-service/src/conf.rs::<ShoalSettings as Default>::default`
- `central/reef-service/src/conf.rs::<SearchSettings as Default>::default`
- `central/reef-service/src/conf.rs::<ClientSettings as Default>::default`
- `central/reef-service/src/conf.rs::<RemoteSettings as Default>::default`
- `central/reef-service/src/conf.rs::<ApiSettings as Default>::default`
- `central/reef-service/src/index/analyze.rs::<Analyzer as Default>::default`
- `central/reef-service/src/index/bm25.rs::<Bm25 as Default>::default`
- `central/reef-service/src/service/throttle.rs::<Throttle as Default>::default`
- `crates/reef-draw/src/accept.rs::<Filter as Default>::default`
- `crates/reef-draw/src/kinds.rs::<KindFilter as Default>::default`
- `crates/reef-draw/src/view.rs::<Camera as Default>::default`
- `crates/reef-layout/src/level.rs::<Spacing as Default>::default`
- `crates/reef-model/src/record.rs::<Origin as Default>::default`
- `crates/reef-model/src/view.rs::<Expand as Default>::default`
- `crates/reef-render/src/docs.rs::<Sections as Default>::default`
- `crates/reef/src/conf.rs::<ClientSettings as Default>::default`
- `crates/reef/src/conf.rs::<ApiSettings as Default>::default`
- `crates/reef/src/test_run/nextest.rs::<Tally as Default>::default`

## 38. `prompted_in` (macro), central/reef-service/tests/hooks.rs:1973:12

Caller: `central/reef-service/tests/hooks.rs::a_loops_session_is_named_for_the_node_it_holds`

```rust
   1968     assert_eq!(
   1969         hx.prompted_in(pane, None).await?.as_deref(),
   1970         Some("C Some work")
   1971     );
   1972     assert_eq!(
>  1973         hx.prompted_in(bare, None).await?.as_deref(),
   1974         Some("B Some work")
   1975     );
```

The repo's fns named `prompted_in` (1):

- `central/reef-service/tests/hooks.rs::Hx::prompted_in`

## 80. `unwrap_or_default` (method), crates/reef/tests/support/oracle.rs:358:34

Caller: `crates/reef/tests/support/oracle.rs::parse_header`

```rust
    353 /// * `line` - The header line
    354 fn parse_header(line: &str) -> (u32, u32, u32, u32) {
    355     // one side's `start[,len]`, the length 1 when left out
    356     let side = |text: &str| -> (u32, u32) {
    357         let mut parts = text.splitn(2, ',');
>   358         let start = parts.next().unwrap_or_default().parse().expect("a start");
    359         let len = parts.next().map_or(1, |len| len.parse().expect("a length"));
    360         (start, len)
```

No fn of the repo is named `unwrap_or_default`.

## 21. `swap_in` (method), central/reef-service/src/service/semantic.rs:441:14

Caller: `central/reef-service/src/service/semantic.rs::Service::embed_keys`

```rust
    436             done.extend(made);
    437             done.extend(taken);
    438             // swapped in only where the document still holds the text they were cut from
    439             self.swap_in(slot, &model, std::mem::take(&mut done)).await;
    440         }
>   441         self.swap_in(slot, &model, done).await;
    442         Ok(embedded)
    443     }
```

The repo's fns named `swap_in` (1):

- `central/reef-service/src/service/semantic.rs::Service::swap_in`

## 8. `git` (path), crates/reef/tests/git.rs:257:5

Caller: `crates/reef/tests/git.rs::remote_urls_match_git_remote_get_url`

```rust
    252             "add",
    253             "zeta",
    254             "ssh://git:hunter2@example.com/o/zeta.git",
    255         ],
    256     );
>   257     git(&repo, &["config", "branch.main.remote", "zeta"]);
    258     git(&repo, &["config", "branch.main.merge", "refs/heads/main"]);
    259     // each is git's own URL, its user and password left out, in the order to try them
```

The repo's fns named `git` (9):

- `central/reef-service/src/remote.rs::git`
- `central/reef-service/src/written.rs::tests::git`
- `central/reef-service/tests/common/git.rs::git`
- `crates/reef/src/git.rs::Checkout::git`
- `crates/reef/tests/claude.rs::git`
- `crates/reef/tests/git.rs::git`
- `crates/reef/tests/support/oracle.rs::git`
- `crates/reefadm/src/sources.rs::git`
- `crates/reefadm/tests/common/mod.rs::git`

## 77. `try_use_context` (path), central/reef-app/src/session.rs:245:27

Caller: `central/reef-app/src/session.rs::SessionPanel`

```rust
    240                         .iter()
    241                         .find(|session| session.live())
    242                         .map(|session| session.id.clone())
    243                 });
    244             // whether a test run on no node is live, which the panel shows in place of its hint
>   245             let testing = try_use_context::<TestRuns>()
    246                 .is_some_and(|runs| runs.on_no_node().iter().any(TestRun::live));
    247             // each session beside its loop, a runner's with its buttons and a terminal's to read
```

No fn of the repo is named `try_use_context`.

## 37. `left` (macro), central/reef-service/tests/common/test_run_cases.rs:171:46

Caller: `central/reef-service/tests/common/test_run_cases.rs::test_run_routes_answer_with_their_status`

```rust
    166     // halfway through, it counts what is done and left, and keeps the failure's end
    167     let path = paths::test_run("r-1");
    168     let (status, run): (_, TestRun) = ax.client.post(&path, &halfway()).await?;
    169     assert_eq!(status, StatusCode::OK);
    170     assert_eq!(run.state, RunState::Running);
>   171     assert_eq!((run.total(), run.done(), run.left()), (7, 4, 3));
    172     assert_eq!((run.passed(), run.failed()), (3, 1));
    173     let output = &run.failures[0].output;
```

The repo's fns named `left` (4):

- `central/reef-app/src/side/perf.rs::left`
- `central/reef-service/src/store/removing.rs::PlanRemoval::left`
- `crates/reef-api/src/test_run.rs::Binary::left`
- `crates/reef-api/src/test_run.rs::TestRun::left`

## 14. `activate` (path), crates/reefadm/src/release.rs:385:9

Caller: `crates/reefadm/src/release.rs::tests::a_release_is_staged_then_made_current`

```rust
    380                 tables: Default::default(),
    381                 build: None,
    382             },
    383         };
    384         let release = stage(&mut script, &layout, &built, &record).unwrap();
>   385         activate(&mut script, &layout, &release).unwrap();
    386         assert_eq!(release, std::path::Path::new("/opt/reef/releases/r1"));
    387         assert_eq!(
```

The repo's fns named `activate` (1):

- `crates/reefadm/src/release.rs::activate`

## 67. `map` (method), crates/reef-render/src/registers.rs:937:61

Caller: `crates/reef-render/src/registers.rs::tests::with_registers_reads_under_a_page_and_lists_nothing`

```rust
    932             .expect("a generated chapter");
    933         assert_eq!(features, page(&NodeKind::parse("feature").unwrap()));
    934         assert!(docs.headings("registers/spike.md").is_some());
    935         assert!(docs.read("registers/generic.md").is_none());
    936         // the folder lists only what the docs hold
>   937         let names: Vec<String> = docs.list(DIR).into_iter().map(|entry| entry.name).collect();
    938         assert_eq!(names, ["issue.md"]);
    939         // a book listing the issues' chapter already gets a part with the features' alone
```

The repo's fns named `map` (1):

- `crates/reef/src/import.rs::BookLinks::map`

## 30. `wide_keys` (method), central/reef-service/src/store/users.rs:325:50

Caller: `central/reef-service/src/store/users.rs::Store::remove_user`

```rust
    320             return Ok(UserDropped::LastAdmin);
    321         }
    322         // their own notes first, each one's history then the rows that name it, so a removal
    323         // killed partway leaves the user to be removed again, and a new user of the same name
    324         // never meets one (C168)
>   325         let (notes_history, notes_naming) = self.wide_keys(&NoteHome::of_user(name)).await?;
    326         self.delete_all(notes_history).await?;
    327         self.delete_all(notes_naming).await?;
```

The repo's fns named `wide_keys` (1):

- `central/reef-service/src/store/removing.rs::Store::wide_keys`

## 85. `Some` (macro), central/reef-service/tests/common/history_cases.rs:979:42

Caller: `central/reef-service/tests/common/history_cases.rs::a_plan_answers_its_last_update_and_its_nodes_done`

```rust
    974         .backend()
    975         .write_edits(Vec::new(), vec![row])
    976         .await?;
    977     // bob marks C1 and C2 done in one batch, the plan's last update
    978     let done = vec![
>   979         at_status("C1", 0, Status::Done, Some(1)),
    980         at_status("C2", 1, Status::Done, Some(1)),
    981     ];
```

No fn of the repo is named `Some`.

## 10. `perf::zoomable` (path), crates/reef-view/src/chartui.rs:207:19

Caller: `crates/reef-view/src/chartui.rs::State::pressed`

```rust
    202         let Some(t) = target(e) else { return };
    203         if t.closest(".reef-perf-legend-item, .reef-perf-reset").ok().flatten().is_some() {
    204             return;
    205         }
    206         let Some((svg, node, r, v)) = chart_at(&t) else { return };
>   207         if !perf::zoomable(self.graph(), node, &r) {
    208             return;
    209         }
```

The repo's fns named `zoomable` (2):

- `crates/reef-draw/src/perf.rs::ChartRef::zoomable`
- `crates/reef-draw/src/perf.rs::zoomable`

## 28. `stopped_in` (method), central/reef-service/tests/hooks.rs:3878:14

Caller: `central/reef-service/tests/hooks.rs::an_unplanned_node_holds_writes_back`

```rust
   3873     assert!(took.starts_with("Took `cli/docs/B`"), "{took}");
   3874     let said = hx.tool_asked(&a, pane, "Write", Some("auto")).await?;
   3875     assert!(refused_for(&said, "cli/docs/B"), "{said}");
   3876     // and once its end is acted on, the loop between nodes holds nothing back, planned or not
   3877     hx.reef(&a, &["status", "B", "done"]).await?;
>  3878     told(&hx.stopped_in(&a, Some(pane), false).await?);
   3879     assert_eq!(hx.tool_asked(&a, pane, "Write", Some("auto")).await?, "");
   3880     Ok(())
```

The repo's fns named `stopped_in` (1):

- `central/reef-service/tests/hooks.rs::Hx::stopped_in`

## 75. `is_empty` (macro), crates/reefadm/tests/upgrade.rs:487:28

Caller: `crates/reefadm/tests/upgrade.rs::uninstall_keeps_the_data_and_purge_only_the_backups`

```rust
    482     );
    483     // and no is no
    484     let mut script = deployed(old(PROJECT_ROW));
    485     script.yes = false;
    486     assert!(run(&mut script, &["uninstall"]).is_err());
>   487     assert!(script.steps().is_empty());
    488 }
```

The repo's fns named `is_empty` (4):

- `central/reef-service/src/index/bm25.rs::Bm25::is_empty`
- `central/reef-service/src/index/vectors.rs::Vectors::is_empty`
- `central/reef-service/src/store/promotion.rs::ItemSpec::is_empty`
- `crates/reef-model/src/graph.rs::Graph::is_empty`

## 13. `check_project_pages_size` (path), central/reef-service/src/store/project_page.rs:304:9

Caller: `central/reef-service/src/store/project_page.rs::Store::edit_project_page_from`

```rust
    299             .collect();
    300         if let PageEdit::Put { page, .. } = &edit {
    301             after.push(page.clone());
    302             after.sort_by(|a, b| a.path.cmp(&b.path));
    303         }
>   304         check_project_pages_size(&after)?;
    305         // judged within the project: its pages' links to the project's notes
    306         let notes = self.project_note_names(project).await?;
```

The repo's fns named `check_project_pages_size` (1):

- `central/reef-service/src/store/project_page.rs::check_project_pages_size`

## 53. `oracle::git_diff` (macro), central/reef-service/tests/cli.rs:5991:18

Caller: `central/reef-service/tests/cli.rs::a_capture_needs_no_git_binary`

```rust
   5986             ("left.txt", Modified)
   5987         ]
   5988     );
   5989     assert_eq!(
   5990         files,
>  5991         &oracle::git_diff(&repo, &revision.shas.base, &revision.shas.tree)
   5992     );
   5993     Ok(())
```

The repo's fns named `git_diff` (1):

- `crates/reef/tests/support/oracle.rs::git_diff`

## 72. `len` (macro), central/reef-service/tests/hooks.rs:1148:25

Caller: `central/reef-service/tests/hooks.rs::a_rebase_captures_once_at_its_end`

```rust
   1143     assert!(
   1144         said.starts_with("reef: updated `A`'s draft, revision 1, 2 files +2 -0\n"),
   1145         "{said}"
   1146     );
   1147     let captures = hx.captures("A").await?;
>  1148     assert_eq!(captures.len(), 3);
   1149     assert_eq!(captures[2].shas.head, head);
   1150     // the draft holds A's own changes, carried over what main brought in
```

The repo's fns named `len` (3):

- `central/reef-service/src/index/bm25.rs::Bm25::len`
- `central/reef-service/src/index/vectors.rs::Vectors::len`
- `crates/reef-model/src/graph.rs::Graph::len`

## 27. `id` (method), central/reef-service/tests/common/service_cases.rs:2442:41

Caller: `central/reef-service/tests/common/service_cases.rs::a_token_sealed_under_another_key_says_to_set_it_again`

```rust
   2437         .service
   2438         .add_remote_project("up", &forge.url, None, Some(&token), asker)
   2439         .await?;
   2440     assert!(matches!(added, AddedProject::Added(_)), "{added:?}");
   2441     sx.service.fetch("up").await?;
>  2442     let old = super::token_key(&sx.dir).id().to_string();
   2443     // restarted with the key lost, a new one is made, and the fetch says to set the token again
   2444     std::fs::remove_file(sx.dir.join("token.key"))?;
```

The repo's fns named `id` (3):

- `central/reef-service/src/seal.rs::TokenKey::id`
- `crates/reef/src/follow.rs::Follow::id`
- `crates/reef/src/git.rs::id`

## 56. `plan` (path), central/reef-app/tests/app.rs:821:13

Caller: `central/reef-app/tests/app.rs::comments_are_kept_through_server_functions`

```rust
    816             side: Side::New,
    817             line: 2,
    818         });
    819         let on_line = start_thread(
    820             project(),
>   821             plan(),
    822             "A1".into(),
    823             line.clone(),
```

The repo's fns named `plan` (21):

- `central/reef-app/src/session.rs::tests::plan`
- `central/reef-app/tests/diagram.rs::plan`
- `central/reef-service/src/api.rs::plan`
- `central/reef-service/src/backend.rs::Backend::plan`
- `central/reef-service/src/client.rs::<ShoalBackend as Backend>::plan`
- `central/reef-service/src/index/query.rs::tests::plan`
- `central/reef-service/src/memory.rs::<MemoryBackend as Backend>::plan`
- `central/reef-service/tests/common/decision_cases.rs::plan`
- `central/reef-service/tests/common/faulty.rs::<Faulty as Backend>::plan`
- `crates/reef-api/src/change.rs::Change::plan`
- `crates/reef-api/src/paths.rs::plan`
- `crates/reef-api/src/preference.rs::Scope::plan`
- `crates/reef-draw/src/accept.rs::tests::plan`
- `crates/reef-draw/src/kinds.rs::tests::plan`
- `crates/reef-model/src/queue.rs::tests::plan`
- `crates/reef/src/history.rs::plan`
- `crates/reef/src/mcp.rs::Tools::plan`
- `crates/reef/src/run/transcript.rs::tests::plan`
- `crates/reef/src/test_run/cargo.rs::plan`
- `crates/reef/src/test_run/libtest.rs::Tally::plan`
- `crates/reef/src/test_run/mod.rs::Reader::plan`

## 50. `fullscreen_element` (method), central/reef-app/src/canvas/dom.rs:241:16

Caller: `central/reef-app/src/canvas/dom.rs::web::toggle_fullscreen`

```rust
    236     /// * `el` - The element
    237     pub fn toggle_fullscreen(el: &El) {
    238         let Some(doc) = window().and_then(|w| w.document()) else {
    239             return;
    240         };
>   241         if doc.fullscreen_element().is_some() {
    242             doc.exit_fullscreen();
    243         } else {
```

No fn of the repo is named `fullscreen_element`.

## 63. `map` (method), crates/reef-model/src/kind.rs:339:16

Caller: `crates/reef-model/src/kind.rs::name_from_title`

```rust
    334         .get(..id.len())
    335         .filter(|head| !id.is_empty() && head.eq_ignore_ascii_case(id))
    336         .map(|_| &title[id.len()..])
    337         .filter(|rest| rest.is_empty() || rest.starts_with(breaks));
    338     // the rest with its breaks dropped, or the whole title when there is no rest
>   339     match rest.map(|rest| rest.trim_start_matches(breaks)) {
    340         Some(name) if !name.is_empty() => name.to_string(),
    341         _ => title.to_string(),
```

The repo's fns named `map` (1):

- `crates/reef/src/import.rs::BookLinks::map`

## 15. `git::run` (path), central/reef-service/tests/cli.rs:6281:10

Caller: `central/reef-service/tests/cli.rs::a_trailer_resolves_its_comment_and_the_link_survives_a_squash`

```rust
   6276         &["worktree", "remove", "--force", a.to_str().expect("utf-8")],
   6277     )?;
   6278     git::run(&repo, &["branch", "-q", "-D", "cli-a"])?;
   6279     git::run(&repo, &["update-ref", "-d", "refs/reef/start/docs/A"])?;
   6280     git::run(&repo, &["reflog", "expire", "--expire=now", "--all"])?;
>  6281     git::run(&repo, &["gc", "-q", "--prune=now"])?;
   6282     // the commit that answered the thread is gone from git
   6283     assert!(
```

The repo's fns named `run` (25):

- `central/reef-app/tests/timeline.rs::run`
- `central/reef-service/examples/semantic_bench.rs::run`
- `central/reef-service/src/bin/reef-serve.rs::run`
- `central/reef-service/src/service/test_runs.rs::tests::run`
- `central/reef-service/tests/common/git.rs::run`
- `central/reef-service/tests/common/test_run_store_cases.rs::run`
- `central/reef-service/tests/test_runs.rs::Tx::run`
- `crates/mdbook-reef/src/import.rs::run`
- `crates/mdbook-reef/src/preprocess.rs::<Reef as Preprocessor>::run`
- `crates/reef-api/src/test_run.rs::tests::run`
- `crates/reef/src/clear.rs::run`
- `crates/reef/src/cli.rs::run`
- `crates/reef/src/follow.rs::run`
- `crates/reef/src/run/mod.rs::run`
- `crates/reef/src/test_run/cargo.rs::Quieted::run`
- `crates/reef/src/test_run/mod.rs::run`
- `crates/reefadm/src/exec.rs::Runner::run`
- `crates/reefadm/src/exec.rs::<Real as Runner>::run`
- `crates/reefadm/src/exec.rs::<Dry as Runner>::run`
- `crates/reefadm/src/exec.rs::<Script as Runner>::run`
- `crates/reefadm/src/lib.rs::run`
- `crates/reefadm/src/remote.rs::run`
- `crates/reefadm/tests/common/mod.rs::run`
- `crates/reefadm/tests/remote.rs::run`
- `xtask/src/main.rs::run`

## 3. `halfway` (path), central/reef-service/tests/common/test_run_cases.rs:388:21

Caller: `central/reef-service/tests/common/test_run_cases.rs::ended_tests_reach_their_nodes_results`

```rust
    383         outcome,
    384     };
    385     // opened again with a test that failed, then reported with it passing and another ignored
    386     let mut open = opened("r-1", Some("central"), Some("C1"));
    387     open.state = RunState::Running;
>   388     open.binaries = halfway().binaries;
    389     open.ended = vec![ended(0, "tests::flaky", TestOutcome::Failed)];
    390     let (status, _): (_, TestRun) = ax.client.post(paths::TEST_RUNS, &open).await?;
```

The repo's fns named `halfway` (2):

- `central/reef-app/tests/test_runs.rs::halfway`
- `central/reef-service/tests/common/test_run_cases.rs::halfway`

## 76. `len` (macro), central/reef-service/tests/cli.rs:398:22

Caller: `central/reef-service/tests/cli.rs::histories_name_their_authors`

```rust
    393     // ada puts C1 and sets it in progress
    394     cx.put("c1.yaml", &work("C1", &[])).await?;
    395     cx.reef(&repo, &["status", "C1", "in-progress"]).await?;
    396     let log = cx.reef(&repo, &["node", "log", "C1"]).await?;
    397     let lines: Vec<&str> = log.lines().collect();
>   398     assert_eq!(lines.len(), 2, "{log}");
    399     assert!(lines[0].starts_with("v2 "), "{log}");
    400     assert!(
```

The repo's fns named `len` (3):

- `central/reef-service/src/index/bm25.rs::Bm25::len`
- `central/reef-service/src/index/vectors.rs::Vectors::len`
- `crates/reef-model/src/graph.rs::Graph::len`

## 26. `work_of` (method), central/reef-service/tests/hooks.rs:2674:10

Caller: `central/reef-service/tests/hooks.rs::a_comment_on_a_done_node_comes_back_as_a_round_squashed_into_its_commit`

```rust
   2669         "{took}"
   2670     );
   2671     assert!(took.contains("status: in-progress"), "{took}");
   2672     let record = hx
   2673         .client()?
>  2674         .work_of(&PlanName::new("cli", "docs")?.node("A")?)
   2675         .await?;
   2676     assert_eq!(record.map(|record| record.start.start), Some(first.clone()));
```

The repo's fns named `work_of` (4):

- `central/reef-service/src/api.rs::work_of`
- `central/reef-service/src/service/work.rs::Service::work_of`
- `central/reef-service/src/store/work.rs::Store::work_of`
- `crates/reef/src/client.rs::Client::work_of`

## 25. `join_activity` (method), central/reef-service/src/store/activity.rs:684:38

Caller: `central/reef-service/src/store/activity.rs::Store::plan_worked`

```rust
    679             }
    680         })
    681         .await?;
    682         // the nodes each entry kept before C183 added, from its edits, a few at a time
    683         let joined: Vec<Wrote> = stream::iter(untold)
>   684             .map(|(key, entry)| self.join_activity(plan, key, entry))
    685             .buffered(JOINS_AT_ONCE)
    686             .try_collect()
```

The repo's fns named `join_activity` (1):

- `central/reef-service/src/store/activity.rs::Store::join_activity`

## 65. `lines` (method), crates/reef/src/run/drive.rs:181:55

Caller: `crates/reef/src/run/drive.rs::Claude::spawn`

```rust
    176         // stdout's lines until it ends or is killed, then its exit
    177         let (kill, killed) = oneshot::channel::<()>();
    178         tokio::spawn(async move {
    179             let mut killed = killed;
    180             if let Some(stdout) = stdout {
>   181                 let mut read = BufReader::new(stdout).lines();
    182                 loop {
    183                     tokio::select! {
```

The repo's fns named `lines` (3):

- `central/reef-service/src/service/history.rs::Filled::lines`
- `crates/reef/src/export.rs::Registers::lines`
- `crates/reef/src/follow.rs::Tail::lines`

## 55. `plan` (path), central/reef-app/tests/app.rs:841:47

Caller: `central/reef-app/tests/app.rs::comments_are_kept_through_server_functions`

```rust
    836             .map_err(failed)?;
    837         assert!(
    838             matches!(replied, Commented::Added { comment: 3, .. }),
    839             "{replied:?}"
    840         );
>   841         let threads = plan_threads(project(), plan()).await.map_err(failed)?;
    842         let read: Vec<(u32, Target, usize)> = threads
    843             .iter()
```

The repo's fns named `plan` (21):

- `central/reef-app/src/session.rs::tests::plan`
- `central/reef-app/tests/diagram.rs::plan`
- `central/reef-service/src/api.rs::plan`
- `central/reef-service/src/backend.rs::Backend::plan`
- `central/reef-service/src/client.rs::<ShoalBackend as Backend>::plan`
- `central/reef-service/src/index/query.rs::tests::plan`
- `central/reef-service/src/memory.rs::<MemoryBackend as Backend>::plan`
- `central/reef-service/tests/common/decision_cases.rs::plan`
- `central/reef-service/tests/common/faulty.rs::<Faulty as Backend>::plan`
- `crates/reef-api/src/change.rs::Change::plan`
- `crates/reef-api/src/paths.rs::plan`
- `crates/reef-api/src/preference.rs::Scope::plan`
- `crates/reef-draw/src/accept.rs::tests::plan`
- `crates/reef-draw/src/kinds.rs::tests::plan`
- `crates/reef-model/src/queue.rs::tests::plan`
- `crates/reef/src/history.rs::plan`
- `crates/reef/src/mcp.rs::Tools::plan`
- `crates/reef/src/run/transcript.rs::tests::plan`
- `crates/reef/src/test_run/cargo.rs::plan`
- `crates/reef/src/test_run/libtest.rs::Tally::plan`
- `crates/reef/src/test_run/mod.rs::Reader::plan`

## 51. `name` (macro), central/reef-app/src/server.rs:94:24

Caller: `central/reef-app/src/server.rs::serve`

```rust
     89     // shoal in this process, or the external node the config names: opened once per process
     90     let service = Service::shared(&conf).await?;
     91     eprintln!(
     92         "reef-app: serving the app and reef's JSON API on {}, shoal {}",
     93         listeners.roots()?.join(" and "),
>    94         service.mode().name()
     95     );
     96     // where reef's own CA is, to trust
```

The repo's fns named `name` (12):

- `central/reef-service/src/api.rs::PlanSegments::name`
- `central/reef-service/src/api.rs::NodeSegments::name`
- `central/reef-service/src/api.rs::AttachmentSegments::name`
- `central/reef-service/src/api.rs::RevisionSegments::name`
- `central/reef-service/src/api.rs::ThreadSegments::name`
- `central/reef-service/src/client.rs::Mode::name`
- `crates/mdbook-reef/src/preprocess.rs::<Reef as Preprocessor>::name`
- `crates/reef-api/src/note.rs::NoteEdit::name`
- `crates/reef-model/src/kind.rs::NodeKind::name`
- `crates/reef/src/outline/mod.rs::Grammar::name`
- `crates/reef/src/outline/rust.rs::<Rust as Grammar>::name`
- `crates/reefadm/src/release.rs::name`

## 5. `ymd` (path), central/reef-app/src/calendar.rs:302:37

Caller: `central/reef-app/src/calendar.rs::column_labels`

```rust
    297 fn column_labels(by: CountBy, cells: &[ActivityCell]) -> Vec<(usize, String)> {
    298     // each column a label might name, in order
    299     let mut wanted: Vec<(usize, String)> = Vec::new();
    300     for (i, cell) in cells.iter().enumerate() {
    301         let (col, _) = place(by, cells, i);
>   302         let Some((_, month, day)) = ymd(&cell.day) else {
    303             continue;
    304         };
```

The repo's fns named `ymd` (1):

- `central/reef-app/src/calendar.rs::ymd`

## 41. `safe_next` (macro), central/reef-service/src/auth.rs:761:20

Caller: `central/reef-service/src/auth.rs::tests::next_is_a_path_of_this_origin`

```rust
    756 
    757     /// Only a path of this origin is followed after sign-in
    758     #[test]
    759     fn next_is_a_path_of_this_origin() {
    760         // paths of this origin, queries and all
>   761         assert_eq!(safe_next(Some("/")), "/");
    762         assert_eq!(
    763             safe_next(Some("/plans/reef/central")),
```

The repo's fns named `safe_next` (1):

- `central/reef-service/src/auth.rs::safe_next`

## 70. `join` (method), crates/reefadm/src/commands/adopt.rs:868:33

Caller: `crates/reefadm/src/commands/adopt.rs::own_word`

```rust
    863 /// * `layout` - The deployment's paths
    864 /// * `found` - The install
    865 fn own_word(runner: &mut dyn Runner, layout: &Layout, found: &Found) -> Result<Option<Schema>> {
    866     let serve = match found.kind {
    867         Kind::Serve => found.program.clone(),
>   868         Kind::App => layout.bin.join("reef-serve"),
    869     };
    870     if !exec::exists(runner, &serve, As::Me)? {
```

The repo's fns named `join` (4):

- `central/reef-service/src/store/loops.rs::Store::join`
- `crates/reef-render/src/paths.rs::join`
- `crates/reef/src/cli.rs::Drive::join`
- `crates/reef/src/worktree.rs::join`

## 49. `add_1` (method), central/reef-app/src/canvas/dom.rs:548:44

Caller: `central/reef-app/src/canvas/dom.rs::web::light`

```rust
    543             return;
    544         };
    545         if let Ok(list) = sec.query_selector_all(&format!(r#"[data-metric="{k}"]"#)) {
    546             for j in 0..list.length() {
    547                 if let Some(e) = list.item(j).and_then(|n| n.dyn_into::<El>().ok()) {
>   548                     let _ = e.class_list().add_1("reef-perf-hl");
    549                 }
    550             }
```

No fn of the repo is named `add_1`.

## 83. `is_dir` (macro), central/reef-service/tests/common/remove_cases.rs:732:18

Caller: `central/reef-service/tests/common/remove_cases.rs::a_removed_remote_project_is_listed_no_more_and_its_clone_is_gone`

```rust
    727     assert!(
    728         listed.iter().all(|project| project.name != "up"),
    729         "{listed:?}"
    730     );
    731     assert!(!ax.service.store().remotes().await?.contains_key("up"));
>   732     assert!(bare.is_dir());
    733     // a second removal finds none
    734     let (status, again) = remove(&ax, "up").await?;
```

No fn of the repo is named `is_dir`.

## 33. `key` (macro), central/reef-service/src/remote.rs:755:20

Caller: `central/reef-service/src/remote.rs::tests::urls_of_one_repo_share_a_key`

```rust
    750         assert_eq!(key("/srv/reef.git"), key("file:///srv/reef"));
    751         assert_eq!(key("/srv/reef.git").as_deref(), Some("file:/srv/reef"));
    752         assert_ne!(key("/srv/reef"), key("https://srv/reef"));
    753         // another repo on the same host, or another host, is another key
    754         assert_ne!(key("https://example.com/reef/shoal"), Some(first.clone()));
>   755         assert_ne!(key("https://example.org/reef/reef"), Some(first));
    756         // a path's case is the repo's own
    757         assert_ne!(
```

The repo's fns named `key` (14):

- `central/reef-app/src/canvas/float.rs::Handle::key`
- `central/reef-app/src/panes.rs::Kept::key`
- `central/reef-app/src/side/mod.rs::Tab::key`
- `central/reef-app/src/side/mod.rs::DiffMode::key`
- `central/reef-service/src/conf.rs::Conf::key`
- `central/reef-service/src/index/project.rs::tests::key`
- `central/reef-service/src/index/vectors.rs::tests::key`
- `central/reef-service/src/remote.rs::key`
- `crates/reef-api/src/preference.rs::key`
- `crates/reef-api/src/test_run.rs::Binary::key`
- `crates/reef-model/src/perf.rs::Metric::key`
- `crates/reef-model/src/register.rs::RegisterEntry::key`
- `crates/reef/src/conf.rs::Conf::key`
- `crates/reef/src/outline/mod.rs::key`

## 52. `contains` (macro), crates/reef-render/src/markdown.rs:857:53

Caller: `crates/reef-render/src/markdown.rs::tests::a_rust_fence_is_highlighted`

```rust
    852         assert!(html.contains("<pre><code class=\"language-rust reef-hl\">"), "{html}");
    853         assert!(html.contains("<span class=\"hl-storage hl-type hl-function hl-rust\">fn</span>"), "{html}");
    854         assert!(html.contains("hl-keyword"), "{html}");
    855         assert!(html.contains("hl-string"), "{html}");
    856         assert!(html.contains("hl-comment"), "{html}");
>   857         assert!(html.contains("&lt;b&gt;") && !html.contains("<b>"), "{html}");
    858         // a toml fence too
    859         let toml = runs_html("```toml\n[api]\naddress = \"127.0.0.1\"\n```\n");
```

The repo's fns named `contains` (1):

- `crates/reef-layout/src/lib.rs::Rect::contains`

## 19. `plan_done` (method), central/reef-service/tests/common/history_cases.rs:1027:10

Caller: `central/reef-service/tests/common/history_cases.rs::a_plan_answers_its_last_update_and_its_nodes_done`

```rust
   1022         .plan_done(&plan, now - 3 * DAY_MS..u64::MAX)
   1023         .await?;
   1024     assert_eq!(three_days, ["C1", "C4", "C3"]);
   1025     let that_day = fx
   1026         .store
>  1027         .plan_done(&plan, then - DAY_MS / 2..then + DAY_MS / 2)
   1028         .await?;
   1029     assert_eq!(that_day, ["C4"]);
```

The repo's fns named `plan_done` (1):

- `central/reef-service/src/store/activity.rs::Store::plan_done`

## 22. `node_threads` (method), central/reef-service/tests/common/comment_cases.rs:261:10

Caller: `central/reef-service/tests/common/comment_cases.rs::a_comment_and_its_reply_survive_a_restart`

```rust
    256     let threads = fx.store.threads(&fx.plan, Pending::Include).await?;
    257     let numbers: Vec<u32> = threads.iter().map(|thread| thread.number).collect();
    258     assert_eq!(numbers, [1, 2, 5]);
    259     let on_a: Vec<u32> = fx
    260         .store
>   261         .node_threads(&a, Pending::Include)
    262         .await?
    263         .iter()
```

The repo's fns named `node_threads` (4):

- `central/reef-service/src/api.rs::node_threads`
- `central/reef-service/src/service/comments.rs::Service::node_threads`
- `central/reef-service/src/store/comment.rs::Store::node_threads`
- `crates/reef/src/client.rs::Client::node_threads`

## 84. `is_err` (macro), crates/reefadm/src/backup.rs:293:76

Caller: `crates/reefadm/src/backup.rs::tests::a_backup_is_private_and_holds_every_path`

```rust
    288         );
    289         assert!(script.files[0].text.contains("cores = 2"));
    290         // an external node's data isn't reef's to back up
    291         let mut served = Served::default();
    292         served.shoal.address = vec!["127.0.0.1:12100".into()];
>   293         assert!(take(&mut script, &layout, &served, &release(), now, None).is_err());
    294         // nor is a cluster's (C52)
    295         served.shoal.address = vec!["10.0.0.1:12000".into(), "10.0.0.2:12000".into()];
```

No fn of the repo is named `is_err`.

## 17. `run` (method), crates/reefadm/src/sources.rs:228:16

Caller: `crates/reefadm/src/sources.rs::fetch_reef`

```rust
    223     reference: &str,
    224 ) -> Result<(String, Manifest)> {
    225     // the sources directory holds every checkout
    226     let dir = src.join("reef");
    227     if !crate::exec::exists(runner, src, crate::exec::As::Me)? {
>   228         runner.run(&Cmd::new("mkdir").arg("-p").arg(src))?;
    229     }
    230     let rev = checkout(
```

The repo's fns named `run` (25):

- `central/reef-app/tests/timeline.rs::run`
- `central/reef-service/examples/semantic_bench.rs::run`
- `central/reef-service/src/bin/reef-serve.rs::run`
- `central/reef-service/src/service/test_runs.rs::tests::run`
- `central/reef-service/tests/common/git.rs::run`
- `central/reef-service/tests/common/test_run_store_cases.rs::run`
- `central/reef-service/tests/test_runs.rs::Tx::run`
- `crates/mdbook-reef/src/import.rs::run`
- `crates/mdbook-reef/src/preprocess.rs::<Reef as Preprocessor>::run`
- `crates/reef-api/src/test_run.rs::tests::run`
- `crates/reef/src/clear.rs::run`
- `crates/reef/src/cli.rs::run`
- `crates/reef/src/follow.rs::run`
- `crates/reef/src/run/mod.rs::run`
- `crates/reef/src/test_run/cargo.rs::Quieted::run`
- `crates/reef/src/test_run/mod.rs::run`
- `crates/reefadm/src/exec.rs::Runner::run`
- `crates/reefadm/src/exec.rs::<Real as Runner>::run`
- `crates/reefadm/src/exec.rs::<Dry as Runner>::run`
- `crates/reefadm/src/exec.rs::<Script as Runner>::run`
- `crates/reefadm/src/lib.rs::run`
- `crates/reefadm/src/remote.rs::run`
- `crates/reefadm/tests/common/mod.rs::run`
- `crates/reefadm/tests/remote.rs::run`
- `xtask/src/main.rs::run`

## 79. `Some` (path), central/reef-app/src/calendar.rs:309:64

Caller: `central/reef-app/src/calendar.rs::column_labels`

```rust
    304         };
    305         let name = match by {
    306             // the month of each week's first day, where it differs from the week before's
    307             CountBy::Day => MONTHS[month - 1].to_string(),
    308             // each Monday's date, at its first hour
>   309             CountBy::Hour if cell.weekday == 1 && cell.hour == Some(0) => {
    310                 format!("{day} {}", MONTHS[month - 1])
    311             }
```

No fn of the repo is named `Some`.

## 16. `recover` (path), central/reef-service/src/bin/reef-serve.rs:150:31

Caller: `central/reef-service/src/bin/reef-serve.rs::main`

```rust
    145     let done = match args.command {
    146         Command::Serve => runtime.block_on(run(args.conf)),
    147         Command::Recover {
    148             name,
    149             password_file,
>   150         } => runtime.block_on(recover(args.conf, &name, password_file.as_deref())),
    151         Command::Initialize { nodes } => runtime.block_on(initialize(args.conf, nodes)),
    152         // printed above, before the runtime started
```

The repo's fns named `recover` (3):

- `central/reef-service/src/bin/reef-serve.rs::recover`
- `central/reef-service/src/store.rs::Store::recover`
- `crates/reefadm/src/commands/recover.rs::recover`

## 40. `summed_up` (macro), crates/reef/src/cli.rs:6173:13

Caller: `crates/reef/src/cli.rs::tests::plan_ls_long_sums_up_each_plan`

```rust
   6168         assert_eq!(
   6169             listed(&project, &busy.plan),
   6170             "revision 1, reads its project's working tree, listed by ada"
   6171         );
   6172         assert_eq!(
>  6173             summed_up(&busy),
   6174             vec![
   6175                 "active, testing, 7 of 12 nodes done, 2 in the last 24 hours, updated \
```

The repo's fns named `summed_up` (2):

- `central/reef-service/tests/common/summary_cases.rs::summed_up`
- `crates/reef/src/cli.rs::summed_up`

## 74. `contains` (macro), central/reef-service/tests/common/service_cases.rs:2501:14

Caller: `central/reef-service/tests/common/service_cases.rs::a_token_sealed_under_another_key_says_to_set_it_again`

```rust
   2496         .fetch("up")
   2497         .await
   2498         .expect_err("a changed token was opened");
   2499     let said = format!("{failed:#}");
   2500     assert!(
>  2501         said.contains(&format!("doesn't open under key {new}")),
   2502         "{said}"
   2503     );
```

The repo's fns named `contains` (1):

- `crates/reef-layout/src/lib.rs::Rect::contains`

## 73. `map` (macro), central/reef-app/src/queue.rs:1520:26

Caller: `central/reef-app/src/queue.rs::tests::a_nodes_needs_are_asked_about`

```rust
   1515                 group: false,
   1516                 needs: needs(&["R1", "R3", "RG1"]),
   1517                 with: QueueEdit::AddAll {
   1518                     nodes: ["R1", "R3", "RG1", "R4"]
   1519                         .iter()
>  1520                         .map(|id| named(id))
   1521                         .collect(),
   1522                     at: Place::Bottom
```

The repo's fns named `map` (1):

- `crates/reef/src/import.rs::BookLinks::map`

## 71. `as_str` (macro), central/reef-service/src/store/counts.rs:513:28

Caller: `central/reef-service/src/store/counts.rs::tests::the_default_windows_end_today_in_the_zone`

```rust
    508             tz: tz.map(str::to_string),
    509             ..CountsQuery::default()
    510         };
    511         // by day in UTC: today a Sunday, so 52 weeks and a day, from a Sunday
    512         let utc = Window::new(&by_day(None), now)?.into_counts(now);
>   513         assert_eq!((utc.tz.as_str(), utc.by), ("UTC", CountBy::Day));
    514         assert_eq!(
    515             (utc.from.as_str(), utc.to.as_str()),
```

The repo's fns named `as_str` (22):

- `central/reef-app/src/search/tokens.rs::Key::as_str`
- `crates/reef-api/src/comment.rs::ThreadState::as_str`
- `crates/reef-api/src/comment.rs::Writer::as_str`
- `crates/reef-api/src/comment.rs::ReviewState::as_str`
- `crates/reef-api/src/history.rs::CountBy::as_str`
- `crates/reef-api/src/loops.rs::LoopState::as_str`
- `crates/reef-api/src/note.rs::NoteScope::as_str`
- `crates/reef-api/src/page.rs::PageScope::as_str`
- `crates/reef-api/src/promotion.rs::PromotionKind::as_str`
- `crates/reef-api/src/promotion.rs::ListedAs::as_str`
- `crates/reef-api/src/promotion.rs::PromotionState::as_str`
- `crates/reef-api/src/search.rs::Within::as_str`
- `crates/reef-api/src/test_result.rs::TestOutcome::as_str`
- `crates/reef-model/src/accept.rs::Kind::as_str`
- `crates/reef-model/src/accept.rs::Met::as_str`
- `crates/reef-model/src/attachment.rs::AttachmentKind::as_str`
- `crates/reef-model/src/kind.rs::NodeKind::as_str`
- `crates/reef-model/src/note.rs::NoteType::as_str`
- `crates/reef-model/src/note.rs::LinkChange::as_str`
- `crates/reef-model/src/queue.rs::EntryState::as_str`
- `crates/reef-model/src/spec.rs::Status::as_str`
- `crates/reef/src/background.rs::TaskKind::as_str`

## 57. `spawn` (path), central/reef-app/src/explorer.rs:464:13

Caller: `central/reef-app/src/explorer.rs::PlanRow`

```rust
    459     let remove = {
    460         let name = info.name.clone();
    461         move |_| {
    462             let name = name.clone();
    463             confirming.set(false);
>   464             spawn(async move {
    465                 // the row goes once the stream says the plan went, so only a miss is said
    466                 let removed = calls::remove_plan(name.project.clone(), name.plan.clone()).await;
```

The repo's fns named `spawn` (6):

- `central/reef-service/tests/common/cluster.rs::Member::spawn`
- `crates/reef/src/clear.rs::spawn`
- `crates/reef/src/follow.rs::spawn`
- `crates/reef/src/run/drive.rs::Claude::spawn`
- `crates/reef/src/test_run/mod.rs::Cargo::spawn`
- `crates/reef/src/update.rs::spawn`

## 42. `work` (macro), central/reef-service/tests/common/service_cases.rs:1764:22

Caller: `central/reef-service/tests/common/service_cases.rs::a_plans_book_ends_with_its_notes`

```rust
   1759     use reef_api::{NoteEdit, NoteEdited};
   1760     use reef_service::WideOf;
   1761     let put = |note, read| NoteEdit::Put { note, read };
   1762     let nobody = Asker::default();
   1763     // a root, and a feature for a register before the notes
>  1764     let nodes = vec![work("R", 0), kinded(work("C2", 1), "feature")];
   1765     let answer = sx
   1766         .service
```

The repo's fns named `work` (19):

- `central/reef-app/tests/timeline.rs::work`
- `central/reef-service/src/api.rs::work`
- `central/reef-service/src/backend.rs::Backend::work`
- `central/reef-service/src/client.rs::<ShoalBackend as Backend>::work`
- `central/reef-service/src/memory.rs::<MemoryBackend as Backend>::work`
- `central/reef-service/src/service.rs::tests::work`
- `central/reef-service/src/service/work.rs::Service::work`
- `central/reef-service/src/store/work.rs::Store::work`
- `central/reef-service/tests/cli.rs::work`
- `central/reef-service/tests/common/api_cases.rs::work`
- `central/reef-service/tests/common/author_cases.rs::work`
- `central/reef-service/tests/common/faulty.rs::<Faulty as Backend>::work`
- `central/reef-service/tests/common/mod.rs::work`
- `central/reef-service/tests/common/sign_in_cases.rs::work`
- `central/reef-service/tests/hooks.rs::work`
- `crates/reef-api/src/paths.rs::work`
- `crates/reef/src/client.rs::Client::work`
- `crates/reef/src/start.rs::work`
- `crates/reef/src/test_run/mod.rs::work`

## 44. `Ok` (path), central/reef-app/src/server.rs:120:5

Caller: `central/reef-app/src/server.rs::serve`

```rust
    115         served = serving => served?,
    116         () = service.follow_remotes() => {}
    117         // and loading the model, then embedding each project's documents as they change (C178)
    118         () = service.search_by_meaning(&conf.search, |line| eprintln!("reef-app: {line}")) => {}
    119     }
>   120     Ok(())
    121 }
    122 
```

No fn of the repo is named `Ok`.

## 24. `read_transcript` (method), crates/reef/src/follow.rs:814:14

Caller: `crates/reef/src/follow.rs::run_until`

```rust
    809             }
    810         }
    811     };
    812     // the rest of the transcript, a new session that said nothing yet, why it ended, and
    813     // central reef told
>   814     follower.read_transcript();
    815     follower.note_session();
    816     follower.relay.push(Entry {
```

The repo's fns named `read_transcript` (1):

- `crates/reef/src/follow.rs::Follower::read_transcript`

## 35. `encode` (macro), crates/reef-api/src/paths.rs:611:39

Caller: `crates/reef-api/src/paths.rs::branches`

```rust
    606 ///
    607 /// # Arguments
    608 ///
    609 /// * `project` - The project's name
    610 pub fn branches(project: &str) -> String {
>   611     format!("{PROJECTS}/{}/branches", encode(project))
    612 }
    613 
```

The repo's fns named `encode` (1):

- `crates/reef-api/src/paths.rs::encode`

## 1. `Window::new` (path), central/reef-service/src/store/counts.rs:533:29

Caller: `central/reef-service/src/store/counts.rs::tests::the_default_windows_end_today_in_the_zone`

```rust
    528         // by hour: 28 days ending today, each 24 hours in order
    529         let hourly = CountsQuery {
    530             by: Some(CountBy::Hour),
    531             ..CountsQuery::default()
    532         };
>   533         let hours = Window::new(&hourly, now)?.into_counts(now);
    534         assert_eq!(
    535             (hours.from.as_str(), hours.to.as_str()),
```

The repo's fns named `new` (64):

- `central/reef-app/src/canvas/dom.rs::web::Measure::new`
- `central/reef-app/src/canvas/dom.rs::server::Measure::new`
- `central/reef-service/src/api.rs::Failure::new`
- `central/reef-service/src/backend.rs::RevisionKey::new`
- `central/reef-service/src/index/bm25.rs::Bm25::new`
- `central/reef-service/src/index/vectors.rs::Vectors::new`
- `central/reef-service/src/memory.rs::MemoryBackend::new`
- `central/reef-service/src/service.rs::Service::new`
- `central/reef-service/src/service.rs::PlanNotes::new`
- `central/reef-service/src/service/throttle.rs::Counts::new`
- `central/reef-service/src/store.rs::Store::new`
- `central/reef-service/src/store/activity.rs::Told::new`
- `central/reef-service/src/store/counts.rs::Window::new`
- `central/reef-service/src/tls.rs::TlsListener::new`
- `central/reef-service/tests/cli.rs::Cx::new`
- `central/reef-service/tests/common/faulty.rs::Faulty::new`
- `central/reef-service/tests/common/http.rs::Client::new`
- `central/reef-service/tests/common/http.rs::Events::new`
- `central/reef-service/tests/common/service_cases.rs::new`
- `central/reef-service/tests/hooks.rs::Hx::new`
- `central/reef-service/tests/sessions.rs::Sx::new`
- `central/reef-service/tests/sessions.rs::Terminal::new`
- `central/reef-service/tests/test_runs.rs::Tx::new`
- `crates/reef-api/src/error.rs::ApiError::new`
- `crates/reef-api/src/grep.rs::GrepQuery::new`
- and 39 more

## 34. `item` (macro), crates/reef-api/src/outline.rs:769:13

Caller: `crates/reef-api/src/outline.rs::tests::scaler`

```rust
    764                 Some(("Scaler", ItemKind::Struct)),
    765                 1,
    766                 Some((2, 4)),
    767                 Some((3, 5)),
    768             ),
>   769             item(
    770                 ItemKind::Fn,
    771                 "stop",
```

The repo's fns named `item` (2):

- `central/reef-app/tests/outline.rs::item`
- `crates/reef-api/src/outline.rs::tests::item`

## 46. `crate::server::service` (path), central/reef-app/src/calls.rs:584:20

Caller: `central/reef-app/src/calls.rs::chapter`

```rust
    579     // a name that breaks the naming rule is refused before the store is read
    580     let name = plan_name(project, plan)?;
    581     // read as the caller, whose own notes have pages too (C173)
    582     let caller = caller();
    583     let user = caller.user.as_ref().map(|user| user.name.as_str());
>   584     crate::server::service()
    585         .chapter(&name, &path, user)
    586         .await
```

The repo's fns named `service` (4):

- `central/reef-app/src/server.rs::service`
- `central/reef-service/src/api.rs::Serves::service`
- `central/reef-service/src/api.rs::<Arc as Serves>::service`
- `central/reef-service/src/api.rs::<Service as Serves>::service`

## 4. `git::worktree` (path), central/reef-service/tests/hooks.rs:2278:18

Caller: `central/reef-service/tests/hooks.rs::a_blocked_member_let_go_of_keeps_its_worktree`

```rust
   2273     let hx = Hx::new("release-blocked", &["A", "B"]).await?;
   2274     committed(&hx.repo, "base.txt", "base\n", "base").await?;
   2275     // a loop two wide takes A with B beside it, and B's session gets its worktree
   2276     let lead = "zellij:work:3";
   2277     let member = "zellij:work:7";
>  2278     let a = git::worktree(&hx.repo, &hx.ax.dir.join("cli-a"))?;
   2279     hx.started_wide(&a, lead, 2, true).await?;
   2280     hx.taken_in(&a, lead).await?;
```

The repo's fns named `worktree` (1):

- `central/reef-service/tests/common/git.rs::worktree`

## 39. `moved` (macro), crates/reef-render/src/paths.rs:358:20

Caller: `crates/reef-render/src/paths.rs::tests::moved_links_lead_where_they_did`

```rust
    353         // what leads the same place from anywhere is left as written, a node named by its id too
    354         for link in ["https://x.org/a.md", "mailto:a@b.org", "/abs.md", "data:x", "node:C28#x"] {
    355             assert_eq!(moved(file, "", link), None, "{link}");
    356         }
    357         // from the root, a heading of no file is left as written, and the directory itself is `.`
>   358         assert_eq!(moved("", "out/src", "#x"), None);
    359         assert_eq!(moved("", "out/src", "out/src").as_deref(), Some("."));
    360         // moved into another file and back to the root, each link is as it was rooted
```

The repo's fns named `moved` (3):

- `crates/reef-render/src/paths.rs::moved`
- `crates/reef-view/src/chartui.rs::State::moved`
- `crates/reef/src/clear.rs::Watch::moved`

## 36. `names` (macro), crates/reef-render/src/extract.rs:527:34

Caller: `crates/reef-render/src/extract.rs::tests::an_anchored_entry_skips_its_table`

```rust
    522         // the entry's own paragraph is never taken
    523         assert!(brief_part(sec, &names(&["What it does"]), "a.md").is_none());
    524         // a row of the register table, named
    525         let (from, html) = brief_part(sec, &names(&["What it does", "Rank"]), "a.md").unwrap();
    526         assert_eq!((from.as_str(), html.trim()), ("Rank", "<p>high</p>"));
>   527         assert!(brief_part(sec, &names(&["Impact"]), "a.md").is_none());
    528         assert!(design(sec, &names(&["Design choices"]), "a.md").is_none());
    529         assert!(section(md, &hs, Some("nope")).is_none());
```

The repo's fns named `names` (8):

- `central/reef-service/src/certs.rs::names`
- `central/reef-service/src/service.rs::PlanNotes::names`
- `central/reef-service/tests/cli.rs::names`
- `central/reef-service/tests/common/history_cases.rs::names`
- `crates/reef-model/src/accept.rs::Evidence::names`
- `crates/reef-model/src/queue.rs::tests::names`
- `crates/reef-render/src/extract.rs::tests::names`
- `crates/reef/src/note.rs::Whose::names`

## 9. `paths::test_run` (path), central/reef-service/tests/common/summary_cases.rs:191:59

Caller: `central/reef-service/tests/common/summary_cases.rs::report`

```rust
    186         state,
    187         binaries: Vec::new(),
    188         failures: Vec::new(),
    189         ended: Vec::new(),
    190     };
>   191     let (status, run): (_, TestRun) = client.post(&paths::test_run(id), &report).await?;
    192     anyhow::ensure!(
    193         status == StatusCode::OK,
```

The repo's fns named `test_run` (5):

- `central/reef-app/src/calls.rs::test_run`
- `central/reef-service/src/api.rs::test_run`
- `central/reef-service/src/service/test_runs.rs::Service::test_run`
- `crates/reef-api/src/paths.rs::test_run`
- `crates/reef/src/client.rs::Client::test_run`

## 69. `len` (method), crates/reef-model/tests/round_trip.rs:44:37

Caller: `crates/reef-model/tests/round_trip.rs::every_book_node_round_trips`

```rust
     39             let yaml = spec.to_yaml();
     40             let back = NodeSpec::from_yaml(&yaml).unwrap_or_else(|e| panic!("{}: {e:?}\n{yaml}", path.display()));
     41             assert_eq!(back, spec, "{}:\n{yaml}", path.display());
     42             // and printing it again gives the same text
     43             assert_eq!(back.to_yaml(), yaml, "{}", path.display());
>    44             specs += 1 + spec.nodes.len();
     45         }
     46     }
```

The repo's fns named `len` (3):

- `central/reef-service/src/index/bm25.rs::Bm25::len`
- `central/reef-service/src/index/vectors.rs::Vectors::len`
- `crates/reef-model/src/graph.rs::Graph::len`

## 29. `reef` (method), central/reef-app/tests/app.rs:485:12

Caller: `central/reef-app/tests/app.rs::the_queue_moves_an_entry_with_one_row`

```rust
    480         std::fs::write(
    481             &file,
    482             "id: B1\ntitle: \"B1 The second of first\"\ndescription:\n  why: \"first has one node.\"\n  what: \"first has two.\"\n",
    483         )?;
    484         let file = file.to_str().expect("the file is a utf-8 path");
>   485         fx.reef(&repo, &["node", "put", file, "--plan", "first"])
    486             .await?;
    487         for node in ["queued/first/A1", "queued/second/A1", "queued/first/B1"] {
```

The repo's fns named `reef` (5):

- `central/reef-app/tests/app.rs::Fx::reef`
- `central/reef-service/tests/cli.rs::Cx::reef`
- `central/reef-service/tests/hooks.rs::Hx::reef`
- `central/reef-service/tests/sessions.rs::reef`
- `central/reef-service/tests/test_runs.rs::Tx::reef`

## 7. `hit` (path), central/reef-service/src/index/query.rs:260:28

Caller: `central/reef-service/src/index/query.rs::fused`

```rust
    255     fuse(&[&words, &meaning], K, filter.wanted.limit)
    256         .into_iter()
    257         .filter_map(|((scope, link), score)| {
    258             index
    259                 .document(scope, link)
>   260                 .map(|doc| hit(index, doc, score, &terms))
    261         })
    262         .collect()
```

The repo's fns named `hit` (1):

- `central/reef-service/src/index/query.rs::hit`

## 54. `contains` (macro), crates/reef-render/src/markdown.rs:857:22

Caller: `crates/reef-render/src/markdown.rs::tests::a_rust_fence_is_highlighted`

```rust
    852         assert!(html.contains("<pre><code class=\"language-rust reef-hl\">"), "{html}");
    853         assert!(html.contains("<span class=\"hl-storage hl-type hl-function hl-rust\">fn</span>"), "{html}");
    854         assert!(html.contains("hl-keyword"), "{html}");
    855         assert!(html.contains("hl-string"), "{html}");
    856         assert!(html.contains("hl-comment"), "{html}");
>   857         assert!(html.contains("&lt;b&gt;") && !html.contains("<b>"), "{html}");
    858         // a toml fence too
    859         let toml = runs_html("```toml\n[api]\naddress = \"127.0.0.1\"\n```\n");
```

The repo's fns named `contains` (1):

- `crates/reef-layout/src/lib.rs::Rect::contains`

## 59. `edit` (path), crates/reef-api/src/search.rs:379:13

Caller: `crates/reef-api/src/search.rs::tests::a_query_is_checked`

```rust
    374         assert_eq!(wanted.node_kind.unwrap().as_str(), "issue");
    375         assert_eq!(wanted.status, Some(Status::Done));
    376         // no word, an unknown kind or type, a node's filter with a note's, and a limit too big
    377         let refused = |edit: fn(&mut SearchQuery)| {
    378             let mut query = SearchQuery::new("index");
>   379             edit(&mut query);
    380             query.checked().unwrap_err()
    381         };
```

The repo's fns named `edit` (3):

- `central/reef-app/src/queue.rs::Queue::edit`
- `central/reef-app/src/queue.rs::Drag::edit`
- `central/reef-app/tests/timeline.rs::edit`

## 45. `plan_name` (path), central/reef-app/src/calls.rs:818:9

Caller: `central/reef-app/src/calls.rs::grep`

```rust
    813     plan: Option<String>,
    814     query: GrepQuery,
    815 ) -> Result<GrepMatches, ServerFnError> {
    816     // a name that breaks the naming rule is refused before the index is read
    817     if let Some(plan) = &plan {
>   818         plan_name(project.clone(), plan.clone())?;
    819     }
    820     // matched as the caller, whose own notes alone are read
```

The repo's fns named `plan_name` (1):

- `central/reef-app/src/calls.rs::plan_name`

## 66. `remove` (method), crates/reef-draw/src/web/zoom.rs:260:16

Caller: `crates/reef-draw/src/web/zoom.rs::close`

```rust
    255 /// Closes the open pop-up, giving the focus back to what had it
    256 fn close() {
    257     let Some(open) = OPEN.with(|open| open.borrow_mut().take()) else {
    258         return;
    259     };
>   260     open.popup.remove();
    261     // the focus back where it was, if that is still on the page
    262     if let Some(focused) = open.focused
```

The repo's fns named `remove` (3):

- `central/reef-service/src/index/vectors.rs::Vectors::remove`
- `central/reef-service/src/service/remotes.rs::remove`
- `central/reef-service/tests/common/remove_cases.rs::remove`

## 61. `plan` (path), central/reef-app/tests/app.rs:876:41

Caller: `central/reef-app/tests/app.rs::comments_are_kept_through_server_functions`

```rust
    871         let Commented::Added { thread, comment } = pending else {
    872             anyhow::bail!("the review's thread wasn't kept: {pending:?}");
    873         };
    874         assert!(thread.pending && thread.comments[0].review.is_some());
    875         assert_eq!(comment, 5);
>   876         let added = reply_to(project(), plan(), 5, "And this.".into(), true)
    877             .await
    878             .map_err(failed)?;
```

The repo's fns named `plan` (21):

- `central/reef-app/src/session.rs::tests::plan`
- `central/reef-app/tests/diagram.rs::plan`
- `central/reef-service/src/api.rs::plan`
- `central/reef-service/src/backend.rs::Backend::plan`
- `central/reef-service/src/client.rs::<ShoalBackend as Backend>::plan`
- `central/reef-service/src/index/query.rs::tests::plan`
- `central/reef-service/src/memory.rs::<MemoryBackend as Backend>::plan`
- `central/reef-service/tests/common/decision_cases.rs::plan`
- `central/reef-service/tests/common/faulty.rs::<Faulty as Backend>::plan`
- `crates/reef-api/src/change.rs::Change::plan`
- `crates/reef-api/src/paths.rs::plan`
- `crates/reef-api/src/preference.rs::Scope::plan`
- `crates/reef-draw/src/accept.rs::tests::plan`
- `crates/reef-draw/src/kinds.rs::tests::plan`
- `crates/reef-model/src/queue.rs::tests::plan`
- `crates/reef/src/history.rs::plan`
- `crates/reef/src/mcp.rs::Tools::plan`
- `crates/reef/src/run/transcript.rs::tests::plan`
- `crates/reef/src/test_run/cargo.rs::plan`
- `crates/reef/src/test_run/libtest.rs::Tally::plan`
- `crates/reef/src/test_run/mod.rs::Reader::plan`

## 2. `sort_key` (path), central/reef-service/src/store/revision.rs:152:20

Caller: `central/reef-service/src/store/revision.rs::Store::node_revision`

```rust
    147         node: &NodeName,
    148         number: u32,
    149     ) -> anyhow::Result<Option<Revision>> {
    150         // the one row under the revision's key
    151         let key = node_key(node);
>   152         let sort = sort_key(number);
    153         let rows = self
    154             .backend
```

The repo's fns named `sort_key` (2):

- `central/reef-service/src/store/comment.rs::sort_key`
- `central/reef-service/src/store/revision.rs::sort_key`

## 78. `std::process::exit` (path), crates/mdbook-reef/src/main.rs:76:27

Caller: `crates/mdbook-reef/src/main.rs::main`

```rust
     71                 install::write_skill(&dir)
     72             }
     73         }
     74         Some(Command::Check { dir, quiet }) => {
     75             let n = check::check(&dir, quiet)?;
>    76             std::process::exit(if n == 0 { 0 } else { 1 })
     77         }
     78         Some(Command::Next { dir }) => next::next(&dir),
```

No fn of the repo is named `exit`.

