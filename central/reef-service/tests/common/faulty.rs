//! A backend that fails or waits where a test asks it to, to stand in for a write killed midway
//!
//! A bulk write is not atomic, so a process killed partway leaves some of its rows written. A
//! write that fails partway leaves the same rows, which the store neither cleans up nor hides,
//! so the next write must recover from both the same way.

use reef_model::PlanName;
use reef_service::schema::{
    ActivityRow, AttachmentRow, CodeBlobKey, CodeBlobRow, CodeBranchRow, CodeCommitEdgesKey,
    CodeCommitEdgesRow, CodeCommitKey, CodeCommitRow, CodeCoverageKey, CodeCoverageRow,
    CodeEdgesKey, CodeEdgesRow, CodeReachKey, CodeReachRow, CommentRow, DecisionRow, EditRow,
    EveryonePreferencesRow, LoopRow, NodeKey, NodeRow, NoteRow, PageKey, PageRow, PlanBranchRow,
    PlanDocsRow, PlanRow, ProjectRow, PromotionRow, QueueRow, RemoteRow, RevisionFileRow,
    RevisionRow, TestCommandRow, TestResultRow, TestRunRow, TieRow, TokenRow, UserRow, VectorRow,
    WorkRow,
};
use reef_service::{Backend, Expect, Pointers, Refusal, RevisionKey, RowKey, Written};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use tokio::sync::Notify;

/// A point in a write where it waits, so a test can act while the write holds its plan's lock
#[derive(Debug, Default)]
pub struct Pause {
    /// Notified when the write has reached the point: a flip with its rows in, or a node write
    pub reached: Notify,
    /// Notified to let the write go on
    pub resume: Notify,
}

/// The faults armed for the next writes
#[derive(Debug, Default)]
pub struct Faults {
    /// Fail the next bulk write of rows after writing this many of them
    rows_left: Mutex<Option<usize>>,
    /// Fail the next delete of rows, before deleting any
    fail_prune: AtomicBool,
    /// Wait here before the next write that makes a revision current
    pause: Mutex<Option<Arc<Pause>>>,
    /// Wait here before the next write of one node row
    node_pause: Mutex<Option<Arc<Pause>>>,
    /// Let this many writes of one node row through, then refuse the next as moved
    node_writes_left: Mutex<Option<usize>>,
    /// Fail the next delete of a queue row, before deleting it
    fail_queue_delete: AtomicBool,
    /// Let this many writes of a queue row through, then fail the next before writing it
    queue_inserts_left: Mutex<Option<usize>>,
    /// Fail the next bulk write of page rows after writing this many of them
    page_rows_left: Mutex<Option<usize>>,
    /// Fail the next delete of page rows, before deleting any
    fail_page_prune: AtomicBool,
    /// Refuse the next write of a work row as moved, as another writer having written would
    refuse_work_write: AtomicBool,
    /// Refuse the next write of one page row as moved, without writing it
    refuse_page_write: AtomicBool,
    /// Fail the next write of a revision row, before writing it, its files already written
    fail_revision_write: AtomicBool,
    /// Refuse the next write of a comment row as moved, as another writer having written would
    refuse_comment_write: AtomicBool,
    /// Refuse the next write of a loop row as moved, as another writer having written would
    refuse_loop_write: AtomicBool,
    /// Fail the next insert of a project row, before writing it, as a registration killed after
    /// its remote's row would be
    fail_project_insert: AtomicBool,
    /// Fail the next delete of a moved node's rows, before deleting any, as a move killed after
    /// its nodes joined the other plan would be
    fail_row_deletes: AtomicBool,
    /// Let this many deletes of rows through, then fail the next before deleting any, as a
    /// removal killed partway would be (C79)
    row_deletes_left: Mutex<Option<usize>>,
    /// Fail the next write of edit rows, before writing any, as a history that couldn't keep
    fail_edit_write: AtomicBool,
    /// Fail the next write of an attachment row, before writing it, its object already written
    fail_attachment_write: AtomicBool,
    /// Let this many writes of a note row through, then fail the next before writing it (C167)
    note_writes_left: Mutex<Option<usize>>,
    /// Fail the next write of a code commit, before writing it, its blobs already kept (C186)
    fail_code_commit_write: AtomicBool,
}

impl Faults {
    /// Fails the next bulk write of rows once it has written `rows` of them
    ///
    /// # Arguments
    ///
    /// * `rows` - How many rows to write before failing
    pub fn fail_rows_after(&self, rows: usize) {
        *self.rows_left.lock().unwrap() = Some(rows);
    }

    /// Fails the next delete of rows, before deleting any
    pub fn fail_next_prune(&self) {
        self.fail_prune.store(true, Ordering::SeqCst);
    }

    /// Makes the next flip wait, and returns where to hear it is waiting and to let it go
    pub fn pause_next_flip(&self) -> Arc<Pause> {
        let pause = Arc::new(Pause::default());
        *self.pause.lock().unwrap() = Some(pause.clone());
        pause
    }

    /// Makes the next write of one node row wait, and returns where to hear it is waiting and
    /// to let it go
    pub fn pause_next_node_write(&self) -> Arc<Pause> {
        let pause = Arc::new(Pause::default());
        *self.node_pause.lock().unwrap() = Some(pause.clone());
        pause
    }

    /// Lets `writes` writes of one node row through, then refuses the next as another process's
    /// write would, without writing it
    ///
    /// # Arguments
    ///
    /// * `writes` - How many node writes to let through first
    pub fn refuse_node_writes_after(&self, writes: usize) {
        *self.node_writes_left.lock().unwrap() = Some(writes);
    }

    /// Fails the next delete of a queue row before deleting it, as a move killed between writing
    /// its new row and deleting its old one would
    pub fn fail_next_queue_delete(&self) {
        self.fail_queue_delete.store(true, Ordering::SeqCst);
    }

    /// Fails the next delete of a moved node's rows, before deleting any
    pub fn fail_next_row_delete(&self) {
        self.fail_row_deletes.store(true, Ordering::SeqCst);
    }

