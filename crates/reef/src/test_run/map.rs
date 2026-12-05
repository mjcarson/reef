//! `reef test --map`: the suite run by cargo-nextest under coverage, and the items each test
//! ran kept in central reef at the commit it ran at (C196)
//!
//! ```text
//! reef test --map [ARGS]...   # cargo nextest run [ARGS]..., each test's items kept
//! ```
//!
//! - **The toolchain's llvm-tools first.** `llvm-profdata` and `llvm-cov` come from the
//!   toolchain's `llvm-tools` component, whose LLVM is the one rustc writes profiles for. Without
//!   them it says what to install and runs nothing.
//! - **The repo's own crates are instrumented,** through a rustc wrapper that adds
//!   `-C instrument-coverage` to each crate whose manifest is in the checkout, never a build
//!   script or a proc-macro. `RUSTFLAGS` would have replaced the flags a config gives, as
//!   central's `-Ctarget-cpu=native`, and instrumented every dependency too.
//! - **Built apart.** The build goes to `<target>/reef-map/target`, since cargo's fingerprint
//!   never sees a rustc wrapper, so a plain build never reuses an instrumented one.
//! - **A profile for each test.** nextest runs each test through a target runner that points
//!   `LLVM_PROFILE_FILE` at a directory of the test's own, so each of its processes writes
//!   there, one file a binary, and names its binaries beside them. What the test itself sees is
//!   otherwise as it was.
//! - **Merged as each test ends** into a sparse text profile, which names only the functions
//!   that ran, so the raw profiles never pile up.
//! - **Matched to items once a binary.** One `llvm-cov export` of each binary places each
//!   function by its first code region, in the innermost item whose span holds it, as the
//!   worktree's files read; a test's items are the functions its profile names.
//! - **Kept at HEAD,** marked dirty where the worktree holds changes HEAD lacks, with the
//!   branch and the run, by `PUT` to central reef, which lets go of the branch's last map.

use reef_api::code::{COVERAGE_VERSION, CodeItem, CoverageMap, CoveredItem, TestCoverage};
use reef_api::test_result::{NamedTest, TestOutcome, TestResult};
use serde::Deserialize;
use std::collections::{BTreeSet, HashMap, HashSet};
use std::ffi::{OsStr, OsString};
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;
use tokio::sync::Semaphore;
use tokio::task::JoinSet;

use super::cargo::{self, Args};
use super::{Shared, Tests};
use crate::client::Client;
use crate::conf::Conf;
use crate::git::Checkout;
use crate::outline::grammar_for;

/// The directory under the target directory a map keeps its build, scripts and profiles in
const MAP_DIR: &str = "reef-map";

/// What each test's merged profile is named, in its directory
const RAN: &str = "ran.proftext";

/// What the file naming each test's binaries is named, in its directory
const OBJECTS: &str = "objects";

/// How often the tests that ended are looked for, to merge their profiles
const POLL: Duration = Duration::from_millis(500);

/// The kind llvm-cov gives a region of code that ran or could have, rather than an expansion,
/// a skipped region, a gap or a branch
const CODE_REGION: u64 = 0;

/// The tools a map needs: the toolchain's `llvm-profdata` and `llvm-cov`
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Tools {
    /// `llvm-profdata`, which merges profiles
    pub profdata: PathBuf,
    /// `llvm-cov`, which exports a binary's regions
    pub cov: PathBuf,
}

impl Tools {
    /// Finds the tools in a directory, or in the toolchain's own, else says what to install
    ///
    /// # Arguments
    ///
    /// * `toolchain` - The `+toolchain` the command line names, if any
    /// * `dir` - A directory to look in rather than the toolchain's
    pub async fn find(toolchain: Option<&OsStr>, dir: Option<&Path>) -> anyhow::Result<Tools> {
        // the directory named, else the toolchain's `lib/rustlib/<host>/bin`
        let dir = match dir {
            Some(dir) => dir.to_path_buf(),
            None => toolchain_bin(toolchain).await?,
        };
        Tools::in_dir(&dir, toolchain)
    }

    /// The tools in a directory, else an error saying how to install them
    ///
    /// # Arguments
    ///
    /// * `dir` - The directory
    /// * `toolchain` - The `+toolchain` the command line names, if any
    pub fn in_dir(dir: &Path, toolchain: Option<&OsStr>) -> anyhow::Result<Tools> {
        let tools = Tools {
            profdata: dir.join("llvm-profdata"),
            cov: dir.join("llvm-cov"),
        };
        // each named where it is missing, with the component that brings both
        let missing: Vec<&str> = [(&tools.profdata, "llvm-profdata"), (&tools.cov, "llvm-cov")]
            .into_iter()
            .filter(|(path, _)| !path.is_file())
            .map(|(_, name)| name)
            .collect();
        if missing.is_empty() {
            return Ok(tools);
        }
        let named = toolchain
            .map(|toolchain| {
                let toolchain = toolchain.to_string_lossy();
                format!(" --toolchain {}", toolchain.trim_start_matches('+'))
            })
            .unwrap_or_default();
        anyhow::bail!(
            "`reef test --map` needs llvm-profdata and llvm-cov from the toolchain's llvm-tools, \
             and {} has no {}: install them with `rustup component add llvm-tools{named}`",
            dir.display(),
            missing.join(" or ")
        )
    }
}

/// The directory a toolchain's llvm-tools are in: its sysroot's `lib/rustlib/<host>/bin`
///
/// # Arguments
///
/// * `toolchain` - The `+toolchain` the command line names, if any
async fn toolchain_bin(toolchain: Option<&OsStr>) -> anyhow::Result<PathBuf> {
    // the sysroot and the host, each as rustc says
    let sysroot = rustc(toolchain, &["--print", "sysroot"]).await?;
    let version = rustc(toolchain, &["-vV"]).await?;
    let host = version
        .lines()
        .find_map(|line| line.strip_prefix("host: "))
        .ok_or_else(|| anyhow::anyhow!("`rustc -vV` names no host: {version}"))?;
    Ok(Path::new(sysroot.trim())
        .join("lib/rustlib")
        .join(host.trim())
        .join("bin"))
}

