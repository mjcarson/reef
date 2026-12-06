//! The store's suite, every case run against the in-memory twin and, with `embedded`, shoal
//!
//! Shoal is the twin's oracle: a case that passes on one and fails on the other is a twin that
//! doesn't answer as shoal does. With `embedded`, each case runs on a three-node cluster too
//! (C52), a fresh cluster each, which takes a while, so those are ignored unless asked for:
//!
//! ```sh
//! reef test -p reef-service --features embedded --test store -- --include-ignored cluster::
//! ```

// an in-process pool's open nests futures past the compiler's default depth
#![recursion_limit = "256"]

mod common;

/// A cluster member, when the cluster fixture runs this binary as one, and nothing otherwise
#[cfg(feature = "embedded")]
#[test]
#[ignore = "a cluster member, which the cluster fixture runs"]
fn member_process() {
    // serves until the fixture closes its stdin, if this process is a member
    common::cluster::serve_member();
}

/// Expands each case into a test against the twin, one against an in-process pool, and one
/// against a three-node cluster
macro_rules! suite {
    ($($case:ident),* $(,)?) => {
        /// Each case against the in-memory twin
        mod memory {
            $(
                #[tokio::test]
                async fn $case() -> anyhow::Result<()> {
                    // a fresh twin with the case's project registered and its plan listed
                    let fx = crate::common::Fx::memory(stringify!($case)).await?;
                    crate::common::cases::$case(fx).await
                }
            )*
        }

        /// Each case against shoal, one pool at a time
        #[cfg(feature = "embedded")]
        mod shoal {
            $(
                #[tokio::test(flavor = "multi_thread")]
                async fn $case() -> anyhow::Result<()> {
                    // one pool at a time, over a fresh directory of the case's own
                    let _serial = crate::common::SERIAL.lock().await;
                    let fx = crate::common::Fx::shoal(stringify!($case)).await?;
                    crate::common::cases::$case(fx).await
                }
            )*
        }

        /// Each case against a three-node cluster, one cluster at a time (C52)
        #[cfg(feature = "embedded")]
        mod cluster {
            $(
                #[tokio::test(flavor = "multi_thread")]
                #[ignore = "a three-node cluster each: run with --include-ignored cluster::"]
                async fn $case() -> anyhow::Result<()> {
                    // one cluster at a time, and no pool beside it, each over fresh directories
                    let _serial = crate::common::SERIAL.lock().await;
                    let fx = crate::common::Fx::cluster(stringify!($case)).await?;
                    crate::common::cases::$case(fx).await
                }
            )*
        }
    };
}