    /// Lets a number of deletes of rows through, then fails the next before deleting any
    ///
    /// # Arguments
    ///
    /// * `deletes` - How many deletes to let through
    pub fn fail_row_deletes_after(&self, deletes: usize) {
        *self.row_deletes_left.lock().unwrap() = Some(deletes);
    }

    /// Refuses the next write of a work row as moved, as a write from another process between
    /// the store's read and its write would be
    pub fn refuse_next_work_write(&self) {
        self.refuse_work_write.store(true, Ordering::SeqCst);
    }

    /// Fails the next write of a revision row before it is written, as a capture killed after
    /// its files would leave it
    pub fn fail_next_revision_write(&self) {
        self.fail_revision_write.store(true, Ordering::SeqCst);
    }

    /// Fails the next write of edit rows before any is written, as a history the store couldn't
    /// keep after the write it records landed
    pub fn fail_next_edit_write(&self) {
        self.fail_edit_write.store(true, Ordering::SeqCst);
    }

    /// Fails the next write of an attachment row before it is written, as an attachment put
    /// killed after its object was written would be
    pub fn fail_next_attachment_write(&self) {
        self.fail_attachment_write.store(true, Ordering::SeqCst);
    }

    /// Fails the next write of a code commit, before it is written, as an ingest killed once
    /// its blobs were kept would be (C186)
    pub fn fail_next_code_commit(&self) {
        self.fail_code_commit_write.store(true, Ordering::SeqCst);
    }

    /// Lets `writes` writes of a note row through, then fails the next before it is written, as
    /// a note's put, or a whole plan's write of its notes, killed partway would be (C167)
    ///
    /// # Arguments
    ///
    /// * `writes` - How many note rows to write before failing
    pub fn fail_note_write_after(&self, writes: usize) {
        *self.note_writes_left.lock().unwrap() = Some(writes);
    }

    /// Refuses the next write of a comment row as moved, as a write from another process between
    /// the store's read and its write would be
    pub fn refuse_next_comment_write(&self) {
        self.refuse_comment_write.store(true, Ordering::SeqCst);
    }

    /// Refuses the next write of a loop row as moved, as a write from another process between
    /// the store's read and its write would be
    pub fn refuse_next_loop_write(&self) {
        self.refuse_loop_write.store(true, Ordering::SeqCst);
    }

    /// Fails the next insert of a project row, before writing it, as a registration killed
    /// between its remote's row and its project's would leave it
    pub fn fail_next_project_insert(&self) {
        self.fail_project_insert.store(true, Ordering::SeqCst);
    }

    /// Lets `writes` writes of a queue row through, then fails the next before writing it
    ///
    /// # Arguments
    ///
    /// * `writes` - How many queue row writes to let through first
    pub fn fail_queue_inserts_after(&self, writes: usize) {
        *self.queue_inserts_left.lock().unwrap() = Some(writes);
    }

    /// Fails the next bulk write of page rows once it has written `rows` of them
    ///
    /// # Arguments
    ///
    /// * `rows` - How many page rows to write before failing
    pub fn fail_page_rows_after(&self, rows: usize) {
        *self.page_rows_left.lock().unwrap() = Some(rows);
    }

    /// Fails the next delete of page rows, before deleting any
    pub fn fail_next_page_prune(&self) {
        self.fail_page_prune.store(true, Ordering::SeqCst);
    }

    /// Refuses the next write of one page row as another process's write would, without writing
    /// it
    pub fn refuse_next_page_write(&self) {
        self.refuse_page_write.store(true, Ordering::SeqCst);
    }

    /// Whether the next write of a queue row fails, counting it against the fault armed
    fn fail_queue_insert(&self) -> bool {
        // only an armed fault fails, once its writes have been let through
        let mut left = self.queue_inserts_left.lock().unwrap();
        match left.as_mut() {
            Some(0) => {
                *left = None;
                true
            }
            Some(writes) => {
                *writes -= 1;
                false
            }
            None => false,
        }
    }

    /// Whether the next write of one node row is refused, counting it against the fault armed
    fn refuse_node_write(&self) -> bool {
        // only an armed fault refuses, once its writes have been let through
        let mut left = self.node_writes_left.lock().unwrap();
        match left.as_mut() {
            Some(0) => {
                *left = None;
                true
            }
            Some(writes) => {
                *writes -= 1;
                false
            }
            None => false,
        }
    }
}

/// A backend whose writes fail or wait where its faults say
pub struct Faulty<B> {
    /// The backend that does the work
    inner: B,
    /// The faults armed for the next writes
    faults: Arc<Faults>,
}

impl<B> Faulty<B> {
    /// Wraps a backend, with nothing armed
    ///
    /// # Arguments
    ///
    /// * `inner` - The backend that does the work
    /// * `faults` - The faults a test arms
    pub fn new(inner: B, faults: Arc<Faults>) -> Faulty<B> {
        Faulty { inner, faults }
    }

    /// Gives up the wrapper, keeping the backend
    pub fn into_inner(self) -> B {
        self.inner
    }

    /// The backend that does the work, which a clone of reads the same rows as a restart would
    /// (C195)
    pub fn inner(&self) -> &B {
        &self.inner
    }
}

impl<B: Backend> Backend for Faulty<B> {
    /// Lists every project's row
    async fn projects(&self) -> anyhow::Result<Vec<ProjectRow>> {
        self.inner.projects().await
    }

    /// Writes a project's row only if none is stored under its key
    ///
    /// # Arguments
    ///
    /// * `row` - The project's row
    async fn insert_project(&self, row: ProjectRow) -> anyhow::Result<Written> {
        // a fault armed for this write fails it before anything is written
        if self
            .faults
            .fail_project_insert
            .swap(false, Ordering::SeqCst)
        {
            anyhow::bail!("killed before registering project `{}`", row.name);
        }
        self.inner.insert_project(row).await
    }

    /// Lists a project's plan rows
    ///
    /// # Arguments
    ///
    /// * `project` - The project's name
    async fn plans(&self, project: &str) -> anyhow::Result<Vec<PlanRow>> {
        self.inner.plans(project).await
    }

    /// Gets a plan's row
    ///
    /// # Arguments
    ///
    /// * `plan` - The plan's full name
    async fn plan(&self, plan: &PlanName) -> anyhow::Result<Option<PlanRow>> {
        self.inner.plan(plan).await
    }