/// What rustc prints for some arguments, through the toolchain named
///
/// # Arguments
///
/// * `toolchain` - The `+toolchain` the command line names, if any
/// * `args` - rustc's arguments
async fn rustc(toolchain: Option<&OsStr>, args: &[&str]) -> anyhow::Result<String> {
    // rustup's rustc takes the toolchain first, as cargo does
    let mut command = tokio::process::Command::new("rustc");
    command.args(toolchain).args(args);
    let output = command
        .output()
        .await
        .map_err(|error| anyhow::anyhow!("running rustc {}: {error}", args.join(" ")))?;
    anyhow::ensure!(
        output.status.success(),
        "rustc {} failed: {}",
        args.join(" "),
        String::from_utf8_lossy(&output.stderr).trim()
    );
    Ok(String::from_utf8_lossy(&output.stdout).into_owned())
}

/// A map being made: its tools, where its files go, what nextest runs with, and the commit
/// it is kept at
#[derive(Debug)]
pub struct Mapping {
    /// The tools
    tools: Arc<Tools>,
    /// The checkout's root, which item files are named from
    root: PathBuf,
    /// Where this run's profiles go, a directory a test
    profiles: PathBuf,
    /// What nextest runs with: the rustc wrapper, the target runner and the profile for
    /// anything else that runs
    env: Vec<(OsString, OsString)>,
    /// The commit HEAD is at, which the map is kept at
    commit: String,
    /// The branch checked out, or none on a detached HEAD
    branch: Option<String>,
    /// Whether the worktree holds changes HEAD lacks
    dirty: bool,
}

impl Mapping {
    /// Lays a map out: its tools found, its scripts written and its build pointed apart,
    /// before anything runs, returning the command line nextest runs, its target dir set
    ///
    /// # Arguments
    ///
    /// * `tests` - What `reef test` was asked
    /// * `args` - The command line
    /// * `run` - The run's id, which names its profiles' directory
    pub async fn prepare(tests: &Tests, args: Args, run: &str) -> anyhow::Result<(Mapping, Args)> {
        // the tools, else what to install, before anything is built
        let tools = Tools::find(args.toolchain.as_deref(), tests.llvm.as_deref()).await?;
        // the commit it is kept at, and how the worktree stands
        let checkout = Checkout::open(&tests.cwd).map_err(|error| {
            anyhow::anyhow!(
                "a map is kept at a commit, and {} is in no git checkout: {error:#}",
                tests.cwd.display()
            )
        })?;
        let commit = checkout.head()?.ok_or_else(|| {
            anyhow::anyhow!("a map is kept at a commit, and this checkout has none yet")
        })?;
        let branch = checkout.branch()?;
        let dirty = checkout.dirty()?;
        let root = checkout.root().to_path_buf();
        // the map's own directory in the target dir, and its build apart in it
        let target = target_dir(tests, &args).await?;
        let dir = target.join(MAP_DIR);
        let build = dir.join("target");
        let args = args.with_value("--target-dir", build.as_os_str());
        // this run's profiles, from nothing, and the profiles of whatever else runs
        let profiles = dir.join("profiles").join(run);
        if profiles.exists() {
            std::fs::remove_dir_all(&profiles)?;
        }
        std::fs::create_dir_all(&profiles)?;
        let stray = dir.join("stray");
        let _ = std::fs::remove_dir_all(&stray);
        std::fs::create_dir_all(&stray)?;
        // the scripts cargo and nextest run, each naming what it restores for the tests
        let host = host(args.toolchain.as_deref()).await?;
        let runner_var = format!(
            "CARGO_TARGET_{}_RUNNER",
            host.to_uppercase().replace(['-', '.'], "_")
        );
        let bin = dir.join("bin");
        std::fs::create_dir_all(&bin)?;
        let wrapper = bin.join("rustc");
        let runner = bin.join("runner");
        let inner = std::env::var_os("RUSTC_WRAPPER").filter(|inner| !inner.is_empty());
        write_script(&wrapper, &wrapper_script(&root, inner.as_deref())?)?;
        let restores = [
            ("RUSTC_WRAPPER".to_string(), inner.clone()),
            (runner_var.clone(), std::env::var_os(&runner_var)),
        ];
        write_script(&runner, &runner_script(&profiles, &restores)?)?;
        // and what nextest runs with
        let env = vec![
            ("RUSTC_WRAPPER".into(), wrapper.into_os_string()),
            (runner_var.into(), runner.into_os_string()),
            (
                "LLVM_PROFILE_FILE".into(),
                stray.join("%m.profraw").into_os_string(),
            ),
        ];
        let mapping = Mapping {
            tools: Arc::new(tools),
            root,
            profiles,
            env,
            commit,
            branch,
            dirty,
        };
        Ok((mapping, args))
    }

    /// What nextest runs with
    pub fn env(&self) -> &[(OsString, OsString)] {
        &self.env
    }

    /// A collector of this map's profiles, to merge each test's as it ends
    pub fn collector(&self) -> Collector {
        // a few merges at once, beside the tests still running
        let threads = std::thread::available_parallelism().map_or(4, |threads| threads.get());
        Collector {
            profdata: self.tools.profdata.clone(),
            profiles: self.profiles.clone(),
            seen: 0,
            queued: HashSet::new(),
            merging: JoinSet::new(),
            limit: Arc::new(Semaphore::new((threads / 4).max(1))),
        }
    }

    /// Makes the map from the profiles of the tests that ended, keeps it in central reef, and
    /// says what came of it, its profiles removed either way
    ///
    /// # Arguments
    ///
    /// * `collector` - The collector, with the merges it started
    /// * `shared` - The run's tally
    /// * `tests` - What `reef test` was asked
    /// * `run` - The run's id
    pub async fn keep(
        &self,
        collector: Collector,
        shared: &Shared,
        tests: &Tests,
        run: &str,
    ) -> String {
        // the map made and kept, its profiles gone either way
        let kept = self.made_and_kept(collector, shared, tests, run).await;
        let _ = std::fs::remove_dir_all(&self.profiles);
        match kept {
            Ok(said) => said,
            Err(error) => format!("reef: the map isn't kept: {error:#}"),
        }
    }

