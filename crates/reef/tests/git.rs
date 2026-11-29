//! reef's git module against git's CLI, which stays its oracle
//!
//! Each case makes scratch repos under cargo's target dir, with no remote, and works them with
//! real git. Every gix read is checked against what git's CLI answers for the same repo, and the
//! snapshot and the pin are read back through the CLI.

use reef::git::{Checkout, Pinned};
use std::path::{Path, PathBuf};
use std::process::Command;

/// Runs git in a directory as the tests' own author, with no one's config, returning its output
///
/// # Arguments
///
/// * `dir` - The directory to run in
/// * `args` - Git's arguments
fn git(dir: &Path, args: &[&str]) -> String {
    // from the directory alone, as this test's author
    let output = Command::new("git")
        .arg("-C")
        .arg(dir)
        .args([
            "-c",
            "user.name=test",
            "-c",
            "user.email=test@example.invalid",
        ])
        .args(["-c", "init.defaultBranch=main"])
        .args(args)
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env_remove("GIT_DIR")
        .env_remove("GIT_WORK_TREE")
        .env_remove("GIT_INDEX_FILE")
        .output()
        .expect("git runs");
    assert!(
        output.status.success(),
        "git {} in {}: {}",
        args.join(" "),
        dir.display(),
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8(output.stdout).unwrap().trim().to_string()
}

/// What git's CLI answers, or `None` where it fails, for answers a failure gives
///
/// # Arguments
///
/// * `dir` - The directory to run in
/// * `args` - Git's arguments
fn answer(dir: &Path, args: &[&str]) -> Option<String> {
    // the same command, its failure an answer
    let output = Command::new("git")
        .arg("-C")
        .arg(dir)
        .args(args)
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .output()
        .expect("git runs");
    output
        .status
        .success()
        .then(|| String::from_utf8(output.stdout).unwrap().trim().to_string())
}

/// A fresh directory for one case, under cargo's target dir
///
/// # Arguments
///
/// * `name` - The case's name
fn fresh(name: &str) -> PathBuf {
    // wipe what an earlier run left
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR"))
        .join("git")
        .join(name);
    if dir.exists() {
        std::fs::remove_dir_all(&dir).unwrap();
    }
    std::fs::create_dir_all(&dir).unwrap();
    dir.canonicalize().unwrap()
}

/// A repo on `main` with a commit of one file
///
/// # Arguments
///
/// * `dir` - Where to make it
fn repo(dir: &Path) -> PathBuf {
    // an empty repo, then a first commit
    std::fs::create_dir_all(dir).unwrap();
    git(dir, &["init", "-q"]);
    commit(dir, "a.txt", "one\n", "first");
    dir.canonicalize().unwrap()
}

/// Writes a file and commits it, returning the commit
///
/// # Arguments
///
/// * `dir` - The worktree
/// * `path` - The file's path in it
/// * `text` - What it holds
/// * `message` - The commit's message
fn commit(dir: &Path, path: &str, text: &str, message: &str) -> String {
    // write it, stage it, commit it
    std::fs::write(dir.join(path), text).unwrap();
    git(dir, &["add", path]);
    git(dir, &["commit", "-q", "-m", message]);
    git(dir, &["rev-parse", "HEAD"])
}

/// HEAD and its branch read as git reads them, detached and unborn included
#[test]
fn head_and_branch_match_the_cli() {
    let dir = fresh("head");
    let repo = repo(&dir.join("repo"));
    // on a branch
    let checkout = Checkout::open(&repo).unwrap();
    assert_eq!(
        checkout.head().unwrap(),
        answer(&repo, &["rev-parse", "HEAD"])
    );
    assert_eq!(
        checkout.branch().unwrap(),
        answer(&repo, &["symbolic-ref", "--short", "HEAD"])
    );
    assert_eq!(checkout.branch().unwrap().as_deref(), Some("main"));
    // from a directory deep in it, the worktree's root
    std::fs::create_dir_all(repo.join("src/deep")).unwrap();
    let deep = Checkout::open(&repo.join("src/deep")).unwrap();
    assert_eq!(deep.root(), repo);
    assert_eq!(deep.main_root().unwrap(), repo);
    // detached, there is a commit but no branch
    commit(&repo, "b.txt", "two\n", "second");
    git(&repo, &["checkout", "-q", "--detach", "HEAD~1"]);
    let detached = Checkout::open(&repo).unwrap();
    assert_eq!(
        detached.head().unwrap(),
        answer(&repo, &["rev-parse", "HEAD"])
    );
    assert_eq!(detached.branch().unwrap(), None);
    assert_eq!(answer(&repo, &["symbolic-ref", "--short", "HEAD"]), None);
    // and with no commit yet, a branch but no commit
    let unborn = dir.join("unborn");
    std::fs::create_dir_all(&unborn).unwrap();
    git(&unborn, &["init", "-q"]);
    let empty = Checkout::open(&unborn).unwrap();
    assert_eq!(empty.head().unwrap(), None);
    assert_eq!(
        answer(&unborn, &["rev-parse", "--verify", "--quiet", "HEAD"]),
        None
    );
    assert_eq!(empty.branch().unwrap().as_deref(), Some("main"));
}

/// A revision resolves to the commit git's `rev-parse` peels it to, or to none where git finds
/// none
#[test]
fn commit_resolves_as_rev_parse_does() {
    let dir = fresh("commit");
    let repo = repo(&dir.join("repo"));
    commit(&repo, "b.txt", "two\n", "second");
    // a tag, a tracking ref no fetch made, and a tree
    git(&repo, &["tag", "-a", "-m", "v1", "v1", "HEAD~1"]);
    let head = git(&repo, &["rev-parse", "HEAD"]);
    git(&repo, &["update-ref", "refs/remotes/origin/main", &head]);
    let tree = git(&repo, &["rev-parse", "HEAD^{tree}"]);
    let checkout = Checkout::open(&repo).unwrap();
    for rev in [
        "main",
        "HEAD",
        "HEAD~1",
        "v1",
        "origin/main",
        "refs/remotes/origin/main",
        head.as_str(),
        tree.as_str(),
        "nope",
        "origin/nope",
    ] {
        // git peels each to a commit, or answers nothing
        let peeled = format!("{rev}^{{commit}}");
        let expected = answer(&repo, &["rev-parse", "--verify", "--quiet", &peeled]);
        assert_eq!(checkout.commit(rev).unwrap(), expected, "{rev}");
    }
}

/// A branch's upstream is the tracking ref `@{upstream}` names, and none when it isn't set or
/// was never fetched
#[test]
fn upstream_matches_at_upstream() {
    let dir = fresh("upstream");
    let repo = repo(&dir.join("repo"));
    // a remote that is never fetched, its tracking ref written by hand
    git(&repo, &["remote", "add", "origin", "/nowhere/at/all"]);
    let head = git(&repo, &["rev-parse", "HEAD"]);
    git(&repo, &["update-ref", "refs/remotes/origin/main", &head]);
    git(
        &repo,
        &["branch", "-q", "--set-upstream-to=origin/main", "main"],
    );
    git(&repo, &["branch", "-q", "alone"]);
    // a branch whose upstream's tracking ref is gone
    git(&repo, &["update-ref", "refs/remotes/origin/gone", &head]);
    git(
        &repo,
        &["branch", "-q", "--track", "orphaned", "origin/gone"],
    );
    git(&repo, &["update-ref", "-d", "refs/remotes/origin/gone"]);
    let checkout = Checkout::open(&repo).unwrap();
    for branch in ["main", "alone", "orphaned"] {
        // git abbreviates the tracking ref, and fails for none or one gone
        let spec = format!("{branch}@{{upstream}}");
        let expected = answer(&repo, &["rev-parse", "--abbrev-ref", &spec]);
        assert_eq!(checkout.upstream(branch).unwrap(), expected, "{branch}");
    }
    assert_eq!(
        checkout.upstream("main").unwrap().as_deref(),
        Some("origin/main")
    );
}

/// A checkout's remotes are the URLs `git remote get-url` gives, with no user or password in
/// them, the current branch's upstream's remote first, then `origin`, then the rest by name
#[test]
fn remote_urls_match_git_remote_get_url() {
    let dir = fresh("remotes");
    let repo = repo(&dir.join("repo"));
    // with no remote, there are none
    assert!(Checkout::open(&repo).unwrap().remote_urls().is_empty());
    // three remotes, one URL with a token in it, and `main` tracking the last of them by name
    git(
        &repo,
        &[
            "remote",
            "add",
            "alpha",
            "https://ghp_token@example.com/o/alpha.git",
        ],
    );
    git(
        &repo,
        &["remote", "add", "origin", "git@example.com:o/reef.git"],
    );
    git(
        &repo,
        &[
            "remote",
            "add",
            "zeta",
            "ssh://git:hunter2@example.com/o/zeta.git",
        ],
    );
    git(&repo, &["config", "branch.main.remote", "zeta"]);
    git(&repo, &["config", "branch.main.merge", "refs/heads/main"]);
    // each is git's own URL, its user and password left out, in the order to try them
    let urls = Checkout::open(&repo).unwrap().remote_urls();
    assert_eq!(
        urls,
        [
            "ssh://example.com/o/zeta.git",
            "example.com:o/reef.git",
            "https://example.com/o/alpha.git",
        ]
    );
    for url in &urls {
        assert!(
            !url.contains("ghp_token") && !url.contains("hunter2"),
            "{url}"
        );
    }
    // a remote with no user is the URL git gives, as it gives it
    let plain = repo_with_remote(&dir.join("plain"), "/srv/reef.git");
    let expected = git(&plain, &["remote", "get-url", "origin"]);
    assert_eq!(Checkout::open(&plain).unwrap().remote_urls(), [expected]);
}

/// A fresh repo with one commit and an `origin`
///
/// # Arguments
///
/// * `dir` - Where to make it
/// * `url` - Its `origin`'s URL
fn repo_with_remote(dir: &Path, url: &str) -> PathBuf {
    // the repo, then the remote
    let repo = repo(dir);
    git(&repo, &["remote", "add", "origin", url]);
    repo
}

/// The default branch is the one `origin/HEAD` names, local if it can be, else `main` or
/// `master`, else none
#[test]
fn default_branch_follows_origin_head_then_the_usual_names() {
    let dir = fresh("default");
    let repo = repo(&dir.join("repo"));
    let head = git(&repo, &["rev-parse", "HEAD"]);
    // with no remote, the local `main`
    let checkout = Checkout::open(&repo).unwrap();
    assert_eq!(checkout.default_branch().unwrap().as_deref(), Some("main"));
    // `origin/HEAD` naming `trunk`, which has no local branch, then one that has
    git(&repo, &["update-ref", "refs/remotes/origin/trunk", &head]);
    git(
        &repo,
        &[
            "symbolic-ref",
            "refs/remotes/origin/HEAD",
            "refs/remotes/origin/trunk",
        ],
    );
    assert_eq!(
        Checkout::open(&repo)
            .unwrap()
            .default_branch()
            .unwrap()
            .as_deref(),
        Some("origin/trunk")
    );
    git(&repo, &["branch", "-q", "trunk"]);
    assert_eq!(
        Checkout::open(&repo)
            .unwrap()
            .default_branch()
            .unwrap()
            .as_deref(),
        Some("trunk")
    );
    // `master` where there is no `main`, and nothing where there is neither
    let other = dir.join("other");
    std::fs::create_dir_all(&other).unwrap();
    git(&other, &["init", "-q", "-b", "master"]);
    commit(&other, "a.txt", "one\n", "first");
    let checkout = Checkout::open(&other).unwrap();
    assert_eq!(
        checkout.default_branch().unwrap().as_deref(),
        Some("master")
    );
    git(&other, &["branch", "-q", "-m", "master", "dev"]);
    let checkout = Checkout::open(&other).unwrap();
    assert_eq!(checkout.default_branch().unwrap(), None);
}

/// merge-base agrees with git's for every pair of commits in a history with a merge, and
/// unrelated histories have none
#[test]
fn merge_base_matches_the_cli() {
    let dir = fresh("merge-base");
    let repo = repo(&dir.join("repo"));
    // main and a branch apart, then merged, then each moving on
    let mut commits = vec![git(&repo, &["rev-parse", "HEAD"])];
    git(&repo, &["checkout", "-q", "-b", "side"]);
    commits.push(commit(&repo, "s.txt", "side\n", "side one"));
    git(&repo, &["checkout", "-q", "main"]);
    commits.push(commit(&repo, "m.txt", "main\n", "main one"));
    git(&repo, &["merge", "-q", "--no-edit", "side"]);
    commits.push(git(&repo, &["rev-parse", "HEAD"]));
    commits.push(commit(&repo, "m.txt", "main two\n", "main two"));
    git(&repo, &["checkout", "-q", "side"]);
    commits.push(commit(&repo, "s.txt", "side two\n", "side two"));
    // and a history of its own
    git(&repo, &["checkout", "-q", "--orphan", "alone"]);
    commits.push(commit(&repo, "o.txt", "alone\n", "alone"));
    let checkout = Checkout::open(&repo).unwrap();
    for a in &commits {
        for b in &commits {
            let expected = answer(&repo, &["merge-base", a, b]);
            assert_eq!(checkout.merge_base(a, b).unwrap(), expected, "{a} {b}");
        }
    }
}

/// The snapshot holds the worktree as it is, staged, unstaged and untracked alike but not
/// what is ignored, and leaves the index as it was, in a linked worktree too
#[test]
fn snapshot_writes_the_worktree_and_leaves_the_index() {
    let dir = fresh("snapshot");
    let repo = repo(&dir.join("repo"));
    commit(&repo, ".gitignore", "target/\n", "ignore");
    commit(&repo, "gone.txt", "gone\n", "to delete");
    // a change staged, one not, a file untracked, one deleted, and one ignored
    std::fs::write(repo.join("a.txt"), "one, staged\n").unwrap();
    git(&repo, &["add", "a.txt"]);
    std::fs::write(repo.join("a.txt"), "one, staged, then edited\n").unwrap();
    std::fs::write(repo.join("new.txt"), "untracked\n").unwrap();
    std::fs::remove_file(repo.join("gone.txt")).unwrap();
    std::fs::create_dir_all(repo.join("target")).unwrap();
    std::fs::write(repo.join("target/out"), "ignored\n").unwrap();
    let status = git(&repo, &["status", "--porcelain"]);
    let staged = git(&repo, &["diff", "--cached", "--name-status"]);
    // the tree holds every file as the worktree has it, and nothing ignored or deleted
    let tree = Checkout::open(&repo).unwrap().snapshot().unwrap();
    let files = git(&repo, &["ls-tree", "-r", "--name-only", &tree]);
    assert_eq!(
        files.lines().collect::<Vec<_>>(),
        [".gitignore", "a.txt", "new.txt"]
    );
    let a = git(&repo, &["cat-file", "blob", &format!("{tree}:a.txt")]);
    assert_eq!(a, "one, staged, then edited");
    // the user's index and staging are as they were, and no copy is left behind
    assert_eq!(git(&repo, &["status", "--porcelain"]), status);
    assert_eq!(git(&repo, &["diff", "--cached", "--name-status"]), staged);
    let git_dir = repo.join(".git");
    let left = std::fs::read_dir(&git_dir).unwrap();
    assert!(
        !left
            .flatten()
            .any(|e| e.file_name().to_string_lossy().starts_with("reef-"))
    );
    // a linked worktree's snapshot is its own, from its own index
    let linked = dir.join("linked");
    git(
        &repo,
        &[
            "worktree",
            "add",
            "-q",
            "-b",
            "linked",
            linked.to_str().unwrap(),
        ],
    );
    let linked = linked.canonicalize().unwrap();
    std::fs::write(linked.join("b.txt"), "linked only\n").unwrap();
    let checkout = Checkout::open(&linked).unwrap();
    assert_eq!(checkout.root(), linked);
    assert_eq!(checkout.main_root().unwrap(), repo);
    let tree = checkout.snapshot().unwrap();
    let files = git(&repo, &["ls-tree", "-r", "--name-only", &tree]);
    assert_eq!(
        files.lines().collect::<Vec<_>>(),
        [".gitignore", "a.txt", "b.txt", "gone.txt"]
    );
    assert_eq!(git(&linked, &["status", "--porcelain"]), "?? b.txt");
}

/// A pin is a commit of the start's tree whose parent is the start, written as reef, and
/// taking it back puts its ref as it was, but never over a later pin
#[test]
fn pin_reads_back_through_the_cli_and_unpin_puts_it_back() {
    let dir = fresh("pin");
    let repo = repo(&dir.join("repo"));
    let start = git(&repo, &["rev-parse", "HEAD"]);
    std::fs::write(repo.join("wip.txt"), "uncommitted\n").unwrap();
    let checkout = Checkout::open(&repo).unwrap();
    let tree = checkout.snapshot().unwrap();
    // the first pin of a node finds no ref there
    let name = "refs/reef/start/central/C30";
    let first = checkout
        .pin(name, &tree, &start, "reef: C30 started")
        .unwrap();
    assert_eq!(first.previous, None);
    assert_eq!(git(&repo, &["rev-parse", name]), first.id);
    assert_eq!(
        git(&repo, &["rev-parse", &format!("{name}^{{tree}}")]),
        tree
    );
    assert_eq!(git(&repo, &["rev-parse", &format!("{name}^")]), start);
    let who = git(
        &repo,
        &["log", "-1", "--format=%an <%ae>|%cn <%ce>|%s", name],
    );
    assert_eq!(
        who,
        "reef <reef@localhost>|reef <reef@localhost>|reef: C30 started"
    );
    assert_eq!(
        checkout.ref_id(name).unwrap().as_deref(),
        Some(first.id.as_str())
    );
    assert_eq!(checkout.tree_of(&first.id).unwrap(), tree);
    // a second pin names the first as what it replaced, and taking it back restores the first
    std::fs::write(repo.join("wip.txt"), "more\n").unwrap();
    let again = checkout.snapshot().unwrap();
    let second = checkout
        .pin(name, &again, &start, "reef: C30 started")
        .unwrap();
    assert_eq!(second.previous.as_deref(), Some(first.id.as_str()));
    checkout.unpin(&second).unwrap();
    assert_eq!(git(&repo, &["rev-parse", name]), first.id);
    // a pin taken back after a later one is refused, leaving the later one
    let later = checkout
        .pin(name, &again, &start, "reef: C30 started again")
        .unwrap();
    assert_ne!(later.id, second.id);
    let stale = Pinned {
        id: second.id.clone(),
        ..second
    };
    assert!(checkout.unpin(&stale).is_err());
    assert_eq!(git(&repo, &["rev-parse", name]), later.id);
    // and a pin of a ref that didn't exist is taken back by deleting it
    checkout.unpin(&later).unwrap();
    checkout.unpin(&first).unwrap();
    assert_eq!(
        answer(&repo, &["rev-parse", "--verify", "--quiet", name]),
        None
    );
    assert!(!checkout.has_ref(name).unwrap());
}

#[path = "support/oracle.rs"]
mod oracle;

/// Writes files into a worktree, making their directories, each from its path and its bytes
///
/// # Arguments
///
/// * `dir` - The worktree
/// * `files` - Each file's path and what it holds
fn write_all(dir: &Path, files: &[(&str, &[u8])]) {
    for (path, bytes) in files {
        // its directory first, as git would check it out
        let path = dir.join(path);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, bytes).unwrap();
    }
}