    /// Writes a plan's row only if none is stored under its key
    ///
    /// # Arguments
    ///
    /// * `row` - The plan's row
    async fn insert_plan(&self, row: PlanRow) -> anyhow::Result<Written> {
        self.inner.insert_plan(row).await
    }

    /// Reads a revision's node rows
    ///
    /// # Arguments
    ///
    /// * `key` - The revision's key
    /// * `id` - The one node to read, or `None` for all of them
    async fn nodes(&self, key: &RevisionKey, id: Option<&str>) -> anyhow::Result<Vec<NodeRow>> {
        self.inner.nodes(key, id).await
    }

    /// Writes one node row, if its condition holds, waiting or refusing first if asked to
    ///
    /// # Arguments
    ///
    /// * `row` - The row to write
    /// * `expect` - What must be stored under its key
    async fn write_node(&self, row: NodeRow, expect: Expect) -> anyhow::Result<Written> {
        // say the write has come, and wait to be let go, with no lock held across the wait
        let pause = self.faults.node_pause.lock().unwrap().take();
        if let Some(pause) = pause {
            pause.reached.notify_one();
            pause.resume.notified().await;
        }
        // a fault armed for this write refuses it, as another process having written would
        if self.faults.refuse_node_write() {
            return Ok(Written::Refused(Refusal::Moved));
        }
        self.inner.write_node(row, expect).await
    }

    /// Changes a plan's pointers, waiting first if this flip was asked to
    ///
    /// # Arguments
    ///
    /// * `plan` - The plan's full name
    /// * `read` - The version the row was read at
    /// * `pointers` - The revisions that change
    async fn update_plan(
        &self,
        plan: &PlanName,
        read: u64,
        pointers: Pointers,
    ) -> anyhow::Result<Written> {
        // only a write that makes a revision current is a flip
        let pause = match pointers.current {
            Some(_) => self.faults.pause.lock().unwrap().take(),
            None => None,
        };
        // say the rows are in, and wait to be let go
        if let Some(pause) = pause {
            pause.reached.notify_one();
            pause.resume.notified().await;
        }
        self.inner.update_plan(plan, read, pointers).await
    }

    /// Lists a revision's keys
    ///
    /// # Arguments
    ///
    /// * `key` - The revision's key
    async fn node_keys(&self, key: &RevisionKey) -> anyhow::Result<Vec<NodeKey>> {
        self.inner.node_keys(key).await
    }

    /// Writes node rows, failing partway if asked to
    ///
    /// # Arguments
    ///
    /// * `rows` - The rows to write
    async fn write_nodes(&self, mut rows: Vec<NodeRow>) -> anyhow::Result<()> {
        // a fault armed for this write lets only so many rows through
        let Some(left) = self.faults.rows_left.lock().unwrap().take() else {
            return self.inner.write_nodes(rows).await;
        };
        rows.truncate(left);
        self.inner.write_nodes(rows).await?;
        anyhow::bail!("killed after writing {left} rows")
    }

    /// Deletes node rows, failing before any if asked to
    ///
    /// # Arguments
    ///
    /// * `key` - The revision's key
    /// * `ids` - The ids of the nodes to delete
    async fn delete_nodes(&self, key: &RevisionKey, ids: Vec<String>) -> anyhow::Result<()> {
        // a fault armed for this delete stops it before anything is deleted
        if self.faults.fail_prune.swap(false, Ordering::SeqCst) {
            anyhow::bail!("killed before pruning");
        }
        self.inner.delete_nodes(key, ids).await
    }

    /// Reads a revision's page rows
    ///
    /// # Arguments
    ///
    /// * `key` - The revision's key
    /// * `path` - The one page to read, or `None` for all of them
    async fn pages(&self, key: &RevisionKey, path: Option<&str>) -> anyhow::Result<Vec<PageRow>> {
        self.inner.pages(key, path).await
    }

    /// Writes one page row, if its condition holds, refusing first if asked to
    ///
    /// # Arguments
    ///
    /// * `row` - The row to write
    /// * `expect` - What must be stored under its key
    async fn write_page(&self, row: PageRow, expect: Expect) -> anyhow::Result<Written> {
        // a fault armed for this write refuses it, as another process having written would
        if self.faults.refuse_page_write.swap(false, Ordering::SeqCst) {
            return Ok(Written::Refused(Refusal::Moved));
        }
        self.inner.write_page(row, expect).await
    }

    /// Lists a revision's page keys
    ///
    /// # Arguments
    ///
    /// * `key` - The revision's key
    async fn page_keys(&self, key: &RevisionKey) -> anyhow::Result<Vec<PageKey>> {
        self.inner.page_keys(key).await
    }

    /// Writes page rows, failing partway if asked to
    ///
    /// # Arguments
    ///
    /// * `rows` - The rows to write
    async fn write_pages(&self, mut rows: Vec<PageRow>) -> anyhow::Result<()> {
        // a fault armed for this write lets only so many rows through
        let Some(left) = self.faults.page_rows_left.lock().unwrap().take() else {
            return self.inner.write_pages(rows).await;
        };
        rows.truncate(left);
        self.inner.write_pages(rows).await?;
        anyhow::bail!("killed after writing {left} page rows")
    }

    /// Deletes page rows, failing before any if asked to
    ///
    /// # Arguments
    ///
    /// * `key` - The revision's key
    /// * `paths` - The paths of the pages to delete
    async fn delete_pages(&self, key: &RevisionKey, paths: Vec<String>) -> anyhow::Result<()> {
        // a fault armed for this delete stops it before anything is deleted
        if self.faults.fail_page_prune.swap(false, Ordering::SeqCst) {
            anyhow::bail!("killed before pruning pages");
        }
        self.inner.delete_pages(key, paths).await
    }

    /// Lists a project's queue rows
    ///
    /// # Arguments
    ///
    /// * `project` - The project's name
    async fn queue(&self, project: &str) -> anyhow::Result<Vec<QueueRow>> {
        self.inner.queue(project).await
    }