    /// Makes the map and keeps it, saying what was kept
    ///
    /// # Arguments
    ///
    /// * `collector` - The collector, with the merges it started
    /// * `shared` - The run's tally
    /// * `tests` - What `reef test` was asked
    /// * `run` - The run's id
    async fn made_and_kept(
        &self,
        collector: Collector,
        shared: &Shared,
        tests: &Tests,
        run: &str,
    ) -> anyhow::Result<String> {
        // a stopped run's map would stand for a suite that didn't run
        anyhow::ensure!(
            shared.tally().state() != reef_api::test_run::RunState::Stopped,
            "the run was stopped"
        );
        // every test's profiles merged, those of tests that ended last included
        let ended = collector.finish(shared).await;
        anyhow::ensure!(!ended.is_empty(), "no test ran");
        let map = self.made(&ended).await?;
        // kept on the project the checkout picks
        let mut conf = Conf::load(tests.conf.as_deref())?;
        conf.credentials = tests.credentials.clone();
        let client = Client::new(&conf)?;
        let project = client.find_project(&tests.cwd).await?.ok_or_else(|| {
            anyhow::anyhow!(
                "no project is registered for {}: `reef project add <name>` registers one",
                tests.cwd.display()
            )
        })?;
        let map = CoverageMap {
            run: Some(run.to_string()),
            ..map
        };
        let short: String = self.commit.chars().take(7).collect();
        let dirty = if self.dirty {
            ", its worktree dirty"
        } else {
            ""
        };
        // a service older than maps has no route for one, which says what was made all the same
        let Some(kept) = client
            .put_coverage(&project.name, &self.commit, &map)
            .await?
        else {
            anyhow::bail!(
                "central reef keeps no coverage maps, so it is older than this `reef`: the map of \
                 {} tests at {short}{dirty}, {} items in all, was made and let go; upgrade \
                 `reef-serve` to keep it",
                map.tests.len(),
                map.items.len()
            );
        };
        Ok(format!(
            "reef: kept the coverage of {} tests at {short}{dirty}: {} items in all",
            kept.tests, kept.items
        ))
    }

    /// The map of the tests that ended, from their merged profiles and the binaries they name
    ///
    /// # Arguments
    ///
    /// * `ended` - Each test that ended, as its binary's id and its name
    async fn made(&self, ended: &[(String, String)]) -> anyhow::Result<CoverageMap> {
        // each test's functions that ran, and the binaries they ran in
        let mut ran = Vec::with_capacity(ended.len());
        let mut objects = BTreeSet::new();
        for (binary, test) in ended {
            let dir = self.profiles.join(binary).join(test);
            let names = match std::fs::read_to_string(dir.join(RAN)) {
                Ok(text) => functions_ran(&text),
                Err(_) => Vec::new(),
            };
            if let Ok(listed) = std::fs::read_to_string(dir.join(OBJECTS)) {
                objects.extend(
                    listed
                        .lines()
                        .filter(|line| !line.is_empty())
                        .map(PathBuf::from),
                );
            }
            ran.push(names);
        }
        // every test's profile merged into one, which each binary's export reads, each listed
        // with its weight, so a comma in a path is never read as one
        let all = self.profiles.join("all.profdata");
        let inputs = self.profiles.join("inputs");
        let listed: String = ended
            .iter()
            .map(|(binary, test)| self.profiles.join(binary).join(test).join(RAN))
            .filter(|path| path.is_file())
            .map(|path| format!("1,{}\n", path.display()))
            .collect();
        anyhow::ensure!(!listed.is_empty(), "no test wrote a profile");
        std::fs::write(&inputs, listed)?;
        let mut input_files = OsString::from("--input-files=");
        input_files.push(&inputs);
        tool(
            &self.tools.profdata,
            &[
                OsStr::new("merge"),
                OsStr::new("-sparse"),
                &input_files,
                OsStr::new("-o"),
                all.as_os_str(),
            ],
        )
        .await?;
        // each binary's functions placed in the items they are in, once a binary
        let mut items = Items::new(&self.root);
        let mut placed = HashMap::new();
        for export in self.exports(&all, objects).await? {
            for function in export.functions() {
                let name = function_name(&function.name);
                if placed.contains_key(name) {
                    continue;
                }
                if let Some(item) = items.place(function) {
                    placed.insert(name.to_string(), item);
                }
            }
        }
        Ok(items.map(ended, &ran, &placed, self))
    }

    /// Each binary's export, a few at once; a binary that is gone, or that llvm-cov can't read,
    /// as a test's runner may name one built for another target, is left out
    ///
    /// # Arguments
    ///
    /// * `profile` - The merged profile
    /// * `objects` - The binaries the tests ran
    async fn exports(
        &self,
        profile: &Path,
        objects: BTreeSet<PathBuf>,
    ) -> anyhow::Result<Vec<Export>> {
        let limit = Arc::new(Semaphore::new(
            std::thread::available_parallelism().map_or(4, |threads| threads.get()),
        ));
        let mut exporting = JoinSet::new();
        for object in objects.into_iter().filter(|object| object.is_file()) {
            let (cov, profile, limit) =
                (self.tools.cov.clone(), profile.to_path_buf(), limit.clone());
            exporting.spawn(async move {
                let _permit = limit.acquire_owned().await;
                export(&cov, &profile, &object).await
            });
        }
        // every export that read, the rest left out
        let mut exports = Vec::new();
        while let Some(done) = exporting.join_next().await {
            if let Ok(Ok(export)) = done {
                exports.push(export);
            }
        }
        anyhow::ensure!(
            !exports.is_empty(),
            "llvm-cov read none of the tests' binaries"
        );
        Ok(exports)
    }
}

