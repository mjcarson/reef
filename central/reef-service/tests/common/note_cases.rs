//! The store suite's note cases, each generic over the backend so it runs against shoal and the
//! twin (C167), a project's and a user's own among them (C168)

use reef_api::{
    Author, Checked, Edited, HistoryQuery, NOBODY, NodePut, NoteEdit, NoteEdited, NoteScope,
    NotesEdited, PlanWrite, Puts, Refusal, Rewrite, StoredNote, Writer,
};
use reef_model::{Diagnostic, NoteSpec, PlanName};
use reef_service::store::{Proposal, Wide};
use reef_service::{Backend, Store};

use super::faulty::Faulty;
use super::{Fx, Reopen, git, node};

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

/// A note linking each of the others, as Claude Code's memories link each other
///
/// # Arguments
///
/// * `name` - The note's name
/// * `links` - The notes it links, by name
fn linking(name: &str, links: &[&str]) -> NoteSpec {
    NoteSpec {
        links: links.iter().map(|link| format!("note:{link}")).collect(),
        ..note(name, "recipe", "")
    }
}

/// A batch of puts of new notes, as `reef note import` sends one
///
/// # Arguments
///
/// * `notes` - The notes to put
fn new_notes(notes: Vec<NoteSpec>) -> Vec<NoteEdit> {
    notes
        .into_iter()
        .map(|note| NoteEdit::Put { note, read: None })
        .collect()
}

