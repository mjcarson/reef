//! The canvas's diagram draws what reef-view draws
//!
//! For one plan and each kind of view (collapsed, expanded, a root, a focus with its faded
//! neighbours, arrows left to right, a selection), the Dioxus `Diagram` is rendered natively and
//! compared with reef-draw's markup for the same scene, which reef-view writes into the page.
//! Both are parsed, so the comparison is of elements, attributes and text, not of how each
//! escapes or closes its tags. A live test run's bar on a box and a box's scoped badges, its
//! queue spot and its open threads, are the app's own, and the rest of a diagram that draws them
//! still draws as reef-view does. So are the items the search's who and when filters light
//! (C183), each classed `sifted`. A graph that isn't a plan, whose boxes give their own label,
//! kind and pills, draws alike too (C193), and so do the rows a fn's box lists under its pills,
//! as reef-draw's `rows_svg` draws them (C205).

use dioxus::prelude::*;
use reef_api::RunState;
use reef_app::canvas::{Diagram, Drawing, Shown, use_hits};
use reef_app::queue::{QueueSpot, QueueSpots};
use reef_app::side::threads::{CommentCounts, ThreadCounts};
use reef_app::test_runs::{BoxRun, BoxRuns};
use reef_draw::{Boxes, Filter, Pill, Scene, markup};
use reef_layout::Dir;
use reef_model::{
    Criterion, Direction, EdgeKind, Expand, Graph, Kind, Met, Node, NodeKind, Numbered, Shape,
    Status, ViewSpec,
};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::rc::Rc;

/// The uid both drawings name their arrowhead marker with
const UID: &str = "test";

/// A node with an id, a title, a group and needs
///
/// # Arguments
///
/// * `id` - Its id
/// * `parent` - Its group, if any
/// * `needs` - What it needs
fn node(id: &str, parent: Option<&str>, needs: &[&str]) -> Node {
    Node {
        id: id.into(),
        title: format!("{id} does <its> \"work\" & more than fits on one line of a box"),
        parent: parent.map(Into::into),
        needs: needs.iter().map(|s| s.to_string()).collect(),
        ..Node::default()
    }
}

/// A criterion of a kind, met or not
///
/// # Arguments
///
/// * `kind` - Its kind
/// * `met` - Whether it is met
fn criterion(kind: Kind, met: bool) -> Criterion {
    Criterion {
        kind,
        text: "it holds".into(),
        status: Some(if met { Met::Met } else { Met::Unmet }),
        ..Criterion::default()
    }
}

/// A numbered kind's number, its name taken from its node
///
/// # Arguments
///
/// * `number` - Its number
fn numbered(number: u32) -> Numbered {
    Numbered {
        number: Some(number),
        name: None,
    }
}

/// A plan with most of what a diagram draws: a group in a group, needs and helps, several
/// arrows into one collapsed group, an optional node, done work, criteria, and kinds, numbered
/// and not, on boxes beside pills and on a group that is a box collapsed and a frame open
fn plan() -> Graph {
    let mut a = node("a", Some("g1"), &[]);
    a.status = Some(Status::Done);
    a.acceptance = vec![criterion(Kind::Unit, true), criterion(Kind::Feature, false)];
    a.kind = NodeKind::Feature(numbered(7));
    let mut b = node("b", Some("g1"), &["a"]);
    b.optional = true;
    b.helps = vec!["d".into()];
    b.kind = NodeKind::Refactor;
    let mut d = node("d", Some("g2"), &["a"]);
    d.acceptance = vec![criterion(Kind::Integration, true)];
    d.kind = NodeKind::Question(numbered(4));
    let mut g1 = node("g1", None, &[]);
    g1.kind = NodeKind::Milestone(numbered(3));
    let nodes = vec![
        g1,
        a,
        b,
        node("g2", Some("g1"), &[]),
        d,
        node("x", None, &["a", "b", "d"]),
        node("y", None, &["g1"]),
        node("z", None, &["x"]),
    ];
    let (g, problems) = Graph::build(nodes);
    assert!(problems.is_empty(), "{problems:?}");
    g
}

/// A label's width, the same for both drawings
///
/// # Arguments
///
/// * `s` - The label
fn measure(s: &str) -> f64 {
    s.chars().count() as f64 * 7.0
}

/// What a view of the plan draws, laid out, with the selected node's item
///
/// # Arguments
///
/// * `g` - The plan
/// * `spec` - The view
/// * `selected` - The selected node's id, if any
fn drawing(g: &Rc<Graph>, spec: &ViewSpec, selected: Option<&str>) -> (Rc<Drawing>, Option<usize>) {
    let root = spec.root_id().and_then(|id| g.index_of(id));
    let dir = if spec.direction == Direction::LR {
        Dir::LR
    } else {
        Dir::TB
    };
    let open = spec.initial_expanded(g);
    let scene = Scene::build(
        g,
        root,
        spec.focus.is_some(),
        &open,
        &Filter::default(),
        dir,
        &measure,
    );
    let sel = selected
        .and_then(|id| g.index_of(id))
        .and_then(|n| scene.item_of(n));
    let d = Drawing {
        graph: g.clone(),
        scene,
        rows: Vec::new(),
        inlined: Default::default(),
        marks: Default::default(),
        dir,
        root,
        ms: 0.0,
        draws: 1,
    };
    (Rc::new(d), sel)
}

/// Props for the harness: the drawing, the selection, and the live runs on its nodes, their
/// spots in the queue and their open threads
#[derive(Props, Clone)]
struct HarnessProps {
    /// What to draw
    d: Rc<Drawing>,
    /// The selected item
    sel: Option<usize>,
    /// The live test run on each node, by its id, as a plan's page provides them
    runs: HashMap<String, BoxRun>,
    /// Each queued node's spot in the queue, by its id, as a plan's page provides them
    queued: HashMap<String, QueueSpot>,
    /// Each node's open threads counted by who they wait on, by its id, as a plan's page
    /// provides them
    comments: HashMap<String, ThreadCounts>,
    /// The items the search's who and when filters light, if any are typed (C183)
    sifted: Option<HashSet<usize>>,
}

impl PartialEq for HarnessProps {
    /// The same drawing, selection, runs, spots and counts
    fn eq(&self, other: &Self) -> bool {
        Rc::ptr_eq(&self.d, &other.d)
            && self.sel == other.sel
            && self.runs == other.runs
            && self.queued == other.queued
            && self.comments == other.comments
            && self.sifted == other.sifted
    }
}

/// Draws the diagram as the canvas does, with nothing under the pointer
///
/// # Arguments
///
/// * `props` - The drawing, the selection, the runs, the spots and the counts
#[allow(non_snake_case)]
fn Harness(props: HarnessProps) -> Element {
    // the runs, spots and counts as a plan's page shares them, none for a view with none
    let runs = use_signal(|| props.runs.clone());
    use_context_provider(|| BoxRuns(runs.into()));
    let queued = use_signal(|| props.queued.clone());
    use_context_provider(|| QueueSpots(queued.into()));
    let comments = use_signal(|| props.comments.clone());
    use_context_provider(|| CommentCounts(comments.into()));
    let d = props.d.clone();
    let shown = use_memo(move || Some(Shown(d.clone())));
    let at = props.sel;
    let sel = use_memo(move || at);
    let lit = use_memo(|| None::<HashSet<usize>>);
    let lights = props.sifted.clone();
    let sifted = use_memo(move || lights.clone());
    let hits = use_hits();
    rsx! {
        Diagram { shown, sel, lit, sifted, uid: UID.to_string(), hits }
    }
}

/// The Dioxus diagram, rendered natively
///
/// # Arguments
///
/// * `d` - What to draw
/// * `sel` - The selected item
fn native(d: Rc<Drawing>, sel: Option<usize>) -> String {
    with_runs(d, sel, HashMap::new())
}

/// The Dioxus diagram, rendered natively with live test runs on some of its nodes
///
/// # Arguments
///
/// * `d` - What to draw
/// * `sel` - The selected item
/// * `runs` - The live run on each node, by its id
fn with_runs(d: Rc<Drawing>, sel: Option<usize>, runs: HashMap<String, BoxRun>) -> String {
    render(HarnessProps {
        d,
        sel,
        runs,
        queued: HashMap::new(),
        comments: HashMap::new(),
        sifted: None,
    })
}

/// The Dioxus diagram, rendered natively with some of its nodes queued and some commented on
///
/// # Arguments
///
/// * `d` - What to draw
/// * `queued` - Each queued node's spot, by its id
/// * `comments` - Each node's open threads waiting on Claude and on the user, by its id
fn with_badges(
    d: Rc<Drawing>,
    queued: &[(&str, QueueSpot)],
    comments: &[(&str, usize, usize)],
) -> String {
    // the spots and counts by id, as a plan's page shares them
    let queued = queued
        .iter()
        .map(|(id, spot)| (id.to_string(), *spot))
        .collect();
    let comments = comments
        .iter()
        .map(|(id, comments, questions)| {
            let counts = ThreadCounts {
                comments: *comments,
                questions: *questions,
            };
            (id.to_string(), counts)
        })
        .collect();
    render(HarnessProps {
        d,
        sel: None,
        runs: HashMap::new(),
        queued,
        comments,
        sifted: None,
    })
}