/// The target directory a run builds in: a `--target-dir` on the command line, else
/// `CARGO_TARGET_DIR`, else the one cargo's metadata says
///
/// # Arguments
///
/// * `tests` - What `reef test` was asked
/// * `args` - The command line
async fn target_dir(tests: &Tests, args: &Args) -> anyhow::Result<PathBuf> {
    // one named, from the working directory
    let named = args
        .value("--target-dir")
        .or_else(|| std::env::var_os("CARGO_TARGET_DIR").filter(|dir| !dir.is_empty()));
    if let Some(named) = named {
        return Ok(tests.cwd.join(named));
    }
    // else cargo's, for the manifest the command line names, if one
    let mut command = tokio::process::Command::new(cargo::program(args));
    command
        .args(&args.toolchain)
        .args(["metadata", "--no-deps", "--format-version", "1"])
        .current_dir(&tests.cwd);
    if let Some(manifest) = args.value("--manifest-path") {
        command.arg("--manifest-path").arg(manifest);
    }
    let output = command
        .output()
        .await
        .map_err(|error| anyhow::anyhow!("running cargo metadata: {error}"))?;
    anyhow::ensure!(
        output.status.success(),
        "cargo metadata failed: {}",
        String::from_utf8_lossy(&output.stderr).trim()
    );
    /// The one field of cargo's metadata a map needs
    #[derive(Deserialize)]
    struct Metadata {
        /// Where the workspace builds
        target_directory: PathBuf,
    }
    let metadata: Metadata = serde_json::from_slice(&output.stdout)?;
    Ok(metadata.target_directory)
}

/// The host rustc builds for, which names cargo's runner variable
///
/// # Arguments
///
/// * `toolchain` - The `+toolchain` the command line names, if any
async fn host(toolchain: Option<&OsStr>) -> anyhow::Result<String> {
    let version = rustc(toolchain, &["-vV"]).await?;
    version
        .lines()
        .find_map(|line| line.strip_prefix("host: "))
        .map(|host| host.trim().to_string())
        .ok_or_else(|| anyhow::anyhow!("`rustc -vV` names no host: {version}"))
}

/// Text quoted for `/bin/sh`, whole, a quote in it closed and escaped
///
/// # Arguments
///
/// * `text` - The text, which must be UTF-8
fn quoted(text: &OsStr) -> anyhow::Result<String> {
    let text = text
        .to_str()
        .ok_or_else(|| anyhow::anyhow!("{} isn't UTF-8", text.to_string_lossy()))?;
    Ok(format!("'{}'", text.replace('\'', r"'\''")))
}

/// The rustc wrapper's script: `-C instrument-coverage` added for each crate whose manifest is
/// in the checkout, never a build script or a proc-macro, through the wrapper the user had set
///
/// # Arguments
///
/// * `root` - The checkout's root
/// * `inner` - The wrapper the user had set, if any
fn wrapper_script(root: &Path, inner: Option<&OsStr>) -> anyhow::Result<String> {
    // the root as found and as resolved, either of which cargo may name a manifest under
    let resolved = root.canonicalize().unwrap_or_else(|_| root.to_path_buf());
    let roots = [root.as_os_str(), resolved.as_os_str()]
        .iter()
        .map(|root| Ok(format!("{}/*", quoted(root)?)))
        .collect::<anyhow::Result<Vec<_>>>()?
        .join("|");
    let inner = match inner {
        Some(inner) => format!("{} ", quoted(inner)?),
        None => String::new(),
    };
    Ok(format!(
        "#!/bin/sh\n\
         # reef test --map's rustc wrapper (C196): the checkout's own crates are built with\n\
         # coverage, never a build script or a proc-macro\n\
         case \"$CARGO_MANIFEST_DIR/\" in\n\
         {roots})\n\
         \x20 case \"$CARGO_CRATE_NAME\" in\n\
         \x20 build_script_*) ;;\n\
         \x20 *)\n\
         \x20   case \" $* \" in\n\
         \x20   *\" --crate-type proc-macro \"*) ;;\n\
         \x20   *) set -- \"$@\" -C instrument-coverage ;;\n\
         \x20   esac\n\
         \x20   ;;\n\
         \x20 esac\n\
         \x20 ;;\n\
         esac\n\
         exec {inner}\"$@\"\n"
    ))
}

/// The target runner's script: each test's processes pointed at a profile directory of the
/// test's own, its binaries named in it, and what the test sees otherwise as it was
///
/// # Arguments
///
/// * `profiles` - Where the run's profiles go
/// * `restores` - Each variable the map set for nextest, with the value the user had, if any
fn runner_script(
    profiles: &Path,
    restores: &[(String, Option<OsString>)],
) -> anyhow::Result<String> {
    // each variable put back as it was, or unset where it wasn't
    let mut restore = String::new();
    for (name, value) in restores {
        match value {
            Some(value) => restore.push_str(&format!("export {name}={}\n", quoted(value)?)),
            None => restore.push_str(&format!("unset {name}\n")),
        }
    }
    let profiles = quoted(profiles.as_os_str())?;
    Ok(format!(
        "#!/bin/sh\n\
         # reef test --map's target runner (C196): each test's processes write their profiles\n\
         # to a directory of the test's own, which names its binaries too\n\
         if [ -n \"$NEXTEST_TEST_NAME\" ]; then\n\
         \x20 dir={profiles}/\"$NEXTEST_BINARY_ID/$NEXTEST_TEST_NAME\"\n\
         \x20 mkdir -p \"$dir\"\n\
         \x20 {{ printf '%s\\n' \"$1\"; env | sed -n 's/^NEXTEST_BIN_EXE_[^=]*=//p'; }} > \"$dir/{OBJECTS}\"\n\
         \x20 LLVM_PROFILE_FILE=\"$dir/%m.profraw\"\n\
         \x20 export LLVM_PROFILE_FILE\n\
         fi\n\
         {restore}\
         exec \"$@\"\n"
    ))
}

/// Writes a script, executable
///
/// # Arguments
///
/// * `path` - Where
/// * `text` - The script
fn write_script(path: &Path, text: &str) -> anyhow::Result<()> {
    std::fs::write(path, text)?;
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o755))?;
    Ok(())
}

/// Merges each test's profiles as it ends, a few at once, so raw profiles never pile up
#[derive(Debug)]
pub struct Collector {
    /// `llvm-profdata`
    profdata: PathBuf,
    /// Where the run's profiles go
    profiles: PathBuf,
    /// How many of the run's ended tests it has seen
    seen: usize,
    /// Each test it has started a merge of, by its binary's id and its name
    queued: HashSet<(String, String)>,
    /// The merges running
    merging: JoinSet<()>,
    /// How many merges may run at once
    limit: Arc<Semaphore>,
}