/// A batch of note edits is judged as one: notes that link each other land together, in a
/// plan's and a project's notes alike, and a batch that is stale, refused or names a note twice
/// writes nothing (C176)
///
/// # Arguments
///
/// * `fx` - The store and its plan
pub async fn a_batch_of_notes_lands_together<B: Reopen>(fx: Fx<B>) -> anyhow::Result<()> {
    let ada = user("ada");
    // two notes linking each other land in one batch, the check seeing both after it
    let batch = new_notes(vec![
        linking("a-run", &["b-run"]),
        linking("b-run", &["a-run"]),
    ]);
    let edited = fx
        .store
        .edit_notes_checked(&fx.plan, batch, &ada, |proposal: Proposal| async move {
            let after: Vec<String> = proposal
                .notes_after
                .expect("a batch names the notes after it")
                .iter()
                .map(|n| n.name.clone())
                .collect();
            assert_eq!(after, ["a-run", "b-run"]);
            Ok(Vec::new())
        })
        .await?;
    let versions = [
        ("a-run".to_string(), Some(1)),
        ("b-run".to_string(), Some(1)),
    ];
    assert_eq!(
        edited,
        NotesEdited::Applied {
            versions: versions.into()
        }
    );
    let stored = fx.store.notes(&fx.plan).await?;
    let read: Vec<(&str, &[String])> = stored
        .iter()
        .map(|stored| (stored.note.name.as_str(), stored.note.links.as_slice()))
        .collect();
    assert_eq!(
        read,
        [
            ("a-run", &["note:b-run".to_string()][..]),
            ("b-run", &["note:a-run".to_string()][..])
        ]
    );
    // each kept in its own history
    let history = fx
        .store
        .note_history(&fx.plan, "b-run", &HistoryQuery::default())
        .await?;
    assert_eq!(history.edits.len(), 1);
    // a batch the check refuses writes none of it, neither the new note nor the update
    let batch = vec![
        NoteEdit::Put {
            note: note("c-run", "recipe", ""),
            read: None,
        },
        NoteEdit::Put {
            note: linking("a-run", &["b-run", "c-run"]),
            read: Some(1),
        },
    ];
    let refused = fx
        .store
        .edit_notes_checked(&fx.plan, batch, &ada, |_: Proposal| async {
            Ok(vec![Diagnostic {
                source: "note `a-run`".to_string(),
                line: None,
                message: "refused".to_string(),
            }])
        })
        .await?;
    assert!(matches!(refused, NotesEdited::Refused(_)), "{refused:?}");
    assert!(fx.store.note(&fx.plan, "c-run").await?.is_none());
    assert_eq!(
        fx.store.note(&fx.plan, "a-run").await?.map(|n| n.version),
        Some(1)
    );
    // and so does one any of whose notes moved since it was read, naming that note
    let batch = vec![
        NoteEdit::Put {
            note: note("d-run", "recipe", ""),
            read: None,
        },
        NoteEdit::Put {
            note: note("b-run", "recipe", "Moved on."),
            read: Some(4),
        },
    ];
    let stale = fx
        .store
        .edit_notes_checked(&fx.plan, batch, &ada, no_problems)
        .await?;
    assert_eq!(
        stale,
        NotesEdited::Stale {
            name: "b-run".to_string(),
            refusal: Refusal::Moved
        }
    );
    assert!(fx.store.note(&fx.plan, "d-run").await?.is_none());
    // while one naming a note twice is refused before anything is read
    let twice = new_notes(vec![
        note("e-run", "recipe", ""),
        note("e-run", "gotcha", ""),
    ]);
    let error = fx
        .store
        .edit_notes_checked(&fx.plan, twice, &ada, no_problems)
        .await
        .expect_err("a note named twice is refused");
    assert!(error.to_string().contains("`e-run` twice"), "{error}");
    // a project's notes linking each other are refused one at a time, its own scope judging them
    let project = Wide::Project(fx.plan.project.as_str());
    let alone = put_wide(&fx.store, project, linking("x-run", &["y-run"]), None, &ada).await?;
    assert!(matches!(alone, NoteEdited::Refused(_)), "{alone:?}");
    // but land together in one batch
    let batch = new_notes(vec![
        linking("x-run", &["y-run"]),
        linking("y-run", &["x-run"]),
    ]);
    let edited = fx
        .store
        .edit_wide_notes_checked(project, batch, &ada, no_problems)
        .await?;
    assert!(matches!(edited, NotesEdited::Applied { .. }), "{edited:?}");
    let names: Vec<String> = fx
        .store
        .wide_notes(project)
        .await?
        .into_iter()
        .map(|stored| stored.note.name)
        .collect();
    assert_eq!(names, ["x-run", "y-run"]);
    // and a batch with one link to a note the project lacks writes nothing
    let batch = new_notes(vec![
        note("z-run", "recipe", ""),
        linking("w-run", &["gone"]),
    ]);
    let refused = fx
        .store
        .edit_wide_notes_checked(project, batch, &ada, no_problems)
        .await?;
    let NotesEdited::Refused(problems) = refused else {
        panic!("a link to a missing note was kept: {refused:?}");
    };
    assert!(problems[0].to_string().contains("gone"), "{problems:?}");
    assert!(fx.store.wide_note(project, "z-run").await?.is_none());
    // all of it as it was after a restart
    let fx = fx.reopen().await?;
    assert_eq!(fx.store.notes(&fx.plan).await?.len(), 2);
    let project = Wide::Project(fx.plan.project.as_str());
    assert_eq!(fx.store.wide_notes(project).await?.len(), 2);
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

/// Puts a project's note or a user's own, judging nothing, and says what came of it (C168)
///
/// # Arguments
///
/// * `store` - The store
/// * `wide` - Whose note it is
/// * `note` - The note
/// * `read` - The version its writer read, or `None` for a new note
/// * `author` - Who puts it
async fn put_wide<B: Backend>(
    store: &Store<Faulty<B>>,
    wide: Wide<'_>,
    note: NoteSpec,
    read: Option<u64>,
    author: &Author,
) -> anyhow::Result<NoteEdited> {
    store
        .edit_wide_note_checked(wide, NoteEdit::Put { note, read }, author, no_problems)
        .await
}

/// Each note's name, type and scope, as a listing gives them
///
/// # Arguments
///
/// * `notes` - The notes listed
fn seen(notes: &[StoredNote]) -> Vec<(String, String, NoteScope)> {
    notes
        .iter()
        .map(|stored| {
            (
                stored.note.name.clone(),
                stored.note.note_type.clone(),
                stored.scope,
            )
        })
        .collect()
}

/// A project's note is listed under each of its plans, as its project's, and a plan's own note
/// of the same name hides it there alone, after a restart too (C168)
///
/// # Arguments
///
/// * `fx` - The store and its plan
pub async fn project_notes_are_read_under_every_plan<B: Reopen>(fx: Fx<B>) -> anyhow::Result<()> {
    let ada = user("ada");
    let side = PlanName::new(fx.plan.project.as_str(), "side")?;
    fx.store.add_plan(&side, &NOBODY).await?;
    // a note kept for the whole project
    let project = Wide::Project(&fx.plan.project);
    let shared = note("a-trap", "gotcha", "It bites everywhere.\n");
    let put1 = put_wide(&fx.store, project, shared.clone(), None, &ada).await?;
    assert_eq!(put1, NoteEdited::Applied { version: Some(1) });
    // is listed under each plan as the project's, and is no plan's own
    let theirs = || {
        (
            "a-trap".to_string(),
            "gotcha".to_string(),
            NoteScope::Project,
        )
    };
    for plan in [&fx.plan, &side] {
        let listed = fx.store.notes_under(plan, None).await?;
        assert_eq!(seen(&listed), [theirs()], "{plan}");
        assert_eq!(listed[0].note, shared);
        assert!(fx.store.notes(plan).await?.is_empty(), "{plan}");
    }
    assert_eq!(seen(&fx.store.wide_notes(project).await?), [theirs()]);
    // a plan's own note of its name hides it in that plan alone
    let own = note("a-trap", "finding", "It bit here.\n");
    put(&fx.store, &fx.plan, own.clone(), None, &ada).await?;
    put(&fx.store, &fx.plan, note("b-run", "recipe", ""), None, &ada).await?;
    let mine =
        |name: &str, note_type: &str| (name.to_string(), note_type.to_string(), NoteScope::Plan);
    let check = |fx: Fx<B>| async move {
        let central = fx.store.notes_under(&fx.plan, None).await?;
        assert_eq!(
            seen(&central),
            [mine("a-trap", "finding"), mine("b-run", "recipe")]
        );
        let side = PlanName::new(fx.plan.project.as_str(), "side")?;
        assert_eq!(seen(&fx.store.notes_under(&side, None).await?), [theirs()]);
        // and a read of the name finds the nearest
        let near = fx.store.note_under(&fx.plan, "a-trap", None).await?;
        assert_eq!(near.map(|stored| stored.scope), Some(NoteScope::Plan));
        let far = fx.store.note_under(&side, "a-trap", None).await?;
        assert_eq!(far.map(|stored| stored.scope), Some(NoteScope::Project));
        anyhow::Ok(fx)
    };
    let fx = check(fx).await?;
    // and the same after a restart
    let fx = check(fx.reopen().await?).await?;
    // the project's note's edit names the version read, as a plan's does
    let project = Wide::Project(&fx.plan.project);
    let stale = put_wide(&fx.store, project, shared.clone(), Some(7), &ada).await?;
    assert!(
        matches!(
            stale,
            NoteEdited::Stale {
                refusal: Refusal::Moved,
                ..
            }
        ),
        "{stale:?}"
    );
    // and its history is its own, apart from the plan's note of its name
    let query = HistoryQuery::default();
    let told = fx
        .store
        .wide_note_history(project, "a-trap", &query)
        .await?;
    assert_eq!(told.edits.len(), 1);
    assert_eq!(told.edits[0].edits, [Edited::Added]);
    let own_told = fx.store.note_history(&fx.plan, "a-trap", &query).await?;
    assert_eq!(own_told.edits.len(), 1);
    // and a project not registered keeps none
    assert!(fx.store.wide_notes(Wide::Project("nowhere")).await.is_err());
    Ok(())
}

/// A user's own note is listed under every plan of every project they read, and never to
/// another user or to no one, whose own a project's note of its name hides (C168)
///
/// # Arguments
///
/// * `fx` - The store and its plan
pub async fn a_users_notes_follow_them_and_no_one_else<B: Reopen>(fx: Fx<B>) -> anyhow::Result<()> {
    // ada and bob, and a second project with a plan of its own
    fx.store
        .add_user("ada", "$argon2id$ada", &NOBODY, |_| Ok(true))
        .await?;
    fx.store
        .add_user("bob", "$argon2id$bob", &NOBODY, |_| Ok(false))
        .await?;
    let repo = git::repo(&fx.dir.join("app"))?;
    fx.store.add_project("app", &repo, &NOBODY).await?;
    let app = PlanName::new("app", "main")?;
    fx.store.add_plan(&app, &NOBODY).await?;
    // ada's own note
    let way = note("my-way", "feedback", "Plan in plan mode.\n");
    let put1 = put_wide(
        &fx.store,
        Wide::User("ada"),
        way.clone(),
        None,
        &user("ada"),
    )
    .await?;
    assert_eq!(put1, NoteEdited::Applied { version: Some(1) });
    // is read under every plan of every project, as hers
    let hers = (
        "my-way".to_string(),
        "feedback".to_string(),
        NoteScope::Mine,
    );
    for plan in [&fx.plan, &app] {
        let listed = fx.store.notes_under(plan, Some("ada")).await?;
        assert_eq!(seen(&listed), std::slice::from_ref(&hers), "{plan}");
        let read = fx.store.note_under(plan, "my-way", Some("ada")).await?;
        assert_eq!(read.map(|stored| stored.note), Some(way.clone()), "{plan}");
    }
    assert_eq!(
        seen(&fx.store.wide_notes(Wide::User("ada")).await?),
        std::slice::from_ref(&hers)
    );
    // and never by bob, nor by no one
    for reader in [Some("bob"), None] {
        for plan in [&fx.plan, &app] {
            assert!(
                fx.store.notes_under(plan, reader).await?.is_empty(),
                "{reader:?}"
            );
            let read = fx.store.note_under(plan, "my-way", reader).await?;
            assert!(read.is_none(), "{reader:?}");
        }
    }
    assert!(fx.store.wide_notes(Wide::User("bob")).await?.is_empty());
    assert!(
        fx.store
            .wide_note(Wide::User("bob"), "my-way")
            .await?
            .is_none()
    );
    let query = HistoryQuery::default();
    let bobs = fx
        .store
        .wide_note_history(Wide::User("bob"), "my-way", &query)
        .await?;
    assert!(bobs.edits.is_empty());
    // a project's note of its name hides hers under that project's plans alone
    let shared = note("my-way", "decision", "");
    put_wide(&fx.store, Wide::Project("reef"), shared, None, &user("ada")).await?;
    let under = fx.store.notes_under(&fx.plan, Some("ada")).await?;
    assert_eq!(under[0].scope, NoteScope::Project);
    let under = fx.store.notes_under(&app, Some("ada")).await?;
    assert_eq!(under[0].scope, NoteScope::Mine);
    // and a user who isn't there keeps none
    let nobody = put_wide(&fx.store, Wide::User("cy"), way, None, &user("cy")).await;
    assert!(nobody.is_err(), "{nobody:?}");
    assert!(fx.store.backend().notes("", "cy", None).await?.is_empty());
    Ok(())
}

/// Removing a plan leaves its project's notes and their histories, and removing the project
/// takes them, a note taken out earlier included (C168)
///
/// # Arguments
///
/// * `fx` - The store and its plan
pub async fn removing_a_plan_leaves_its_projects_notes_and_removing_the_project_takes_them<
    B: Reopen,
>(
    fx: Fx<B>,
) -> anyhow::Result<()> {
    let ada = user("ada");
    let side = PlanName::new(fx.plan.project.as_str(), "side")?;
    fx.store.add_plan(&side, &NOBODY).await?;
    // a project's note, and one taken out of it
    let project = Wide::Project(&fx.plan.project);
    put_wide(&fx.store, project, note("a-trap", "gotcha", ""), None, &ada).await?;
    put_wide(&fx.store, project, note("b-gone", "gotcha", ""), None, &ada).await?;
    let remove = NoteEdit::Remove {
        name: "b-gone".to_string(),
        read: 1,
    };
    let removed = fx
        .store
        .edit_wide_note_checked(project, remove, &ada, no_problems)
        .await?;
    assert_eq!(removed, NoteEdited::Applied { version: None });
    // removing a plan leaves the project's note, which its other plan still reads
    fx.store.remove_plan(&fx.plan).await?;
    let backend = fx.store.backend();
    assert_eq!(backend.notes("reef", "", None).await?.len(), 1);
    let kept = fx.store.notes_under(&side, None).await?;
    assert_eq!(
        seen(&kept),
        [(
            "a-trap".to_string(),
            "gotcha".to_string(),
            NoteScope::Project
        )]
    );
    for subject in ["note//a-trap", "note//b-gone"] {
        let edits = backend.edits("reef", subject, None, 10).await?;
        assert!(!edits.is_empty(), "{subject}");
    }
    // while removing the project takes the rows, each note's history and their activity
    fx.store.remove_project("reef", None).await?;
    assert!(backend.notes("reef", "", None).await?.is_empty());
    for subject in ["note//a-trap", "note//b-gone"] {
        let edits = backend.edits("reef", subject, None, 10).await?;
        assert!(edits.is_empty(), "{subject}: {edits:?}");
    }
    let every_plan = PlanName {
        project: "reef".to_string(),
        plan: String::new(),
    };
    assert!(backend.activity(&every_plan, None, 10).await?.is_empty());
    Ok(())
}

/// Removing a user takes their own notes, their histories and activity with them, so a new user
/// of the same name keeps none, and leaves every other user's (C168)
///
/// # Arguments
///
/// * `fx` - The store and its plan
pub async fn removing_a_user_takes_their_notes<B: Reopen>(fx: Fx<B>) -> anyhow::Result<()> {
    fx.store
        .add_user("ada", "$argon2id$ada", &NOBODY, |_| Ok(true))
        .await?;
    fx.store
        .add_user("bob", "$argon2id$bob", &NOBODY, |_| Ok(false))
        .await?;
    // bob's own notes, one taken out, and ada's
    let bob = user("bob");
    put_wide(
        &fx.store,
        Wide::User("bob"),
        note("b-way", "feedback", ""),
        None,
        &bob,
    )
    .await?;
    put_wide(
        &fx.store,
        Wide::User("bob"),
        note("c-gone", "feedback", ""),
        None,
        &bob,
    )
    .await?;
    let remove = NoteEdit::Remove {
        name: "c-gone".to_string(),
        read: 1,
    };
    fx.store
        .edit_wide_note_checked(Wide::User("bob"), remove, &bob, no_problems)
        .await?;
    let ada = user("ada");
    put_wide(
        &fx.store,
        Wide::User("ada"),
        note("a-way", "feedback", ""),
        None,
        &ada,
    )
    .await?;
    // bob removed
    fx.store.remove_user("bob", |_| Ok(())).await?;
    // takes his notes, their histories and his activity
    let backend = fx.store.backend();
    assert!(backend.notes("", "bob", None).await?.is_empty());
    for subject in ["note/bob/b-way", "note/bob/c-gone"] {
        let edits = backend.edits("", subject, None, 10).await?;
        assert!(edits.is_empty(), "{subject}: {edits:?}");
    }
    let his = PlanName {
        project: String::new(),
        plan: "bob".to_string(),
    };
    assert!(backend.activity(&his, None, 10).await?.is_empty());
    // so a new bob keeps none, and ada keeps hers
    fx.store
        .add_user("bob", "$argon2id$bob2", &NOBODY, |_| Ok(false))
        .await?;
    assert!(fx.store.wide_notes(Wide::User("bob")).await?.is_empty());
    assert!(
        fx.store
            .notes_under(&fx.plan, Some("bob"))
            .await?
            .is_empty()
    );
    assert_eq!(fx.store.wide_notes(Wide::User("ada")).await?.len(), 1);
    assert_eq!(
        backend.edits("", "note/ada/a-way", None, 10).await?.len(),
        1
    );
    Ok(())
}
