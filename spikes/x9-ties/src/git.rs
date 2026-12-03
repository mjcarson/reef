//! The repo's history, read by shelling out to git: its commits, each one's changed files, and
//! blobs through one `git cat-file --batch`

use anyhow::{Context, bail};
use std::collections::HashMap;
use std::io::{BufRead, BufReader, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};
use std::rc::Rc;

use crate::items::{self, Item};

/// One commit of the history
#[derive(Debug, Clone)]
pub struct Commit {
    /// Its id
    pub sha: String,
    /// Its first parent, if it has one
    pub parent: Option<String>,
    /// Its subject line
    pub subject: String,
}

/// How a commit changed one file
#[derive(Debug, Clone)]
pub struct Change {
    /// `A`, `M`, `D` or `R`, as git's raw diff says it
    pub status: char,
    /// Its path on the parent's side, if it was there
    pub old_path: Option<String>,
    /// Its path on the commit's side, if it is there
    pub new_path: Option<String>,
    /// Its blob on the parent's side
    pub old_blob: Option<String>,
    /// Its blob on the commit's side
    pub new_blob: Option<String>,
}

/// A repo, with a blob reader and each blob's items cached
pub struct Repo {
    /// The repo's root
    pub root: PathBuf,
    /// The `git cat-file --batch` process blobs are read through
    batch: Child,
    /// Its stdin
    input: ChildStdin,
    /// Its stdout
    output: BufReader<ChildStdout>,
    /// Each blob's items, or `None` for one that doesn't parse
    parsed: HashMap<String, Option<Rc<Vec<Item>>>>,
}

/// Runs git in a repo and returns its output
///
/// # Arguments
///
/// * `root` - The repo's root
/// * `args` - Git's arguments
pub fn git(root: &Path, args: &[&str]) -> anyhow::Result<String> {
    // git's own output, or what it said on failing
    let out = Command::new("git")
        .arg("-C")
        .arg(root)
        .args(args)
        .output()
        .with_context(|| format!("running git {args:?}"))?;
    if !out.status.success() {
        bail!("git {args:?}: {}", String::from_utf8_lossy(&out.stderr));
    }
    Ok(String::from_utf8(out.stdout)?)
}

impl Repo {
    /// Opens a repo, starting its blob reader
    ///
    /// # Arguments
    ///
    /// * `root` - The repo's root
    pub fn open(root: &Path) -> anyhow::Result<Self> {
        // one long-lived reader, so each blob costs a line and not a process
        let mut batch = Command::new("git")
            .arg("-C")
            .arg(root)
            .args(["cat-file", "--batch"])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .context("starting git cat-file")?;
        let input = batch.stdin.take().context("cat-file's stdin")?;
        let output = BufReader::new(batch.stdout.take().context("cat-file's stdout")?);
        Ok(Repo {
            root: root.to_path_buf(),
            batch,
            input,
            output,
            parsed: HashMap::new(),
        })
    }

    /// Every commit reachable from a revision by first parents, newest first
    ///
    /// # Arguments
    ///
    /// * `rev` - The revision to start at
    pub fn commits(&self, rev: &str) -> anyhow::Result<Vec<Commit>> {
        // each commit's id, its parents and its subject, a line each
        let log = git(
            &self.root,
            &["log", "--first-parent", "--format=%H%x09%P%x09%s", rev],
        )?;
        let mut commits = Vec::new();
        for line in log.lines() {
            let mut parts = line.splitn(3, '\t');
            let sha = parts.next().unwrap_or_default().to_string();
            let parent = parts
                .next()
                .and_then(|parents| parents.split_whitespace().next())
                .map(str::to_string);
            let subject = parts.next().unwrap_or_default().to_string();
            commits.push(Commit {
                sha,
                parent,
                subject,
            });
        }
        Ok(commits)
    }