impl Collector {
    /// Merges each test's profiles as it ends, until the run is done with, never returning
    ///
    /// # Arguments
    ///
    /// * `shared` - The run's tally
    pub async fn watch(&mut self, shared: &Shared) -> std::convert::Infallible {
        loop {
            tokio::time::sleep(POLL).await;
            self.take(shared);
            // merges that ended are let go of
            while self.merging.try_join_next().is_some() {}
        }
    }

    /// Starts a merge of each test that ended since it last looked, once a test
    ///
    /// # Arguments
    ///
    /// * `shared` - The run's tally
    fn take(&mut self, shared: &Shared) {
        // the tests that ended since, a retried one once
        let ended: Vec<(String, String)> = {
            let tally = shared.tally();
            let ended = tally.ended();
            let since = ended.get(self.seen..).unwrap_or_default();
            self.seen = ended.len();
            since
                .iter()
                .filter_map(|ended| named(&ended.test))
                .collect()
        };
        for test in ended {
            if self.queued.insert(test.clone()) {
                let dir = self.profiles.join(&test.0).join(&test.1);
                let (profdata, limit) = (self.profdata.clone(), self.limit.clone());
                self.merging.spawn(async move {
                    let _permit = limit.acquire_owned().await;
                    let _ = merge(&profdata, &dir).await;
                });
            }
        }
    }

    /// Waits for the merges running, then merges every test's profiles once more, so a test
    /// that ended last, or tried again, is whole, returning each test that ended
    ///
    /// # Arguments
    ///
    /// * `shared` - The run's tally
    pub async fn finish(mut self, shared: &Shared) -> Vec<(String, String)> {
        // the merges started, done
        self.take(shared);
        while self.merging.join_next().await.is_some() {}
        // then every test's, each raw profile left folded into its merged one
        let ended: Vec<(String, String)> = {
            let mut seen = HashSet::new();
            shared
                .tally()
                .ended()
                .iter()
                .filter_map(|ended| named(&ended.test))
                .filter(|test| seen.insert(test.clone()))
                .collect()
        };
        let mut merging = JoinSet::new();
        for (binary, test) in &ended {
            let dir = self.profiles.join(binary).join(test);
            let (profdata, limit) = (self.profdata.clone(), self.limit.clone());
            merging.spawn(async move {
                let _permit = limit.acquire_owned().await;
                let _ = merge(&profdata, &dir).await;
            });
        }
        while merging.join_next().await.is_some() {}
        ended
    }
}

/// A test as nextest names it, `<binary-id> <name>`, split
///
/// # Arguments
///
/// * `test` - The test's name
fn named(test: &str) -> Option<(String, String)> {
    test.split_once(' ')
        .map(|(binary, name)| (binary.to_string(), name.to_string()))
}

/// Merges a test's raw profiles into its sparse text profile, folding in what an earlier merge
/// of it kept, and removes them
///
/// # Arguments
///
/// * `profdata` - `llvm-profdata`
/// * `dir` - The test's profile directory
async fn merge(profdata: &Path, dir: &Path) -> anyhow::Result<()> {
    // its raw profiles, if it wrote any since
    let raws: Vec<PathBuf> = match std::fs::read_dir(dir) {
        Ok(entries) => entries
            .filter_map(|entry| entry.ok().map(|entry| entry.path()))
            .filter(|path| path.extension().is_some_and(|ext| ext == "profraw"))
            .collect(),
        Err(_) => return Ok(()),
    };
    if raws.is_empty() {
        return Ok(());
    }
    // merged with what it kept, into a new file put in its place
    let ran = dir.join(RAN);
    let fresh = dir.join(format!("{RAN}.new"));
    let mut args: Vec<&OsStr> = vec![
        OsStr::new("merge"),
        OsStr::new("-sparse"),
        OsStr::new("--text"),
        OsStr::new("-o"),
        fresh.as_os_str(),
    ];
    args.extend(raws.iter().map(|raw| raw.as_os_str()));
    if ran.is_file() {
        args.push(ran.as_os_str());
    }
    tool(profdata, &args).await?;
    std::fs::rename(&fresh, &ran)?;
    for raw in raws {
        let _ = std::fs::remove_file(raw);
    }
    Ok(())
}

/// Runs one of the llvm tools, failing with what it said where it fails
///
/// # Arguments
///
/// * `program` - The tool
/// * `args` - Its arguments
async fn tool(program: &Path, args: &[&OsStr]) -> anyhow::Result<Vec<u8>> {
    let output = tokio::process::Command::new(program)
        .args(args)
        .output()
        .await
        .map_err(|error| anyhow::anyhow!("running {}: {error}", program.display()))?;
    anyhow::ensure!(
        output.status.success(),
        "{} failed: {}",
        program.display(),
        String::from_utf8_lossy(&output.stderr).trim()
    );
    Ok(output.stdout)
}

/// The functions a sparse text profile names as having run: each with a counter above 0
///
/// # Arguments
///
/// * `text` - The profile, as `llvm-profdata merge --text` writes it
///
/// # Examples
///
/// ```
/// use reef::test_run::map::functions_ran;
///
/// let text = "f\n# Func Hash:\n7\n# Num Counters:\n2\n# Counter Values:\n0\n3\n\n\
///             g\n# Func Hash:\n8\n# Num Counters:\n1\n# Counter Values:\n0\n";
/// assert_eq!(functions_ran(text), ["f"]);
/// ```
pub fn functions_ran(text: &str) -> Vec<String> {
    let mut ran = Vec::new();
    // each record a block: its name first, then its hash, counters and anything else
    for block in text.split("\n\n") {
        let mut lines = block
            .lines()
            .map(str::trim)
            .filter(|line| !line.is_empty() && !line.starts_with(':'));
        let Some(name) = lines.next() else {
            continue;
        };
        if name.starts_with('#') {
            continue;
        }
        // its counters, from their heading to the next
        let mut counting = false;
        let mut counted = false;
        for line in lines {
            if line.starts_with('#') {
                counting = line == "# Counter Values:";
            } else if counting && line.parse::<u64>().is_ok_and(|count| count > 0) {
                counted = true;
            }
        }
        if counted {
            ran.push(function_name(name).to_string());
        }
    }
    ran
}

/// A function's name as llvm-cov names it: a local symbol's name without the file a profile
/// puts before it, up to a `;`
///
/// # Arguments
///
/// * `name` - The name, as a profile or an export gives it
fn function_name(name: &str) -> &str {
    name.rsplit_once(';').map_or(name, |(_, name)| name)
}

