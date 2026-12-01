//! The store suite's note cases, each generic over the backend so it runs against shoal and the
//! twin (C167)

use reef_api::{
    Author, Checked, Edited, HistoryQuery, NOBODY, NodePut, NoteEdit, NoteEdited, PlanWrite, Puts,
    Refusal, Rewrite, Writer,
};
use reef_model::{Diagnostic, NoteSpec, PlanName};
use reef_service::store::Proposal;
use reef_service::{Backend, Store};

use super::faulty::Faulty;
use super::{Fx, Reopen, node};

/// A check that finds no problem, for the cases that judge nothing
///
/// # Arguments
///
/// * `_proposal` - The plan as it stands and as the write would leave it
async fn no_problems(_proposal: Proposal) -> anyhow::Result<Vec<Diagnostic>> {
    Ok(Vec::new())
}

/// A user, as an edit names its author
///
/// # Arguments
///
/// * `name` - The user's name
fn user(name: &str) -> Author {
    Author {
        user: Some(name.to_string()),
        since: Some(1),
        by: Writer::User,
    }
}

/// A note of a type, with a body
///
/// # Arguments
///
/// * `name` - The note's name
/// * `note_type` - Its type
/// * `body` - Its body
fn note(name: &str, note_type: &str, body: &str) -> NoteSpec {
    NoteSpec {
        name: name.to_string(),
        note_type: note_type.to_string(),
        description: format!("What {name} says"),
        body: body.to_string(),
        ..NoteSpec::default()
    }
}

/// Puts a note, judging nothing, and says what came of it
///
/// # Arguments
///
/// * `store` - The store
/// * `plan` - The plan
/// * `note` - The note
/// * `read` - The version its writer read, or `None` for a new note
/// * `author` - Who puts it
async fn put<B: Backend>(
    store: &Store<Faulty<B>>,
    plan: &PlanName,
    note: NoteSpec,
    read: Option<u64>,
    author: &Author,
) -> anyhow::Result<NoteEdited> {
    store
        .edit_note_checked(plan, NoteEdit::Put { note, read }, author, no_problems)
        .await
}

