//! The store suite's loop cases, each generic over the backend so it runs against shoal and the
//! twin

use reef_api::{Loop, LoopEdit, LoopEdited, LoopState, Pane};
use reef_model::NodeName;
use reef_service::Backend;

use super::{Fx, Reopen};

/// A pane kept by a Claude Code process, as a session with no multiplexer runs in
///
/// # Arguments
///
/// * `pid` - The process's id
fn pane(pid: u32) -> Pane {
    Pane::Claude { pid }
}

/// A node of the case's plan
///
/// # Arguments
///
/// * `fx` - The store and its plan
/// * `id` - The node's id
fn node_of<B>(fx: &Fx<B>, id: &str) -> NodeName {
    fx.plan.node(id).expect("a node's id")
}

/// A start of a loop feeding the case's plan, fed by a session
///
/// # Arguments
///
/// * `fx` - The store and its plan
/// * `session` - The session's id
fn start<B>(fx: &Fx<B>, session: &str) -> LoopEdit {
    LoopEdit::Start {
        project: fx.plan.project.clone(),
        plan: Some(fx.plan.plan.clone()),
        session: Some(session.to_string()),
        width: None,
        opens: None,
        pid: None,
    }
}

/// Edits a pane's loop, which must be written, and hands back the loop as it now stands
///
/// # Arguments
///
/// * `fx` - The store and its plan
/// * `pane` - The pane
/// * `edit` - The change
async fn edited<B: Backend>(fx: &Fx<B>, pane: &Pane, edit: LoopEdit) -> anyhow::Result<Loop> {
    match fx.store.edit_loop(pane, edit, &reef_api::NOBODY).await? {
        LoopEdited::Started { r#loop }
        | LoopEdited::Resumed { r#loop }
        | LoopEdited::Edited { r#loop }
        | LoopEdited::Stopped { r#loop } => Ok(r#loop),
        other => panic!("the loop in {pane} wasn't written: {other:?}"),
    }
}

/// A pane keeps one loop: a start where one of the same plan is runs it again, one of another
/// plan is busy, a pause and a stop change it, an edit with no loop finds none, and a loop reads
/// back once the store is reopened
///
/// # Arguments
///
/// * `fx` - The store and its plan
pub async fn a_pane_keeps_one_loop<B: Reopen>(fx: Fx<B>) -> anyhow::Result<()> {
    // no loop yet, anywhere
    let here = pane(1);
    assert!(fx.store.loops().await?.is_empty());
    assert_eq!(fx.store.loop_in(&here).await?, None);
    // started, running and holding nothing, at version 1
    let LoopEdited::Started { r#loop: started } = fx
        .store
        .edit_loop(&here, start(&fx, "s1"), &reef_api::NOBODY)
        .await?
    else {
        panic!("no loop was started");
    };
    assert_eq!(
        (started.state, started.version, &started.node),
        (LoopState::Running, 1, &None)
    );
    assert_eq!(started.session.as_deref(), Some("s1"));
    assert_eq!(fx.store.loop_in(&here).await?, Some(started.clone()));
    // a start of another plan of the project is busy, and changes nothing
    let other = LoopEdit::Start {
        project: fx.plan.project.clone(),
        plan: None,
        session: None,
        width: None,
        opens: None,
        pid: None,
    };
    let busy = fx.store.edit_loop(&here, other, &reef_api::NOBODY).await?;
    assert_eq!(
        busy,
        LoopEdited::Busy {
            r#loop: started.clone()
        }
    );
    // paused, then started again, it runs, keeping the session it had
    let paused = edited(&fx, &here, LoopEdit::Pause).await?;
    assert_eq!((paused.state, paused.version), (LoopState::Paused, 2));
    let again = LoopEdit::Start {
        project: fx.plan.project.clone(),
        plan: Some(fx.plan.plan.clone()),
        session: None,
        width: None,
        opens: None,
        pid: None,
    };
    let LoopEdited::Resumed { r#loop: resumed } =
        fx.store.edit_loop(&here, again, &reef_api::NOBODY).await?
    else {
        panic!("the paused loop wasn't resumed");
    };
    assert_eq!((resumed.state, resumed.version), (LoopState::Running, 3));
    assert_eq!(resumed.session.as_deref(), Some("s1"));
    assert_eq!(resumed.started_at, started.started_at);
    // another pane keeps a loop of its own
    let there = pane(2);
    edited(&fx, &there, start(&fx, "s2")).await?;
    let panes: Vec<Pane> = fx
        .store
        .loops()
        .await?
        .into_iter()
        .map(|feeding| feeding.pane)
        .collect();
    assert_eq!(panes, [here.clone(), there.clone()]);
    // and every loop reads back the same once the store is reopened
    let before = fx.store.loops().await?;
    let fx = fx.reopen().await?;
    assert_eq!(fx.store.loops().await?, before);
    // stopped, the pane has no loop, and an edit of it finds none
    let stopped = edited(&fx, &here, LoopEdit::Stop).await?;
    assert_eq!(stopped, resumed);
    assert_eq!(fx.store.loop_in(&here).await?, None);
    for edit in [LoopEdit::Pause, LoopEdit::Stop] {
        let none = fx.store.edit_loop(&here, edit, &reef_api::NOBODY).await?;
        assert_eq!(none, LoopEdited::NoLoop { pane: here.clone() });
    }
    assert_eq!(fx.store.loops().await?.len(), 1);
    Ok(())
}

/// Two sessions never take the same node: a node one loop holds is refused to another, two
/// loops taking one node at once are taken one at a time, a loop holds one node at a time, and
/// a node let go of, or a loop stopped, frees it
///
/// # Arguments
///
/// * `fx` - The store and its plan
pub async fn two_loops_never_hold_one_node<B: Reopen>(fx: Fx<B>) -> anyhow::Result<()> {
    // a loop in each of two panes
    let (one, two) = (pane(1), pane(2));
    edited(&fx, &one, start(&fx, "s1")).await?;
    edited(&fx, &two, start(&fx, "s2")).await?;
    let hold = |id: &str| LoopEdit::Hold {
        node: Some(node_of(&fx, id)),
        members: Vec::new(),
    };
    // the first takes C39, and the second is refused it, naming the first
    let held = edited(&fx, &one, hold("C39")).await?;
    assert_eq!(held.node, Some(node_of(&fx, "C39")));
    let refused = fx
        .store
        .edit_loop(&two, hold("C39"), &reef_api::NOBODY)
        .await?;
    assert_eq!(
        refused,
        LoopEdited::Held {
            node: node_of(&fx, "C39"),
            by: held.clone()
        }
    );
    // the first taking C39 again still holds it
    assert_eq!(edited(&fx, &one, hold("C39")).await?.node, held.node);
    // both taking C40 at once: one takes it, and the other is refused
    let (first, second) = tokio::join!(
        fx.store.edit_loop(&one, hold("C40"), &reef_api::NOBODY),
        fx.store.edit_loop(&two, hold("C40"), &reef_api::NOBODY),
    );
    let outcomes = [first?, second?];
    let took = outcomes
        .iter()
        .filter(|outcome| matches!(outcome, LoopEdited::Edited { .. }))
        .count();
    let refused = outcomes
        .iter()
        .filter(|outcome| matches!(outcome, LoopEdited::Held { .. }))
        .count();
    assert_eq!((took, refused), (1, 1), "{outcomes:?}");
    let holders: Vec<Pane> = fx
        .store
        .loops()
        .await?
        .into_iter()
        .filter(|feeding| feeding.node == Some(node_of(&fx, "C40")))
        .map(|feeding| feeding.pane)
        .collect();
    assert_eq!(holders.len(), 1);
    // a node of another plan is none of a loop's that feeds this one
    let elsewhere: NodeName = format!("{}/other/C40", fx.plan.project).parse()?;
    let outside = LoopEdit::Hold {
        node: Some(elsewhere.clone()),
        members: Vec::new(),
    };
    assert!(matches!(
        fx.store.edit_loop(&one, outside, &reef_api::NOBODY).await?,
        LoopEdited::NotInLoop { node, .. } if node == elsewhere
    ));
    // the holder of C40 lets go of it, and the other takes it
    let (holder, other) = match holders[0] == one {
        true => (one.clone(), two.clone()),
        false => (two.clone(), one.clone()),
    };
    edited(
        &fx,
        &holder,
        LoopEdit::Hold {
            node: None,
            members: Vec::new(),
        },
    )
    .await?;
    assert_eq!(
        edited(&fx, &other, hold("C40")).await?.node,
        Some(node_of(&fx, "C40"))
    );
    // a loop holds one node at a time, so taking C40 let go of anything else it held
    let loops = fx.store.loops().await?;
    let on: Vec<Option<NodeName>> = loops.iter().map(|feeding| feeding.node.clone()).collect();
    assert!(on.contains(&Some(node_of(&fx, "C40"))), "{on:?}");
    assert!(on.contains(&None), "{on:?}");
    // and a loop stopped frees what it held, for the other to take
    edited(&fx, &other, LoopEdit::Stop).await?;
    assert_eq!(
        edited(&fx, &holder, hold("C40")).await?.node,
        Some(node_of(&fx, "C40"))
    );
    Ok(())
}

/// A clear's new session takes its pane's loop over: its node, the node it acted on and its
/// pause kept, its session the new one, and a session in a pane with no loop takes none
///
/// # Arguments
///
/// * `fx` - The store and its plan
pub async fn a_clears_session_takes_its_panes_loop<B: Reopen>(fx: Fx<B>) -> anyhow::Result<()> {
    // a paused loop holding C39, which acted on C37's end, fed by the session before the clear
    let here = pane(1);
    edited(&fx, &here, start(&fx, "before")).await?;
    let hold = LoopEdit::Hold {
        node: Some(node_of(&fx, "C39")),
        members: Vec::new(),
    };
    edited(&fx, &here, hold).await?;
    let acted = LoopEdit::Acted {
        node: node_of(&fx, "C37"),
    };
    edited(&fx, &here, acted).await?;
    let cleared = edited(&fx, &here, LoopEdit::Pause).await?;
    // the clear's new session takes it, keeping everything it held
    let session = LoopEdit::Session {
        session: "after".to_string(),
        pid: None,
    };
    let handed = edited(&fx, &here, session.clone()).await?;
    assert_eq!(handed.session.as_deref(), Some("after"));
    assert_eq!(
        Loop {
            session: cleared.session.clone(),
            version: cleared.version,
            ..handed.clone()
        },
        cleared
    );
    assert_eq!(handed.version, cleared.version + 1);
    assert_eq!(fx.store.loop_in(&here).await?, Some(handed));
    // and a session starting where no loop is takes none
    let elsewhere = pane(2);
    assert_eq!(
        fx.store
            .edit_loop(&elsewhere, session, &reef_api::NOBODY)
            .await?,
        LoopEdited::NoLoop { pane: elsewhere }
    );
    Ok(())
}

/// A loop write another writer beat is an error, and leaves the loop as that writer left it
///
/// # Arguments
///
/// * `fx` - The store and its plan
pub async fn a_beaten_loop_write_is_an_error<B: Reopen>(fx: Fx<B>) -> anyhow::Result<()> {
    // a loop, then a pause another process beat to its row
    let here = pane(1);
    let started = edited(&fx, &here, start(&fx, "s1")).await?;
    fx.faults.refuse_next_loop_write();
    let error = fx
        .store
        .edit_loop(&here, LoopEdit::Pause, &reef_api::NOBODY)
        .await
        .expect_err("a beaten write was taken as written");
    assert!(format!("{error:#}").contains("another writer"), "{error:#}");
    assert_eq!(fx.store.loop_in(&here).await?, Some(started));
    Ok(())
}

/// A loop acts on each node's end once: the node whose end it acted on is recorded, a second
/// record of the same node is refused under the lock without a write, and the next node's end
/// is recorded over it
///
/// # Arguments
///
/// * `fx` - The store and its plan
pub async fn a_loop_acts_on_a_nodes_end_once<B: Reopen>(fx: Fx<B>) -> anyhow::Result<()> {
    // a loop that acted on C39's end
    let here = pane(1);
    edited(&fx, &here, start(&fx, "s1")).await?;
    let acted = LoopEdit::Acted {
        node: node_of(&fx, "C39"),
    };
    let once = edited(&fx, &here, acted.clone()).await?;
    assert_eq!(once.acted, Some(node_of(&fx, "C39")));
    // acting on it again writes nothing, and says so with the loop as it stands
    assert_eq!(
        fx.store.edit_loop(&here, acted, &reef_api::NOBODY).await?,
        LoopEdited::ActedAlready {
            node: node_of(&fx, "C39"),
            r#loop: once.clone()
        }
    );
    assert_eq!(fx.store.loop_in(&here).await?, Some(once.clone()));
    // and the next node's end is recorded over it
    let next = LoopEdit::Acted {
        node: node_of(&fx, "C40"),
    };
    let moved = edited(&fx, &here, next).await?;
    assert_eq!(moved.acted, Some(node_of(&fx, "C40")));
    assert_eq!(moved.version, once.version + 1);
    Ok(())
}

/// Holding again the node whose end a loop acted on, for a round of its comments, clears that
/// end, and holding another keeps it
///
/// # Arguments
///
/// * `fx` - The store and its plan
pub async fn holding_the_acted_node_again_clears_its_end<B: Reopen>(
    fx: Fx<B>,
) -> anyhow::Result<()> {
    // a loop that held C39 and acted on its end
    let here = pane(1);
    edited(&fx, &here, start(&fx, "s1")).await?;
    let hold = |id: &str| LoopEdit::Hold {
        node: Some(node_of(&fx, id)),
        members: Vec::new(),
    };
    edited(&fx, &here, hold("C39")).await?;
    let acted = LoopEdit::Acted {
        node: node_of(&fx, "C39"),
    };
    edited(&fx, &here, acted.clone()).await?;
    // holding another node keeps the end it acted on
    let other = edited(&fx, &here, hold("C40")).await?;
    assert_eq!(other.acted, Some(node_of(&fx, "C39")));
    // holding C39 again, as a round of its comments does, clears it
    let round = edited(&fx, &here, hold("C39")).await?;
    assert_eq!(round.node, Some(node_of(&fx, "C39")));
    assert_eq!(round.acted, None);
    assert_eq!(fx.store.loop_in(&here).await?, Some(round));
    // so the round's end is acted on, once
    let ended = edited(&fx, &here, acted.clone()).await?;
    assert_eq!(ended.acted, Some(node_of(&fx, "C39")));
    assert!(matches!(
        fx.store.edit_loop(&here, acted, &reef_api::NOBODY).await?,
        LoopEdited::ActedAlready { .. }
    ));
    Ok(())
}

/// A start of a loop feeding the case's plan, as wide as named
///
/// # Arguments
///
/// * `fx` - The store and its plan
/// * `width` - How many nodes it works at once
fn wide<B>(fx: &Fx<B>, width: u8) -> LoopEdit {
    LoopEdit::Start {
        project: fx.plan.project.clone(),
        plan: Some(fx.plan.plan.clone()),
        session: Some("s1".to_string()),
        width: Some(width),
        opens: Some(false),
        pid: Some(4242),
    }
}

/// A hold of a node and its group's members, by id in the case's plan
///
/// # Arguments
///
/// * `fx` - The store and its plan
/// * `ids` - The loop's own node's id, then each member's
fn group<B>(fx: &Fx<B>, ids: &[&str]) -> LoopEdit {
    LoopEdit::Hold {
        node: Some(node_of(fx, ids[0])),
        members: ids[1..].iter().map(|id| node_of(fx, id)).collect(),
    }
}

/// A loop holds its group as one: as wide as it is and no wider, none of it taken by another
/// loop, a member another loop holds refused whole, its next group in place of the last, and
/// everything let go of by a stop
///
/// # Arguments
///
/// * `fx` - The store and its plan
pub async fn a_loop_holds_its_group_as_one<B: Reopen>(fx: Fx<B>) -> anyhow::Result<()> {
    // a loop two wide, opening no panes, its process known, and one a node wide
    let (two, one) = (pane(1), pane(2));
    let started = edited(&fx, &two, wide(&fx, 2)).await?;
    assert_eq!(
        (started.width, started.opens, started.pid),
        (2, false, Some(4242))
    );
    edited(&fx, &one, start(&fx, "s2")).await?;
    // it holds C39 with C40 beside it, neither joined yet
    let held = edited(&fx, &two, group(&fx, &["C39", "C40"])).await?;
    assert_eq!(held.node, Some(node_of(&fx, "C39")));
    let members: Vec<(NodeName, Option<Pane>)> = held
        .members
        .iter()
        .map(|member| (member.node.clone(), member.pane.clone()))
        .collect();
    assert_eq!(members, vec![(node_of(&fx, "C40"), None)]);
    // a group wider than the loop is refused, and writes nothing
    assert!(matches!(
        fx.store
            .edit_loop(&two, group(&fx, &["C41", "C42", "C43"]), &reef_api::NOBODY)
            .await?,
        LoopEdited::TooWide { named: 3, .. }
    ));
    assert_eq!(fx.store.loop_in(&two).await?, Some(held.clone()));
    // its member is refused to another loop, naming the loop that holds it
    assert_eq!(
        fx.store
            .edit_loop(&one, group(&fx, &["C40"]), &reef_api::NOBODY)
            .await?,
        LoopEdited::Held {
            node: node_of(&fx, "C40"),
            by: held.clone()
        }
    );
    // and a group with a member another loop holds is refused whole
    edited(&fx, &one, group(&fx, &["C41"])).await?;
    assert!(matches!(
        fx.store.edit_loop(&two, group(&fx, &["C42", "C41"]), &reef_api::NOBODY).await?,
        LoopEdited::Held { node, .. } if node == node_of(&fx, "C41")
    ));
    assert_eq!(fx.store.loop_in(&two).await?, Some(held));
    // its next group replaces the last, members and all
    let next = edited(&fx, &two, group(&fx, &["C42", "C43"])).await?;
    let ids: Vec<&str> = next.group().map(|node| node.id.as_str()).collect();
    assert_eq!(ids, ["C42", "C43"]);
    // and the width, the process and the members read back once the store is reopened
    let fx = fx.reopen().await?;
    assert_eq!(fx.store.loop_in(&two).await?, Some(next));
    // a stop lets go of all of it, for the other loop to take
    edited(&fx, &two, LoopEdit::Stop).await?;
    edited(&fx, &one, group(&fx, &["C43"])).await?;
    Ok(())
}

/// A pane joins a group's member: once, from one pane, never from a loop's own pane or to a
/// node that is no member, moving off any member it joined before, and a pane working a member
/// starts no loop of its own
///
/// # Arguments
///
/// * `fx` - The store and its plan
pub async fn a_pane_joins_a_member<B: Reopen>(fx: Fx<B>) -> anyhow::Result<()> {
    // a loop three wide holding C39, with C40 and C41 beside it
    let (lead, member, other) = (pane(1), pane(5), pane(6));
    edited(&fx, &lead, wide(&fx, 3)).await?;
    edited(&fx, &lead, group(&fx, &["C39", "C40", "C41"])).await?;
    let plan = fx.plan.clone();
    let join = |id: &str| LoopEdit::Join {
        node: plan.node(id).expect("a node's id"),
    };
    let joined_by = |feeding: &Loop, id: &str| {
        feeding
            .member(&plan.node(id).expect("a node's id"))
            .and_then(|member| member.pane.clone())
    };
    // a pane with no loop joins C40, and joining it again changes nothing
    let LoopEdited::Joined { r#loop: joined } = fx
        .store
        .edit_loop(&member, join("C40"), &reef_api::NOBODY)
        .await?
    else {
        panic!("the pane didn't join C40");
    };
    assert_eq!(joined.pane, lead);
    assert_eq!(joined_by(&joined, "C40"), Some(member.clone()));
    assert_eq!(
        fx.store
            .edit_loop(&member, join("C40"), &reef_api::NOBODY)
            .await?,
        LoopEdited::Joined {
            r#loop: joined.clone()
        }
    );
    // another pane is refused it, naming the loop that holds it
    assert!(matches!(
        fx.store.edit_loop(&other, join("C40"), &reef_api::NOBODY).await?,
        LoopEdited::Held { node, .. } if node == node_of(&fx, "C40")
    ));
    // the loop's own node, or one no loop holds, is no member to join
    for id in ["C39", "C42"] {
        assert_eq!(
            fx.store
                .edit_loop(&other, join(id), &reef_api::NOBODY)
                .await?,
            LoopEdited::NotMember {
                node: node_of(&fx, id)
            }
        );
    }
    // the loop's own pane works its own node, not a member
    assert!(matches!(
        fx.store.edit_loop(&lead, join("C41"), &reef_api::NOBODY).await?,
        LoopEdited::Busy { r#loop } if r#loop.pane == lead
    ));
    // a pane working a member starts no loop of its own
    assert!(matches!(
        fx.store.edit_loop(&member, start(&fx, "s9"), &reef_api::NOBODY).await?,
        LoopEdited::Busy { r#loop } if r#loop.pane == lead
    ));
    assert_eq!(fx.store.loop_in(&member).await?, None);
    // joining C41, it leaves C40 for another session
    let LoopEdited::Joined { r#loop: moved } = fx
        .store
        .edit_loop(&member, join("C41"), &reef_api::NOBODY)
        .await?
    else {
        panic!("the pane didn't join C41");
    };
    assert_eq!(joined_by(&moved, "C41"), Some(member.clone()));
    assert_eq!(joined_by(&moved, "C40"), None);
    assert!(matches!(
        fx.store
            .edit_loop(&other, join("C40"), &reef_api::NOBODY)
            .await?,
        LoopEdited::Joined { .. }
    ));
    // and who joined what reads back once the store is reopened
    let fx = fx.reopen().await?;
    let read = fx.store.loop_in(&lead).await?.expect("the loop reads back");
    assert_eq!(joined_by(&read, "C40"), Some(other));
    assert_eq!(joined_by(&read, "C41"), Some(member));
    Ok(())
}

/// A loop lets go of one member of its group: it keeps the rest, the member's node is free for
/// another loop to hold, a node that is none of its members changes nothing, and the release is
/// kept in the loops' history
///
/// # Arguments
///
/// * `fx` - The store and its plan
pub async fn a_loop_lets_go_of_a_member<B: Reopen>(fx: Fx<B>) -> anyhow::Result<()> {
    // a loop three wide holding C39, with C40 and C41 beside it, and another a node wide
    let (lead, other) = (pane(1), pane(2));
    edited(&fx, &lead, wide(&fx, 3)).await?;
    edited(&fx, &other, start(&fx, "s2")).await?;
    let held = edited(&fx, &lead, group(&fx, &["C39", "C40", "C41"])).await?;
    // C40 is let go of, and the loop keeps the rest of its group
    let release = |id: &str| LoopEdit::Release {
        node: node_of(&fx, id),
    };
    let released = edited(&fx, &lead, release("C40")).await?;
    let ids: Vec<&str> = released.group().map(|node| node.id.as_str()).collect();
    assert_eq!(ids, ["C39", "C41"]);
    assert_eq!(released.version, held.version + 1);
    // so the other loop holds it
    let taken = edited(&fx, &other, group(&fx, &["C40"])).await?;
    assert_eq!(taken.node, Some(node_of(&fx, "C40")));
    // the loop's own node, a member let go of already, and a node no loop holds are no member
    // of its, and change nothing
    for id in ["C39", "C40", "C42"] {
        assert_eq!(
            fx.store
                .edit_loop(&lead, release(id), &reef_api::NOBODY)
                .await?,
            LoopEdited::NotMember {
                node: node_of(&fx, id)
            }
        );
    }
    assert_eq!(fx.store.loop_in(&lead).await?, Some(released.clone()));
    // a pane with no loop has none to let go of
    assert_eq!(
        fx.store
            .edit_loop(&pane(3), release("C41"), &reef_api::NOBODY)
            .await?,
        LoopEdited::NoLoop { pane: pane(3) }
    );
    // and the release is kept in the loops' history, once
    let history = fx
        .store
        .loop_history(&fx.plan.project, &reef_api::HistoryQuery::default())
        .await?
        .edits;
    let told: Vec<String> = history
        .iter()
        .map(|logged| logged.describe())
        .filter(|told| told.contains("a member of its group"))
        .collect();
    let name = node_of(&fx, "C40");
    assert_eq!(
        told,
        [format!(
            "the loop in Claude Code process 1 let go of `{name}`, a member of its group"
        )]
    );
    // and it reads back once the store is reopened
    let fx = fx.reopen().await?;
    assert_eq!(fx.store.loop_in(&lead).await?, Some(released));
    Ok(())
}

/// A mark of the plan for a node of the case's plan
///
/// # Arguments
///
/// * `fx` - The store and its plan
/// * `id` - The node's id
fn planned<B>(fx: &Fx<B>, id: &str) -> LoopEdit {
    LoopEdit::Planned {
        node: node_of(fx, id),
    }
}

/// How many acts the case's project's loops' history keeps
///
/// # Arguments
///
/// * `fx` - The store and its plan
async fn logged<B: Backend>(fx: &Fx<B>) -> anyhow::Result<usize> {
    // every page's worth the default query reads, which a case never outgrows
    let query = reef_api::HistoryQuery::default();
    Ok(fx
        .store
        .loop_history(&fx.plan.project, &query)
        .await?
        .edits
        .len())
}

/// A loop marks the plans put up for approval of the nodes it holds: its own node's and a
/// member's, once each, never one it doesn't hold, none kept in its history or as its latest
/// change; a member let go of loses its mark, every hold empties them, a round's of its own done
/// node included, and the marks read back once the store is reopened
///
/// # Arguments
///
/// * `fx` - The store and its plan
pub async fn a_loop_marks_the_plans_put_up_for_approval<B: Reopen>(
    fx: Fx<B>,
) -> anyhow::Result<()> {
    // a loop two wide holding C39, with C40 beside it, none of them planned yet
    let here = pane(1);
    edited(&fx, &here, wide(&fx, 2)).await?;
    let held = edited(&fx, &here, group(&fx, &["C39", "C40"])).await?;
    assert_eq!(held.planned, Some(Vec::new()));
    let before = logged(&fx).await?;
    assert!(held.unplanned(&node_of(&fx, "C39")));
    // its own node's plan is marked, then its member's beside it
    let own = edited(&fx, &here, planned(&fx, "C39")).await?;
    assert_eq!(own.planned, Some(vec![node_of(&fx, "C39")]));
    assert_eq!(own.version, held.version + 1);
    assert!(!own.unplanned(&node_of(&fx, "C39")));
    assert!(own.unplanned(&node_of(&fx, "C40")));
    let both = edited(&fx, &here, planned(&fx, "C40")).await?;
    assert_eq!(
        both.planned,
        Some(vec![node_of(&fx, "C39"), node_of(&fx, "C40")])
    );
    // a mark kept already writes nothing
    let again = edited(&fx, &here, planned(&fx, "C39")).await?;
    assert_eq!(again, both);
    assert_eq!(fx.store.loop_in(&here).await?, Some(both.clone()));
    // a node it doesn't hold is marked for nobody, and nor is a pane with no loop
    assert_eq!(
        fx.store
            .edit_loop(&here, planned(&fx, "C41"), &reef_api::NOBODY)
            .await?,
        LoopEdited::NotHeld {
            node: node_of(&fx, "C41")
        }
    );
    assert_eq!(
        fx.store
            .edit_loop(&pane(2), planned(&fx, "C39"), &reef_api::NOBODY)
            .await?,
        LoopEdited::NoLoop { pane: pane(2) }
    );
    // marks are the loop's own doing: they keep no history, and leave who changed it last
    assert_eq!(logged(&fx).await?, before);
    assert_eq!(both.changed_by, held.changed_by);
    // they read back once the store is reopened
    let fx = fx.reopen().await?;
    assert_eq!(fx.store.loop_in(&here).await?, Some(both));
    // a member let go of loses its mark
    let release = LoopEdit::Release {
        node: node_of(&fx, "C40"),
    };
    let released = edited(&fx, &here, release).await?;
    assert_eq!(released.planned, Some(vec![node_of(&fx, "C39")]));
    // and a hold of the same node again, as a round of its comments takes it, empties them
    let round = edited(&fx, &here, group(&fx, &["C39"])).await?;
    assert_eq!(round.planned, Some(Vec::new()));
    assert!(round.unplanned(&node_of(&fx, "C39")));
    // as does letting go of everything
    edited(&fx, &here, planned(&fx, "C39")).await?;
    let none = LoopEdit::Hold {
        node: None,
        members: Vec::new(),
    };
    let let_go = edited(&fx, &here, none).await?;
    assert_eq!(let_go.planned, Some(Vec::new()));
    Ok(())
}

/// Why reef's injector stepped aside, from where the loop stood
///
/// # Arguments
///
/// * `holds` - The id of the node the loop held, if one
/// * `acted` - The id of the node whose end it had acted on, if one
/// * `fx` - The store and its plan
fn aside<B>(fx: &Fx<B>, holds: Option<&str>, acted: Option<&str>) -> LoopEdit {
    LoopEdit::Aside {
        holds: holds.map(|id| node_of(fx, id)),
        acted: acted.map(|id| node_of(fx, id)),
        why: "waited 10 minutes on a draft in the input box".to_string(),
    }
}

/// A loop keeps why reef's injector stepped aside between its nodes, the loop's own doing with
/// no history, unless the loop moved on from where the injector was handed it, and a node's end
/// acted on, a hold, a new session and a start each clear it, while the same session and a pause
/// keep it
///
/// # Arguments
///
/// * `fx` - The store and its plan
pub async fn a_loop_keeps_why_reef_stepped_aside<B: Reopen>(fx: Fx<B>) -> anyhow::Result<()> {
    // a loop that worked C39 and acted on its end, between nodes
    let here = pane(1);
    edited(&fx, &here, start(&fx, "s1")).await?;
    edited(&fx, &here, group(&fx, &["C39"])).await?;
    let acted = LoopEdit::Acted {
        node: node_of(&fx, "C39"),
    };
    let between = edited(&fx, &here, acted).await?;
    assert_eq!(between.aside, None);
    let before = logged(&fx).await?;
    // a step aside from where it stands is kept, saying why
    let kept = edited(&fx, &here, aside(&fx, Some("C39"), Some("C39"))).await?;
    let said = kept.aside.clone().expect("the step aside kept");
    assert_eq!(said.why, "waited 10 minutes on a draft in the input box");
    assert!(said.at > 0);
    assert_eq!(kept.version, between.version + 1);
    // as the loop's own doing, keeping no history and leaving who changed it last
    assert_eq!(logged(&fx).await?, before);
    assert_eq!(kept.changed_by, between.changed_by);
    // it reads back once the store is reopened, and the same session and a pause keep it
    let fx = fx.reopen().await?;
    assert_eq!(fx.store.loop_in(&here).await?, Some(kept.clone()));
    let same = LoopEdit::Session {
        session: "s1".to_string(),
        pid: None,
    };
    assert_eq!(edited(&fx, &here, same).await?.aside, Some(said.clone()));
    assert_eq!(
        edited(&fx, &here, LoopEdit::Pause).await?.aside,
        Some(said.clone())
    );
    // a start, a new session, a hold and a node's end acted on each carry on from it
    let resumed = edited(&fx, &here, start(&fx, "s1")).await?;
    assert_eq!(resumed.aside, None);
    edited(&fx, &here, aside(&fx, Some("C39"), Some("C39"))).await?;
    let cleared = LoopEdit::Session {
        session: "s2".to_string(),
        pid: None,
    };
    assert_eq!(edited(&fx, &here, cleared).await?.aside, None);
    edited(&fx, &here, aside(&fx, Some("C39"), Some("C39"))).await?;
    let took = edited(&fx, &here, group(&fx, &["C40"])).await?;
    assert_eq!(took.aside, None);
    // one from where the loop stood before it took C40 changes nothing
    let stale = edited(&fx, &here, aside(&fx, Some("C39"), Some("C39"))).await?;
    assert_eq!(stale, took);
    // and one from where it stands now is kept until C40's end is acted on
    let mid = edited(&fx, &here, aside(&fx, Some("C40"), Some("C39"))).await?;
    assert!(mid.aside.is_some());
    let ended = LoopEdit::Acted {
        node: node_of(&fx, "C40"),
    };
    assert_eq!(edited(&fx, &here, ended).await?.aside, None);
    // a pane with no loop keeps none
    assert_eq!(
        fx.store
            .edit_loop(&pane(2), aside(&fx, None, None), &reef_api::NOBODY)
            .await?,
        LoopEdited::NoLoop { pane: pane(2) }
    );
    Ok(())
}

/// A hold records each node it takes in the mode its holder prefers for the node's own plan: a
/// plan's override over its project's, over the holder's own, over the default; a change made
/// while a node is worked leaves that node's mode be until the next hold, clearing an override
/// falls back to the next one out, one user's preferences never touch another's holds, a member
/// let go of loses its mode, and the modes read back once the store is reopened
///
/// # Arguments
///
/// * `fx` - The store and its plan
pub async fn a_hold_works_each_node_in_its_holders_mode<B: Reopen>(
    fx: Fx<B>,
) -> anyhow::Result<()> {
    use super::user_cases::{author_of, mode_set};
    use reef_api::{Scope, WorkMode};
    // ada and bob, neither preferring anything yet
    for (name, admin) in [("ada", true), ("bob", false)] {
        fx.store
            .add_user(name, "$argon2id$x", &reef_api::NOBODY, |_| Ok(admin))
            .await?;
    }
    let (ada, bob) = (author_of("ada"), author_of("bob"));
    // ada's loop takes from every plan of the project, two at a time
    let here = pane(1);
    let every_plan = LoopEdit::Start {
        project: fx.plan.project.clone(),
        plan: None,
        session: Some("s1".to_string()),
        width: Some(2),
        opens: Some(false),
        pid: None,
    };
    fx.store.edit_loop(&here, every_plan, &ada).await?;
    let docs = reef_model::PlanName::new("reef", "docs")?;
    let in_docs = |id: &str| docs.node(id).expect("a node's id");
    // a hold by ada, with her preferences, and the loop as it left it
    let hold = |own: &str, member: NodeName| LoopEdit::Hold {
        node: Some(node_of(&fx, own)),
        members: vec![member],
    };
    let held_by = async |edit: LoopEdit, by: &reef_api::Author, pane: &Pane| match fx
        .store
        .edit_loop(pane, edit, by)
        .await?
    {
        LoopEdited::Edited { r#loop } => Ok::<Loop, anyhow::Error>(r#loop),
        other => panic!("the hold in {pane} wasn't written: {other:?}"),
    };
    // with nothing set, each node is planned, as every node was before preferences
    let held = held_by(hold("C1", in_docs("D1")), &ada, &here).await?;
    assert!(held.auto.is_empty());
    assert_eq!(held.mode_of(&node_of(&fx, "C1")), WorkMode::Plan);
    assert!(held.unplanned(&node_of(&fx, "C1")));
    // ada prefers plan mode, auto mode for the project, and plan mode again for docs
    let prefer = async |value: Option<&str>, scope: Scope| {
        fx.store
            .set_preference("ada", &mode_set(value, scope), &ada)
            .await
    };
    let project = Scope::Project {
        project: "reef".to_string(),
    };
    prefer(Some("plan"), Scope::Own).await?;
    prefer(Some("auto"), project.clone()).await?;
    prefer(Some("plan"), Scope::plan(&docs)).await?;
    // so far her loop's nodes keep the mode they were held in
    let kept = fx.store.loop_in(&here).await?.expect("ada's loop");
    assert!(kept.auto.is_empty());
    // the next hold works each node by its own plan's: the project's for central, docs' own
    let held = held_by(hold("C2", in_docs("D2")), &ada, &here).await?;
    assert_eq!(held.auto, vec![node_of(&fx, "C2")]);
    assert!(!held.unplanned(&node_of(&fx, "C2")));
    assert!(held.unplanned(&in_docs("D2")));
    // clearing docs' override falls back to the project's, at the next hold alone
    prefer(None, Scope::plan(&docs)).await?;
    assert_eq!(fx.store.loop_in(&here).await?, Some(held.clone()));
    let held = held_by(hold("C3", in_docs("D3")), &ada, &here).await?;
    assert_eq!(held.auto, vec![node_of(&fx, "C3"), in_docs("D3")]);
    // the modes read back once the store is reopened, and a member let go of loses its own
    let fx = fx.reopen().await?;
    assert_eq!(fx.store.loop_in(&here).await?, Some(held.clone()));
    let release = LoopEdit::Release {
        node: in_docs("D3"),
    };
    let released = edited(&fx, &here, release).await?;
    assert_eq!(released.auto, vec![node_of(&fx, "C3")]);
    // clearing the project's falls back to her own plan mode
    fx.store
        .set_preference("ada", &mode_set(None, project), &ada)
        .await?;
    let alone = LoopEdit::Hold {
        node: Some(node_of(&fx, "C4")),
        members: Vec::new(),
    };
    let held = match fx.store.edit_loop(&here, alone, &ada).await? {
        LoopEdited::Edited { r#loop } => r#loop,
        other => panic!("ada's hold of C4 wasn't written: {other:?}"),
    };
    assert!(held.auto.is_empty());
    // ada preferring auto mode for everything never touches bob's holds
    fx.store
        .set_preference("ada", &mode_set(Some("auto"), Scope::Own), &ada)
        .await?;
    let there = pane(2);
    fx.store.edit_loop(&there, start(&fx, "s2"), &bob).await?;
    let bobs = LoopEdit::Hold {
        node: Some(node_of(&fx, "C5")),
        members: Vec::new(),
    };
    let held = match fx.store.edit_loop(&there, bobs, &bob).await? {
        LoopEdited::Edited { r#loop } => r#loop,
        other => panic!("bob's hold of C5 wasn't written: {other:?}"),
    };
    assert!(held.auto.is_empty());
    assert!(held.unplanned(&node_of(&fx, "C5")));
    // and a hold by nobody signed in is planned, whatever anyone prefers
    let nobodys = LoopEdit::Hold {
        node: Some(node_of(&fx, "C6")),
        members: Vec::new(),
    };
    let held = edited(&fx, &there, nobodys).await?;
    assert!(held.auto.is_empty());
    Ok(())
}

/// A hold records each node in the mode set for everyone working its plan or project where its
/// holder set none for them: everyone's for the plan holds for a user who set none, the user's
/// own override for the plan wins over it, everyone's for the project wins over the user's own
/// for everything, clearing it falls back to their own, and a hold by nobody signed in takes
/// everyone's too (C151)
///
/// # Arguments
///
/// * `fx` - The store and its plan
pub async fn a_hold_works_each_node_by_everyones_preference<B: Reopen>(
    fx: Fx<B>,
) -> anyhow::Result<()> {
    use super::user_cases::{author_of, everyone_set, mode_set};
    use reef_api::{Scope, WorkMode};
    // ada, an admin, and bob, who sets nothing yet
    for (name, admin) in [("ada", true), ("bob", false)] {
        fx.store
            .add_user(name, "$argon2id$x", &reef_api::NOBODY, |_| Ok(admin))
            .await?;
    }
    let (ada, bob) = (author_of("ada"), author_of("bob"));
    let central = Scope::plan(&fx.plan);
    let project = Scope::Project {
        project: "reef".to_string(),
    };
    // set for everyone by ada, and for himself by bob
    let for_everyone = async |value: Option<&str>, scope: Scope| {
        fx.store
            .set_everyones_preference(&everyone_set(value, scope), &ada)
            .await
    };
    let prefer = async |value: Option<&str>, scope: Scope| {
        fx.store
            .set_preference("bob", &mode_set(value, scope), &bob)
            .await
    };
    // bob's loop, and a hold of one node by whoever sends it
    let here = pane(1);
    fx.store.edit_loop(&here, start(&fx, "s1"), &bob).await?;
    let hold = async |id: &str, by: &reef_api::Author| {
        let edit = LoopEdit::Hold {
            node: Some(node_of(&fx, id)),
            members: Vec::new(),
        };
        match fx.store.edit_loop(&here, edit, by).await? {
            LoopEdited::Edited { r#loop } => Ok::<Loop, anyhow::Error>(r#loop),
            other => panic!("the hold of {id} wasn't written: {other:?}"),
        }
    };
    // auto mode for everyone working central holds for bob, who set none
    for_everyone(Some("auto"), central.clone()).await?;
    let held = hold("C1", &bob).await?;
    assert_eq!(held.auto, vec![node_of(&fx, "C1")]);
    assert_eq!(held.mode_of(&node_of(&fx, "C1")), WorkMode::Auto);
    assert!(!held.unplanned(&node_of(&fx, "C1")));
    // his own override for central wins over it
    prefer(Some("plan"), central.clone()).await?;
    let held = hold("C2", &bob).await?;
    assert!(held.auto.is_empty());
    assert!(held.unplanned(&node_of(&fx, "C2")));
    // and so does one for the project, over everyone's for the plan
    prefer(None, central.clone()).await?;
    prefer(Some("plan"), project.clone()).await?;
    let held = hold("C3", &bob).await?;
    assert!(held.auto.is_empty());
    // with neither, plan mode for everyone working the project wins over his own auto mode for
    // everything, once everyone's for central is cleared
    prefer(None, project.clone()).await?;
    prefer(Some("auto"), Scope::Own).await?;
    for_everyone(None, central.clone()).await?;
    for_everyone(Some("plan"), project.clone()).await?;
    let held = hold("C4", &bob).await?;
    assert!(held.auto.is_empty());
    // clearing it falls back to his own, read back once the store is reopened
    let fx = fx.reopen().await?;
    fx.store
        .set_everyones_preference(&everyone_set(None, project.clone()), &ada)
        .await?;
    let alone = LoopEdit::Hold {
        node: Some(node_of(&fx, "C5")),
        members: Vec::new(),
    };
    let held = match fx.store.edit_loop(&here, alone, &bob).await? {
        LoopEdited::Edited { r#loop } => r#loop,
        other => panic!("bob's hold of C5 wasn't written: {other:?}"),
    };
    assert_eq!(held.auto, vec![node_of(&fx, "C5")]);
    // and everyone's hold for a hold by nobody signed in, who has none of their own
    fx.store
        .set_everyones_preference(&everyone_set(Some("auto"), central), &ada)
        .await?;
    let nobodys = LoopEdit::Hold {
        node: Some(node_of(&fx, "C6")),
        members: Vec::new(),
    };
    let held = edited(&fx, &here, nobodys).await?;
    assert_eq!(held.auto, vec![node_of(&fx, "C6")]);
    Ok(())
}