/// One binary's export from llvm-cov, as far as a map reads it
#[derive(Debug, Deserialize)]
struct Export {
    /// Its data, one entry an export
    #[serde(default)]
    data: Vec<ExportData>,
}

impl Export {
    /// Every function it holds
    fn functions(&self) -> impl Iterator<Item = &Function> {
        self.data.iter().flat_map(|data| &data.functions)
    }
}

/// One entry of an export's data
#[derive(Debug, Deserialize)]
struct ExportData {
    /// Its functions
    #[serde(default)]
    functions: Vec<Function>,
}

/// One function of an export: its name, its regions and the files they are in
#[derive(Debug, Deserialize)]
struct Function {
    /// Its name, its symbol as the binary names it
    name: String,
    /// Its regions: each its first line and column, last line and column, count, file, the
    /// file it expands, and its kind
    #[serde(default)]
    regions: Vec<Vec<u64>>,
    /// The files its regions are in, by their places
    #[serde(default)]
    filenames: Vec<String>,
}

impl Function {
    /// Where its code starts: its first code region's file and line
    fn start(&self) -> Option<(&str, u32)> {
        self.regions.iter().find_map(|region| {
            // a region is its first line, its file at 5 and its kind at 7
            let (line, file, kind) = (*region.first()?, *region.get(5)?, *region.get(7)?);
            (kind == CODE_REGION).then_some(())?;
            let file = self.filenames.get(usize::try_from(file).ok()?)?;
            Some((file.as_str(), u32::try_from(line).ok()?))
        })
    }
}

/// Exports one binary's regions for a profile
///
/// # Arguments
///
/// * `cov` - `llvm-cov`
/// * `profile` - The merged profile
/// * `object` - The binary
async fn export(cov: &Path, profile: &Path, object: &Path) -> anyhow::Result<Export> {
    let mut instr = OsString::from("-instr-profile=");
    instr.push(profile);
    let out = tool(
        cov,
        &[
            OsStr::new("export"),
            OsStr::new("-format=text"),
            OsStr::new("-skip-expansions"),
            OsStr::new("-skip-branches"),
            &instr,
            object.as_os_str(),
        ],
    )
    .await?;
    Ok(serde_json::from_slice(&out)?)
}

/// The worktree's items, each file read once, that functions are placed in
struct Items<'a> {
    /// The checkout's root
    root: &'a Path,
    /// The root as resolved, which llvm-cov may name files under
    resolved: PathBuf,
    /// Each file's items, or none where it can't be read, by its path from the root
    files: HashMap<String, Option<Vec<CodeItem>>>,
}

impl<'a> Items<'a> {
    /// The worktree's items, none read yet
    ///
    /// # Arguments
    ///
    /// * `root` - The checkout's root
    fn new(root: &'a Path) -> Items<'a> {
        Items {
            root,
            resolved: root.canonicalize().unwrap_or_else(|_| root.to_path_buf()),
            files: HashMap::new(),
        }
    }

    /// The item a function's code starts in, where it is in the checkout
    ///
    /// # Arguments
    ///
    /// * `function` - The function
    fn place(&mut self, function: &Function) -> Option<CoveredItem> {
        let (file, line) = function.start()?;
        let file = self.relative(file)?;
        let items = self.of(&file)?;
        innermost(items, line).map(|item| CoveredItem {
            file,
            name: item.name.clone(),
        })
    }

    /// A file llvm-cov names, by its path from the root, if it is in the checkout
    ///
    /// # Arguments
    ///
    /// * `file` - The file as llvm-cov names it
    fn relative(&self, file: &str) -> Option<String> {
        let file = Path::new(file);
        let relative = file
            .strip_prefix(self.root)
            .or_else(|_| file.strip_prefix(&self.resolved))
            .ok()?;
        relative.to_str().map(str::to_string)
    }

    /// A file's items, read once
    ///
    /// # Arguments
    ///
    /// * `file` - The file, by its path from the root
    fn of(&mut self, file: &str) -> Option<&[CodeItem]> {
        let root = self.root;
        self.files
            .entry(file.to_string())
            .or_insert_with(|| {
                let grammar = grammar_for(file)?;
                let text = std::fs::read_to_string(root.join(file)).ok()?;
                grammar.code(&text)
            })
            .as_deref()
    }

    /// The map of the tests that ended, from the functions each ran and where each was placed
    ///
    /// # Arguments
    ///
    /// * `ended` - Each test that ended, as its binary's id and its name
    /// * `ran` - The functions each ran, in the same order
    /// * `placed` - The item each function was placed in
    /// * `mapping` - The map's commit and worktree
    fn map(
        &mut self,
        ended: &[(String, String)],
        ran: &[Vec<String>],
        placed: &HashMap<String, CoveredItem>,
        mapping: &Mapping,
    ) -> CoverageMap {
        let mut items: Vec<CoveredItem> = Vec::new();
        let mut places: HashMap<CoveredItem, u32> = HashMap::new();
        let mut tests = Vec::with_capacity(ended.len());
        for ((binary, test), names) in ended.iter().zip(ran) {
            // each item it ran once, in the order of the map's items
            let mut its: BTreeSet<u32> = BTreeSet::new();
            for item in names.iter().filter_map(|name| placed.get(name)) {
                let place = *places.entry(item.clone()).or_insert_with(|| {
                    items.push(item.clone());
                    (items.len() - 1) as u32
                });
                its.insert(place);
            }
            // its own fn, which ran with it
            let result = nextest_result(binary, test);
            let test_fn = its.iter().copied().find(|place| {
                let item = &items[*place as usize];
                NamedTest {
                    file: item.file.clone(),
                    path: item.name.clone(),
                }
                .matches(&result)
            });
            tests.push(TestCoverage {
                binary: binary.clone(),
                test: test.clone(),
                test_fn,
                ran: its.into_iter().collect(),
            });
        }
        CoverageMap {
            version: COVERAGE_VERSION,
            branch: mapping.branch.clone(),
            dirty: mapping.dirty,
            run: None,
            items,
            tests,
        }
    }
}

/// A test nextest ran as a result names it, so a named test can match it
///
/// # Arguments
///
/// * `binary` - Its binary's id, such as `reef-service::cli`
/// * `test` - Its name in its binary
pub(crate) fn nextest_result(binary: &str, test: &str) -> TestResult {
    // a binary's id is its package, then its target where it isn't the library's
    let (package, target) = binary.split_once("::").unwrap_or((binary, ""));
    TestResult {
        package: package.to_string(),
        target: target.to_string(),
        test: test.to_string(),
        outcome: TestOutcome::Passed,
        run: String::new(),
        at: 0,
    }
}

/// The innermost item holding a line: the one with the fewest lines, the later written where
/// two hold as many
///
/// # Arguments
///
/// * `items` - A file's items, in the order they are written
/// * `line` - The line, 1-based
pub(crate) fn innermost(items: &[CodeItem], line: u32) -> Option<&CodeItem> {
    // from the last written, so the first of the fewest found is the later of two alike, as a
    // fn is after the file's own module where it spans the whole file
    items
        .iter()
        .rev()
        .filter(|item| item.span.holds(line))
        .min_by_key(|item| item.span.end - item.span.start)
}

#[cfg(test)]
mod tests {
    use super::{Function, Items, Tools, functions_ran, innermost, runner_script, wrapper_script};
    use crate::outline::grammar_for;
    use std::collections::HashMap;
    use std::ffi::OsString;
    use std::path::{Path, PathBuf};
    use std::process::Command;