/// Commits everything in a worktree, returning the commit
///
/// # Arguments
///
/// * `dir` - The worktree
/// * `message` - The commit's message
fn commit_all(dir: &Path, message: &str) -> String {
    // stage it all, then commit it
    git(dir, &["add", "-A"]);
    git(dir, &["commit", "-q", "-m", message]);
    git(dir, &["rev-parse", "HEAD"])
}

/// A file of numbered lines, each `line N`, for edits that leave most of it alone
///
/// # Arguments
///
/// * `count` - How many lines
fn numbered(count: usize) -> String {
    (1..=count).map(|n| format!("line {n}\n")).collect()
}

/// The diff gix takes is the one git's CLI shows: every kind of change, between commits and
/// between trees, hunk by hunk and line by line
#[test]
fn diff_matches_git_diff() {
    use std::os::unix::fs::{PermissionsExt, symlink};
    let dir = fresh("diff");
    let repo = repo(&dir.join("repo"));
    // a base holding every kind of file a change can touch
    let functions = "fn a() {\n    1\n}\n\nfn b() {\n    2\n}\n";
    write_all(
        &repo,
        &[
            ("edited.txt", numbered(40).as_bytes()),
            ("gone.txt", b"to be deleted\n"),
            ("renamed.txt", numbered(20).as_bytes()),
            ("moved/edited.txt", numbered(30).as_bytes()),
            ("run.sh", b"#!/bin/sh\necho hi\n"),
            ("blob.bin", b"\x00\x01\x02 binary\n"),
            ("crlf.txt", b"one\r\ntwo\r\nthree\r\n"),
            ("no newline.txt", b"first\nlast"),
            ("slide.rs", functions.as_bytes()),
            ("deep/er/still/é.txt", b"unicode\n"),
        ],
    );
    symlink("edited.txt", repo.join("link")).unwrap();
    let base = commit_all(&repo, "base");
    // then a change of every kind
    let mut edited = numbered(40).replace("line 3\n", "line three\n");
    edited = edited.replace("line 30\n", "line 30\nline 30.5\n");
    let slid = "fn a() {\n    1\n}\n\nfn c() {\n    3\n}\n\nfn b() {\n    2\n}\n";
    write_all(
        &repo,
        &[
            ("edited.txt", edited.as_bytes()),
            (
                "moved/edited.txt",
                numbered(30).replace("line 2\n", "line two\n").as_bytes(),
            ),
            ("blob.bin", b"\x00\x01\x03 binary, changed\n"),
            ("crlf.txt", b"one\r\n2\r\nthree\r\n"),
            ("no newline.txt", b"first\nlast, still no newline"),
            ("slide.rs", slid.as_bytes()),
            ("new/added.txt", b"a new file\n"),
            ("deep/er/still/é.txt", b"unicode, edited\n"),
        ],
    );
    std::fs::remove_file(repo.join("gone.txt")).unwrap();
    std::fs::rename(repo.join("renamed.txt"), repo.join("now named.txt")).unwrap();
    std::fs::rename(
        repo.join("moved/edited.txt"),
        repo.join("moved/edited too.txt"),
    )
    .unwrap();
    let mut mode = std::fs::metadata(repo.join("run.sh"))
        .unwrap()
        .permissions();
    mode.set_mode(0o755);
    std::fs::set_permissions(repo.join("run.sh"), mode).unwrap();
    std::fs::remove_file(repo.join("link")).unwrap();
    symlink("now named.txt", repo.join("link")).unwrap();
    let head = commit_all(&repo, "head");
    // between the commits, and between their trees, gix's diff is git's
    let checkout = Checkout::open(&repo).unwrap();
    let ours = checkout.diff(&base, &head).unwrap();
    let theirs = oracle::git_diff(&repo, &base, &head);
    assert_eq!(ours, theirs);
    let base_tree = checkout.tree_of(&base).unwrap();
    let head_tree = checkout.tree_of(&head).unwrap();
    assert_eq!(checkout.diff(&base_tree, &head_tree).unwrap(), theirs);
    // and it holds every kind of change it was given
    let path = |path: &str| ours.iter().find(|file| file.path() == path).unwrap();
    assert_eq!(path("gone.txt").status, reef_api::FileStatus::Deleted);
    assert_eq!(path("now named.txt").status, reef_api::FileStatus::Renamed);
    assert_eq!(
        path("moved/edited too.txt").status,
        reef_api::FileStatus::Renamed
    );
    assert_eq!(path("new/added.txt").status, reef_api::FileStatus::Added);
    assert_eq!(path("run.sh").new_mode.as_deref(), Some("100755"));
    assert_eq!(path("link").new_mode.as_deref(), Some("120000"));
    assert!(path("blob.bin").binary && path("blob.bin").hunks.is_empty());
    assert_eq!(path("edited.txt").hunks.len(), 2);
    assert!(
        path("crlf.txt").hunks[0]
            .lines
            .iter()
            .any(|line| line.text == "2\r")
    );
    let last = path("no newline.txt").hunks[0].lines.last().unwrap();
    assert!(last.no_newline, "{last:?}");
    // a diff of a tree with itself is empty
    assert!(checkout.diff(&head, &head).unwrap().is_empty());
}

