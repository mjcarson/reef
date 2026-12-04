//! Two texts diffed line by line into hunks, as `git diff` cuts them, for a node's captures and
//! for a tied item's change since its stamp (C191)
//!
//! The CLI diffs a node's files as it captures them, and the service diffs a tied item's source
//! at its stamp's commit against its source today, from the code it keeps. Both cut the same
//! hunks: Myers with git's slider heuristics, and three lines of context around each change.

use gix_diff::blob::unified_diff::{ConsumeHunk, ContextSize, DiffLineKind, HunkHeader};
use gix_diff::blob::{Algorithm, InternedInput, UnifiedDiff, diff_with_slider_heuristics};

use crate::revision::{Hunk, Line, LineKind};

/// Diffs two texts line by line into hunks, as `git diff` cuts them: Myers with git's slider
/// heuristics, and three lines of context around each change
///
/// # Arguments
///
/// * `before` - The base side's bytes
/// * `after` - The worktree side's bytes
///
/// # Examples
///
/// ```
/// use reef_api::diff::line_hunks;
/// use reef_api::revision::LineKind;
///
/// let hunks = line_hunks(b"fn f(x: u32) {\n    x\n}\n", b"fn f(x: u64) {\n    x\n}\n").unwrap();
/// assert_eq!(hunks.len(), 1);
/// let kinds: Vec<LineKind> = hunks[0].lines.iter().map(|line| line.kind).collect();
/// assert_eq!(kinds, [LineKind::Removed, LineKind::Added, LineKind::Context, LineKind::Context]);
/// assert_eq!(hunks[0].lines[1].text, "fn f(x: u64) {");
/// ```
pub fn line_hunks(before: &[u8], after: &[u8]) -> std::io::Result<Vec<Hunk>> {
    // a line diff, with git's slider heuristics, cut into hunks with three lines around each
    let input = InternedInput::new(before, after);
    let diff = diff_with_slider_heuristics(Algorithm::Myers, &input);
    UnifiedDiff::new(&diff, &input, Hunks::default(), ContextSize::symmetrical(3)).consume()
}

/// Moves each hunk's lines and starts down a file, for hunks diffed from two pieces of it that
/// start at the lines given, so they are numbered as the file's own lines are
///
/// # Arguments
///
/// * `hunks` - The hunks, numbered from each piece's first line
/// * `old_from` - The line of the file the base piece starts at
/// * `new_from` - The line of the file the worktree piece starts at
///
/// # Examples
///
/// ```
/// use reef_api::diff::{line_hunks, shift};
///
/// let mut hunks = line_hunks(b"a\nb\n", b"a\nc\n").unwrap();
/// shift(&mut hunks, 10, 20);
/// assert_eq!((hunks[0].old_start, hunks[0].new_start), (10, 20));
/// assert_eq!((hunks[0].lines[1].old, hunks[0].lines[2].new), (Some(11), Some(21)));
/// ```
pub fn shift(hunks: &mut [Hunk], old_from: u32, new_from: u32) {
    // a piece's line 1 is the file's line `from`
    let (old_by, new_by) = (old_from.saturating_sub(1), new_from.saturating_sub(1));
    for hunk in hunks {
        hunk.old_start += old_by;
        hunk.new_start += new_by;
        for line in &mut hunk.lines {
            line.old = line.old.map(|no| no + old_by);
            line.new = line.new.map(|no| no + new_by);
        }
    }
}

/// Gathers the hunks gix's unified diff hands over, each line numbered on its sides
#[derive(Default)]
struct Hunks {
    /// The hunks so far
    hunks: Vec<Hunk>,
}

impl ConsumeHunk for Hunks {
    type Out = Vec<Hunk>;

    /// Numbers one hunk's lines on each side and keeps it
    ///
    /// # Arguments
    ///
    /// * `header` - Where the hunk starts and how long it is on each side
    /// * `lines` - Its lines, each with its kind and its bytes, newline included
    fn consume_hunk(
        &mut self,
        header: HunkHeader,
        lines: &[(DiffLineKind, &[u8])],
    ) -> std::io::Result<()> {
        // git starts an empty side at the line before it
        let start = |start: u32, len: u32| {
            if len == 0 {
                start.saturating_sub(1)
            } else {
                start
            }
        };
        let old_start = start(header.before_hunk_start, header.before_hunk_len);
        let new_start = start(header.after_hunk_start, header.after_hunk_len);
        // number each line from where its sides start
        let mut old_no = old_start.max(1);
        let mut new_no = new_start.max(1);
        let mut out = Vec::with_capacity(lines.len());
        for (kind, bytes) in lines {
            let kind = match kind {
                DiffLineKind::Context => LineKind::Context,
                DiffLineKind::Add => LineKind::Added,
                DiffLineKind::Remove => LineKind::Removed,
            };
            // a line is on the sides its kind says, and moves each one's count on
            let (old, new) = match kind {
                LineKind::Context => (Some(old_no), Some(new_no)),
                LineKind::Added => (None, Some(new_no)),
                LineKind::Removed => (Some(old_no), None),
            };
            if old.is_some() {
                old_no += 1;
            }
            if new.is_some() {
                new_no += 1;
            }
            // a token keeps its newline, and the last line of a file may have none
            let no_newline = !bytes.ends_with(b"\n");
            let text = bytes.strip_suffix(b"\n").unwrap_or(bytes);
            out.push(Line {
                kind,
                old,
                new,
                text: String::from_utf8_lossy(text).into_owned(),
                no_newline,
            });
        }
        self.hunks.push(Hunk {
            old_start,
            old_lines: header.before_hunk_len,
            new_start,
            new_lines: header.after_hunk_len,
            lines: out,
        });
        Ok(())
    }

    /// The hunks gathered, once the diff is done
    fn finish(self) -> Self::Out {
        self.hunks
    }
}