    /// Writes a queue row only if none is stored under its rank, failing first if asked to
    ///
    /// # Arguments
    ///
    /// * `row` - The row to write
    async fn insert_queue(&self, row: QueueRow) -> anyhow::Result<Written> {
        // a fault armed for this write stops it before it is written
        if self.faults.fail_queue_insert() {
            anyhow::bail!("killed before writing queue row `{}`", row.rank);
        }
        self.inner.insert_queue(row).await
    }

    /// Deletes a queue row if it is still the one read, failing first if asked to
    ///
    /// # Arguments
    ///
    /// * `row` - The row to delete, as it was read
    async fn delete_queue(&self, row: &QueueRow) -> anyhow::Result<Written> {
        // a fault armed for this delete stops it before anything is deleted
        if self.faults.fail_queue_delete.swap(false, Ordering::SeqCst) {
            anyhow::bail!("killed before deleting queue row `{}`", row.rank);
        }
        self.inner.delete_queue(row).await
    }

    /// Reads a project's work rows, or one node's
    ///
    /// # Arguments
    ///
    /// * `project` - The project's name
    /// * `node` - The one node's name within its project, or `None` for all of them
    async fn work(&self, project: &str, node: Option<&str>) -> anyhow::Result<Vec<WorkRow>> {
        self.inner.work(project, node).await
    }

    /// Writes one work row, if its condition holds, refusing first if asked to
    ///
    /// # Arguments
    ///
    /// * `row` - The row to write
    /// * `expect` - What must be stored under its key
    async fn write_work(&self, row: WorkRow, expect: Expect) -> anyhow::Result<Written> {
        // a fault armed for this write refuses it, as another process having written would
        if self.faults.refuse_work_write.swap(false, Ordering::SeqCst) {
            return Ok(Written::Refused(Refusal::Moved));
        }
        self.inner.write_work(row, expect).await
    }

    /// Reads a node's revision rows, or one of them
    ///
    /// # Arguments
    ///
    /// * `project` - The project's name
    /// * `node` - The node's `plan/id`
    /// * `revision` - The one revision's sort key, or `None` for all of them
    async fn revisions(
        &self,
        project: &str,
        node: &str,
        revision: Option<&str>,
    ) -> anyhow::Result<Vec<RevisionRow>> {
        self.inner.revisions(project, node, revision).await
    }

    /// Writes one revision row, if its condition holds, failing first if asked to
    ///
    /// # Arguments
    ///
    /// * `row` - The row to write
    /// * `expect` - What must be stored under its key
    async fn write_revision(&self, row: RevisionRow, expect: Expect) -> anyhow::Result<Written> {
        // a fault armed for this write stops it before it is written
        if self
            .faults
            .fail_revision_write
            .swap(false, Ordering::SeqCst)
        {
            anyhow::bail!("killed before writing revision `{}`", row.revision);
        }
        self.inner.write_revision(row, expect).await
    }

    /// Reads a revision's file rows, or one of them
    ///
    /// # Arguments
    ///
    /// * `project` - The project's name
    /// * `node` - The node's `plan/id`
    /// * `revision` - The revision's number
    /// * `path` - The one file's path, or `None` for all of them
    async fn revision_files(
        &self,
        project: &str,
        node: &str,
        revision: u64,
        path: Option<&str>,
    ) -> anyhow::Result<Vec<RevisionFileRow>> {
        self.inner
            .revision_files(project, node, revision, path)
            .await
    }

    /// Writes revision file rows over whatever is stored under their keys
    ///
    /// # Arguments
    ///
    /// * `rows` - The rows to write
    async fn write_revision_files(&self, rows: Vec<RevisionFileRow>) -> anyhow::Result<()> {
        self.inner.write_revision_files(rows).await
    }

    /// Reads a plan's comment rows, or one of them
    ///
    /// # Arguments
    ///
    /// * `project` - The project's name
    /// * `plan` - The plan's name
    /// * `number` - The one comment's sort key, or `None` for all of them
    async fn comments(
        &self,
        project: &str,
        plan: &str,
        number: Option<&str>,
    ) -> anyhow::Result<Vec<CommentRow>> {
        self.inner.comments(project, plan, number).await
    }

    /// Writes one comment row, if its condition holds, refusing first if asked to
    ///
    /// # Arguments
    ///
    /// * `row` - The row to write
    /// * `expect` - What must be stored under its key
    async fn write_comment(&self, row: CommentRow, expect: Expect) -> anyhow::Result<Written> {
        // a fault armed for this write refuses it, as another process having written would
        if self
            .faults
            .refuse_comment_write
            .swap(false, Ordering::SeqCst)
        {
            return Ok(Written::Refused(Refusal::Moved));
        }
        self.inner.write_comment(row, expect).await
    }

    /// Reads every loop row, or one pane's
    ///
    /// # Arguments
    ///
    /// * `pane` - The one pane's key, or `None` for every loop
    async fn loops(&self, pane: Option<&str>) -> anyhow::Result<Vec<LoopRow>> {
        self.inner.loops(pane).await
    }

    /// Writes one loop row, if its condition holds, refusing first if asked to
    ///
    /// # Arguments
    ///
    /// * `row` - The row to write
    /// * `expect` - What must be stored under its key
    async fn write_loop(&self, row: LoopRow, expect: Expect) -> anyhow::Result<Written> {
        // a fault armed for this write refuses it, as another process having written would
        if self.faults.refuse_loop_write.swap(false, Ordering::SeqCst) {
            return Ok(Written::Refused(Refusal::Moved));
        }
        self.inner.write_loop(row, expect).await
    }

    /// Deletes one loop row, if it is still at the version read
    ///
    /// # Arguments
    ///
    /// * `row` - The row to delete, as it was read
    async fn delete_loop(&self, row: &LoopRow) -> anyhow::Result<Written> {
        self.inner.delete_loop(row).await
    }

    /// Reads a node's decision rows
    ///
    /// # Arguments
    ///
    /// * `project` - The project the node's plan belongs to
    /// * `node` - The node's name within its project, `plan/id`
    async fn decisions(&self, project: &str, node: &str) -> anyhow::Result<Vec<DecisionRow>> {
        self.inner.decisions(project, node).await
    }