suite!(
    code_is_kept_by_blob_and_commit,
    a_blob_near_the_most_text_is_kept_with_its_values,
    code_is_removed_with_its_project,
    edges_are_kept_by_set_and_commit,
    reach_is_kept_for_a_commit_and_let_go,
    coverage_is_kept_for_a_commit_and_let_go,
    a_branchs_newest_coverage_is_found,
    put_then_get,
    get_of_missing_node_is_none,
    list_of_new_plan_is_empty,
    list_is_in_written_order,
    stale_put_is_refused,
    new_node_over_existing_is_refused,
    put_naming_missing_node_is_refused,
    concurrent_puts_from_one_version_one_wins,
    put_to_unlisted_plan_is_an_error,
    nested_members_are_refused,
    duplicate_plan_is_refused,
    bulk_write_replaces_the_revision,
    bulk_write_moves_versions_on,
    bulk_write_refuses_what_it_cant_keep,
    killed_write_leaves_old_revision_whole,
    next_write_prunes_what_a_killed_write_left,
    killed_prune_is_finished_by_the_next_put,
    put_during_bulk_write_waits_and_is_refused,
    deleting_a_missing_row_deletes_nothing,
    linked_worktree_finds_its_project,
    a_clone_finds_its_remote_project,
    a_registration_killed_after_its_remote_leaves_no_project,
    subdirectory_finds_its_project,
    unregistered_directory_finds_none,
    projects_list_by_name,
    plans_list_by_name,
    plan_of_unknown_project_is_refused,
    queue_of_new_project_is_empty,
    queue_reads_in_the_order_entries_are_placed,
    several_nodes_are_added_in_order_at_either_end,
    a_move_writes_one_row,
    interrupted_move_leaves_a_duplicate_dropped_on_read,
    long_ranks_are_rebalanced_in_order,
    killed_rebalance_leaves_the_queue_in_order,
    edits_of_entries_not_queued_are_refused,
    concurrent_edits_both_land,
    each_project_has_its_own_queue,
    queue_deletes_only_the_row_read,
    a_move_killed_partway_is_finished_by_running_it_again,
    two_plans_queues_are_edited_apart,
    a_node_already_in_place_in_its_plan_changes_nothing,
    bulk_write_with_pages_replaces_them,
    bulk_write_without_pages_keeps_them,
    node_batch_leaves_pages_in_place,
    killed_page_write_leaves_old_pages_whole,
    next_write_prunes_killed_pages,
    killed_page_prune_is_finished_by_the_next_put,
    page_edit_lands_in_place,
    stale_page_edit_is_refused,
    page_edit_during_import_waits_and_is_refused,
    pages_it_cant_keep_are_refused,
    page_write_refused_in_place_is_an_error,
    work_of_unstarted_node_is_none,
    start_reads_back_after_a_restart,
    second_start_is_stale_unless_it_names_the_record,
    a_worktree_is_on_its_latest_start,
    captures_add_to_their_own_start,
    refused_and_unkeepable_starts_write_nothing,
    each_project_has_its_own_work,
    captures_are_kept_as_numbered_revisions,
    drafts_are_rewritten_until_sealed,
    killed_capture_serves_none_of_its_files,
    an_attachment_reads_back_and_a_killed_put_leaves_it,
    a_moved_node_takes_its_attachments,
    a_note_reads_back_and_a_stale_or_killed_edit_leaves_it,
    a_plans_activity_names_its_notes,
    a_whole_plans_write_replaces_its_notes,
    a_notes_edit_is_judged_beside_the_notes_it_lands_with,
    a_batch_of_notes_lands_together,
    removing_a_plan_takes_its_notes,
    project_notes_are_read_under_every_plan,
    a_users_notes_follow_them_and_no_one_else,
    removing_a_plan_leaves_its_projects_notes_and_removing_the_project_takes_them,
    removing_a_user_takes_their_notes,
    project_pages_are_kept_under_the_project,
    a_project_pages_links_to_notes_are_judged_in_the_project,
    removing_a_plan_leaves_its_projects_pages_and_removing_the_project_takes_them,
    a_moved_node_takes_its_test_runs,
    a_node_keeps_its_latest_ended_runs,
    a_projects_commands_last_runs_are_kept_until_let_go,
    a_node_keeps_each_tests_last_result,
    captures_keep_what_fits_and_refuse_what_cant_be_read,
    a_comment_and_its_reply_survive_a_restart,
    a_line_comment_off_its_revision_is_refused,
    marking_over_an_older_version_is_stale,
    deleting_a_commented_line_outdates_its_thread,
    captures_follow_their_nodes_threads,
    drafts_hold_no_thread_until_sealed,
    trailers_resolve_each_thread_once_a_change,
    resolving_by_hand_is_over_the_version_read,
    a_review_holds_its_comments_until_submitted,
    a_pane_keeps_one_loop,
    two_loops_never_hold_one_node,
    a_clears_session_takes_its_panes_loop,
    a_beaten_loop_write_is_an_error,
    a_loop_acts_on_a_nodes_end_once,
    holding_the_acted_node_again_clears_its_end,
    a_loop_holds_its_group_as_one,
    a_pane_joins_a_member,
    a_loop_lets_go_of_a_member,
    a_loop_marks_the_plans_put_up_for_approval,
    a_loop_keeps_why_reef_stepped_aside,
    decisions_are_kept_by_call,
    users_and_tokens_are_kept_by_key,
    users_are_removed_with_their_tokens,
    preferences_are_kept_with_their_user,
    everyones_preferences_are_kept_with_their_project,
    a_hold_works_each_node_in_its_holders_mode,
    a_hold_works_each_node_by_everyones_preference,
    a_nodes_history_says_who_changed_what,
    writes_log_only_what_they_changed,
    pages_and_the_queue_keep_histories,
    an_unkept_history_leaves_its_edit,
    a_history_pages_past_its_newest,
    a_start_is_kept_in_its_nodes_history,
    loop_acts_keep_a_history,
    rows_kept_before_c89_name_nobody,
    a_plan_answers_its_last_update_and_its_nodes_done,
    a_plan_never_written_answers_its_listing,
    a_plans_activity_pages_newest_first,
    a_write_of_two_nodes_is_one_entry,
    a_plans_writes_before_c119_are_told_from_their_histories,
    a_second_fill_in_adds_no_entry,
);