/// A note put reads back, is written over the version read, and survives a restart; a put over
/// another version, a new one over a name taken and a removal of none are stale, and a put
/// killed before its row leaves the note as it was
///
/// # Arguments
///
/// * `fx` - The store and its plan
pub async fn a_note_reads_back_and_a_stale_or_killed_edit_leaves_it<B: Reopen>(
    fx: Fx<B>,
) -> anyhow::Result<()> {
    let (ada, bob) = (user("ada"), user("bob"));
    // ada's note is written at version 1, and reads back as put
    let first = note("a-trap", "gotcha", "It bites.\n");
    let put1 = put(&fx.store, &fx.plan, first.clone(), None, &ada).await?;
    assert_eq!(put1, NoteEdited::Applied { version: Some(1) });
    let stored = fx
        .store
        .note(&fx.plan, "a-trap")
        .await?
        .expect("it was put");
    assert_eq!((stored.note, stored.version), (first.clone(), 1));
    // a new note over its name, and a put over a version it isn't at, are stale
    let taken = put(&fx.store, &fx.plan, first.clone(), None, &bob).await?;
    assert_eq!(
        taken,
        NoteEdited::Stale {
            name: "a-trap".to_string(),
            refusal: Refusal::Exists
        }
    );
    let moved = put(&fx.store, &fx.plan, first.clone(), Some(7), &bob).await?;
    assert!(
        matches!(
            moved,
            NoteEdited::Stale {
                refusal: Refusal::Moved,
                ..
            }
        ),
        "{moved:?}"
    );
    // bob's edit of its type and body, over the version read
    let edited = NoteSpec {
        note_type: "finding".to_string(),
        body: "It bit twice.\n".to_string(),
        ..first.clone()
    };
    let put2 = put(&fx.store, &fx.plan, edited.clone(), Some(1), &bob).await?;
    assert_eq!(put2, NoteEdited::Applied { version: Some(2) });
    // a put killed before its row is written fails, and leaves the note as it was
    fx.faults.fail_note_write_after(0);
    let killed = put(&fx.store, &fx.plan, first.clone(), Some(2), &ada).await;
    assert!(format!("{:#}", killed.expect_err("a killed put succeeded")).contains("killed"));
    let stood = fx
        .store
        .note(&fx.plan, "a-trap")
        .await?
        .expect("it was kept");
    assert_eq!((stood.note, stood.version), (edited.clone(), 2));
    // a second note beside it, listed by name
    put(&fx.store, &fx.plan, note("b-run", "recipe", ""), None, &ada).await?;
    let names: Vec<String> = fx
        .store
        .notes(&fx.plan)
        .await?
        .into_iter()
        .map(|stored| stored.note.name)
        .collect();
    assert_eq!(names, ["a-trap", "b-run"]);
    // a removal of a note there isn't is stale, and of one there is takes it out
    let none = NoteEdit::Remove {
        name: "c-none".to_string(),
        read: 1,
    };
    let refused = fx
        .store
        .edit_note_checked(&fx.plan, none, &ada, no_problems)
        .await?;
    assert!(
        matches!(
            refused,
            NoteEdited::Stale {
                refusal: Refusal::Missing,
                ..
            }
        ),
        "{refused:?}"
    );
    let remove = NoteEdit::Remove {
        name: "b-run".to_string(),
        read: 1,
    };
    let removed = fx
        .store
        .edit_note_checked(&fx.plan, remove, &ada, no_problems)
        .await?;
    assert_eq!(removed, NoteEdited::Applied { version: None });
    // and through a restart, the first note reads back as bob left it, the second gone
    let fx = fx.reopen().await?;
    let notes = fx.store.notes(&fx.plan).await?;
    assert_eq!(notes.len(), 1);
    assert_eq!((&notes[0].note, notes[0].version), (&edited, 2));
    assert!(fx.store.note(&fx.plan, "b-run").await?.is_none());
    // its history names who changed what, newest first
    let history = fx
        .store
        .note_history(&fx.plan, "a-trap", &HistoryQuery::default())
        .await?;
    let told: Vec<(Option<u64>, Option<String>, Vec<Edited>)> = history
        .edits
        .into_iter()
        .map(|logged| (logged.version, logged.author.user, logged.edits))
        .collect();
    assert_eq!(
        told,
        [
            (
                Some(2),
                Some("bob".to_string()),
                vec![
                    Edited::Keys {
                        keys: vec!["type".to_string()]
                    },
                    Edited::Body
                ]
            ),
            (Some(1), Some("ada".to_string()), vec![Edited::Added]),
        ]
    );
    // and the removed note's history keeps its removal
    let gone = fx
        .store
        .note_history(&fx.plan, "b-run", &HistoryQuery::default())
        .await?;
    let gone: Vec<Vec<Edited>> = gone.edits.into_iter().map(|logged| logged.edits).collect();
    assert_eq!(gone, [vec![Edited::Removed], vec![Edited::Added]]);
    Ok(())
}

/// A note's edits are kept in its plan's activity, by name, and a note written again as it was
/// keeps nothing
///
/// # Arguments
///
/// * `fx` - The store and its plan
pub async fn a_plans_activity_names_its_notes<B: Reopen>(fx: Fx<B>) -> anyhow::Result<()> {
    let ada = user("ada");
    // a note put, then put again as it was
    let trap = note("a-trap", "gotcha", "It bites.\n");
    put(&fx.store, &fx.plan, trap.clone(), None, &ada).await?;
    put(&fx.store, &fx.plan, trap, Some(1), &ada).await?;
    // the plan's activity holds one write, naming the note and what it did
    let page = fx
        .store
        .plan_activity(&fx.plan, &HistoryQuery::default())
        .await?;
    assert_eq!(page.writes.len(), 1, "{page:?}");
    let wrote = &page.writes[0];
    assert!(wrote.nodes.is_empty() && wrote.pages.is_empty());
    let notes: Vec<(&str, Option<u64>, &[Edited])> = wrote
        .notes
        .iter()
        .map(|touched| {
            (
                touched.name.as_str(),
                touched.version,
                touched.edits.as_slice(),
            )
        })
        .collect();
    assert_eq!(notes, [("a-trap", Some(1), [Edited::Added].as_slice())]);
    Ok(())
}