    /// Writes one decision row, if its condition holds
    ///
    /// # Arguments
    ///
    /// * `row` - The row to write
    /// * `expect` - What must be stored under its key
    async fn write_decision(&self, row: DecisionRow, expect: Expect) -> anyhow::Result<Written> {
        self.inner.write_decision(row, expect).await
    }

    /// Reads every user row, or the one of a name
    ///
    /// # Arguments
    ///
    /// * `name` - The one user's name, or `None` for every user
    async fn users(&self, name: Option<&str>) -> anyhow::Result<Vec<UserRow>> {
        self.inner.users(name).await
    }

    /// Writes one user row, if its condition holds
    ///
    /// # Arguments
    ///
    /// * `row` - The row to write
    /// * `expect` - What must be stored under its key
    async fn write_user(&self, row: UserRow, expect: Expect) -> anyhow::Result<Written> {
        self.inner.write_user(row, expect).await
    }

    /// Deletes one user row, if it is still at the version read
    ///
    /// # Arguments
    ///
    /// * `row` - The row to delete, as it was read
    async fn delete_user(&self, row: &UserRow) -> anyhow::Result<Written> {
        self.inner.delete_user(row).await
    }

    /// Reads every token row
    async fn tokens(&self) -> anyhow::Result<Vec<TokenRow>> {
        self.inner.tokens().await
    }

    /// Reads the token row kept under a hash
    ///
    /// # Arguments
    ///
    /// * `hash` - The token's SHA-256
    async fn token(&self, hash: &str) -> anyhow::Result<Option<TokenRow>> {
        self.inner.token(hash).await
    }

    /// Writes one token row, if its condition holds
    ///
    /// # Arguments
    ///
    /// * `row` - The row to write
    /// * `expect` - What must be stored under its key
    async fn write_token(&self, row: TokenRow, expect: Expect) -> anyhow::Result<Written> {
        self.inner.write_token(row, expect).await
    }

    /// Deletes one token row, if it is still at the version read
    ///
    /// # Arguments
    ///
    /// * `row` - The row to delete, as it was read
    async fn delete_token(&self, row: &TokenRow) -> anyhow::Result<Written> {
        self.inner.delete_token(row).await
    }

    /// Reads every remote row
    async fn remotes(&self) -> anyhow::Result<Vec<RemoteRow>> {
        self.inner.remotes().await
    }

    /// Writes one remote row, if its condition holds
    ///
    /// # Arguments
    ///
    /// * `row` - The row to write
    /// * `expect` - What must be stored under its key
    async fn write_remote(&self, row: RemoteRow, expect: Expect) -> anyhow::Result<Written> {
        self.inner.write_remote(row, expect).await
    }

    /// Deletes rows by their full keys
    ///
    /// # Arguments
    ///
    /// * `rows` - The keys of the rows to delete
    async fn delete_rows(&self, rows: Vec<RowKey>) -> anyhow::Result<()> {
        // a move killed once its nodes joined the other plan deletes nothing
        if self.faults.fail_row_deletes.swap(false, Ordering::SeqCst) {
            anyhow::bail!("deleting a moved node's rows failed, as a fault asked");
        }
        // nor does a removal killed after the deletes let through
        {
            let mut left = self.faults.row_deletes_left.lock().unwrap();
            match *left {
                Some(0) => {
                    *left = None;
                    anyhow::bail!("deleting rows failed partway, as a fault asked");
                }
                Some(deletes) => *left = Some(deletes - 1),
                None => {}
            }
        }
        self.inner.delete_rows(rows).await
    }

    /// Reads the branch rows of a project's plans
    ///
    /// # Arguments
    ///
    /// * `project` - The project's name
    async fn plan_branches(&self, project: &str) -> anyhow::Result<Vec<PlanBranchRow>> {
        self.inner.plan_branches(project).await
    }

    /// Writes one plan's branch row, if its condition holds
    ///
    /// # Arguments
    ///
    /// * `row` - The row to write
    /// * `expect` - What must be stored under its key
    async fn write_plan_branch(
        &self,
        row: PlanBranchRow,
        expect: Expect,
    ) -> anyhow::Result<Written> {
        self.inner.write_plan_branch(row, expect).await
    }

    /// Reads the docs rows of a project's plans
    ///
    /// # Arguments
    ///
    /// * `project` - The project's name
    async fn plan_docs(&self, project: &str) -> anyhow::Result<Vec<PlanDocsRow>> {
        // read the rows from the backend underneath, since no fault is injected into this read
        self.inner.plan_docs(project).await
    }

    /// Writes one plan's docs row, if its condition holds
    ///
    /// # Arguments
    ///
    /// * `row` - The row to write
    /// * `expect` - What must be stored under its key
    async fn write_plan_docs(&self, row: PlanDocsRow, expect: Expect) -> anyhow::Result<Written> {
        // write the row to the backend underneath, since no fault is injected into this write
        self.inner.write_plan_docs(row, expect).await
    }

    /// Reads a subject's edit rows, newest first, after a key if one is named
    ///
    /// # Arguments
    ///
    /// * `project` - The project the subject belongs to
    /// * `subject` - What was edited
    /// * `older` - The key to read the rows after, or `None` for the newest
    /// * `limit` - The most rows to read
    async fn edits(
        &self,
        project: &str,
        subject: &str,
        older: Option<&str>,
        limit: usize,
    ) -> anyhow::Result<Vec<EditRow>> {
        self.inner.edits(project, subject, older, limit).await
    }

    /// Reads the edit rows one write kept under its key, in each of the subjects named
    ///
    /// # Arguments
    ///
    /// * `project` - The project every subject belongs to
    /// * `key` - The write's key
    /// * `subjects` - The subjects whose rows to read
    async fn edits_at(
        &self,
        project: &str,
        key: &str,
        subjects: Vec<String>,
    ) -> anyhow::Result<Vec<EditRow>> {
        self.inner.edits_at(project, key, subjects).await
    }

