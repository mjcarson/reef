//! The store suite's attachment cases, each generic over the backend so it runs against shoal and
//! the twin (C133)

use reef_api::{Checked, Detached, HistoryQuery, NOBODY, NodePut, Puts};
use reef_model::{Diagnostic, PlanName};
use reef_service::store::{MoveProposal, Proposal};
use reef_service::{NoNode, Store};

use super::faulty::Faulty;
use super::{Fx, Reopen, node};

/// The smallest PNG a browser draws: one transparent pixel
const PIXEL_PNG: &[u8] = &[
    0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A, 0x00, 0x00, 0x00, 0x0D, 0x49, 0x48, 0x44, 0x52,
    0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x01, 0x08, 0x06, 0x00, 0x00, 0x00, 0x1F, 0x15, 0xC4,
    0x89, 0x00, 0x00, 0x00, 0x0D, 0x49, 0x44, 0x41, 0x54, 0x78, 0x9C, 0x63, 0x00, 0x01, 0x00, 0x00,
    0x05, 0x00, 0x01, 0x0D, 0x0A, 0x2D, 0xB4, 0x00, 0x00, 0x00, 0x00, 0x49, 0x45, 0x4E, 0x44, 0xAE,
    0x42, 0x60, 0x82,
];

/// A cast of a terminal saying hello
const HELLO_CAST: &[u8] =
    b"{\"version\": 2, \"width\": 40, \"height\": 6}\n[0.2, \"o\", \"hello\\r\\n\"]\n";

/// A check that finds no problem, for the cases that judge nothing
///
/// # Arguments
///
/// * `_proposal` - The plan as it stands and as the write would leave it
async fn no_problems(_proposal: Proposal) -> anyhow::Result<Vec<Diagnostic>> {
    Ok(Vec::new())
}

/// A move's check that finds no problem
///
/// # Arguments
///
/// * `_proposal` - Both plans as they stand and as the move would leave them
async fn no_move_problems(_proposal: MoveProposal) -> anyhow::Result<Vec<Diagnostic>> {
    Ok(Vec::new())
}

/// Puts a node into a plan, judging nothing
///
/// # Arguments
///
/// * `store` - The store
/// * `plan` - The plan
/// * `id` - The node's id
async fn put_node<B: reef_service::Backend>(
    store: &Store<Faulty<B>>,
    plan: &PlanName,
    id: &str,
) -> anyhow::Result<()> {
    let puts = Puts::new(vec![NodePut::new(node(id, 0), None)]);
    let checked = store
        .batch_checked(plan, puts, &NOBODY, no_problems)
        .await?;
    assert!(matches!(checked, Checked::Applied { .. }), "{checked:?}");
    Ok(())
}

/// An attachment put reads back byte for byte, through a restart, and a put killed between its
/// object and its row leaves the attachment as it was; a node the plan lacks takes none
///
/// # Arguments
///
/// * `fx` - The store and its plan
pub async fn an_attachment_reads_back_and_a_killed_put_leaves_it<B: Reopen>(
    fx: Fx<B>,
) -> anyhow::Result<()> {
    put_node(&fx.store, &fx.plan, "A").await?;
    let a = fx.plan.node("A")?;
    // a node the plan lacks takes no attachment
    let refused = fx
        .store
        .put_attachment(&fx.plan.node("Z")?, "shot.png", PIXEL_PNG, &NOBODY)
        .await
        .expect_err("a node the plan lacks took an attachment");
    assert!(refused.downcast_ref::<NoNode>().is_some(), "{refused:#}");
    // A's cast reads back as it was put
    let attached = fx
        .store
        .put_attachment(&a, "run.cast", HELLO_CAST, &NOBODY)
        .await?;
    assert!(!attached.replaced);
    let (read, bytes) = fx
        .store
        .attachment(&a, "run.cast")
        .await?
        .expect("it was put");
    assert_eq!(
        (read, bytes.as_slice()),
        (attached.attachment.clone(), HELLO_CAST)
    );
    // a put of another cast under its name, killed between its object and its row
    fx.faults.fail_next_attachment_write();
    let other = b"{\"version\": 2, \"width\": 10, \"height\": 2}\n[0.1, \"o\", \"bye\"]\n";
    let killed = fx
        .store
        .put_attachment(&a, "run.cast", other, &NOBODY)
        .await;
    assert!(format!("{:#}", killed.expect_err("a killed put succeeded")).contains("killed"));
    // leaves the one it had, alone in the listing
    let (_, bytes) = fx
        .store
        .attachment(&a, "run.cast")
        .await?
        .expect("it was kept");
    assert_eq!(bytes, HELLO_CAST);
    assert_eq!(fx.store.attachments(&a).await?.len(), 1);
    // a screenshot beside it, and the cast removed
    fx.store
        .put_attachment(&a, "shot.png", PIXEL_PNG, &NOBODY)
        .await?;
    assert_eq!(
        fx.store.remove_attachment(&a, "run.cast", &NOBODY).await?,
        Detached::Removed
    );
    assert!(fx.store.attachment(&a, "run.cast").await?.is_none());
    // and through a restart the screenshot still reads back
    let fx = fx.reopen().await?;
    let names: Vec<String> = fx
        .store
        .attachments(&a)
        .await?
        .into_iter()
        .map(|a| a.name)
        .collect();
    assert_eq!(names, ["shot.png"]);
    let (_, bytes) = fx
        .store
        .attachment(&a, "shot.png")
        .await?
        .expect("it was kept");
    assert_eq!(bytes, PIXEL_PNG);
    // the node's history tells of each, and the removal
    let history = fx.store.node_history(&a, &HistoryQuery::default()).await?;
    let told: Vec<String> = history
        .edits
        .iter()
        .map(|logged| logged.describe())
        .collect();
    assert_eq!(
        told,
        [
            "removed attachment run.cast",
            "attached shot.png (1 KiB)",
            "attached run.cast (1 KiB)",
            "added"
        ]
    );
    Ok(())
}

/// A node moved to another plan takes its attachments, which read back there and not where it
/// was
///
/// # Arguments
///
/// * `fx` - The store and its plan
pub async fn a_moved_node_takes_its_attachments<B: Reopen>(fx: Fx<B>) -> anyhow::Result<()> {
    // `central`'s A, with a screenshot, and `side` beside it
    let side = PlanName::new("reef", "side")?;
    fx.store.add_plan(&side, &NOBODY).await?;
    put_node(&fx.store, &fx.plan, "A").await?;
    fx.store
        .put_attachment(&fx.plan.node("A")?, "shot.png", PIXEL_PNG, &NOBODY)
        .await?;
    // moved to `side`
    let ids = ["A".to_string()];
    fx.store
        .move_nodes(&fx.plan, &side, &ids, None, &NOBODY, no_move_problems)
        .await?;
    // its screenshot is there, whole, and gone from where it was
    let (_, bytes) = fx
        .store
        .attachment(&side.node("A")?, "shot.png")
        .await?
        .expect("it moved with its node");
    assert_eq!(bytes, PIXEL_PNG);
    assert!(fx.store.attachments(&fx.plan.node("A")?).await?.is_empty());
    let listed = fx.store.plan_attachments(&side).await?;
    assert_eq!(listed.len(), 1);
    assert_eq!(
        (listed[0].node.as_str(), listed[0].name.as_str()),
        ("A", "shot.png")
    );
    Ok(())
}