/// A whole plan's write that carries notes replaces the plan's: each new or changed note put,
/// each it lacks taken out, each kept in its history as the whole plan's, and a write killed
/// partway through its notes finished by running it again
///
/// # Arguments
///
/// * `fx` - The store and its plan
pub async fn a_whole_plans_write_replaces_its_notes<B: Reopen>(fx: Fx<B>) -> anyhow::Result<()> {
    let ada = user("ada");
    // a plan with a node, and notes kept, changed and dropped
    let puts = Puts::new(vec![NodePut::new(node("C1", 0), None)]);
    let checked = fx
        .store
        .batch_checked(&fx.plan, puts, &ada, no_problems)
        .await?;
    assert!(matches!(checked, Checked::Applied { .. }), "{checked:?}");
    for name in ["kept", "changed", "dropped"] {
        put(
            &fx.store,
            &fx.plan,
            note(name, "finding", "Found.\n"),
            None,
            &ada,
        )
        .await?;
    }
    // an import of the node and its notes, one changed, one new and one left out
    let changed = note("changed", "finding", "Found again.\n");
    let write = |notes: Vec<NoteSpec>| PlanWrite {
        nodes: vec![node("C1", 0)],
        pages: None,
        notes: Some(notes),
    };
    let notes = vec![
        note("added", "recipe", "Run it.\n"),
        changed.clone(),
        note("kept", "finding", "Found.\n"),
    ];
    // killed after its first note's row, so the plan has its nodes but not all its notes
    fx.faults.fail_note_write_after(1);
    let killed = fx
        .store
        .write_plan_checked(&fx.plan, write(notes.clone()), &ada, no_problems)
        .await;
    assert!(format!("{:#}", killed.expect_err("a killed write succeeded")).contains("killed"));
    // and run again, it finishes
    let rewrite = fx
        .store
        .write_plan_checked(&fx.plan, write(notes), &ada, no_problems)
        .await?;
    assert!(matches!(rewrite, Rewrite::Applied(_)), "{rewrite:?}");
    let stood: Vec<(String, u64)> = fx
        .store
        .notes(&fx.plan)
        .await?
        .into_iter()
        .map(|stored| (stored.note.name, stored.version))
        .collect();
    assert_eq!(
        stood,
        [
            ("added".to_string(), 1),
            ("changed".to_string(), 2),
            ("kept".to_string(), 1)
        ]
    );
    // each change kept as the whole plan's, and the kept note's history untouched
    let history = |name: &'static str| {
        let store = &fx.store;
        let plan = &fx.plan;
        async move {
            let page = store
                .note_history(plan, name, &HistoryQuery::default())
                .await?;
            anyhow::Ok(
                page.edits
                    .into_iter()
                    .map(|logged| (logged.whole_plan, logged.edits))
                    .collect::<Vec<_>>(),
            )
        }
    };
    assert_eq!(history("changed").await?[0], (true, vec![Edited::Body]));
    assert_eq!(history("dropped").await?[0], (true, vec![Edited::Removed]));
    assert_eq!(history("kept").await?, [(false, vec![Edited::Added])]);
    // and the note written before the kill keeps its addition, as the killed write's
    assert_eq!(history("added").await?, [(true, vec![Edited::Added])]);
    // and a whole plan's write that carries none leaves them as they are
    let bare = PlanWrite {
        nodes: vec![node("C1", 0)],
        pages: None,
        notes: None,
    };
    fx.store
        .write_plan_checked(&fx.plan, bare, &ada, no_problems)
        .await?;
    assert_eq!(fx.store.notes(&fx.plan).await?.len(), 3);
    Ok(())
}