    /// Writes edit rows and the activity rows beside them, failing first if asked to
    ///
    /// # Arguments
    ///
    /// * `rows` - The edit rows to write
    /// * `activity` - The activity rows to write with them
    async fn write_edits(
        &self,
        rows: Vec<EditRow>,
        activity: Vec<ActivityRow>,
    ) -> anyhow::Result<()> {
        // a fault armed for this write stops it before any row is written, its activity too
        if self.faults.fail_edit_write.swap(false, Ordering::SeqCst) {
            anyhow::bail!(
                "killed before writing {} edit rows and {} activity rows",
                rows.len(),
                activity.len()
            );
        }
        self.inner.write_edits(rows, activity).await
    }

    /// Reads a plan's activity rows, newest first, after a key if one is named
    ///
    /// # Arguments
    ///
    /// * `plan` - The plan's full name
    /// * `older` - The key to read the rows after, or `None` for the newest
    /// * `limit` - The most rows to read
    async fn activity(
        &self,
        plan: &PlanName,
        older: Option<&str>,
        limit: usize,
    ) -> anyhow::Result<Vec<ActivityRow>> {
        self.inner.activity(plan, older, limit).await
    }

    /// Writes one activity row only if none is stored under its key
    ///
    /// # Arguments
    ///
    /// * `row` - The activity row to write
    async fn insert_activity(&self, row: ActivityRow) -> anyhow::Result<Written> {
        self.inner.insert_activity(row).await
    }

    /// Reads a node's attachment rows, or one of them
    ///
    /// # Arguments
    ///
    /// * `project` - The project's name
    /// * `node` - The node's name within its project, `plan/id`
    /// * `name` - The one attachment's name, or `None` for all of them
    async fn attachments(
        &self,
        project: &str,
        node: &str,
        name: Option<&str>,
    ) -> anyhow::Result<Vec<AttachmentRow>> {
        self.inner.attachments(project, node, name).await
    }

    /// Writes one attachment row, unless a fault armed for it stops it first
    ///
    /// # Arguments
    ///
    /// * `row` - The row to write
    /// * `expect` - What must be stored under its key for it to be written
    async fn write_attachment(
        &self,
        row: AttachmentRow,
        expect: Expect,
    ) -> anyhow::Result<Written> {
        // a fault armed for this write stops it before it is written
        if self
            .faults
            .fail_attachment_write
            .swap(false, Ordering::SeqCst)
        {
            anyhow::bail!("killed before writing attachment `{}`", row.name);
        }
        self.inner.write_attachment(row, expect).await
    }

    /// Deletes one attachment row, if it is still at the version it was read at
    ///
    /// # Arguments
    ///
    /// * `row` - The row to delete, as it was read
    async fn delete_attachment(&self, row: &AttachmentRow) -> anyhow::Result<Written> {
        self.inner.delete_attachment(row).await
    }

    /// Writes an object's bytes
    ///
    /// # Arguments
    ///
    /// * `path` - The object's path
    /// * `bytes` - Its bytes
    /// * `content_type` - The media type it says it is
    async fn put_object(&self, path: &str, bytes: &[u8], content_type: &str) -> anyhow::Result<()> {
        self.inner.put_object(path, bytes, content_type).await
    }

    /// Reads an object's bytes
    ///
    /// # Arguments
    ///
    /// * `path` - The object's path
    async fn get_object(&self, path: &str) -> anyhow::Result<Option<Vec<u8>>> {
        self.inner.get_object(path).await
    }

    /// Deletes an object
    ///
    /// # Arguments
    ///
    /// * `path` - The object's path
    async fn delete_object(&self, path: &str) -> anyhow::Result<bool> {
        self.inner.delete_object(path).await
    }

    /// Reads a node's test run rows
    ///
    /// # Arguments
    ///
    /// * `project` - The project the node's plan belongs to
    /// * `node` - The node's name within its project, `plan/id`
    async fn test_runs(&self, project: &str, node: &str) -> anyhow::Result<Vec<TestRunRow>> {
        self.inner.test_runs(project, node).await
    }

    /// Writes one test run row
    ///
    /// # Arguments
    ///
    /// * `row` - The row to write
    async fn write_test_run(&self, row: TestRunRow) -> anyhow::Result<()> {
        self.inner.write_test_run(row).await
    }

    /// Reads a project's command rows
    ///
    /// # Arguments
    ///
    /// * `project` - The project's name
    async fn test_commands(&self, project: &str) -> anyhow::Result<Vec<TestCommandRow>> {
        self.inner.test_commands(project).await
    }

    /// Writes one command row
    ///
    /// # Arguments
    ///
    /// * `row` - The row to write
    async fn write_test_command(&self, row: TestCommandRow) -> anyhow::Result<()> {
        self.inner.write_test_command(row).await
    }

    /// Reads a node's test result rows, those of one last path segment alone if it is named
    ///
    /// # Arguments
    ///
    /// * `project` - The project the node's plan belongs to
    /// * `node` - The node's name within its project, `plan/id`
    /// * `leaf` - The tests' last path segment, or `None` for every result
    async fn test_results(
        &self,
        project: &str,
        node: &str,
        leaf: Option<&str>,
    ) -> anyhow::Result<Vec<TestResultRow>> {
        self.inner.test_results(project, node, leaf).await
    }

    /// Writes test result rows
    ///
    /// # Arguments
    ///
    /// * `rows` - The rows to write
    async fn write_test_results(&self, rows: Vec<TestResultRow>) -> anyhow::Result<()> {
        self.inner.write_test_results(rows).await
    }

    /// Reads the rows of the preferences set for everyone working a project or its plans
    ///
    /// # Arguments
    ///
    /// * `project` - The project's name
    async fn everyone_preferences(
        &self,
        project: &str,
    ) -> anyhow::Result<Vec<EveryonePreferencesRow>> {
        self.inner.everyone_preferences(project).await
    }

    /// Writes one row of the preferences set for everyone
    ///
    /// # Arguments
    ///
    /// * `row` - The row to write
    /// * `expect` - What must be stored under its key for it to be written
    async fn write_everyone_preferences(
        &self,
        row: EveryonePreferencesRow,
        expect: Expect,
    ) -> anyhow::Result<Written> {
        self.inner.write_everyone_preferences(row, expect).await
    }

    /// Reads the note rows stored in a plan's partition
    ///
    /// # Arguments
    ///
    /// * `project` - The project's name
    /// * `plan` - The plan's name within its project
    /// * `name` - The one note's name, or `None` for all of them
    async fn notes(
        &self,
        project: &str,
        plan: &str,
        name: Option<&str>,
    ) -> anyhow::Result<Vec<NoteRow>> {
        self.inner.notes(project, plan, name).await
    }