/// The harness, rendered natively
///
/// # Arguments
///
/// * `props` - What it draws
fn render(props: HarnessProps) -> String {
    let mut dom = VirtualDom::new_with_props(Harness, props);
    dom.rebuild_in_place();
    dioxus_ssr::render(&dom)
}

/// An element as compared: its name, its attributes, and its children, text included
#[derive(Debug, PartialEq)]
enum Tree {
    /// An element
    El(String, BTreeMap<String, String>, Vec<Tree>),
    /// A run of text
    Text(String),
}

/// Parses SVG content into the trees compared
///
/// # Arguments
///
/// * `content` - The elements, as they go inside an `<svg>`
fn parse(content: &str) -> Vec<Tree> {
    let doc = format!(r#"<svg xmlns="http://www.w3.org/2000/svg">{content}</svg>"#);
    let parsed = roxmltree::Document::parse(&doc).unwrap_or_else(|e| panic!("{e}: {doc}"));
    parsed.root_element().children().filter_map(tree).collect()
}

/// One parsed node as compared, with neighbouring text merged
///
/// # Arguments
///
/// * `n` - The node
fn tree(n: roxmltree::Node) -> Option<Tree> {
    if n.is_text() {
        return n.text().map(|t| Tree::Text(t.to_string()));
    }
    if !n.is_element() {
        return None;
    }
    let attrs = n
        .attributes()
        .map(|a| (a.name().to_string(), a.value().to_string()))
        .collect();
    // dioxus writes each text node apart, so runs of text are joined before comparing
    let mut kids: Vec<Tree> = Vec::new();
    for kid in n.children().filter_map(tree) {
        match (kids.last_mut(), kid) {
            (Some(Tree::Text(a)), Tree::Text(b)) => a.push_str(&b),
            (_, kid) => kids.push(kid),
        }
    }
    kids.retain(|k| !matches!(k, Tree::Text(t) if t.is_empty()));
    Some(Tree::El(n.tag_name().name().to_string(), attrs, kids))
}

/// Each view draws in Dioxus as it does in reef-draw's markup
#[test]
fn every_view_draws_as_reef_view_does() {
    let g = Rc::new(plan());
    let views: Vec<(&str, ViewSpec, Option<&str>)> = vec![
        ("the whole plan, collapsed", ViewSpec::default(), None),
        (
            "every group open",
            ViewSpec {
                expand: Expand::Keyword("all".into()),
                ..ViewSpec::default()
            },
            None,
        ),
        (
            "one group's members",
            ViewSpec {
                root: Some("g1".into()),
                ..ViewSpec::default()
            },
            None,
        ),
        (
            "a focus with its neighbours",
            ViewSpec {
                focus: Some("g1".into()),
                ..ViewSpec::default()
            },
            None,
        ),
        (
            "left to right, open",
            ViewSpec {
                direction: Direction::LR,
                expand: Expand::Keyword("all".into()),
                ..ViewSpec::default()
            },
            None,
        ),
        (
            "a selected node",
            ViewSpec {
                expand: Expand::Keyword("all".into()),
                ..ViewSpec::default()
            },
            Some("b"),
        ),
        (
            "a selected collapsed group",
            ViewSpec::default(),
            Some("g1"),
        ),
    ];
    for (what, spec, selected) in views {
        let (d, sel) = drawing(&g, &spec, selected);
        let reference = markup::diagram(
            &*g,
            &d.scene.vis,
            &d.scene.out,
            &d.scene.sizes,
            d.dir,
            UID,
            sel,
        );
        let drawn = native(d, sel);
        // the view drew something worth comparing
        assert!(reference.contains("reef-node"), "{what}: {reference}");
        let (ours, theirs) = (parse(&drawn), parse(&reference));
        // and the parse found its elements
        assert!(ours.len() > 5, "{what}: {drawn}");
        assert_eq!(
            ours, theirs,
            "{what}\n--- dioxus\n{drawn}\n--- markup\n{reference}"
        );
    }
}

/// The plan exercises what the comparison is for: pills, a merged arrow and faded neighbours
#[test]
fn the_plan_draws_pills_merged_arrows_and_ghosts() {
    let g = Rc::new(plan());
    let (collapsed, _) = drawing(&g, &ViewSpec::default(), None);
    let markup = |d: &Drawing| {
        markup::diagram(
            &*g,
            &d.scene.vis,
            &d.scene.out,
            &d.scene.sizes,
            d.dir,
            UID,
            None,
        )
    };
    assert!(
        markup(&collapsed).contains(" arrows</title>"),
        "a merged arrow says how many"
    );
    let (open, _) = drawing(
        &g,
        &ViewSpec {
            expand: Expand::Keyword("all".into()),
            ..ViewSpec::default()
        },
        None,
    );
    assert!(markup(&open).contains("reef-acc-pill"), "pills");
    let (focus, _) = drawing(
        &g,
        &ViewSpec {
            focus: Some("g1".into()),
            ..ViewSpec::default()
        },
        None,
    );
    assert!(markup(&focus).contains(" ghost"), "ghosts");
}

/// A node's kind is drawn by the app's canvas as reef-draw's markup draws it: a numbered kind's
/// name and number and an unnumbered kind's name on boxes, beside their pills, and a group's on
/// its box collapsed and in its frame's head open (C146)
#[test]
fn the_plan_draws_kinds_on_boxes_and_frames() {
    let g = Rc::new(plan());
    let views = [
        ("collapsed", ViewSpec::default()),
        (
            "open",
            ViewSpec {
                expand: Expand::Keyword("all".into()),
                ..ViewSpec::default()
            },
        ),
    ];
    for (what, spec) in &views {
        let (d, sel) = drawing(&g, spec, None);
        let reference = markup::diagram(
            &*g,
            &d.scene.vis,
            &d.scene.out,
            &d.scene.sizes,
            d.dir,
            UID,
            sel,
        );
        // the group's kind is drawn whether it is a box or a frame
        assert!(
            reference.contains(r#"<g class="reef-kind kind-milestone"><title>Milestone 3</title>"#),
            "{what}: {reference}"
        );
        let drawn = native(d, sel);
        assert_eq!(
            parse(&drawn),
            parse(&reference),
            "{what}\n--- dioxus\n{drawn}\n--- markup\n{reference}"
        );
    }
    // open, every member's kind shows: a numbered one's number and an unnumbered one's name alone
    let (open, _) = drawing(&g, &views[1].1, None);
    let reference = markup::diagram(
        &*g,
        &open.scene.vis,
        &open.scene.out,
        &open.scene.sizes,
        open.dir,
        UID,
        None,
    );
    for kind in [
        "<title>Feature 7</title>",
        "<title>Question 4</title>",
        "<title>Refactor</title>",
    ] {
        assert!(reference.contains(kind), "{kind}: {reference}");
    }
    // the open group's title is placed past its badge, which its head holds
    assert!(
        reference.contains(r#"<tspan class="reef-chev">▾</tspan><tspan x=""#),
        "{reference}"
    );
}

/// The app's canvas names each box's kind, a generic one's too, each open group's frame's, and
/// each arrow's two ends' as classes, as reef-draw's markup does, so a kind is muted by the view
/// root's class alone (C147)
#[test]
fn boxes_frames_and_arrows_name_their_kinds() {
    let g = Rc::new(plan());
    let spec = ViewSpec {
        expand: Expand::Keyword("all".into()),
        ..ViewSpec::default()
    };
    let (d, sel) = drawing(&g, &spec, None);
    let reference = markup::diagram(
        &*g,
        &d.scene.vis,
        &d.scene.out,
        &d.scene.sizes,
        d.dir,
        UID,
        sel,
    );
    let drawn = native(d, sel);
    // the classes of every box, frame and arrow the app draws, which are reef-draw's
    let classes = |drawn: &str, of: &str| -> Vec<String> {
        let doc = roxmltree::Document::parse(drawn).expect("the drawing parses");
        doc.descendants()
            .filter_map(|n| n.attribute("class"))
            .filter(|class| class.split(' ').next() == Some(of))
            .map(String::from)
            .collect()
    };
    let wrapped = format!("<svg>{drawn}</svg>");
    let reference = format!("<svg>{reference}</svg>");
    for of in ["reef-node", "reef-group", "reef-edge"] {
        assert_eq!(classes(&wrapped, of), classes(&reference, of), "{of}");
    }
    let boxes = classes(&wrapped, "reef-node");
    // a feature's box, a refactor's and a generic one's each name their kind
    for kind in ["kind-feature", "kind-refactor", "kind-generic"] {
        assert!(
            boxes
                .iter()
                .any(|class| class.split(' ').any(|c| c == kind)),
            "{kind}: {boxes:?}"
        );
    }
    // the open milestone's frame names its kind
    let frames = classes(&wrapped, "reef-group");
    assert!(
        frames.iter().any(|class| class.contains(" kind-milestone")),
        "{frames:?}"
    );
    // b, a refactor, needs a, a feature, and x, generic, needs both
    let arrows = classes(&wrapped, "reef-edge");
    for ends in [
        "kind-from-feature kind-to-refactor",
        "kind-from-refactor kind-to-generic",
    ] {
        assert!(
            arrows.iter().any(|class| class.contains(ends)),
            "{ends}: {arrows:?}"
        );
    }
}

/// The search's who and when filters class each item they light `sifted`, and each arrow between
/// two of them, leaving every other box, frame and arrow as it was, and nothing is classed so
/// while none is typed (C183)
#[test]
fn the_items_the_search_lights_are_classed_sifted() {
    let g = Rc::new(plan());
    let spec = ViewSpec {
        expand: Expand::Keyword("all".into()),
        ..ViewSpec::default()
    };
    let (d, sel) = drawing(&g, &spec, None);
    // a and x lit, and g1's frame, which holds a, as the canvas lights a group holding a node lit
    let item = |id: &str| {
        let n = d.graph.index_of(id).expect("a node of the plan");
        d.scene.item_of(n).expect("an item drawn")
    };
    let lit: HashSet<usize> = ["a", "x", "g1"].map(item).into_iter().collect();
    let drawn = render(HarnessProps {
        d: d.clone(),
        sel,
        runs: HashMap::new(),
        queued: HashMap::new(),
        comments: HashMap::new(),
        sifted: Some(lit.clone()),
    });
    let wrapped = format!("<svg>{drawn}</svg>");
    let doc = roxmltree::Document::parse(&wrapped).expect("the drawing parses");
    // what an element's class leads with, and whether it is classed sifted
    let class_of = |n: &roxmltree::Node| n.attribute("class").unwrap_or_default().to_string();
    let leads = |class: &str, with: &str| class.split(' ').next() == Some(with);
    let sifted = |class: &str| class.split(' ').any(|c| c == "sifted");
    // each box and frame is sifted exactly when its item is lit
    let items: Vec<(usize, bool)> = doc
        .descendants()
        .filter(|n| leads(&class_of(n), "reef-node") || leads(&class_of(n), "reef-group"))
        .filter_map(|n| {
            Some((
                n.attribute("data-item")?.parse().ok()?,
                sifted(&class_of(&n)),
            ))
        })
        .collect();
    assert!(items.len() > lit.len(), "{items:?}");
    for (i, classed) in &items {
        assert_eq!(*classed, lit.contains(i), "item {i}");
    }
    // and each arrow exactly when both its ends are, a → x among them
    let arrows: Vec<(usize, usize, bool)> = doc
        .descendants()
        .filter(|n| leads(&class_of(n), "reef-edge"))
        .filter_map(|n| {
            let from = n.attribute("data-from")?.parse().ok()?;
            let to = n.attribute("data-to")?.parse().ok()?;
            Some((from, to, sifted(&class_of(&n))))
        })
        .collect();
    assert!(arrows.contains(&(item("a"), item("x"), true)), "{arrows:?}");
    for (from, to, classed) in arrows {
        assert_eq!(
            classed,
            lit.contains(&from) && lit.contains(&to),
            "{from} → {to}"
        );
    }
    // with no filter typed, nothing is
    assert!(!native(d, sel).contains("sifted"));
}

/// A live run as a box draws it
///
/// # Arguments
///
/// * `done` - How many of its tests ended
/// * `total` - How many it holds
/// * `failed` - How many of them failed
fn box_run(done: u64, total: u64, failed: u64) -> BoxRun {
    BoxRun {
        state: RunState::Running,
        done,
        total,
        failed,
        title: format!("Tests running: {done} of {total} done"),
    }
}

/// Whether an element's classes are a test run's bar, rather than one of its parts
///
/// # Arguments
///
/// * `class` - The element's classes
fn is_run_bar(class: &str) -> bool {
    class.split_whitespace().next() == Some("reef-run")
}

/// Whether an element's classes are one of a box's scoped badges
///
/// # Arguments
///
/// * `class` - The element's classes
fn is_badge(class: &str) -> bool {
    class.split_whitespace().next() == Some("reef-scoped")
}

/// The trees with each test run's bar and each box's badges left out, which reef-view never
/// draws
///
/// # Arguments
///
/// * `trees` - The trees
fn without_runs(trees: Vec<Tree>) -> Vec<Tree> {
    trees
        .into_iter()
        .filter(|tree| {
            !matches!(tree, Tree::El(name, attrs, _) if name == "g"
                && attrs.get("class").is_some_and(|class| is_run_bar(class) || is_badge(class)))
        })
        .map(|tree| match tree {
            Tree::El(name, attrs, kids) => Tree::El(name, attrs, without_runs(kids)),
            text => text,
        })
        .collect()
}

/// A live run on a box draws as a thin bar along its foot, filled as far as its tests have got
/// and marked where one failed, with what it says as the bar's tooltip; a collapsed group, whose
/// own bar is there, draws none, and the rest draws as reef-view does
#[test]
fn a_box_draws_its_runs_progress() {
    let g = Rc::new(plan());
    let open = ViewSpec {
        expand: Expand::Keyword("all".into()),
        ..ViewSpec::default()
    };
    let (d, _) = drawing(&g, &open, None);
    let reference = markup::diagram(
        &*g,
        &d.scene.vis,
        &d.scene.out,
        &d.scene.sizes,
        d.dir,
        UID,
        None,
    );
    // a quarter of b's tests ended, and three of d's four, one failed
    let runs = HashMap::from([
        ("b".to_string(), box_run(1, 4, 0)),
        ("d".to_string(), box_run(3, 4, 1)),
    ]);
    let drawn = with_runs(d, None, runs);
    let doc = format!(r#"<svg xmlns="http://www.w3.org/2000/svg">{drawn}</svg>"#);
    let parsed = roxmltree::Document::parse(&doc).expect("the diagram is well formed");
    // each bar, by the node whose box holds it
    let bars: Vec<(String, roxmltree::Node)> = parsed
        .descendants()
        .filter(|n| n.attribute("class").is_some_and(is_run_bar))
        .map(|bar| {
            let node = bar.parent().expect("a bar is in a box");
            let label: String = node
                .descendants()
                .filter(|n| n.has_tag_name("tspan"))
                .filter_map(|n| n.text())
                .collect();
            (label, bar)
        })
        .collect();
    assert_eq!(bars.len(), 2, "{drawn}");
    for (label, bar) in bars {
        let box_w: f64 = bar
            .parent()
            .and_then(|node| {
                node.children()
                    .find(|n| n.attribute("class") == Some("reef-box"))
            })
            .and_then(|rect| rect.attribute("width"))
            .and_then(|w| w.parse().ok())
            .expect("a box has a width");
        let width = |class: &str| -> f64 {
            bar.children()
                .find(|n| n.attribute("class") == Some(class))
                .and_then(|rect| rect.attribute("width"))
                .and_then(|w| w.parse().ok())
                .unwrap_or_else(|| panic!("{class} in {label}"))
        };
        let title: String = bar
            .children()
            .find(|n| n.has_tag_name("title"))
            .and_then(|t| t.text())
            .unwrap_or_default()
            .to_string();
        // the bar spans the box inside its padding, filled as far as its tests have got
        let (track, filled) = (width("reef-run-bg"), width("reef-run-bar"));
        assert!(
            (track - (box_w - 24.0)).abs() < 0.2,
            "{label}: {track} in {box_w}"
        );
        let (class, share, said) = match label.starts_with("b ") {
            true => ("reef-run s-running", 0.25, "Tests running: 1 of 4 done"),
            false => (
                "reef-run s-running failing",
                0.75,
                "Tests running: 3 of 4 done",
            ),
        };
        assert_eq!(bar.attribute("class"), Some(class), "{label}");
        assert!(
            (filled - track * share).abs() < 0.2,
            "{label}: {filled} of {track}"
        );
        assert_eq!(title, said, "{label}");
    }
    // and with the bars left out, the boxes are where and as big as reef-view draws them
    assert_eq!(
        without_runs(parse(&drawn)),
        parse(&reference),
        "--- dioxus\n{drawn}\n--- markup\n{reference}"
    );
    // a collapsed group draws its own bar, and no run's
    let (collapsed, _) = drawing(&g, &ViewSpec::default(), None);
    let drawn = with_runs(
        collapsed,
        None,
        HashMap::from([("g1".to_string(), box_run(1, 2, 0))]),
    );
    assert!(!drawn.contains("reef-run"), "{drawn}");
}

/// One badge found in a drawing, with what holds it and where it is
#[derive(Debug)]
struct Found {
    /// The classes of the box or frame holding it
    holder: String,
    /// The text of its box's label or its frame's title
    label: String,
    /// Its classes
    class: String,
    /// What its `data-badge` names
    badge: String,
    /// Its scope's text
    scope: String,
    /// Its value's text
    value: String,
    /// What its `data-value` says
    data_value: String,
    /// Its tooltip
    title: String,
    /// Its left end
    left: f64,
    /// Its right end
    right: f64,
}

/// Each badge in a drawing, in the order drawn
///
/// # Arguments
///
/// * `drawn` - The drawing's markup
fn badges(drawn: &str) -> Vec<Found> {
    let doc = format!(r#"<svg xmlns="http://www.w3.org/2000/svg">{drawn}</svg>"#);
    let parsed = roxmltree::Document::parse(&doc).expect("the diagram is well formed");
    // the text of an element's first descendant of a tag and class
    let text_of = |n: roxmltree::Node, tag: &str, class: Option<&str>| -> String {
        n.descendants()
            .find(|k| k.has_tag_name(tag) && class.is_none_or(|c| k.attribute("class") == Some(c)))
            .map(|k| {
                k.descendants()
                    .filter(|t| t.is_text())
                    .filter_map(|t| t.text())
                    .collect()
            })
            .unwrap_or_default()
    };
    // a number an element's attribute holds
    let number = |n: Option<roxmltree::Node>, name: &str| -> f64 {
        n.and_then(|n| n.attribute(name))
            .and_then(|v| v.parse().ok())
            .unwrap_or_else(|| panic!("a badge's key has its {name}"))
    };
    parsed
        .descendants()
        .filter(|n| n.attribute("class").is_some_and(is_badge))
        .map(|badge| {
            let holder = badge.parent().expect("a badge is in a box or a frame");
            let class = holder.attribute("class").unwrap_or_default().to_string();
            // a box's label is its tspans, and a frame's its title
            let label = match class.starts_with("reef-group") {
                true => text_of(holder, "text", Some("reef-group-title")),
                false => text_of(holder, "text", Some("reef-label")),
            };
            // its ends, from the key that spans it
            let key = badge
                .children()
                .find(|n| n.attribute("class") == Some("reef-scoped-key"));
            let left = number(key, "x");
            let attr = |name: &str| badge.attribute(name).unwrap_or_default().to_string();
            Found {
                holder: class,
                label,
                class: attr("class"),
                badge: attr("data-badge"),
                scope: text_of(badge, "text", Some("reef-scoped-scope")),
                value: text_of(badge, "text", Some("reef-scoped-value")),
                data_value: attr("data-value"),
                title: text_of(badge, "title", None),
                left,
                right: left + number(key, "width"),
            }
        })
        .collect()
}

/// A queued node's box draws a scoped badge with its spot at its top right, a collapsed group
/// queued whole on its box and an open one on its frame, outside its head, no box not queued
/// draws one, and the rest draws as reef-view does
#[test]
fn a_queued_box_draws_its_place() {
    let g = Rc::new(plan());
    let open = ViewSpec {
        expand: Expand::Keyword("all".into()),
        ..ViewSpec::default()
    };
    let views = [
        ("collapsed", ViewSpec::default()),
        ("every group open", open),
    ];
    for (what, spec) in views {
        let (d, _) = drawing(&g, &spec, None);
        let reference = markup::diagram(
            &*g,
            &d.scene.vis,
            &d.scene.out,
            &d.scene.sizes,
            d.dir,
            UID,
            None,
        );
        // x next in the queue and the group g1 queued whole twelfth of the work not done
        let queued = [("x", QueueSpot::Next), ("g1", QueueSpot::Place(12))];
        let drawn = with_badges(d.clone(), &queued, &[]);
        let found = badges(&drawn);
        assert_eq!(found.len(), 2, "{what}: {drawn}");
        // each by its box's label, a frame's after its chevron
        let on = |label: &str| {
            found
                .iter()
                .find(|badge| badge.label.contains(label))
                .unwrap_or_else(|| panic!("{what}: no badge on {label}: {found:?}"))
        };
        let (g1, x) = (on("g1 does"), on("x does"));
        // the group's badge is on its box collapsed, and on its frame open
        let group = match what {
            "collapsed" => "reef-node",
            _ => "reef-group",
        };
        assert!(g1.holder.starts_with(group), "{what}: {g1:?}");
        // each a queue badge, saying its spot as its scope and value
        let said = |b: &Found| {
            (
                b.class.clone(),
                b.badge.clone(),
                b.scope.clone(),
                b.value.clone(),
                b.data_value.clone(),
                b.title.clone(),
            )
        };
        assert_eq!(
            said(g1),
            (
                "reef-scoped k-queue s-place".to_string(),
                "queue".to_string(),
                "queue".to_string(),
                "12".to_string(),
                "12".to_string(),
                "12th of the queue's work not done".to_string()
            ),
            "{what}"
        );
        assert!(x.holder.starts_with("reef-node"), "{what}: {x:?}");
        assert_eq!(
            said(x),
            (
                "reef-scoped k-queue s-next".to_string(),
                "queue".to_string(),
                "queue".to_string(),
                "next".to_string(),
                "next".to_string(),
                "The loop takes it next".to_string()
            ),
            "{what}"
        );
        // and with the badges left out, the rest is as reef-view draws it
        assert_eq!(
            without_runs(parse(&drawn)),
            parse(&reference),
            "{what}\n--- dioxus\n{drawn}\n--- markup\n{reference}"
        );
    }
}

/// A box draws its queue spot, its comments waiting on Claude and its questions waiting on the
/// user as scoped badges, right to left along its top edge from past its right corner, each only
/// if it has any; a row too wide for its box draws its comment badges compact, inside the box's
/// left edge; a collapsed group counts its members' threads with its own and an open one's frame
/// only its own; and the rest draws as reef-view does
#[test]
fn a_box_draws_its_comment_badges() {
    let g = Rc::new(plan());
    let open = ViewSpec {
        expand: Expand::Keyword("all".into()),
        ..ViewSpec::default()
    };
    // x active with comments and a question, z with a question alone, and g1's members b and d
    // with threads of their own
    let queued = [("x", QueueSpot::Active)];
    let comments = [("x", 2, 1), ("z", 0, 1), ("b", 1, 0), ("d", 0, 2)];
    for (what, spec) in [
        ("collapsed", ViewSpec::default()),
        ("every group open", open),
    ] {
        let (d, _) = drawing(&g, &spec, None);
        let reference = markup::diagram(
            &*g,
            &d.scene.vis,
            &d.scene.out,
            &d.scene.sizes,
            d.dir,
            UID,
            None,
        );
        let drawn = with_badges(d.clone(), &queued, &comments);
        let found = badges(&drawn);
        // each box's badges, in the order drawn, as their scopes and values
        let on = |label: &str| -> Vec<&Found> {
            found
                .iter()
                .filter(|badge| badge.label.contains(label))
                .collect()
        };
        let said = |row: &[&Found]| -> Vec<(String, String)> {
            row.iter()
                .map(|b| (b.badge.clone(), b.value.clone()))
                .collect()
        };
        // the scope each badge writes, none for a compact one
        let scopes =
            |row: &[&Found]| -> Vec<String> { row.iter().map(|b| b.scope.clone()).collect() };
        let pairs = |row: &[(&str, &str)]| -> Vec<(String, String)> {
            row.iter()
                .map(|(scope, value)| (scope.to_string(), value.to_string()))
                .collect()
        };
        // x's three, right to left: the queue's on the corner, then comments, then questions,
        // too wide for its box whole, so the comment badges are compact and the queue's isn't
        let x = on("x does");
        assert_eq!(
            said(&x),
            pairs(&[("queue", "active"), ("comments", "2"), ("questions", "1")]),
            "{what}"
        );
        assert_eq!(
            x.iter().map(|b| b.class.as_str()).collect::<Vec<_>>(),
            [
                "reef-scoped k-queue s-active",
                "reef-scoped k-comments s-count compact",
                "reef-scoped k-questions s-count compact"
            ],
            "{what}"
        );
        assert_eq!(scopes(&x), ["queue", "", ""], "{what}");
        // and so the row stays inside the box's left edge, which is its own origin
        assert!(x[2].left >= 0.0, "{what}: {x:?}");
        assert_eq!(x[1].title, "2 comment threads wait on Claude", "{what}");
        assert_eq!(
            x[2].title, "1 thread waits on your answer to Claude",
            "{what}"
        );
        // each left of the last, apart, and the row's right end past the box's right edge
        for pair in x.windows(2) {
            assert!(pair[1].right < pair[0].left, "{what}: {pair:?}");
        }
        assert!(x[0].right > x[1].right, "{what}: {x:?}");
        // z's question alone, with no queue or comments badge, whole
        let z = on("z does");
        assert_eq!(said(&z), pairs(&[("questions", "1")]), "{what}");
        assert_eq!(scopes(&z), ["questions"], "{what}");
        // the group's members' threads show on its box collapsed, and on their own boxes open
        let (g1, b, dd) = (on("g1 does"), on("b does"), on("d does"));
        match what {
            "collapsed" => {
                assert_eq!(
                    said(&g1),
                    pairs(&[("comments", "1"), ("questions", "2")]),
                    "{what}"
                );
                // which fit its box whole
                assert_eq!(scopes(&g1), ["comments", "questions"], "{what}");
                assert!(b.is_empty() && dd.is_empty(), "{what}: {found:?}");
            }
            _ => {
                assert!(g1.is_empty(), "{what}: {g1:?}");
                assert_eq!(said(&b), pairs(&[("comments", "1")]), "{what}");
                assert_eq!(said(&dd), pairs(&[("questions", "2")]), "{what}");
            }
        }
        // and with the badges left out, the rest is as reef-view draws it
        assert_eq!(
            without_runs(parse(&drawn)),
            parse(&reference),
            "{what}\n--- dioxus\n{drawn}\n--- markup\n{reference}"
        );
    }
}

/// A crate's code as a graph that isn't a plan: modules holding fns, each fn's callers drawn as
/// arrows into it, a pill for the sections tied to it, and a tick on each fn its tests cover
struct Code {
    /// Each item's name, its kind and the module it is in
    items: Vec<(&'static str, &'static str, Option<usize>)>,
    /// Each item's own items
    children: Vec<Vec<usize>>,
    /// The items in nothing
    roots: Vec<usize>,
    /// The fns that call each item
    callers: Vec<Vec<usize>>,
    /// How many sections are tied to each item
    ties: Vec<usize>,
}

impl Code {
    /// Modules `outline` (`parse`, `items`) and `graph` (`draw`), where `items` and `draw` call
    /// `parse`, two sections are tied to `parse`, and `parse` is covered by its tests
    fn new() -> Code {
        let items = vec![
            ("outline", "mod", None),
            ("parse", "fn", Some(0)),
            ("items", "fn", Some(0)),
            ("graph", "mod", None),
            ("draw", "fn", Some(3)),
        ];
        let mut code = Code {
            children: vec![Vec::new(); items.len()],
            roots: Vec::new(),
            callers: vec![Vec::new(); items.len()],
            ties: vec![0, 2, 0, 0, 0],
            items,
        };
        // each item under its module, or as a root
        for i in 0..code.items.len() {
            match code.items[i].2 {
                Some(p) => code.children[p].push(i),
                None => code.roots.push(i),
            }
        }
        // each call under the fn it calls
        for (from, to) in [(2, 1), (4, 1)] {
            code.callers[to].push(from);
        }
        code
    }

    /// An item's pill, how many sections are tied to it and its members when it is collapsed
    ///
    /// # Arguments
    ///
    /// * `i` - The item
    /// * `deep` - Whether it is drawn collapsed
    fn pills(&self, i: usize, deep: bool) -> Vec<Pill> {
        // its own ties, and its members' if it stands in for them
        let under = if deep {
            self.descendants(i)
        } else {
            Vec::new()
        };
        let tied = self.ties[i] + under.into_iter().map(|d| self.ties[d]).sum::<usize>();
        (tied > 0)
            .then(|| Pill {
                class: "reef-code-pill k-tied".into(),
                title: format!("{tied} sections tied"),
                text: format!("ties {tied}"),
            })
            .into_iter()
            .collect()
    }
}

impl Shape for Code {
    /// How many items
    fn len(&self) -> usize {
        self.items.len()
    }

    /// The items in nothing
    fn roots(&self) -> &[usize] {
        &self.roots
    }

    /// An item's own items
    ///
    /// # Arguments
    ///
    /// * `i` - The item
    fn children(&self, i: usize) -> &[usize] {
        &self.children[i]
    }

    /// The module an item is in
    ///
    /// # Arguments
    ///
    /// * `i` - The item
    fn parent(&self, i: usize) -> Option<usize> {
        self.items[i].2
    }

    /// An item's callers, drawn solid, and nothing dashed
    ///
    /// # Arguments
    ///
    /// * `to` - The item called
    /// * `kind` - How the arrows are drawn
    fn arrows_to(&self, to: usize, kind: EdgeKind) -> &[usize] {
        match kind {
            EdgeKind::Needs => &self.callers[to],
            EdgeKind::Helps => &[],
        }
    }
}

impl Boxes for Code {
    /// An item's name
    ///
    /// # Arguments
    ///
    /// * `i` - The item
    fn id(&self, i: usize) -> &str {
        self.items[i].0
    }

    /// The item named so
    ///
    /// # Arguments
    ///
    /// * `id` - Its name
    fn index_of(&self, id: &str) -> Option<usize> {
        self.items.iter().position(|it| it.0 == id)
    }

    /// An item's name
    ///
    /// # Arguments
    ///
    /// * `i` - The item
    fn label(&self, i: usize) -> &str {
        self.items[i].0
    }

    /// An item's kind
    ///
    /// # Arguments
    ///
    /// * `i` - The item
    fn kind(&self, i: usize) -> &'static str {
        self.items[i].1
    }

    /// An item's kind's name, with no number
    ///
    /// # Arguments
    ///
    /// * `i` - The item
    fn badge(&self, i: usize) -> Option<(&'static str, Option<u32>)> {
        Some((self.items[i].1, None))
    }

    /// Every item is drawn alike
    ///
    /// # Arguments
    ///
    /// * `i` - The item
    fn state(&self, i: usize) -> &'static str {
        let _ = i;
        "s-code"
    }

    /// Whether an item is covered by its tests: `parse` alone
    ///
    /// # Arguments
    ///
    /// * `i` - The item
    fn done(&self, i: usize) -> bool {
        self.items[i].0 == "parse"
    }

    /// How many of a module's fns have sections tied to them, of how many
    ///
    /// # Arguments
    ///
    /// * `i` - The module
    fn count(&self, i: usize) -> (usize, usize) {
        let fns = self.descendants(i);
        let tied = fns.iter().filter(|&&f| self.ties[f] > 0).count();
        (tied, fns.len())
    }
}

/// A graph that isn't a plan draws in Dioxus as it does in reef-draw's markup, open, collapsed
/// and with a box selected, each box as its graph gives it (C193)
#[test]
fn a_graph_that_isnt_a_plan_draws_as_reef_view_does() {
    let code = Rc::new(Code::new());
    let open = HashSet::from([0, 3]);
    let views: Vec<(&str, HashSet<usize>, Option<&str>)> = vec![
        ("open", open.clone(), None),
        ("collapsed", HashSet::new(), None),
        ("a selected fn", open, Some("draw")),
    ];
    for (what, expanded, selected) in views {
        // laid out as the canvas lays out a plan, its pills the graph's own
        let pills = |i: usize, deep: bool| code.pills(i, deep);
        let scene = Scene::of(&*code, None, false, &expanded, &pills, Dir::TB, &measure);
        let sel = selected
            .and_then(|id| code.index_of(id))
            .and_then(|n| scene.item_of(n));
        let reference = markup::diagram(
            &*code,
            &scene.vis,
            &scene.out,
            &scene.sizes,
            Dir::TB,
            UID,
            sel,
        );
        let d = Drawing {
            graph: code.clone(),
            scene,
            rows: Vec::new(),
            inlined: Default::default(),
            marks: Default::default(),
            dir: Dir::TB,
            root: None,
            ms: 0.0,
            draws: 1,
        };
        let drawn = native(Rc::new(d), sel);
        // the view drew the graph's own kinds, pills and arrows
        assert!(
            reference.contains("reef-node s-code kind-"),
            "{what}: {reference}"
        );
        assert!(
            reference.contains("reef-code-pill k-tied"),
            "{what}: {reference}"
        );
        assert!(reference.contains("reef-edge needs"), "{what}: {reference}");
        // and Dioxus drew it alike
        let (ours, theirs) = (parse(&drawn), parse(&reference));
        assert!(ours.len() >= 3, "{what}: {drawn}");
        assert_eq!(
            ours, theirs,
            "{what}\n--- dioxus\n{drawn}\n--- markup\n{reference}"
        );
    }
}

/// A box of a code graph, as the service answers it (C194)
///
/// # Arguments
///
/// * `id` - Its id
/// * `label` - What it says
/// * `kind` - What it is
/// * `parent` - The group it is drawn in, if any
/// * `badges` - The ties naming it and those flagged
fn code_node(
    id: &str,
    label: &str,
    kind: reef_api::CodeKind,
    parent: Option<usize>,
    badges: (u32, u32),
) -> reef_api::CodeNode {
    let item = !kind.opens();
    reef_api::CodeNode {
        id: id.to_string(),
        label: label.to_string(),
        path: format!("a::{label}"),
        kind,
        parent,
        file: item.then(|| "src/lib.rs".to_string()),
        name: item.then(|| label.to_string()),
        module: item.then(|| "mod:#a".to_string()),
        items: if item { 0 } else { 3 },
        tied: badges.0,
        flagged: badges.1,
        test: label.ends_with("works"),
        signature: None,
        more: 0,
        folded: 0,
        code: None,
        lit: Vec::new(),
    }
}

/// A code graph lays out with a crate open around its modules, one of them open around its
/// items and its type a group of its members, another crate closed beside it, and an arrow
/// counting the edges it stands for drawn thicker, and Dioxus draws it as reef-draw's markup
/// does, each box badged by its ties, its flags and whether it is a test (C194, C203)
#[test]
fn the_code_graph_draws_open_crates_and_counted_arrows() {
    use reef_api::{CodeArrow, CodeGraph, CodeKind, CodeOpen, ItemKind};
    use reef_app::code_graph::CodeBoxes;
    // crate `a` open, holding module `a`, open, and `more`, closed; module `a` holds `f`,
    // flagged, `S` with its field `n`, and the test `works`; crate `b` is closed beside them
    let item = |kind| CodeKind::Item(kind);
    let nodes = vec![
        code_node("crate:#a", "a", CodeKind::Crate, None, (2, 1)),
        code_node("mod:#a", "a", CodeKind::Module, Some(0), (2, 1)),
        code_node("src/lib.rs::f", "f", item(ItemKind::Fn), Some(1), (2, 1)),
        code_node(
            "src/lib.rs::S",
            "S",
            item(ItemKind::Struct),
            Some(1),
            (0, 0),
        ),
        code_node(
            "src/lib.rs::S::n",
            "n",
            item(ItemKind::Field),
            Some(3),
            (0, 0),
        ),
        code_node(
            "src/lib.rs::tests::works",
            "works",
            item(ItemKind::Fn),
            Some(1),
            (0, 0),
        ),
        code_node("mod:#a::more", "more", CodeKind::Module, Some(0), (0, 0)),
        code_node("crate:b#b", "b", CodeKind::Crate, None, (0, 0)),
    ];
    // `works` calls `f`, `f` uses `S` and calls into `more` twice, and `b` calls `f` three times
    let arrow = |from, to, calls, count| CodeArrow {
        from,
        to,
        calls,
        count,
        lines: Vec::new(),
        label: None,
    };
    let arrows = vec![
        arrow(5, 2, true, 1),
        arrow(2, 3, false, 1),
        arrow(2, 6, true, 2),
        arrow(7, 2, true, 3),
    ];
    let graph = CodeGraph {
        commit: "c".repeat(40),
        branch: "main".to_string(),
        open: CodeOpen::default(),
        nodes,
        arrows,
        calls: None,
    };
    let code = Rc::new(CodeBoxes::new(graph));
    // laid out as the code graph is: every group open, no root and no ghosts, each arrow
    // counting its edges
    let open = HashSet::from([0, 1, 3]);
    let pills = |i: usize, deep: bool| code.pills(i, deep);
    let mut scene = Scene::of(&*code, None, false, &open, &pills, Dir::TB, &measure);
    code.count_arrows(&mut scene);
    assert_eq!(scene.vis.items.len(), 8);
    assert!(scene.vis.items.iter().all(|it| !it.ghost));
    let (b, f) = (scene.own_item(7).unwrap(), scene.own_item(2).unwrap());
    let counted = scene
        .vis
        .edges
        .iter()
        .find(|e| e.from == b && e.to == f)
        .map(|e| e.count);
    assert_eq!(counted, Some(3));
    let reference = markup::diagram(
        &*code,
        &scene.vis,
        &scene.out,
        &scene.sizes,
        Dir::TB,
        UID,
        None,
    );
    // the flagged fn's state and pills, the test's pill, the field inside its type, the open
    // crate and module as frames and the closed ones as boxes, a call drawn solid and a use
    // dashed, and the counted arrows thicker, saying how many they stand for
    for wanted in [
        r#"class="reef-node s-code flagged kind-fn""#,
        r#"class="reef-node s-code test kind-fn""#,
        r#"class="reef-group s-code kind-struct""#,
        r#"class="reef-group s-code kind-mod""#,
        r#"class="reef-group s-code kind-crate""#,
        r#"class="reef-node s-code kind-crate""#,
        r#"class="reef-node s-code kind-mod""#,
        ">ties 2</text>",
        "\u{2691} 1</text>",
        ">test</text>",
        ">3 items</text>",
        "reef-edge needs kind-from-fn kind-to-fn",
        "reef-edge helps kind-from-fn kind-to-struct",
        "reef-edge needs kind-from-crate kind-to-fn",
        "<title>3 arrows</title>",
        "<title>2 arrows</title>",
    ] {
        assert!(reference.contains(wanted), "{wanted}: {reference}");
    }
    assert!(!reference.contains("ghost"), "{reference}");
    // and Dioxus draws it alike
    let d = Drawing {
        graph: code.clone(),
        scene,
        rows: Vec::new(),
        inlined: Default::default(),
        marks: Default::default(),
        dir: Dir::TB,
        root: None,
        ms: 0.0,
        draws: 1,
    };
    let drawn = native(Rc::new(d), None);
    assert_eq!(
        parse(&drawn),
        parse(&reference),
        "--- dioxus\n{drawn}\n--- markup\n{reference}"
    );
}

/// A calls graph lays out with its start on the top layer, though a fn it calls calls back into
/// it, its fns counting their calls not drawn, its folded box and its closed crate counting the
/// fns they fold, and its maybe calls drawn dashed, and Dioxus draws it as reef-draw's markup
/// does (C208)
#[test]
fn a_calls_graph_lays_out_its_start_at_the_top() {
    use reef_api::{CallsDrawn, CodeArrow, CodeCalls, CodeGraph, CodeKind, CodeOpen, ItemKind};
    use reef_app::code_graph::CodeBoxes;
    // crate `a` holds module `a`, with the start, `g` and a box folding three fns, and module
    // `m`, with `back`, which calls the start again; crate `b` is closed, folding two
    let item = |kind| CodeKind::Item(kind);
    let mut nodes = vec![
        code_node("crate:#a", "a", CodeKind::Crate, None, (0, 0)),
        code_node("mod:#a", "a", CodeKind::Module, Some(0), (0, 0)),
        code_node(
            "src/lib.rs::start",
            "start",
            item(ItemKind::Fn),
            Some(1),
            (0, 0),
        ),
        code_node("src/lib.rs::g", "g", item(ItemKind::Fn), Some(1), (0, 0)),
        code_node(
            "folded:mod:#a",
            "3 folded",
            CodeKind::Module,
            Some(1),
            (0, 0),
        ),
        code_node("mod:#a::m", "m", CodeKind::Module, Some(0), (0, 0)),
        code_node(
            "src/m.rs::back",
            "back",
            item(ItemKind::Fn),
            Some(5),
            (0, 0),
        ),
        code_node("crate:b#b", "b", CodeKind::Crate, None, (0, 0)),
    ];
    nodes[3].more = 2;
    nodes[4].module = Some("mod:#a".to_string());
    nodes[4].folded = 3;
    nodes[7].folded = 2;
    for node in nodes.iter_mut().filter(|node| node.kind.opens()) {
        node.items = 0;
    }
    // the start calls `g` and `back`, `back` calls it again, `g` calls into what is folded and
    // may call into `b`
    let arrow = |from, to, calls| CodeArrow {
        from,
        to,
        calls,
        count: 1,
        lines: Vec::new(),
        label: None,
    };
    let arrows = vec![
        arrow(2, 3, true),
        arrow(2, 6, true),
        arrow(3, 4, true),
        arrow(3, 7, false),
        arrow(6, 2, true),
    ];
    let mut asked = CodeCalls::new("src/lib.rs::start");
    asked.maybe = true;
    let graph = CodeGraph {
        commit: "c".repeat(40),
        branch: "main".to_string(),
        open: CodeOpen::default(),
        nodes,
        arrows,
        calls: Some(CallsDrawn {
            asked,
            reached: 7,
            folded: 5,
        }),
    };
    let code = Rc::new(CodeBoxes::new(graph));
    // laid out as the code graph is: every group open, no root and no ghosts
    let open: HashSet<usize> = (0..code.len()).filter(|&i| code.is_group(i)).collect();
    let pills = |i: usize, deep: bool| code.pills(i, deep);
    let mut scene = Scene::of(&*code, None, false, &open, &pills, Dir::TB, &measure);
    code.count_arrows(&mut scene);
    // the start sits above every other fn
    let top = |node: usize| scene.out.rects[scene.own_item(node).unwrap()].y;
    for other in [3, 6] {
        assert!(top(2) < top(other), "{} against {}", top(2), top(other));
    }
    let reference = markup::diagram(
        &*code,
        &scene.vis,
        &scene.out,
        &scene.sizes,
        Dir::TB,
        UID,
        None,
    );
    // the start and the folded box stand out, `g` counts its calls not drawn, the closed crate
    // the fns it folds and no items, and the maybe call is dashed
    for wanted in [
        r#"class="reef-node s-code start kind-fn""#,
        r#"class="reef-node s-code folded kind-mod""#,
        r#"class="reef-code-pill k-calls""#,
        ">+2 calls</text>",
        r#"class="reef-code-pill k-folded""#,
        ">2 folded</text>",
        "reef-edge needs kind-from-fn kind-to-fn",
        "reef-edge helps kind-from-fn kind-to-crate",
    ] {
        assert!(reference.contains(wanted), "{wanted}: {reference}");
    }
    assert!(!reference.contains("items</text>"), "{reference}");
    // the folded box says what it folds itself, with no pill, so the crate's is the one
    assert_eq!(reference.matches("k-folded").count(), 1, "{reference}");
    // and Dioxus draws it alike
    let d = Drawing {
        graph: code.clone(),
        scene,
        rows: Vec::new(),
        inlined: Default::default(),
        marks: Default::default(),
        dir: Dir::TB,
        root: None,
        ms: 0.0,
        draws: 1,
    };
    let drawn = native(Rc::new(d), None);
    assert_eq!(
        parse(&drawn),
        parse(&reference),
        "--- dioxus\n{drawn}\n--- markup\n{reference}"
    );
}

/// A drawing's trees with each box's rows taken out of it, and the rows taken, by the box's
/// item
///
/// # Arguments
///
/// * `trees` - The drawing's trees, a box a `g` of its own at the top
fn without_rows(trees: Vec<Tree>) -> (Vec<Tree>, Vec<(String, Tree)>) {
    let mut taken = Vec::new();
    let kept = trees
        .into_iter()
        .map(|tree| match tree {
            // a box's rows are a `g.reef-rows` among its children
            Tree::El(name, attrs, kids) if name == "g" && attrs.contains_key("data-item") => {
                let item = attrs["data-item"].clone();
                let mut rest = Vec::with_capacity(kids.len());
                for kid in kids {
                    match &kid {
                        Tree::El(kid_name, kid_attrs, _)
                            if kid_name == "g"
                                && kid_attrs.get("class").map(String::as_str)
                                    == Some("reef-rows") =>
                        {
                            taken.push((item.clone(), kid));
                        }
                        _ => rest.push(kid),
                    }
                }
                Tree::El(name, attrs, rest)
            }
            tree => tree,
        })
        .collect();
    (kept, taken)
}

/// A fn's box lists its params and its return type under its pills, each row cut to fit with
/// its whole text as its tooltip, and an async fn is marked by a pill: Dioxus draws the rows as
/// reef-draw's `rows_svg` does, and the rest of the graph as its markup does (C205)
#[test]
fn the_code_graph_draws_signatures_as_reef_draw_does() {
    use reef_api::{CodeArrow, CodeGraph, CodeKind, CodeOpen, ItemKind, Param, Signature};
    use reef_app::code_graph::CodeBoxes;
    // crate `a` open around module `a`, which holds `fetch`, async, `merge`, whose param's type
    // is long, and `S`, whose method `get` takes `&self`
    let long = "HashMap<String, BTreeMap<u64, Vec<(String, Option<u32>)>>>";
    let item = |kind| CodeKind::Item(kind);
    let mut fetch = code_node(
        "src/lib.rs::fetch",
        "fetch",
        item(ItemKind::Fn),
        Some(1),
        (1, 0),
    );
    fetch.signature = Some(Signature {
        is_async: true,
        params: vec![
            Param::new("url", Some("&str")),
            Param::new("tries", Some("u32")),
        ],
        returns: Some("Result<Vec<u8>, String>".to_string()),
        ..Signature::default()
    });
    let mut merge = code_node(
        "src/lib.rs::merge",
        "merge",
        item(ItemKind::Fn),
        Some(1),
        (0, 0),
    );
    merge.signature = Some(Signature {
        params: vec![Param::new("mut into", Some(long))],
        ..Signature::default()
    });
    let mut get = code_node(
        "src/lib.rs::S::get",
        "get",
        item(ItemKind::Fn),
        Some(4),
        (0, 0),
    );
    get.signature = Some(Signature {
        params: vec![Param::new("&self", None)],
        returns: Some("u8".to_string()),
        ..Signature::default()
    });
    let nodes = vec![
        code_node("crate:#a", "a", CodeKind::Crate, None, (1, 0)),
        code_node("mod:#a", "a", CodeKind::Module, Some(0), (1, 0)),
        fetch,
        merge,
        code_node(
            "src/lib.rs::S",
            "S",
            item(ItemKind::Struct),
            Some(1),
            (0, 0),
        ),
        get,
    ];
    // `fetch` calls `merge` and `get`
    let arrows = vec![
        CodeArrow {
            from: 2,
            to: 3,
            calls: true,
            count: 1,
            lines: Vec::new(),
            label: None,
        },
        CodeArrow {
            from: 2,
            to: 5,
            calls: true,
            count: 1,
            lines: Vec::new(),
            label: None,
        },
    ];
    let graph = CodeGraph {
        commit: "c".repeat(40),
        branch: "main".to_string(),
        open: CodeOpen::default(),
        nodes,
        arrows,
        calls: None,
    };
    let code = Rc::new(CodeBoxes::new(graph));
    // laid out as the code graph is with signatures shown, every group open
    let open = HashSet::from([0, 1, 4]);
    let pills = |i: usize, deep: bool| code.pills(i, deep);
    let (mut scene, rows) = Scene::with_rows(&*code, None, false, &open, &pills, Dir::TB, &measure);
    code.count_arrows(&mut scene);
    let at = |node: usize| scene.own_item(node).unwrap();
    let wholes =
        |i: usize| -> Vec<String> { rows[i].lines.iter().map(|l| l.whole.clone()).collect() };
    // `fetch` lists each param and its return type, and is marked async before its ties
    assert_eq!(
        wholes(at(2)),
        [
            "url: &str",
            "tries: u32",
            "\u{2192} Result<Vec<u8>, String>"
        ]
    );
    let marked: Vec<&str> = scene.sizes[at(2)]
        .pills
        .iter()
        .map(|(pill, _)| pill.text.as_str())
        .collect();
    assert_eq!(marked, ["async", "ties 1"]);
    // `merge`'s long type is cut to fit, its whole kept for its tooltip
    let cut = &rows[at(3)].lines[0];
    assert_eq!(cut.name, "mut into: ");
    assert!(cut.value.ends_with('\u{2026}'), "{cut:?}");
    assert_eq!(cut.whole, format!("mut into: {long}"));
    // `get` lists its `&self` alone, then what it returns
    assert_eq!(wholes(at(5)), ["&self", "\u{2192} u8"]);
    // the crate, the module and the struct list none
    for node in [0, 1, 4] {
        assert!(rows[at(node)].is_empty(), "{node}: {:?}", rows[at(node)]);
    }
    let reference = markup::diagram(
        &*code,
        &scene.vis,
        &scene.out,
        &scene.sizes,
        Dir::TB,
        UID,
        None,
    );
    assert!(
        reference.contains(r#"<g class="reef-code-pill k-async"><title>An async fn</title>"#),
        "{reference}"
    );
    // each box's rows as reef-draw draws them, inside its box
    let listed: Vec<(String, Tree)> = (0..scene.vis.items.len())
        .filter(|&i| !rows[i].is_empty())
        .map(|i| {
            let mut svg = parse(&markup::rows_svg(&rows[i], scene.out.rects[i].w));
            assert_eq!(svg.len(), 1, "{i}");
            (i.to_string(), svg.remove(0))
        })
        .collect();
    assert_eq!(listed.len(), 3);
    // and Dioxus draws them alike, and the rest as the markup does
    let d = Drawing {
        graph: code.clone(),
        scene,
        rows,
        inlined: Default::default(),
        marks: Default::default(),
        dir: Dir::TB,
        root: None,
        ms: 0.0,
        draws: 1,
    };
    let drawn = native(Rc::new(d), None);
    let (ours, our_rows) = without_rows(parse(&drawn));
    assert_eq!(our_rows, listed, "--- dioxus\n{drawn}");
    assert_eq!(
        ours,
        parse(&reference),
        "--- dioxus\n{drawn}\n--- markup\n{reference}"
    );
}

/// The trees drawn with what reef-draw's markup draws none of taken out: the rest, each box's
/// code by its item, and each arrow's line by the arrow's index (C209)
type WithoutCode = (Vec<Tree>, Vec<(String, Tree)>, Vec<(String, String)>);

/// The trees drawn with each box's code taken out, by its item, and each arrow's line taken
/// off it, by the arrow's index, which reef-draw's markup draws none of (C209)
///
/// # Arguments
///
/// * `trees` - The trees drawn
fn without_code(trees: Vec<Tree>) -> WithoutCode {
    let (mut taken, mut lines) = (Vec::new(), Vec::new());
    let kept = trees
        .into_iter()
        .map(|tree| match tree {
            // a box's code is a `g.reef-code` among its children
            Tree::El(name, attrs, kids) if name == "g" && attrs.contains_key("data-item") => {
                let item = attrs["data-item"].clone();
                let mut rest = Vec::with_capacity(kids.len());
                for kid in kids {
                    match &kid {
                        Tree::El(kid_name, kid_attrs, _)
                            if kid_name == "g"
                                && kid_attrs.get("class").map(String::as_str)
                                    == Some("reef-code") =>
                        {
                            taken.push((item.clone(), kid));
                        }
                        _ => rest.push(kid),
                    }
                }
                Tree::El(name, attrs, rest)
            }
            // and an arrow's line is its `data-line`
            Tree::El(name, mut attrs, kids) if name == "path" => {
                if let Some(line) = attrs.remove("data-line") {
                    lines.push((attrs["data-edge"].clone(), line));
                }
                Tree::El(name, attrs, kids)
            }
            tree => tree,
        })
        .collect();
    (kept, taken, lines)
}

/// With code inlined, a fn's box draws its source under its pills, each line numbered as its
/// file numbers it and coloured by its kinds, and its two calls to one fn on two lines draw two
/// arrows, each saying its line: Dioxus draws the code as reef-draw's `code_svg` does, and the
/// rest of the graph as its markup does (C209)
#[test]
fn the_code_graph_draws_code_as_reef_draw_does() {
    use reef_api::{CodeArrow, CodeGraph, CodeKind, CodeLines, CodeOpen, CodeRun, Hl, ItemKind};
    use reef_app::code_graph::CodeBoxes;
    // crate `a` open around module `a`, which holds `start`, lines 1 to 5 of its file, calling
    // `helper` on lines 3 and 4, and `helper`, lines 7 to 9, declared on its second
    let item = |kind| CodeKind::Item(kind);
    let run = |kind: Option<Hl>, text: &str| CodeRun(kind, text.to_string());
    let mut start = code_node(
        "src/lib.rs::start",
        "start",
        item(ItemKind::Fn),
        Some(1),
        (0, 0),
    );
    start.code = Some(CodeLines {
        first: 1,
        head: 1,
        lines: vec![
            vec![run(Some(Hl::Comment), "/// Starts it, if a < b && \"c\"")],
            vec![
                run(Some(Hl::Keyword), "fn"),
                run(None, " "),
                run(Some(Hl::Title), "start"),
                run(None, "() {"),
            ],
            vec![
                run(None, "    helper("),
                run(Some(Hl::String), "\"one\""),
                run(None, ");"),
            ],
            vec![
                run(None, "    helper("),
                run(Some(Hl::String), "\"two\""),
                run(None, ");"),
            ],
            vec![run(None, "}")],
        ],
    });
    let mut helper = code_node(
        "src/lib.rs::helper",
        "helper",
        item(ItemKind::Fn),
        Some(1),
        (0, 0),
    );
    helper.code = Some(CodeLines {
        first: 7,
        head: 1,
        lines: vec![
            vec![run(Some(Hl::Comment), "/// Helps")],
            vec![
                run(Some(Hl::Keyword), "fn"),
                run(None, " helper(_: &str) {}"),
            ],
            Vec::new(),
        ],
    });
    let nodes = vec![
        code_node("crate:#a", "a", CodeKind::Crate, None, (0, 0)),
        code_node("mod:#a", "a", CodeKind::Module, Some(0), (0, 0)),
        start,
        helper,
    ];
    let arrows = vec![CodeArrow {
        from: 2,
        to: 3,
        calls: true,
        count: 2,
        lines: vec![3, 4],
        label: None,
    }];
    let graph = CodeGraph {
        commit: "c".repeat(40),
        branch: "main".to_string(),
        open: CodeOpen::default(),
        nodes,
        arrows,
        calls: None,
    };
    let code = Rc::new(CodeBoxes::new(graph));
    // laid out as the code graph is with code inlined, every group open, each arrow from a
    // line counting the calls on it
    let open = HashSet::from([0, 1]);
    let pills = |i: usize, deep: bool| code.pills(i, deep);
    let (mut scene, rows, inlined) =
        Scene::with_code(&*code, None, false, &open, &pills, Dir::TB, &measure, true);
    code.count_arrows(&mut scene);
    for (edge, line) in scene.vis.edges.iter_mut().zip(&inlined.lines) {
        if let Some((_, calls)) = line {
            edge.count = *calls;
        }
    }
    let at = |node: usize| scene.own_item(node).unwrap();
    // `start`'s two calls are two arrows, from lines 3 and 4, each one call
    assert_eq!(inlined.lines, [Some((3, 1)), Some((4, 1))]);
    assert!(
        scene
            .vis
            .edges
            .iter()
            .all(|e| e.count == 1 && e.from == at(2) && e.to == at(3))
    );
    // both fns draw their code, numbered from their first lines, in place of their rows
    let numbers =
        |i: usize| -> Vec<u32> { inlined.code[i].lines.iter().map(|l| l.number).collect() };
    assert_eq!(numbers(at(2)), [1, 2, 3, 4, 5]);
    assert_eq!(numbers(at(3)), [7, 8, 9]);
    assert!(rows.iter().all(|r| r.is_empty()));
    assert_eq!(
        inlined.code[at(2)].lines[1].runs[0],
        ("k-keyword".to_string(), "fn".to_string())
    );
    assert_eq!(
        inlined.code[at(2)].lines[1].runs[1],
        ("k-plain".to_string(), " ".to_string())
    );
    let reference = markup::diagram(
        &*code,
        &scene.vis,
        &scene.out,
        &scene.sizes,
        Dir::TB,
        UID,
        None,
    );
    // each box's code as reef-draw draws it, inside its box
    let listed: Vec<(String, Tree)> = (0..scene.vis.items.len())
        .filter(|&i| !inlined.code[i].is_empty())
        .map(|i| {
            let mut svg = parse(&markup::code_svg(&inlined.code[i], scene.out.rects[i].w));
            assert_eq!(svg.len(), 1, "{i}");
            (i.to_string(), svg.remove(0))
        })
        .collect();
    assert_eq!(listed.len(), 2);
    // and Dioxus draws it alike, each arrow saying its line, and the rest as the markup does
    let d = Drawing {
        graph: code.clone(),
        scene,
        rows,
        inlined,
        marks: Default::default(),
        dir: Dir::TB,
        root: None,
        ms: 0.0,
        draws: 1,
    };
    let drawn = native(Rc::new(d), None);
    let (ours, our_code, our_lines) = without_code(parse(&drawn));
    assert_eq!(our_code, listed, "--- dioxus\n{drawn}");
    assert_eq!(
        our_lines,
        [
            ("0".to_string(), "3".to_string()),
            ("1".to_string(), "4".to_string())
        ],
        "--- dioxus\n{drawn}"
    );
    assert_eq!(
        ours,
        parse(&reference),
        "--- dioxus\n{drawn}\n--- markup\n{reference}"
    );
}

/// A value's graph names each arrow by what the value becomes where it ends, drawn over the
/// boxes at the middle of its route, and with code inlined lights each line reading the value,
/// a band behind it; no other graph marks anything (C210)
#[test]
fn a_values_graph_names_its_arrows_and_lights_its_lines() {
    use reef_api::{
        CallsDrawn, CodeArrow, CodeCalls, CodeGraph, CodeKind, CodeLines, CodeOpen, CodeRun,
        ItemKind,
    };
    use reef_app::code_graph::CodeBoxes;
    // `start` passes its `x` to `helper` on line 2, where it becomes `n`, read on line 8
    let item = |kind| CodeKind::Item(kind);
    let run = |text: &str| CodeRun(None, text.to_string());
    let mut start = code_node(
        "src/lib.rs::start",
        "start",
        item(ItemKind::Fn),
        Some(1),
        (0, 0),
    );
    start.code = Some(CodeLines {
        first: 1,
        head: 0,
        lines: vec![
            vec![run("fn start(x: u32) {")],
            vec![run("    helper(x);")],
            vec![run("}")],
        ],
    });
    start.lit = vec![2];
    let mut helper = code_node(
        "src/lib.rs::helper",
        "helper",
        item(ItemKind::Fn),
        Some(1),
        (0, 0),
    );
    helper.code = Some(CodeLines {
        first: 7,
        head: 0,
        lines: vec![
            vec![run("fn helper(n: u32) {")],
            vec![run("    keep(n);")],
            vec![run("}")],
        ],
    });
    helper.lit = vec![8];
    let nodes = vec![
        code_node("crate:#a", "a", CodeKind::Crate, None, (0, 0)),
        code_node("mod:#a", "a", CodeKind::Module, Some(0), (0, 0)),
        start,
        helper,
    ];
    let arrows = vec![CodeArrow {
        from: 2,
        to: 3,
        calls: true,
        count: 1,
        lines: vec![2],
        label: Some("n".to_string()),
    }];
    let graph = |value: Option<&str>| CodeGraph {
        commit: "c".repeat(40),
        branch: "main".to_string(),
        open: CodeOpen::default(),
        nodes: nodes.clone(),
        arrows: arrows.clone(),
        calls: Some(CallsDrawn {
            asked: CodeCalls {
                value: value.map(str::to_string),
                ..CodeCalls::new("src/lib.rs::start")
            },
            reached: 1,
            folded: 0,
        }),
    };
    // laid out with code inlined, as a value's graph is drawn with it
    let drawn = |value: Option<&str>| {
        let code = Rc::new(CodeBoxes::new(graph(value)));
        let open = HashSet::from([0, 1]);
        let pills = |i: usize, deep: bool| code.pills(i, deep);
        let (scene, rows, inlined) =
            Scene::with_code(&*code, None, false, &open, &pills, Dir::TB, &measure, true);
        let marks = code.marks(&scene.vis);
        let d = Drawing {
            graph: code.clone(),
            scene,
            rows,
            inlined,
            marks,
            dir: Dir::TB,
            root: None,
            ms: 0.0,
            draws: 1,
        };
        native(Rc::new(d), None)
    };
    let valued = drawn(Some("x"));
    // its arrow named `n`, and `start`'s line 2 and `helper`'s line 8 lit, a band behind each
    let labels: Vec<String> = valued
        .match_indices("class=\"reef-edge-label\"")
        .map(|(at, _)| {
            let text = &valued[at..];
            let open = text.find('>').unwrap() + 1;
            let close = text.find("</text>").unwrap();
            text[open..close].to_string()
        })
        .collect();
    assert_eq!(labels, ["n"], "{valued}");
    for line in [2, 8] {
        assert!(
            valued.contains(&format!(
                "class=\"reef-code-line lit\" data-line=\"{line}\""
            )),
            "line {line} lit in {valued}"
        );
        assert!(
            valued.contains(&format!("class=\"reef-code-lit\" data-line=\"{line}\"")),
            "line {line}'s band in {valued}"
        );
    }
    assert!(!valued.contains("class=\"reef-code-line lit\" data-line=\"1\""));
    // a fn's calls graph, following no value, marks nothing
    let calls = drawn(None);
    assert!(!calls.contains("reef-edge-label"), "{calls}");
    assert!(!calls.contains("reef-code-lit"), "{calls}");
}