    /// The Rust files a commit changed from its parent, renames followed
    ///
    /// # Arguments
    ///
    /// * `commit` - The commit
    pub fn changes(&self, commit: &Commit) -> anyhow::Result<Vec<Change>> {
        // a root commit has nothing to compare
        let Some(parent) = &commit.parent else {
            return Ok(Vec::new());
        };
        let raw = git(
            &self.root,
            &[
                "diff-tree",
                "-r",
                "-M",
                "--raw",
                "--no-commit-id",
                parent,
                &commit.sha,
            ],
        )?;
        let mut changes = Vec::new();
        for line in raw.lines() {
            // `:old_mode new_mode old_blob new_blob status\tpath[\tpath]`
            let Some((meta, paths)) = line.split_once('\t') else {
                continue;
            };
            let fields: Vec<&str> = meta.trim_start_matches(':').split_whitespace().collect();
            if fields.len() < 5 {
                continue;
            }
            let status = fields[4].chars().next().unwrap_or('?');
            let paths: Vec<&str> = paths.split('\t').collect();
            // the zero id is the side a file isn't on
            let blob = |id: &str| (!id.chars().all(|c| c == '0')).then(|| id.to_string());
            let (old_path, new_path) = match status {
                'A' => (None, Some(paths[0].to_string())),
                'D' => (Some(paths[0].to_string()), None),
                'R' | 'C' => (
                    Some(paths[0].to_string()),
                    paths.get(1).map(|p| p.to_string()),
                ),
                _ => (Some(paths[0].to_string()), Some(paths[0].to_string())),
            };
            // only Rust files hold items
            let rust = [&old_path, &new_path]
                .iter()
                .any(|path| path.as_deref().is_some_and(|path| path.ends_with(".rs")));
            if !rust {
                continue;
            }
            changes.push(Change {
                status,
                old_path,
                new_path,
                old_blob: blob(fields[2]),
                new_blob: blob(fields[3]),
            });
        }
        Ok(changes)
    }

    /// A blob's bytes
    ///
    /// # Arguments
    ///
    /// * `id` - The blob's id
    pub fn blob(&mut self, id: &str) -> anyhow::Result<Vec<u8>> {
        // ask for it, then read `<id> blob <size>`, its bytes and a newline
        writeln!(self.input, "{id}")?;
        self.input.flush()?;
        let mut header = String::new();
        self.output.read_line(&mut header)?;
        let size: usize = header
            .split_whitespace()
            .nth(2)
            .with_context(|| format!("no blob {id}: {header}"))?
            .parse()?;
        let mut bytes = vec![0; size + 1];
        self.output.read_exact(&mut bytes)?;
        bytes.pop();
        Ok(bytes)
    }

    /// A blob's text, if it is UTF-8
    ///
    /// # Arguments
    ///
    /// * `id` - The blob's id
    pub fn text(&mut self, id: &str) -> anyhow::Result<Option<String>> {
        Ok(String::from_utf8(self.blob(id)?).ok())
    }

    /// A blob's items, parsed once, or `None` for one that doesn't parse
    ///
    /// # Arguments
    ///
    /// * `id` - The blob's id
    pub fn items(&mut self, id: &str) -> anyhow::Result<Option<Rc<Vec<Item>>>> {
        if let Some(cached) = self.parsed.get(id) {
            return Ok(cached.clone());
        }
        // a blob that isn't text, or doesn't parse, has no items
        let items = self
            .text(id)?
            .and_then(|text| items::items(&text))
            .map(Rc::new);
        self.parsed.insert(id.to_string(), items.clone());
        Ok(items)
    }

    /// A file's blob at a commit, if it is there
    ///
    /// # Arguments
    ///
    /// * `rev` - The commit
    /// * `path` - The file's path
    pub fn blob_at(&self, rev: &str, path: &str) -> anyhow::Result<Option<String>> {
        let out = git(&self.root, &["ls-tree", rev, "--", path])?;
        Ok(out.split_whitespace().nth(2).map(str::to_string))
    }
}

impl Drop for Repo {
    /// Stops the blob reader
    fn drop(&mut self) {
        // closing its input would end it, but the handle is still held, so kill it
        let _ = self.batch.kill();
        let _ = self.batch.wait();
    }
}