    /// Writes one note row, unless a fault armed for it stops it first
    ///
    /// # Arguments
    ///
    /// * `row` - The row to write
    /// * `expect` - What must be stored under its key for it to be written
    async fn write_note(&self, row: NoteRow, expect: Expect) -> anyhow::Result<Written> {
        // a fault armed for this write lets its count through, then stops the next
        {
            let mut left = self.faults.note_writes_left.lock().unwrap();
            match *left {
                Some(0) => {
                    *left = None;
                    anyhow::bail!("killed before writing note `{}`", row.name);
                }
                Some(writes) => *left = Some(writes - 1),
                None => {}
            }
        }
        self.inner.write_note(row, expect).await
    }

    /// Deletes one note row, if it is still at the version it was read at
    ///
    /// # Arguments
    ///
    /// * `row` - The row to delete, as it was read
    async fn delete_note(&self, row: &NoteRow) -> anyhow::Result<Written> {
        self.inner.delete_note(row).await
    }

    /// Reads the promotion rows stored in a plan's partition, or a project's register entries
    ///
    /// # Arguments
    ///
    /// * `project` - The project's name
    /// * `plan` - The plan's name within its project, or the empty plan's
    /// * `key` - The one row's key, or `None` for all of them
    async fn promotions(
        &self,
        project: &str,
        plan: &str,
        key: Option<&str>,
    ) -> anyhow::Result<Vec<PromotionRow>> {
        self.inner.promotions(project, plan, key).await
    }

    /// Writes one promotion row, if the condition holds of the row stored under its key
    ///
    /// # Arguments
    ///
    /// * `row` - The row to write
    /// * `expect` - What must be stored under its key for it to be written
    async fn write_promotion(&self, row: PromotionRow, expect: Expect) -> anyhow::Result<Written> {
        self.inner.write_promotion(row, expect).await
    }

    /// Deletes one promotion row, if it is still at the version it was read at
    ///
    /// # Arguments
    ///
    /// * `row` - The row to delete, as it was read
    async fn delete_promotion(&self, row: &PromotionRow) -> anyhow::Result<Written> {
        self.inner.delete_promotion(row).await
    }

    /// Reads the vector rows stored in one shard of a scope's partitions
    ///
    /// # Arguments
    ///
    /// * `project` - The project's name, or `""` for a user's own
    /// * `scope` - The plan's name, `""` for the project's own, or the user's name
    /// * `shard` - Which of the scope's partitions to read
    /// * `link` - The one row's link, or `None` for all of them
    async fn vectors(
        &self,
        project: &str,
        scope: &str,
        shard: u64,
        link: Option<&str>,
    ) -> anyhow::Result<Vec<VectorRow>> {
        self.inner.vectors(project, scope, shard, link).await
    }

    /// Writes vector rows over whatever is stored under their keys
    ///
    /// # Arguments
    ///
    /// * `rows` - The rows to write
    async fn write_vectors(&self, rows: Vec<VectorRow>) -> anyhow::Result<()> {
        self.inner.write_vectors(rows).await
    }

    /// Reads the keys of a project's code blobs in some of its shards
    ///
    /// # Arguments
    ///
    /// * `project` - The project's name
    /// * `shards` - The shards to read
    /// * `keys` - The keys to read, or `None` for every one
    async fn code_blob_keys(
        &self,
        project: &str,
        shards: Vec<u64>,
        keys: Option<Vec<String>>,
    ) -> anyhow::Result<Vec<CodeBlobKey>> {
        self.inner.code_blob_keys(project, shards, keys).await
    }

    /// Reads the code blob rows of keys in one of a project's shards
    ///
    /// # Arguments
    ///
    /// * `project` - The project's name
    /// * `shard` - The shard the keys are in
    /// * `keys` - The keys
    async fn code_blobs(
        &self,
        project: &str,
        shard: u64,
        keys: Vec<String>,
    ) -> anyhow::Result<Vec<CodeBlobRow>> {
        self.inner.code_blobs(project, shard, keys).await
    }

    /// Writes code blob rows over whatever is stored under their keys
    ///
    /// # Arguments
    ///
    /// * `rows` - The rows to write
    async fn write_code_blobs(&self, rows: Vec<CodeBlobRow>) -> anyhow::Result<()> {
        self.inner.write_code_blobs(rows).await
    }

    /// Reads the keys of every commit in one of a project's shards
    ///
    /// # Arguments
    ///
    /// * `project` - The project's name
    /// * `shard` - The shard to read
    async fn code_commit_keys(
        &self,
        project: &str,
        shard: u64,
    ) -> anyhow::Result<Vec<CodeCommitKey>> {
        self.inner.code_commit_keys(project, shard).await
    }

    /// Reads one commit of a project's code
    ///
    /// # Arguments
    ///
    /// * `project` - The project's name
    /// * `shard` - The shard it is in
    /// * `sha` - The commit's id
    async fn code_commit(
        &self,
        project: &str,
        shard: u64,
        sha: &str,
    ) -> anyhow::Result<Option<CodeCommitRow>> {
        self.inner.code_commit(project, shard, sha).await
    }

    /// Writes one commit of a project's code
    ///
    /// # Arguments
    ///
    /// * `row` - The row to write
    async fn write_code_commit(&self, row: CodeCommitRow) -> anyhow::Result<()> {
        // a fault armed for this write stops it before it is written
        if self
            .faults
            .fail_code_commit_write
            .swap(false, Ordering::SeqCst)
        {
            anyhow::bail!("killed before writing code commit {}", row.sha);
        }
        self.inner.write_code_commit(row).await
    }

    /// Reads a project's branches' newest ingested commits, or one branch's
    ///
    /// # Arguments
    ///
    /// * `project` - The project's name
    /// * `branch` - The one branch to read, or `None` for every one
    async fn code_branches(
        &self,
        project: &str,
        branch: Option<&str>,
    ) -> anyhow::Result<Vec<CodeBranchRow>> {
        self.inner.code_branches(project, branch).await
    }

