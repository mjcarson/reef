//! The service's suite, every case run against the in-memory twin and, with `embedded`, shoal
//!
//! Every write through the service is checked against the whole plan, its docs read from the
//! project's working tree, so each case's project is registered for a git repo of its own.

// an in-process pool's open nests futures past the compiler's default depth
#![recursion_limit = "256"]

mod common;

/// Expands each case into a test against the twin, and one against an in-process pool
macro_rules! suite {
    ($($case:ident),* $(,)?) => {
        /// Each case against the in-memory twin
        mod memory {
            $(
                #[tokio::test]
                async fn $case() -> anyhow::Result<()> {
                    // a fresh twin with the case's project registered and its plan listed, under
                    // directories apart from the store suite's
                    let name = format!("service-{}", stringify!($case));
                    let fx = crate::common::Fx::memory(&name).await?;
                    crate::common::service_cases::$case(fx.serve()).await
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
                    let name = format!("service-{}", stringify!($case));
                    let fx = crate::common::Fx::shoal(&name).await?;
                    crate::common::service_cases::$case(fx.serve()).await
                }
            )*
        }
    };
}

suite!(
    a_finished_runs_summary_outlives_a_restart,
    remotes_are_fetched_on_their_interval,
    a_token_sealed_under_another_key_says_to_set_it_again,
    refused_batch_writes_none_of_it,
    fix_gets_through_on_a_broken_plan,
    half_brief_fix_gets_through,
    batch_adds_a_group_with_its_members,
    missing_doc_is_refused_and_present_doc_accepted,
    link_leaving_the_repo_is_refused,
    stale_put_in_a_batch_writes_nothing,
    batch_it_cant_keep_is_an_error,
    concurrent_puts_that_together_cycle_one_is_refused,
    put_during_checked_import_is_judged_against_it,
    checked_import_refuses_a_broken_plan,
    payload_equals_graph_build_of_stored_nodes,
    put_to_unlisted_plan_is_an_error,
    node_write_refused_in_place_is_an_error,
    killed_batch_leaves_the_plan_as_it_was,
    untouched_nodes_keep_their_versions_through_a_batch,
    removes_are_checked_with_the_batch,
    next_follows_the_queue_across_plans,
    queue_lists_each_entry_with_its_state,
    queue_edit_is_a_change_and_a_refusal_none,
    adding_several_nodes_is_one_change,
    plan_pages_are_docs_over_the_repo,
    a_plans_book_ends_with_its_registers,
    a_plans_book_ends_with_its_notes,
    page_edits_are_checked,
    notes_are_checked_against_the_plan,
    wide_notes_are_judged_from_every_plan,
    each_plan_reads_its_own_pages,
    project_pages_lie_between_a_plans_pages_and_the_repo,
    project_pages_are_checked_from_every_plan,
    a_plans_book_shows_the_project_pages_its_summary_lists,
    the_first_user_needs_this_host,
    remotes_come_from_the_hosts_listed,
    a_removal_killed_partway_is_finished_again,
    a_plan_removal_killed_partway_is_finished_again,
    writes_are_searched_with_no_rebuild,
    a_search_is_scoped_as_a_read,
    a_grep_is_scoped_as_a_search,
    the_index_is_built_from_the_store_after_a_start,
    removals_drop_their_documents,
    a_put_is_found_by_meaning_once_embedded,
    vectors_outlive_a_restart,
    code_vectors_outlive_a_restart,
    an_unused_code_index_is_let_go,
    idle_sessions_are_let_go_past_their_bound,
    the_model_is_kept_in_the_store,
    a_merge_promotes_flagged_notes_and_pages,
    a_merge_lists_the_rest_for_review_once,
    promoted_work_outlives_its_plan,
    a_note_is_promoted_by_hand,
    forks_update_the_project_unless_it_moved,
    a_note_taken_out_and_added_again_is_new,
    following_the_projects_branch_by_name_merges,
);