    /// A directory of a case's own, empty, under the system's temporary directory
    ///
    /// # Arguments
    ///
    /// * `case` - The case's name
    fn scratch(case: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("reef-map-{case}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    /// A crate's lib, with a method and a closure in it, as a test would run
    const LIB: &str = "\
/// Adds
pub fn add(a: u64, b: u64) -> u64 {
    a + b
}

/// A dog
pub struct Dog;

impl Dog {
    /// Barks
    pub fn bark(&self) -> String {
        let loud = |s: &str| s.to_uppercase();
        loud(\"woof\")
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn adds() {
        assert_eq!(super::add(1, 2), 3);
    }
}
";

    /// A function an export holds, its code starting at a line of a file
    ///
    /// # Arguments
    ///
    /// * `name` - Its name
    /// * `file` - The file
    /// * `regions` - Its regions, each its first line and its kind
    fn function(name: &str, file: &str, regions: &[(u64, u64)]) -> Function {
        let json = serde_json::json!({
            "name": name,
            "count": 1,
            "regions": regions
                .iter()
                .map(|(line, kind)| [*line, 1, *line, 9, 1, 0, 0, *kind])
                .collect::<Vec<_>>(),
            "filenames": [file],
        });
        serde_json::from_value(json).unwrap()
    }

    /// Each function is placed in the innermost item its first code region is in, a closure
    /// in its fn, a method in its impl's member rather than the impl, and a file outside the
    /// checkout nowhere
    #[test]
    fn functions_are_matched_to_their_innermost_items() {
        let dir = scratch("matched");
        let root = dir.as_path();
        std::fs::create_dir_all(root.join("src")).unwrap();
        std::fs::write(root.join("src/lib.rs"), LIB).unwrap();
        let file = root.join("src/lib.rs").display().to_string();
        let mut items = Items::new(root);
        let placed = |items: &mut Items, function: Function| {
            items.place(&function).map(|item| (item.file, item.name))
        };
        // a fn, from its first line
        let add = function("_RNvC1a3add", &file, &[(2, 0), (3, 0)]);
        assert_eq!(
            placed(&mut items, add),
            Some(("src/lib.rs".to_string(), "add".to_string()))
        );
        // a closure, inside its method, and the method inside its impl
        let closure = function("_RNCNvMs_C1a3Dog4bark0B5_", &file, &[(12, 0)]);
        assert_eq!(placed(&mut items, closure).unwrap().1, "Dog::bark");
        // a test in an inline module, its expansions and gaps passed over
        let test = function("_RNvNtC1a5tests4adds", &file, &[(21, 1), (21, 3), (20, 0)]);
        assert_eq!(placed(&mut items, test).unwrap().1, "tests::adds");
        // a file outside the checkout, as std's, places nothing
        let std = function(
            "_RNvNtCs1_4core3ops3add",
            "/rustc/abc/library/core/src/ops.rs",
            &[(1, 0)],
        );
        assert_eq!(placed(&mut items, std), None);
        // and no line any item holds is no item's but the file's own module
        let read = grammar_for("src/lib.rs").unwrap().code(LIB).unwrap();
        assert_eq!(innermost(&read, 5).map(|item| item.name.as_str()), Some(""));
        // a fn that spans its whole file is its own, not the file's module
        std::fs::create_dir_all(root.join("tests")).unwrap();
        std::fs::write(
            root.join("tests/more.rs"),
            "#[test]\nfn more() {\n    assert!(true);\n}\n",
        )
        .unwrap();
        let more = root.join("tests/more.rs").display().to_string();
        let test = function("_RNvC4more4more", &more, &[(2, 0)]);
        assert_eq!(
            placed(&mut items, test),
            Some(("tests/more.rs".to_string(), "more".to_string()))
        );
    }

    /// A sparse text profile names each function with a counter above 0, a local one without
    /// the file a profile puts before it, and none from its header
    #[test]
    fn a_sparse_profile_names_the_functions_that_ran() {
        let text = ":fe\n\
            _RNvC1a3add\n# Func Hash:\n12\n# Num Counters:\n2\n# Counter Values:\n0\n4\n\n\
            src/lib.rs;_RNvC1a5local\n# Func Hash:\n13\n# Num Counters:\n1\n# Counter Values:\n1\n\n\
            _RNvC1a4idle\n# Func Hash:\n14\n# Num Counters:\n1\n# Counter Values:\n0\n";
        assert_eq!(functions_ran(text), ["_RNvC1a3add", "_RNvC1a5local"]);
        assert!(functions_ran("").is_empty());
    }

    /// The runner gives each test's processes a profile directory of the test's own, names its
    /// binaries in it, and puts back what the map set for nextest; a listing gets neither
    #[test]
    fn the_runner_gives_each_test_its_own_profile() {
        let dir = scratch("runner");
        let profiles = dir.as_path().join("profiles");
        let script = runner_script(
            &profiles,
            &[
                (
                    "RUSTC_WRAPPER".to_string(),
                    Some(OsString::from("sccache it's")),
                ),
                ("CARGO_TARGET_X_RUNNER".to_string(), None),
            ],
        )
        .unwrap();
        let runner = dir.as_path().join("runner");
        std::fs::write(&runner, script).unwrap();
        // the test binary stood in for by `env`, which prints what the test would see
        let run = |test: Option<&str>| {
            let mut command = Command::new("sh");
            // none of what nextest or a map gave this test's own process
            for (name, _) in std::env::vars_os() {
                let name = name.to_string_lossy();
                if name.starts_with("NEXTEST_") || name == "LLVM_PROFILE_FILE" {
                    command.env_remove(name.as_ref());
                }
            }
            command
                .arg(&runner)
                .arg("env")
                .env("RUSTC_WRAPPER", "reef's")
                .env("CARGO_TARGET_X_RUNNER", "runner")
                .env("NEXTEST_BINARY_ID", "fixture::more")
                .env("NEXTEST_BIN_EXE_fixture", "/target/fixture");
            match test {
                Some(test) => command.env("NEXTEST_TEST_NAME", test),
                None => command.env_remove("NEXTEST_TEST_NAME"),
            };
            let output = command.output().unwrap();
            assert!(output.status.success(), "{output:?}");
            let seen: HashMap<String, String> = String::from_utf8(output.stdout)
                .unwrap()
                .lines()
                .filter_map(|line| line.split_once('='))
                .map(|(name, value)| (name.to_string(), value.to_string()))
                .collect();
            seen
        };
        let seen = run(Some("tests::adds"));
        let own = profiles.join("fixture::more/tests::adds");
        assert_eq!(
            seen.get("LLVM_PROFILE_FILE").map(String::as_str),
            Some(own.join("%m.profraw").to_str().unwrap())
        );
        assert_eq!(
            seen.get("RUSTC_WRAPPER").map(String::as_str),
            Some("sccache it's")
        );
        assert!(!seen.contains_key("CARGO_TARGET_X_RUNNER"), "{seen:?}");
        assert_eq!(
            std::fs::read_to_string(own.join("objects")).unwrap(),
            "env\n/target/fixture\n"
        );
        // a listing runs as it would have, with no directory of its own
        let listed = run(None);
        assert!(!listed.contains_key("LLVM_PROFILE_FILE"), "{listed:?}");
        assert_eq!(std::fs::read_dir(&profiles).unwrap().count(), 1);
    }

    /// The wrapper adds coverage to a crate whose manifest is in the checkout, and never to
    /// one outside it, a build script or a proc-macro, running the wrapper the user had set
    #[test]
    fn the_wrapper_instruments_only_the_repos_crates() {
        let dir = scratch("wrapper");
        let root = dir.as_path().join("repo");
        std::fs::create_dir_all(&root).unwrap();
        let wrapper = dir.as_path().join("rustc");
        std::fs::write(&wrapper, wrapper_script(&root, None).unwrap()).unwrap();
        let inner = dir.as_path().join("inner");
        std::fs::write(
            &inner,
            wrapper_script(&root, Some("echo".as_ref())).unwrap(),
        )
        .unwrap();
        // rustc stood in for by `echo`, which prints the arguments it is given
        let run = |script: &Path, manifest: &Path, crate_name: &str, args: &[&str]| {
            let output = Command::new("sh")
                .arg(script)
                .arg("echo")
                .args(args)
                .env("CARGO_MANIFEST_DIR", manifest)
                .env("CARGO_CRATE_NAME", crate_name)
                .output()
                .unwrap();
            String::from_utf8(output.stdout).unwrap().trim().to_string()
        };
        let lib = ["--crate-name", "fixture", "--crate-type", "lib"];
        let crate_dir = root.join("crates/fixture");
        assert_eq!(
            run(&wrapper, &crate_dir, "fixture", &lib),
            "--crate-name fixture --crate-type lib -C instrument-coverage"
        );
        // outside the checkout, as a registry's crate is, it builds as it would have
        assert_eq!(
            run(&wrapper, dir.as_path(), "fixture", &lib),
            "--crate-name fixture --crate-type lib"
        );
        // and so do a build script and a proc-macro
        let build = ["--crate-name", "build_script_build"];
        assert_eq!(
            run(&wrapper, &crate_dir, "build_script_build", &build),
            "--crate-name build_script_build"
        );
        let macros = ["--crate-name", "derive", "--crate-type", "proc-macro"];
        assert_eq!(
            run(&wrapper, &crate_dir, "derive", &macros),
            "--crate-name derive --crate-type proc-macro"
        );
        // a wrapper the user had set runs in turn, rustc as its first argument
        assert_eq!(
            run(&inner, &crate_dir, "fixture", &lib),
            "echo --crate-name fixture --crate-type lib -C instrument-coverage"
        );
    }

    /// Tools missing from the directory they are looked for in name the component that brings
    /// them, and the toolchain it goes on; both there are found
    #[test]
    fn missing_tools_name_the_component_to_install() {
        let dir = scratch("tools");
        let error = Tools::in_dir(dir.as_path(), None).unwrap_err().to_string();
        assert!(
            error.contains("`rustup component add llvm-tools`"),
            "{error}"
        );
        assert!(error.contains("llvm-profdata or llvm-cov"), "{error}");
        let error = Tools::in_dir(dir.as_path(), Some("+nightly".as_ref()))
            .unwrap_err()
            .to_string();
        assert!(
            error.contains("`rustup component add llvm-tools --toolchain nightly`"),
            "{error}"
        );
        // with one there, only the other is missing
        std::fs::write(dir.as_path().join("llvm-cov"), "").unwrap();
        let error = Tools::in_dir(dir.as_path(), None).unwrap_err().to_string();
        assert!(error.contains("has no llvm-profdata:"), "{error}");
        std::fs::write(dir.as_path().join("llvm-profdata"), "").unwrap();
        let tools = Tools::in_dir(dir.as_path(), None).unwrap();
        assert_eq!(tools.cov, dir.as_path().join("llvm-cov"));
    }
}