    /// Writes one branch's newest ingested commit
    ///
    /// # Arguments
    ///
    /// * `row` - The row to write
    async fn write_code_branch(&self, row: CodeBranchRow) -> anyhow::Result<()> {
        self.inner.write_code_branch(row).await
    }

    /// Reads the keys of a project's edge sets in some of its shards
    ///
    /// # Arguments
    ///
    /// * `project` - The project's name
    /// * `shards` - The shards to read
    /// * `keys` - The keys to read, or `None` for every one
    async fn code_edge_keys(
        &self,
        project: &str,
        shards: Vec<u64>,
        keys: Option<Vec<String>>,
    ) -> anyhow::Result<Vec<CodeEdgesKey>> {
        self.inner.code_edge_keys(project, shards, keys).await
    }

    /// Reads the edge set rows of keys in one of a project's shards
    ///
    /// # Arguments
    ///
    /// * `project` - The project's name
    /// * `shard` - The shard the keys are in
    /// * `keys` - The keys
    async fn code_edge_sets(
        &self,
        project: &str,
        shard: u64,
        keys: Vec<String>,
    ) -> anyhow::Result<Vec<CodeEdgesRow>> {
        self.inner.code_edge_sets(project, shard, keys).await
    }

    /// Writes edge set rows over whatever is stored under their keys
    ///
    /// # Arguments
    ///
    /// * `rows` - The rows to write
    async fn write_code_edge_sets(&self, rows: Vec<CodeEdgesRow>) -> anyhow::Result<()> {
        self.inner.write_code_edge_sets(rows).await
    }

    /// Reads the keys of every commit's edges in one of a project's shards
    ///
    /// # Arguments
    ///
    /// * `project` - The project's name
    /// * `shard` - The shard to read
    async fn code_commit_edge_keys(
        &self,
        project: &str,
        shard: u64,
    ) -> anyhow::Result<Vec<CodeCommitEdgesKey>> {
        self.inner.code_commit_edge_keys(project, shard).await
    }

    /// Reads one commit's edges of a project's code
    ///
    /// # Arguments
    ///
    /// * `project` - The project's name
    /// * `shard` - The shard they are in
    /// * `sha` - The commit's id
    async fn code_commit_edges(
        &self,
        project: &str,
        shard: u64,
        sha: &str,
    ) -> anyhow::Result<Option<CodeCommitEdgesRow>> {
        self.inner.code_commit_edges(project, shard, sha).await
    }

    /// Writes one commit's edges of a project's code
    ///
    /// # Arguments
    ///
    /// * `row` - The row to write
    async fn write_code_commit_edges(&self, row: CodeCommitEdgesRow) -> anyhow::Result<()> {
        self.inner.write_code_commit_edges(row).await
    }

    /// Reads the keys of every reach row a project keeps
    ///
    /// # Arguments
    ///
    /// * `project` - The project's name
    async fn code_reach_keys(&self, project: &str) -> anyhow::Result<Vec<CodeReachKey>> {
        self.inner.code_reach_keys(project).await
    }

    /// Reads the reach rows of a project in a range of keys
    ///
    /// # Arguments
    ///
    /// * `project` - The project's name
    /// * `range` - The range of keys, from the first to before the last
    async fn code_reach(
        &self,
        project: &str,
        range: (String, String),
    ) -> anyhow::Result<Vec<CodeReachRow>> {
        self.inner.code_reach(project, range).await
    }

    /// Writes reach rows
    ///
    /// # Arguments
    ///
    /// * `rows` - The rows to write
    async fn write_code_reach(&self, rows: Vec<CodeReachRow>) -> anyhow::Result<()> {
        self.inner.write_code_reach(rows).await
    }

    /// Reads the keys of every coverage row a project keeps
    ///
    /// # Arguments
    ///
    /// * `project` - The project's name
    async fn code_coverage_keys(&self, project: &str) -> anyhow::Result<Vec<CodeCoverageKey>> {
        self.inner.code_coverage_keys(project).await
    }

    /// Reads the coverage rows of a project in a range of keys
    ///
    /// # Arguments
    ///
    /// * `project` - The project's name
    /// * `range` - The range of keys, from the first to before the last
    async fn code_coverage(
        &self,
        project: &str,
        range: (String, String),
    ) -> anyhow::Result<Vec<CodeCoverageRow>> {
        self.inner.code_coverage(project, range).await
    }

    /// Writes coverage rows
    ///
    /// # Arguments
    ///
    /// * `rows` - The rows to write
    async fn write_code_coverage(&self, rows: Vec<CodeCoverageRow>) -> anyhow::Result<()> {
        self.inner.write_code_coverage(rows).await
    }

    /// Reads a plan's sections' ties, or a project's own pages', or one page's or doc's
    ///
    /// # Arguments
    ///
    /// * `project` - The project's name
    /// * `plan` - The plan's name, or `""` for the project's own pages
    /// * `range` - The range of keys one page's or doc's sections sit in, or `None` for every row
    async fn ties(
        &self,
        project: &str,
        plan: &str,
        range: Option<(String, String)>,
    ) -> anyhow::Result<Vec<TieRow>> {
        self.inner.ties(project, plan, range).await
    }

    /// Writes rows of sections' ties
    ///
    /// # Arguments
    ///
    /// * `rows` - The rows to write
    async fn write_ties(&self, rows: Vec<TieRow>) -> anyhow::Result<()> {
        self.inner.write_ties(rows).await
    }
    /// Writes an object's bytes in the models' bucket
    ///
    /// # Arguments
    ///
    /// * `path` - The object's path
    /// * `bytes` - Its bytes
    /// * `content_type` - The media type it says it is
    async fn put_model_object(
        &self,
        path: &str,
        bytes: &[u8],
        content_type: &str,
    ) -> anyhow::Result<()> {
        self.inner.put_model_object(path, bytes, content_type).await
    }

    /// Reads an object's bytes from the models' bucket
    ///
    /// # Arguments
    ///
    /// * `path` - The object's path
    async fn get_model_object(&self, path: &str) -> anyhow::Result<Option<Vec<u8>>> {
        self.inner.get_model_object(path).await
    }
}