/// A check judges a note's edit with the plan's notes as they stand and as it would leave them,
/// so one it refuses writes nothing; a node's put and a page's edit are judged beside the notes
/// as they stand
///
/// # Arguments
///
/// * `fx` - The store and its plan
pub async fn a_notes_edit_is_judged_beside_the_notes_it_lands_with<B: Reopen>(
    fx: Fx<B>,
) -> anyhow::Result<()> {
    let ada = user("ada");
    put(
        &fx.store,
        &fx.plan,
        note("a-trap", "gotcha", ""),
        None,
        &ada,
    )
    .await?;
    // the check sees the notes before the edit and after it
    let edit = NoteEdit::Put {
        note: note("b-run", "recipe", ""),
        read: None,
    };
    let refused = fx
        .store
        .edit_note_checked(&fx.plan, edit, &ada, |proposal: Proposal| async move {
            let before: Vec<String> = proposal.notes.iter().map(|n| n.name.clone()).collect();
            let after: Vec<String> = proposal
                .notes_after
                .expect("a note's edit names the notes after it")
                .iter()
                .map(|n| n.name.clone())
                .collect();
            assert_eq!(
                (before, after),
                (
                    vec!["a-trap".to_string()],
                    vec!["a-trap".to_string(), "b-run".to_string()]
                )
            );
            Ok(vec![Diagnostic {
                source: "note `b-run`".to_string(),
                line: None,
                message: "refused".to_string(),
            }])
        })
        .await?;
    assert!(matches!(refused, NoteEdited::Refused(_)), "{refused:?}");
    // so nothing was written
    assert!(fx.store.note(&fx.plan, "b-run").await?.is_none());
    // and a node's put is judged beside the notes as they stand, which it leaves as they are
    let puts = Puts::new(vec![NodePut::new(node("C1", 0), None)]);
    let checked = fx
        .store
        .batch_checked(&fx.plan, puts, &ada, |proposal: Proposal| async move {
            assert_eq!(proposal.notes.len(), 1);
            assert!(proposal.notes_after.is_none());
            Ok(Vec::new())
        })
        .await?;
    assert!(matches!(checked, Checked::Applied { .. }), "{checked:?}");
    Ok(())
}

/// Removing a plan takes its notes and their histories, and leaves another plan's
///
/// # Arguments
///
/// * `fx` - The store and its plan
pub async fn removing_a_plan_takes_its_notes<B: Reopen>(fx: Fx<B>) -> anyhow::Result<()> {
    let ada = user("ada");
    // a note in the plan, one removed from it, and one in another plan of the project
    put(
        &fx.store,
        &fx.plan,
        note("a-trap", "gotcha", ""),
        None,
        &ada,
    )
    .await?;
    put(
        &fx.store,
        &fx.plan,
        note("b-gone", "gotcha", ""),
        None,
        &ada,
    )
    .await?;
    let remove = NoteEdit::Remove {
        name: "b-gone".to_string(),
        read: 1,
    };
    fx.store
        .edit_note_checked(&fx.plan, remove, &ada, no_problems)
        .await?;
    let side = PlanName::new(fx.plan.project.as_str(), "side")?;
    fx.store.add_plan(&side, &NOBODY).await?;
    put(&fx.store, &side, note("a-trap", "gotcha", ""), None, &ada).await?;
    // the plan removed
    fx.store.remove_plan(&fx.plan).await?;
    // takes its notes' rows and every note's history, the one removed before it too
    let backend = fx.store.backend();
    assert!(
        backend
            .notes(&fx.plan.project, &fx.plan.plan, None)
            .await?
            .is_empty()
    );
    for subject in ["note/central/a-trap", "note/central/b-gone"] {
        let edits = backend.edits(&fx.plan.project, subject, None, 10).await?;
        assert!(edits.is_empty(), "{subject}: {edits:?}");
    }
    // and leaves the other plan's note of the same name, with its history
    assert!(fx.store.note(&side, "a-trap").await?.is_some());
    let kept = backend
        .edits(&fx.plan.project, "note/side/a-trap", None, 10)
        .await?;
    assert_eq!(kept.len(), 1);
    Ok(())
}