/// A merge of trees through gix writes the tree `git merge-tree --write-tree` writes, and names
/// the same conflicted files: a clean merge, a conflict on one line, a delete against an edit,
/// an add on both sides, and a rename against an edit
#[test]
fn merge_trees_writes_git_merge_trees_tree() {
    let dir = fresh("merge");
    let repo = repo(&dir.join("repo"));
    write_all(
        &repo,
        &[
            ("shared.txt", numbered(20).as_bytes()),
            ("conflict.txt", b"one\ntwo\nthree\n"),
            ("deleted.txt", b"keep me\n"),
            ("renamed.txt", numbered(20).as_bytes()),
        ],
    );
    let base = commit_all(&repo, "base");
    // each case: what our side and their side change, from the same base, `None` deleting
    type Side = Vec<(&'static str, Option<Vec<u8>>)>;
    let lines = |from: &str, to: &str| Some(numbered(20).replace(from, to).into_bytes());
    let text = |text: &str| Some(text.as_bytes().to_vec());
    let cases: [(&str, Side, Side); 5] = [
        (
            "clean",
            vec![("shared.txt", lines("line 2\n", "two\n"))],
            vec![("shared.txt", lines("line 19\n", "nineteen\n"))],
        ),
        (
            "one-line",
            vec![("conflict.txt", text("one\nours\nthree\n"))],
            vec![("conflict.txt", text("one\ntheirs\nthree\n"))],
        ),
        (
            "delete-edit",
            vec![("deleted.txt", None)],
            vec![("deleted.txt", text("edited\n"))],
        ),
        (
            "add-add",
            vec![("both.txt", text("ours\n"))],
            vec![("both.txt", text("theirs\n"))],
        ),
        (
            "rename-edit",
            vec![
                ("renamed.txt", None),
                ("now renamed.txt", Some(numbered(20).into_bytes())),
            ],
            vec![("renamed.txt", lines("line 10\n", "ten\n"))],
        ),
    ];
    let checkout = Checkout::open(&repo).unwrap();
    let base_tree = checkout.tree_of(&base).unwrap();
    for (name, ours, theirs) in cases {
        // each side a commit off the base, read as its tree
        let side = |files: Side, label: &str| -> String {
            git(&repo, &["checkout", "-q", "--detach", &base]);
            for (path, bytes) in files {
                match bytes {
                    Some(bytes) => write_all(&repo, &[(path, bytes.as_slice())]),
                    None => std::fs::remove_file(repo.join(path)).unwrap(),
                }
            }
            let commit = commit_all(&repo, &format!("{name}: {label}"));
            checkout.tree_of(&commit).unwrap()
        };
        let ours = side(ours, "ours");
        let theirs = side(theirs, "theirs");
        let merged = checkout.merge_trees(&base_tree, &ours, &theirs).unwrap();
        let (tree, conflicts) = oracle::git_merge_tree(&repo, &base_tree, &ours, &theirs);
        assert_eq!(merged.tree, tree, "{name}: gix wrote another tree");
        assert_eq!(
            merged.conflicts, conflicts,
            "{name}: gix named other conflicts"
        );
        // only the clean merge and the rename against an edit merged cleanly
        let clean = matches!(name, "clean" | "rename-edit");
        assert_eq!(
            merged.conflicts.is_empty(),
            clean,
            "{name}: {:?}",
            merged.conflicts
        );
    }
}

/// A seal takes every tracked file as the worktree has it and a staged new one, leaves out
/// untracked files unless its base holds them, and leaves the user's index as it was
#[test]
fn seal_snapshot_takes_what_is_tracked() {
    let dir = fresh("seal");
    let repo = repo(&dir.join("repo"));
    write_all(
        &repo,
        &[(".gitignore", b"*.log\n"), ("b.txt", b"to be deleted\n")],
    );
    commit_all(&repo, "base");
    // a start that took untracked files along, one named like a pattern
    write_all(
        &repo,
        &[
            ("left.txt", b"left by an earlier node\n"),
            ("w*.txt", b"a star in its name\n"),
        ],
    );
    let checkout = Checkout::open(&repo).unwrap();
    let base = checkout.snapshot().unwrap();
    // then the node's work: tracked files edited and deleted, a new file staged, the start's
    // leftovers edited, and untracked and ignored files it never added
    write_all(
        &repo,
        &[
            ("a.txt", b"one, edited\n"),
            ("c.txt", b"staged\n"),
            ("left.txt", b"left, and edited\n"),
            ("wild.txt", b"matches w*.txt as a pattern\n"),
            ("__pycache__/x.cpython-312.pyc", b"\x00bytecode"),
            ("debug.log", b"ignored\n"),
        ],
    );
    std::fs::remove_file(repo.join("b.txt")).unwrap();
    git(&repo, &["add", "c.txt"]);
    let status = git(&repo, &["status", "--porcelain", "--untracked-files=all"]);
    // the seal holds what is tracked and what the base held, as the worktree has them
    let sealed = checkout.seal_snapshot(&base).unwrap();
    let files = git(&repo, &["ls-tree", "-r", "--name-only", &sealed]);
    assert_eq!(
        files.lines().collect::<Vec<_>>(),
        [".gitignore", "a.txt", "c.txt", "left.txt", "w*.txt"]
    );
    let blob = |path: &str| git(&repo, &["cat-file", "blob", &format!("{sealed}:{path}")]);
    assert_eq!(blob("a.txt"), "one, edited");
    assert_eq!(blob("left.txt"), "left, and edited");
    // so its diff from the base is the node's own, and git's CLI shows the same
    let diff = checkout.diff(&base, &sealed).unwrap();
    let paths: Vec<&str> = diff.iter().map(|file| file.path()).collect();
    assert_eq!(paths, ["a.txt", "b.txt", "c.txt", "left.txt"]);
    assert_eq!(diff, oracle::git_diff(&repo, &base, &sealed));
    // and the user's index and staging are as they were, with no copy left behind
    assert_eq!(
        git(&repo, &["status", "--porcelain", "--untracked-files=all"]),
        status
    );
    let left = std::fs::read_dir(repo.join(".git")).unwrap();
    assert!(
        !left
            .flatten()
            .any(|e| e.file_name().to_string_lossy().starts_with("reef-"))
    );
}

/// Commits a message as written, nothing staged, returning the commit
///
/// # Arguments
///
/// * `dir` - The worktree
/// * `message` - The whole message, its paragraphs split by blank lines
fn commit_message(dir: &Path, message: &str) -> String {
    // an empty commit keeps the message as the case wrote it, cleaned up as git cleans one
    git(dir, &["commit", "-q", "--allow-empty", "-m", message]);
    git(dir, &["rev-parse", "HEAD"])
}

/// A trailer's values are read off the commits a head reaches past those hidden, as `git log`
/// parses them: from the last paragraph alone, the token whatever its case, a merged branch's
/// commits included, with each commit's author and when it was authored
#[test]
fn trailers_match_git_log() {
    let dir = fresh("trailers");
    let repo = repo(&dir.join("repo"));
    // a commit on main naming a thread, which the walk hides
    let hidden = commit_message(&repo, "Earlier\n\nReef-Resolves: 1");
    git(&repo, &["checkout", "-q", "-b", "node"]);
    // one trailer, several in one, another token beside them, and its case changed
    let one = commit_message(&repo, "Take the lock\n\nWhy it raced.\n\nReef-Resolves: 4");
    let many = commit_message(
        &repo,
        "Fix two\n\nReef-Resolves: 5, 6\nreef-resolves: #7\nSigned-off-by: test <t@example.invalid>",
    );
    // a trailer's token in a paragraph before the last is prose, and a subject is no trailer
    commit_message(
        &repo,
        "Prose\n\nReef-Resolves: 8 sits here\n\nThen more prose.",
    );
    commit_message(&repo, "Reef-Resolves: 9");
    // a side branch merged in, its commit's trailer read too
    git(&repo, &["checkout", "-q", "-b", "side", &hidden]);
    let side = commit_message(&repo, "From the side\n\nReef-Resolves: 10");
    git(&repo, &["checkout", "-q", "node"]);
    git(&repo, &["merge", "-q", "--no-ff", "--no-edit", "side"]);
    let head = git(&repo, &["rev-parse", "HEAD"]);
    // read through gix, past the hidden commit
    let checkout = Checkout::open(&repo).unwrap();
    let trailed = checkout
        .trailers(&head, &[&hidden], "Reef-Resolves")
        .unwrap();
    let mut read: Vec<(String, Vec<String>)> = trailed
        .iter()
        .map(|trailed| (trailed.commit.commit.clone(), trailed.values.clone()))
        .collect();
    read.sort();
    // and what git's log parses, a commit carrying none left out
    let format = "--format=%H%x00%(trailers:key=Reef-Resolves,valueonly,separator=%x01)%x02";
    let range = format!("^{hidden}");
    let log = git(&repo, &["log", format, &head, &range]);
    let mut expected: Vec<(String, Vec<String>)> = log
        .split('\u{2}')
        .filter_map(|entry| {
            let (commit, values) = entry.trim().split_once('\0')?;
            let values: Vec<String> = values
                .split('\u{1}')
                .map(|value| value.trim().to_string())
                .filter(|value| !value.is_empty())
                .collect();
            (!values.is_empty()).then(|| (commit.to_string(), values))
        })
        .collect();
    expected.sort();
    assert_eq!(read, expected);
    let commits: Vec<&str> = read.iter().map(|(commit, _)| commit.as_str()).collect();
    let mut named = vec![one.as_str(), many.as_str(), side.as_str()];
    named.sort();
    assert_eq!(commits, named);
    // the node's own line of commits comes oldest first
    let order: Vec<&str> = trailed
        .iter()
        .map(|trailed| trailed.commit.commit.as_str())
        .filter(|commit| *commit != side)
        .collect();
    assert_eq!(order, [one.as_str(), many.as_str()]);
    // each with its summary, its author and when it was authored, as git shows them
    for trailed in &trailed {
        let commit = &trailed.commit;
        let shown = git(
            &repo,
            &["show", "-s", "--format=%s%x00%ae%x00%at", &commit.commit],
        );
        let expected = format!("{}\0{}\0{}", commit.summary, commit.author, commit.authored);
        assert_eq!(shown, expected);
    }
    // a head the hidden commit holds reads nothing
    assert!(
        checkout
            .trailers(&hidden, &[&hidden], "Reef-Resolves")
            .unwrap()
            .is_empty()
    );
}

/// Runs git as the tests' own author, answering whether it succeeded, for a command that may
/// stop partway, as a rebase that conflicts does
///
/// # Arguments
///
/// * `dir` - The directory to run in
/// * `args` - Git's arguments
fn succeeds(dir: &Path, args: &[&str]) -> bool {
    // as `git` runs it, its failure an answer
    Command::new("git")
        .arg("-C")
        .arg(dir)
        .args([
            "-c",
            "user.name=test",
            "-c",
            "user.email=test@example.invalid",
        ])
        .args(args)
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env_remove("GIT_DIR")
        .env_remove("GIT_WORK_TREE")
        .env_remove("GIT_INDEX_FILE")
        .output()
        .expect("git runs")
        .status
        .success()
}

/// Whether git keeps a rebase's markers in a worktree's own git dir, as its prompt reads them
///
/// # Arguments
///
/// * `dir` - The worktree
fn rebase_markers(dir: &Path) -> bool {
    // each marker where git names it for this worktree
    ["rebase-merge", "rebase-apply"].iter().any(|marker| {
        let path = git(
            dir,
            &["rev-parse", "--path-format=absolute", "--git-path", marker],
        );
        Path::new(&path).exists()
    })
}

/// A rebase stopped by a conflict is read from the worktree's own git dir, through either of
/// git's backends, and no other worktree of the repo is rebasing for it
#[test]
fn rebasing_is_read_from_the_worktrees_own_git_dir() {
    let dir = fresh("rebasing");
    let repo = repo(&dir.join("repo"));
    // a branch and main, each changing the same line
    git(&repo, &["checkout", "-q", "-b", "node"]);
    commit(&repo, "a.txt", "node's\n", "node's line");
    git(&repo, &["checkout", "-q", "main"]);
    commit(&repo, "a.txt", "main's\n", "main's line");
    git(&repo, &["checkout", "-q", "node"]);
    // a linked worktree of the repo, on a branch of its own
    let linked = dir.join("linked");
    git(
        &repo,
        &[
            "worktree",
            "add",
            "-q",
            "-b",
            "other",
            linked.to_str().unwrap(),
            "main",
        ],
    );
    let other = Checkout::open(&linked).unwrap();
    // nothing is rebasing yet
    assert!(!Checkout::open(&repo).unwrap().rebasing());
    assert!(!rebase_markers(&repo));
    for backend in ["--merge", "--apply"] {
        // the rebase stops at the conflict, its markers left in the main worktree's git dir
        assert!(!succeeds(&repo, &["rebase", backend, "main"]));
        assert!(rebase_markers(&repo), "{backend} left no marker");
        assert!(Checkout::open(&repo).unwrap().rebasing(), "{backend}");
        // the linked worktree has its own git dir, which holds none
        assert!(!rebase_markers(&linked));
        assert!(!other.rebasing(), "{backend}");
        // and once it is given up, nothing is rebasing again
        git(&repo, &["rebase", "--abort"]);
        assert!(!rebase_markers(&repo));
        assert!(!Checkout::open(&repo).unwrap().rebasing(), "{backend}");
    }
    // a rebase in the linked worktree is its own too
    git(&linked, &["checkout", "-q", "-b", "linked-node"]);
    commit(&linked, "a.txt", "linked's\n", "linked's line");
    git(&repo, &["checkout", "-q", "main"]);
    commit(&repo, "a.txt", "main's again\n", "main's line again");
    assert!(!succeeds(&linked, &["rebase", "main"]));
    assert!(Checkout::open(&linked).unwrap().rebasing());
    assert!(!Checkout::open(&repo).unwrap().rebasing());
    git(&linked, &["rebase", "--abort"]);
}

/// A walk lists a head's commits past those hidden, oldest first, as `git log --reverse` does,
/// marking merges; a change is found again once a rebase rewrites it, by who wrote it, when and
/// under what summary, but never past what is hidden; and a commit a remote branch holds says
/// which
#[test]
fn a_change_is_found_again_after_a_rebase_and_a_remote_says_what_it_holds() {
    let dir = fresh("changes");
    let repo = repo(&dir.join("repo"));
    let first = git(&repo, &["rev-parse", "HEAD"]);
    // a branch with two commits, and a side branch merged into it
    git(&repo, &["checkout", "-q", "-b", "work"]);
    let a = commit(&repo, "b.txt", "two\n", "Add b");
    git(&repo, &["checkout", "-q", "-b", "side", "main"]);
    commit(&repo, "c.txt", "three\n", "Add c");
    git(&repo, &["checkout", "-q", "work"]);
    git(
        &repo,
        &["merge", "-q", "--no-ff", "-m", "Merge side", "side"],
    );
    commit(&repo, "d.txt", "four\n", "Add d");
    let checkout = Checkout::open(&repo).unwrap();
    let head = checkout.head().unwrap().unwrap();
    // the walk past main is git log's, oldest first, the merge marked
    let walked = checkout.walk(&head, &[&first]).unwrap();
    let expected = git(&repo, &["log", "--reverse", "--format=%H", "main..HEAD"]);
    let ids: Vec<&str> = walked
        .iter()
        .map(|walked| walked.commit.commit.as_str())
        .collect();
    assert_eq!(ids, expected.lines().collect::<Vec<_>>());
    let merges: Vec<&str> = walked
        .iter()
        .filter(|walked| walked.merges)
        .map(|walked| walked.commit.summary.as_str())
        .collect();
    assert_eq!(merges, ["Merge side"]);
    // the change `Add b` was, as a capture read it
    let change = walked
        .iter()
        .find(|walked| walked.commit.commit == a)
        .unwrap()
        .commit
        .clone();
    assert_eq!(
        checkout.find_change(&head, &[&first], &change).unwrap(),
        Some(a.clone())
    );
    // squashing a fixup into it rewrites it, and it is found again by the change it is
    std::fs::write(repo.join("b.txt"), "two, fixed\n").unwrap();
    git(
        &repo,
        &[
            "commit",
            "-qa",
            &format!("--fixup={a}"),
            "--trailer",
            "Reef-Resolves: 12",
        ],
    );
    let fixup = git(&repo, &["log", "-1", "--format=%B"]);
    assert!(fixup.ends_with("Reef-Resolves: 12"), "{fixup}");
    git(
        &repo,
        &[
            "-c",
            "sequence.editor=true",
            "rebase",
            "-q",
            "-i",
            "--autosquash",
            "--rebase-merges",
            &format!("{a}~1"),
        ],
    );
    let checkout = Checkout::open(&repo).unwrap();
    let head = checkout.head().unwrap().unwrap();
    let rewritten = git(
        &repo,
        &["log", "--format=%H", "--grep=^Add b$", "main..HEAD"],
    );
    assert_ne!(rewritten, a);
    assert_eq!(
        git(&repo, &["show", &format!("{rewritten}:b.txt")]),
        "two, fixed"
    );
    assert_eq!(
        checkout.find_change(&head, &[&first], &change).unwrap(),
        Some(rewritten.clone())
    );
    // the merge was kept, and the fixup folded away
    assert_eq!(
        git(&repo, &["log", "--merges", "--format=%s", "main..HEAD"]),
        "Merge side"
    );
    assert!(
        git(&repo, &["log", "--format=%s", "main..HEAD"])
            .lines()
            .all(|summary| !summary.starts_with("fixup!"))
    );
    // hidden, it is no change of the walk's, and a change never made is none either
    assert_eq!(
        checkout.find_change(&head, &[&rewritten], &change).unwrap(),
        None
    );
    let never = reef_api::ResolvingCommit {
        commit: "f".repeat(40),
        summary: "Add b".to_string(),
        author: change.author.clone(),
        authored: change.authored + 1,
    };
    assert_eq!(
        checkout.find_change(&head, &[&first], &never).unwrap(),
        None
    );
    // a hidden commit the repo doesn't have hides nothing
    let missing = "e".repeat(40);
    assert_eq!(
        checkout
            .find_change(&head, &[&missing, &first], &change)
            .unwrap(),
        Some(rewritten.clone())
    );
    // no remote holds it, until one is fetched that does, and not its descendants
    assert_eq!(checkout.on_remote(&rewritten).unwrap(), None);
    git(
        &repo,
        &["update-ref", "refs/remotes/origin/work", &rewritten],
    );
    let checkout = Checkout::open(&repo).unwrap();
    assert_eq!(
        checkout.on_remote(&rewritten).unwrap().as_deref(),
        Some("refs/remotes/origin/work")
    );
    assert_eq!(
        checkout.on_remote(&first).unwrap().as_deref(),
        Some("refs/remotes/origin/work")
    );
    assert_eq!(checkout.on_remote(&head).unwrap(), None);
    // and only the first commit is a root
    assert!(checkout.is_root(&first).unwrap());
    assert!(!checkout.is_root(&rewritten).unwrap());
}

/// The empty tree's id, the base a seal starts from in a repo with no commit
const EMPTY_TREE: &str = "4b825dc642cb6eb9a060e54bf8d69288fbee4904";

/// One worktree a snapshot is checked on against git's CLI
struct SnapshotCase {
    /// Its name, which names its directory
    name: &'static str,
    /// Builds it in a fresh directory, returning the worktree to snapshot
    build: fn(&Path) -> PathBuf,
}

/// Makes a symlink in a worktree, its directory first
///
/// # Arguments
///
/// * `dir` - The worktree
/// * `path` - The link's path in it
/// * `target` - What it points at, as written
fn link(dir: &Path, path: &str, target: &str) {
    // a link made fresh, replacing whatever was there
    let path = dir.join(path);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    let _ = std::fs::remove_file(&path);
    std::os::unix::fs::symlink(target, path).unwrap();
}

/// Sets a file's permission bits, as `chmod` would
///
/// # Arguments
///
/// * `dir` - The worktree
/// * `path` - The file's path in it
/// * `mode` - The bits, such as `0o755`
fn chmod(dir: &Path, path: &str, mode: u32) {
    use std::os::unix::fs::PermissionsExt;
    std::fs::set_permissions(dir.join(path), std::fs::Permissions::from_mode(mode)).unwrap();
}

/// A repo of its own beside the case's, with one commit, for a submodule or a nested repo
///
/// # Arguments
///
/// * `dir` - Where to make it
/// * `file` - The file its commit holds
fn other_repo(dir: &Path, file: &str) -> PathBuf {
    // an empty repo, then a first commit
    std::fs::create_dir_all(dir).unwrap();
    git(dir, &["init", "-q"]);
    commit(dir, file, "its own\n", "its first");
    dir.canonicalize().unwrap()
}

/// Staged, unstaged, untracked, deleted and ignored files, nested ignore files, a tracked file an
/// ignore file names, and a file whose deletion is staged while it is still there
fn ordinary(dir: &Path) -> PathBuf {
    let repo = repo(&dir.join("repo"));
    write_all(
        &repo,
        &[
            (".gitignore", b"*.log\nbuild/\n"),
            ("b.txt", b"to delete\n"),
            ("c.txt", b"unstaged, still there\n"),
            ("deep/x/y.txt", b"deep\n"),
        ],
    );
    git(&repo, &["add", "."]);
    std::fs::write(repo.join("tracked.log"), "tracked, though ignored\n").unwrap();
    git(&repo, &["add", "-f", "tracked.log"]);
    git(&repo, &["commit", "-q", "-m", "base"]);
    // the work: an edit staged then edited again, a deletion, a file unstaged but kept
    std::fs::write(repo.join("a.txt"), "staged\n").unwrap();
    git(&repo, &["add", "a.txt"]);
    std::fs::write(repo.join("a.txt"), "staged, then edited\n").unwrap();
    std::fs::remove_file(repo.join("b.txt")).unwrap();
    git(&repo, &["rm", "-q", "--cached", "c.txt"]);
    // new files, deep and shallow, ignored ones, a nested ignore file, and the tracked log edited
    write_all(
        &repo,
        &[
            ("new.txt", b"untracked\n"),
            ("deep/x/z.txt", b"untracked, deep\n"),
            ("newdir/sub/f.txt", b"untracked, in a new dir\n"),
            ("newdir/.gitignore", b"*.tmp\n"),
            ("newdir/skip.tmp", b"ignored by the nested file\n"),
            ("debug.log", b"ignored\n"),
            ("build/out", b"ignored dir\n"),
            ("tracked.log", b"tracked, though ignored, edited\n"),
            ("empty-file", b""),
        ],
    );
    std::fs::create_dir_all(repo.join("empty-dir")).unwrap();
    repo
}

/// Symlinks retargeted, turned into files and back, dangling, and pointing at a directory
fn symlinks(dir: &Path) -> PathBuf {
    let repo = repo(&dir.join("repo"));
    link(&repo, "l1", "a.txt");
    link(&repo, "l2", "a.txt");
    write_all(&repo, &[("f.txt", b"a file\n"), ("deep/in.txt", b"in\n")]);
    commit_all(&repo, "links");
    // retargeted, replaced by a file, a file replaced by one, a new dangling one and one to a dir
    link(&repo, "l1", "deep/in.txt");
    std::fs::remove_file(repo.join("l2")).unwrap();
    std::fs::write(repo.join("l2"), "a file now\n").unwrap();
    link(&repo, "f.txt", "a.txt");
    link(&repo, "dangling", "nowhere/at/all");
    link(&repo, "to-dir", "deep");
    repo
}

/// Links checked out as files where `core.symlinks` is false: one as git writes it, one edited,
/// and a real link made anyway
fn no_symlinks(dir: &Path) -> PathBuf {
    let repo = repo(&dir.join("repo"));
    link(&repo, "kept", "a.txt");
    link(&repo, "edited", "a.txt");
    commit_all(&repo, "links");
    git(&repo, &["config", "core.symlinks", "false"]);
    // as a checkout without links writes them, one of them then edited
    for (path, text) in [("kept", "a.txt"), ("edited", "b.txt")] {
        std::fs::remove_file(repo.join(path)).unwrap();
        std::fs::write(repo.join(path), text).unwrap();
    }
    link(&repo, "real", "a.txt");
    repo
}

/// The executable bit set and cleared, alone and with an edit, and a new executable file
fn exec_bit(dir: &Path) -> PathBuf {
    let repo = repo(&dir.join("repo"));
    write_all(
        &repo,
        &[
            ("run.sh", b"#!/bin/sh\n"),
            ("edited.sh", b"#!/bin/sh\n"),
            ("plain.txt", b"plain\n"),
        ],
    );
    chmod(&repo, "run.sh", 0o755);
    chmod(&repo, "edited.sh", 0o755);
    commit_all(&repo, "modes");
    // cleared, set, cleared with an edit, and a new one
    chmod(&repo, "run.sh", 0o644);
    chmod(&repo, "plain.txt", 0o755);
    std::fs::write(repo.join("edited.sh"), "#!/bin/sh\necho edited\n").unwrap();
    chmod(&repo, "edited.sh", 0o644);
    std::fs::write(repo.join("tool.sh"), "#!/bin/sh\n").unwrap();
    chmod(&repo, "tool.sh", 0o750);
    repo
}

/// The same changes of mode where `core.fileMode` is false, which keeps each file's mode
fn exec_bit_untrusted(dir: &Path) -> PathBuf {
    // the changes, then the bit no longer trusted
    let repo = exec_bit(dir);
    git(&repo, &["config", "core.fileMode", "false"]);
    repo
}

/// A submodule moved to a new commit, one left dirty, one never checked out, a repo embedded
/// with no `.gitmodules`, and an untracked nested repo
fn submodules(dir: &Path) -> PathBuf {
    let repo = repo(&dir.join("repo"));
    let upstream = other_repo(&dir.join("upstream"), "up.txt");
    let upstream = upstream.to_str().unwrap();
    let add = ["-c", "protocol.file.allow=always", "submodule", "add", "-q"];
    for name in ["moved", "dirty", "unchecked"] {
        let mut args = add.to_vec();
        args.extend([upstream, name]);
        git(&repo, &args);
    }
    other_repo(&repo.join("embedded"), "e.txt");
    git(&repo, &["add", "embedded"]);
    git(&repo, &["commit", "-q", "-m", "submodules"]);
    // one moves on, one is edited, one is put away, the embedded one moves, and a new repo
    commit(&repo.join("moved"), "more.txt", "more\n", "moved on");
    std::fs::write(repo.join("dirty/up.txt"), "edited, never committed\n").unwrap();
    git(&repo, &["submodule", "deinit", "-q", "-f", "unchecked"]);
    commit(&repo.join("embedded"), "e.txt", "moved\n", "moved on");
    other_repo(&repo.join("nested"), "n.txt");
    repo
}

/// Files outside a sparse checkout's cone, one put back and edited, and new files in and out of
/// it
fn sparse_cone(dir: &Path) -> PathBuf {
    let repo = repo(&dir.join("repo"));
    write_all(
        &repo,
        &[
            ("in/a.txt", b"in\n"),
            ("in/b.txt", b"in\n"),
            ("out/c.txt", b"out\n"),
            ("out/d.txt", b"out\n"),
        ],
    );
    commit_all(&repo, "base");
    git(&repo, &["sparse-checkout", "set", "--cone", "in"]);
    // the work, in the cone and out of it
    write_all(
        &repo,
        &[
            ("in/a.txt", b"in, edited\n"),
            ("in/new.txt", b"new, in\n"),
            ("out/c.txt", b"put back and edited\n"),
            ("out/new.txt", b"new, out\n"),
        ],
    );
    repo
}

/// A sparse checkout by patterns rather than a cone
fn sparse_patterns(dir: &Path) -> PathBuf {
    let repo = repo(&dir.join("repo"));
    write_all(&repo, &[("keep.md", b"kept\n"), ("drop.txt", b"dropped\n")]);
    commit_all(&repo, "base");
    git(&repo, &["sparse-checkout", "set", "--no-cone", "/*.md"]);
    // an edit kept, and new files the patterns do and don't take
    write_all(
        &repo,
        &[
            ("keep.md", b"kept, edited\n"),
            ("new.md", b"new\n"),
            ("new.txt", b"new\n"),
        ],
    );
    repo
}

/// A sparse index, whose directories outside the cone are entries of their own
fn sparse_index(dir: &Path) -> PathBuf {
    let repo = repo(&dir.join("repo"));
    write_all(
        &repo,
        &[
            ("in/a.txt", b"in\n"),
            ("out/c.txt", b"out\n"),
            ("out/deeper/d.txt", b"out\n"),
        ],
    );
    commit_all(&repo, "base");
    git(
        &repo,
        &["sparse-checkout", "init", "--cone", "--sparse-index"],
    );
    git(&repo, &["sparse-checkout", "set", "in"]);
    // the work, in the cone
    write_all(
        &repo,
        &[("in/a.txt", b"in, edited\n"), ("in/new.txt", b"new\n")],
    );
    repo
}

/// Entries marked skip-worktree by hand, one edited and one deleted
fn skip_worktree(dir: &Path) -> PathBuf {
    let repo = repo(&dir.join("repo"));
    commit(&repo, "b.txt", "two\n", "b");
    git(
        &repo,
        &["update-index", "--skip-worktree", "a.txt", "b.txt"],
    );
    std::fs::write(repo.join("a.txt"), "edited, though skipped\n").unwrap();
    std::fs::remove_file(repo.join("b.txt")).unwrap();
    repo
}

/// Intent-to-add entries, one still there and one deleted
fn intent_to_add(dir: &Path) -> PathBuf {
    let repo = repo(&dir.join("repo"));
    write_all(
        &repo,
        &[
            ("new.txt", b"intended\n"),
            ("gone.txt", b"intended, then deleted\n"),
        ],
    );
    git(&repo, &["add", "-N", "new.txt", "gone.txt"]);
    std::fs::remove_file(repo.join("gone.txt")).unwrap();
    repo
}

/// Entries marked assume-unchanged, one edited and one deleted
fn assume_unchanged(dir: &Path) -> PathBuf {
    let repo = repo(&dir.join("repo"));
    commit(&repo, "b.txt", "two\n", "b");
    git(
        &repo,
        &["update-index", "--assume-unchanged", "a.txt", "b.txt"],
    );
    std::fs::write(repo.join("a.txt"), "edited, though assumed unchanged\n").unwrap();
    std::fs::remove_file(repo.join("b.txt")).unwrap();
    repo
}

/// A merge stopped by conflicts: one on a line, its markers in the worktree, and an edit against
/// a deletion
fn conflict(dir: &Path) -> PathBuf {
    let repo = repo(&dir.join("repo"));
    commit(&repo, "b.txt", "two\n", "b");
    // each side's edits, which conflict
    git(&repo, &["checkout", "-q", "-b", "other"]);
    commit(&repo, "a.txt", "theirs\n", "theirs");
    git(&repo, &["rm", "-q", "b.txt"]);
    git(&repo, &["commit", "-q", "-m", "theirs deletes"]);
    git(&repo, &["checkout", "-q", "main"]);
    commit(&repo, "a.txt", "ours\n", "ours");
    commit(&repo, "b.txt", "two, ours\n", "ours edits");
    assert!(!succeeds(&repo, &["merge", "-q", "other"]));
    repo
}

/// A split index, its shared part written before the work
fn split_index(dir: &Path) -> PathBuf {
    let repo = repo(&dir.join("repo"));
    git(&repo, &["update-index", "--split-index"]);
    commit(&repo, "b.txt", "two\n", "b");
    write_all(&repo, &[("a.txt", b"edited\n"), ("new.txt", b"new\n")]);
    git(&repo, &["add", "new.txt"]);
    repo
}

/// CRLF under `core.autocrlf`: a new file and an edited one, each written with CRLF
fn autocrlf(dir: &Path) -> PathBuf {
    let repo = repo(&dir.join("repo"));
    git(&repo, &["config", "core.autocrlf", "true"]);
    write_all(
        &repo,
        &[
            ("a.txt", b"one\r\nedited\r\n"),
            ("new.txt", b"new\r\nfile\r\n"),
        ],
    );
    repo
}

/// Line endings by `.gitattributes`: `text=auto`, `eol`, a binary file, mixed endings, and a file
/// committed with CRLF before any attribute, which `text=auto` leaves as it is
fn eol_attributes(dir: &Path) -> PathBuf {
    let repo = repo(&dir.join("repo"));
    commit(&repo, "kept-crlf.txt", "committed\r\nwith crlf\r\n", "crlf");
    write_all(
        &repo,
        &[(
            ".gitattributes",
            b"* text=auto\n*.bat eol=crlf\n*.lf text eol=lf\n*.bin binary\n",
        )],
    );
    commit_all(&repo, "attributes");
    write_all(
        &repo,
        &[
            ("kept-crlf.txt", b"committed\r\nwith crlf\r\nedited\r\n"),
            ("crlf.txt", b"one\r\ntwo\r\n"),
            ("mixed.txt", b"one\r\ntwo\nthree\r\n"),
            ("run.bat", b"echo\r\n"),
            ("unix.lf", b"one\r\ntwo\r\n"),
            ("data.bin", b"\x00one\r\ntwo\r\n"),
        ],
    );
    repo
}

/// The `ident` attribute, whose clean step collapses `$Id: ... $` to `$Id$`
fn ident(dir: &Path) -> PathBuf {
    let repo = repo(&dir.join("repo"));
    write_all(&repo, &[(".gitattributes", b"*.c ident\n")]);
    commit_all(&repo, "attributes");
    write_all(
        &repo,
        &[
            ("new.c", b"/* $Id$ */\n"),
            ("expanded.c", b"/* $Id: 0123456789abcdef $ */\n"),
        ],
    );
    repo
}

/// A filter driver's `clean` command, which `git add` runs on each file it names
fn clean_filter(dir: &Path) -> PathBuf {
    let repo = repo(&dir.join("repo"));
    git(&repo, &["config", "filter.upper.clean", "tr a-z A-Z"]);
    git(&repo, &["config", "filter.upper.smudge", "cat"]);
    git(&repo, &["config", "filter.upper.required", "true"]);
    write_all(&repo, &[(".gitattributes", b"*.up filter=upper\n")]);
    commit_all(&repo, "attributes");
    write_all(&repo, &[("shout.up", b"quiet words\n")]);
    repo
}

/// A file turned into a directory, and a directory into a file
fn swaps(dir: &Path) -> PathBuf {
    let repo = repo(&dir.join("repo"));
    write_all(
        &repo,
        &[
            ("x", b"a file\n"),
            ("d/a", b"in a dir\n"),
            ("d/b", b"in a dir\n"),
        ],
    );
    commit_all(&repo, "base");
    // x becomes a directory and d a file
    std::fs::remove_file(repo.join("x")).unwrap();
    write_all(&repo, &[("x/f", b"in what was a file\n")]);
    std::fs::remove_dir_all(repo.join("d")).unwrap();
    std::fs::write(repo.join("d"), "what was a dir\n").unwrap();
    repo
}

/// Names that aren't utf-8, or that read as patterns, or hold spaces, tabs and newlines
fn odd_names(dir: &Path) -> PathBuf {
    use std::os::unix::ffi::OsStrExt;
    let repo = repo(&dir.join("repo"));
    let latin1 = repo.join(std::ffi::OsStr::from_bytes(b"caf\xe9.txt"));
    std::fs::write(&latin1, "latin-1\n").unwrap();
    commit_all(&repo, "latin-1");
    std::fs::write(&latin1, "latin-1, edited\n").unwrap();
    write_all(
        &repo,
        &[
            ("w*.txt", b"a star\n"),
            ("[ab].txt", b"brackets\n"),
            ("with space.txt", b"a space\n"),
            ("-dash.txt", b"a dash\n"),
            ("tab\there.txt", b"a tab\n"),
            ("new\nline.txt", b"a newline\n"),
        ],
    );
    std::fs::write(
        repo.join(std::ffi::OsStr::from_bytes(b"new-\xff.txt")),
        "not utf-8\n",
    )
    .unwrap();
    repo
}

/// A linked worktree's own changes, beside the main worktree's
fn linked_worktree(dir: &Path) -> PathBuf {
    let repo = repo(&dir.join("repo"));
    let linked = dir.join("linked");
    git(
        &repo,
        &[
            "worktree",
            "add",
            "-q",
            "-b",
            "linked",
            linked.to_str().unwrap(),
        ],
    );
    let linked = linked.canonicalize().unwrap();
    write_all(&repo, &[("main-only.txt", b"main's own\n")]);
    write_all(
        &linked,
        &[
            ("a.txt", b"edited in linked\n"),
            ("b.txt", b"linked's own\n"),
        ],
    );
    linked
}

/// A repo with no commit yet: a file staged and one not
fn unborn(dir: &Path) -> PathBuf {
    let repo = dir.join("repo");
    std::fs::create_dir_all(&repo).unwrap();
    git(&repo, &["init", "-q"]);
    write_all(&repo, &[("staged.txt", b"staged\n"), ("new.txt", b"new\n")]);
    git(&repo, &["add", "staged.txt"]);
    repo.canonicalize().unwrap()
}

/// A file rewritten at its own size in the second its index was written, which only its content
/// tells apart
fn racy(dir: &Path) -> PathBuf {
    let repo = repo(&dir.join("repo"));
    commit(&repo, "same.txt", "aaaa\n", "same size");
    std::fs::write(repo.join("same.txt"), "bbbb\n").unwrap();
    repo
}

/// Every worktree the snapshot is checked on
const SNAPSHOT_CASES: &[SnapshotCase] = &[
    SnapshotCase {
        name: "ordinary",
        build: ordinary,
    },
    SnapshotCase {
        name: "symlinks",
        build: symlinks,
    },
    SnapshotCase {
        name: "no-symlinks",
        build: no_symlinks,
    },
    SnapshotCase {
        name: "exec-bit",
        build: exec_bit,
    },
    SnapshotCase {
        name: "exec-bit-untrusted",
        build: exec_bit_untrusted,
    },
    SnapshotCase {
        name: "submodules",
        build: submodules,
    },
    SnapshotCase {
        name: "sparse-cone",
        build: sparse_cone,
    },
    SnapshotCase {
        name: "sparse-patterns",
        build: sparse_patterns,
    },
    SnapshotCase {
        name: "sparse-index",
        build: sparse_index,
    },
    SnapshotCase {
        name: "skip-worktree",
        build: skip_worktree,
    },
    SnapshotCase {
        name: "intent-to-add",
        build: intent_to_add,
    },
    SnapshotCase {
        name: "assume-unchanged",
        build: assume_unchanged,
    },
    SnapshotCase {
        name: "conflict",
        build: conflict,
    },
    SnapshotCase {
        name: "split-index",
        build: split_index,
    },
    SnapshotCase {
        name: "autocrlf",
        build: autocrlf,
    },
    SnapshotCase {
        name: "eol-attributes",
        build: eol_attributes,
    },
    SnapshotCase {
        name: "ident",
        build: ident,
    },
    SnapshotCase {
        name: "clean-filter",
        build: clean_filter,
    },
    SnapshotCase {
        name: "swaps",
        build: swaps,
    },
    SnapshotCase {
        name: "odd-names",
        build: odd_names,
    },
    SnapshotCase {
        name: "linked-worktree",
        build: linked_worktree,
    },
    SnapshotCase {
        name: "unborn",
        build: unborn,
    },
    SnapshotCase {
        name: "racy",
        build: racy,
    },
];

/// The names in a directory, sorted, to tell whether anything was left in it
///
/// # Arguments
///
/// * `dir` - The directory
fn names_in(dir: &Path) -> Vec<String> {
    // each entry's name, whatever it is
    let mut names: Vec<String> = std::fs::read_dir(dir)
        .unwrap()
        .flatten()
        .map(|entry| entry.file_name().to_string_lossy().into_owned())
        .collect();
    names.sort();
    names
}

/// Says how two trees differ, path by path, or `None` if they are the same tree
///
/// # Arguments
///
/// * `dir` - A worktree of the repo both are in
/// * `what` - Which step wrote them, for the message
/// * `ours` - The tree gix wrote
/// * `theirs` - The tree git's CLI wrote
fn differs(dir: &Path, what: &str, ours: &str, theirs: &str) -> Option<String> {
    // the same id is the same tree
    if ours == theirs {
        return None;
    }
    let raw = git(
        dir,
        &["diff-tree", "-r", "--raw", "--no-abbrev", ours, theirs],
    );
    Some(format!(
        "{what}: gix wrote {ours}, git {theirs}, from gix to git:\n{raw}"
    ))
}

/// Checks a worktree's snapshot and both its seals against git's CLI, and that none of them
/// changed its index or left anything in its git dir, saying how any fell short
///
/// # Arguments
///
/// * `worktree` - The worktree
fn snapshot_agrees(worktree: &Path) -> Result<(), String> {
    // the index and the git dir as they are now, which the snapshot must leave as they were
    let git_dir = PathBuf::from(git(
        worktree,
        &["rev-parse", "--path-format=absolute", "--git-dir"],
    ));
    let index = PathBuf::from(git(
        worktree,
        &["rev-parse", "--path-format=absolute", "--git-path", "index"],
    ));
    let index_before = std::fs::read(&index).ok();
    let names_before = names_in(&git_dir);
    // gix's snapshot, a seal on HEAD's tree, which takes no untracked file, and a seal on the
    // snapshot, which takes every one
    let checkout = Checkout::open(worktree).map_err(|error| format!("{error:#}"))?;
    let ours = checkout
        .snapshot()
        .map_err(|error| format!("snapshot: {error:#}"))?;
    let head = answer(worktree, &["rev-parse", "--verify", "-q", "HEAD^{tree}"])
        .unwrap_or_else(|| EMPTY_TREE.to_string());
    let sealed_on_head = checkout
        .seal_snapshot(&head)
        .map_err(|error| format!("seal on HEAD: {error:#}"))?;
    let sealed_on_all = checkout
        .seal_snapshot(&ours)
        .map_err(|error| format!("seal on the snapshot: {error:#}"))?;
    // the user's index and git dir as they were
    if std::fs::read(&index).ok() != index_before {
        return Err("the snapshot changed the worktree's index".to_string());
    }
    if names_in(&git_dir) != names_before {
        return Err(format!(
            "the snapshot left {:?} in the git dir, which held {:?}",
            names_in(&git_dir),
            names_before
        ));
    }
    // and each tree is the one git's CLI writes
    let theirs = oracle::git_snapshot(worktree);
    let found: Vec<String> = [
        differs(worktree, "the snapshot", &ours, &theirs),
        differs(
            worktree,
            "the seal on HEAD",
            &sealed_on_head,
            &oracle::git_seal(worktree, &head),
        ),
        differs(
            worktree,
            "the seal on the snapshot",
            &sealed_on_all,
            &oracle::git_seal(worktree, &theirs),
        ),
    ]
    .into_iter()
    .flatten()
    .collect();
    match found.is_empty() {
        true => Ok(()),
        false => Err(found.join("\n")),
    }
}

/// The gix snapshot writes the tree `git add -A` and `git write-tree` write, and its seal the
/// tree git's CLI seals, on every case: symlinks, the executable bit, submodules, sparse checkout,
/// skip-worktree and the rest of `SNAPSHOT_CASES`, the user's index left as it was each time
#[test]
fn snapshot_matches_git_add_on_every_case() {
    // every case, so one run says all that fell short
    let mut failed = Vec::new();
    for case in SNAPSHOT_CASES {
        let dir = fresh(&format!("snapshot-case/{}", case.name));
        let worktree = (case.build)(&dir);
        if let Err(why) = snapshot_agrees(&worktree) {
            failed.push(format!("{}: {why}", case.name));
        }
    }
    assert!(failed.is_empty(), "\n{}", failed.join("\n\n"));
}

/// A nested repo with no commit yet is left out of the snapshot, which takes the rest, where
/// `git add -A` fails and adds nothing; once it has a commit, it is a gitlink as git adds it
#[test]
fn a_nested_repo_with_no_commit_is_left_out() {
    let dir = fresh("nested-unborn");
    let repo = repo(&dir.join("repo"));
    let nested = repo.join("nested");
    std::fs::create_dir_all(&nested).unwrap();
    git(&nested, &["init", "-q"]);
    write_all(
        &repo,
        &[("nested/f.txt", b"in it\n"), ("top.txt", b"new\n")],
    );
    // git refuses the whole add, so it has no tree to say
    assert!(!succeeds(&repo, &["add", "-A", "--dry-run"]));
    // the snapshot takes the rest, and leaves the nested repo out
    let checkout = Checkout::open(&repo).unwrap();
    let tree = checkout.snapshot().unwrap();
    let files = git(&repo, &["ls-tree", "-r", "--name-only", &tree]);
    assert_eq!(files.lines().collect::<Vec<_>>(), ["a.txt", "top.txt"]);
    // once it has a commit, it is the gitlink git adds
    commit(&nested, "f.txt", "in it\n", "its first");
    assert_eq!(snapshot_agrees(&repo), Ok(()));
}

/// A file under git-lfs's clean filter snapshots as git writes it: a tracked one edited and a new
/// one each go through git-lfs's own `filter-process`, and the tree holds its pointer
#[test]
fn an_lfs_file_snapshots_as_git_writes_it() {
    let dir = fresh("lfs");
    let repo = repo(&dir.join("repo"));
    // git-lfs itself, which this case can't stand in for
    assert!(
        answer(&repo, &["lfs", "version"]).is_some(),
        "install git-lfs, whose clean filter this case runs"
    );
    git(&repo, &["lfs", "install", "--local"]);
    git(&repo, &["lfs", "track", "*.bin"]);
    write_all(&repo, &[("tracked.bin", b"\x00a large file\n")]);
    commit_all(&repo, "lfs");
    // the tracked one edited, and a new one beside it
    write_all(
        &repo,
        &[
            ("tracked.bin", b"\x00a large file, edited\n"),
            ("new.bin", b"\x00another large file\n"),
        ],
    );
    // the snapshot and both seals write git's trees
    assert_eq!(snapshot_agrees(&repo), Ok(()));
    // and each holds the file's pointer, never its contents
    let tree = Checkout::open(&repo).unwrap().snapshot().unwrap();
    for path in ["tracked.bin", "new.bin"] {
        let blob = git(&repo, &["cat-file", "blob", &format!("{tree}:{path}")]);
        assert!(
            blob.starts_with("version https://git-lfs.github.com/spec/v1\noid sha256:"),
            "{path} holds {blob:?}"
        );
    }
}