/// Retries a read or a write while a cluster elects, for up to half a minute
///
/// A member's death fails what was in flight on it, and its groups' failover takes a second or
/// two, so an operation through the cluster meanwhile is refused and is the caller's to send
/// again.
///
/// # Arguments
///
/// * `what` - What is tried, for the message if it never goes through
/// * `op` - Makes each try
#[cfg(feature = "embedded")]
async fn retried<T, F, Fut>(what: &str, mut op: F) -> anyhow::Result<T>
where
    F: FnMut() -> Fut,
    Fut: std::future::Future<Output = anyhow::Result<T>>,
{
    let started = std::time::Instant::now();
    loop {
        match op().await {
            Ok(done) => return Ok(done),
            // refused while the cluster elects, until it has had long enough
            Err(error) if started.elapsed() < std::time::Duration::from_secs(30) => {
                eprintln!("{what}: {error:#}, trying again");
                tokio::time::sleep(std::time::Duration::from_millis(250)).await;
            }
            Err(error) => return Err(error.context(format!("{what} never went through"))),
        }
    }
}

/// With any one of a cluster's three nodes killed, the store reads what it wrote and writes on,
/// and a killed node catches up once it is back (C52)
///
/// Node 2 is killed, then brought back, then node 0, which bootstrapped the cluster and is the
/// first address reef connects to, and a store opened then reaches the other two. Last, node 1
/// is killed once node 0 is back: node 0 missed one write and node 2 another, so the two of them
/// elect a leader holding both only once the one that was down has caught up.
#[cfg(feature = "embedded")]
#[tokio::test(flavor = "multi_thread")]
#[ignore = "a three-node cluster: run with --include-ignored a_cluster_serves_with_a_node_down"]
async fn a_cluster_serves_with_a_node_down() -> anyhow::Result<()> {
    use common::{Fx, ids, node};
    // one cluster at a time, and no pool beside it
    let _serial = common::SERIAL.lock().await;
    let mut fx = Fx::cluster("a_cluster_serves_with_a_node_down").await?;
    // every id the plan should list, in written order, and a put of the next one that reads back
    let mut written: Vec<String> = Vec::new();
    async fn put_next(
        fx: &Fx<reef_service::ShoalBackend>,
        written: &mut Vec<String>,
    ) -> anyhow::Result<()> {
        let id = format!("C{}", written.len() + 1);
        let order = written.len() as u64;
        // a put retried after an outcome it never heard may find its node there already
        retried(&format!("putting {id}"), || {
            fx.store.put(&fx.plan, node(&id, order), None)
        })
        .await?;
        let got = retried(&format!("getting {id}"), || fx.store.get(&fx.plan, &id)).await?;
        anyhow::ensure!(got.is_some(), "{id} was put and isn't there");
        written.push(id);
        Ok(())
    }
    // two nodes in while every member is up
    put_next(&fx, &mut written).await?;
    put_next(&fx, &mut written).await?;
    // node 2 killed, as a crash would: what was written reads back, and more goes in
    fx.cluster
        .as_mut()
        .expect("the fixture is a cluster's")
        .kill(2);
    let listed = retried("listing with node 2 down", || ids(&fx)).await?;
    assert_eq!(listed, written);
    put_next(&fx, &mut written).await?;
    // node 2 back, and node 0 killed, the first address reef connects to
    fx.cluster
        .as_mut()
        .expect("the fixture is a cluster's")
        .restart(2)?;
    put_next(&fx, &mut written).await?;
    fx.cluster
        .as_mut()
        .expect("the fixture is a cluster's")
        .kill(0);
    let listed = retried("listing with node 0 down", || ids(&fx)).await?;
    assert_eq!(listed, written);
    put_next(&fx, &mut written).await?;
    // a store opened now passes over node 0 to the others
    let fx = fx.reopen().await?;
    let listed = retried("listing after a reopen with node 0 down", || ids(&fx)).await?;
    assert_eq!(listed, written);
    // node 0 back, and node 1 killed: the two left hold every write between them only once
    // each has caught up on what it missed while it was down
    let mut fx = fx;
    let cluster = fx.cluster.as_mut().expect("the fixture is a cluster's");
    cluster.restart(0)?;
    cluster.kill(1);
    let listed = retried("listing with node 1 down", || ids(&fx)).await?;
    assert_eq!(listed, written);
    put_next(&fx, &mut written).await?;
    let listed = retried("listing at the end", || ids(&fx)).await?;
    assert_eq!(listed, written);
    Ok(())
}
