//! The canvas's diagram draws what reef-view draws
//!
//! For one plan and each kind of view (collapsed, expanded, a root, a focus with its faded
//! neighbours, arrows left to right, a selection), the Dioxus `Diagram` is rendered natively and
//! compared with reef-draw's markup for the same scene, which reef-view writes into the page.
//! Both are parsed, so the comparison is of elements, attributes and text, not of how each
//! escapes or closes its tags. A live test run's bar on a box is the app's own, and the rest of
//! a diagram that draws one still draws as reef-view does.

use dioxus::prelude::*;
use reef_api::RunState;
use reef_app::canvas::{Diagram, Drawing, Shown, use_hits};
use reef_app::test_runs::{BoxRun, BoxRuns};
use reef_draw::{Filter, Scene, markup};
use reef_layout::Dir;
use reef_model::{Criterion, Direction, Expand, Graph, Kind, Met, Node, Status, ViewSpec};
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

/// A plan with most of what a diagram draws: a group in a group, needs and helps, several
/// arrows into one collapsed group, an optional node, done work, and criteria
fn plan() -> Graph {
    let mut a = node("a", Some("g1"), &[]);
    a.status = Some(Status::Done);
    a.acceptance = vec![criterion(Kind::Unit, true), criterion(Kind::Feature, false)];
    let mut b = node("b", Some("g1"), &["a"]);
    b.optional = true;
    b.helps = vec!["d".into()];
    let mut d = node("d", Some("g2"), &["a"]);
    d.acceptance = vec![criterion(Kind::Integration, true)];
    let nodes = vec![
        node("g1", None, &[]),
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
        dir,
        root,
        ms: 0.0,
        draws: 1,
    };
    (Rc::new(d), sel)
}

/// Props for the harness: the drawing, the selection and the live runs on its nodes
#[derive(Props, Clone)]
struct HarnessProps {
    /// What to draw
    d: Rc<Drawing>,
    /// The selected item
    sel: Option<usize>,
    /// The live test run on each node, by its id, as a plan's page provides them
    runs: HashMap<String, BoxRun>,
}

impl PartialEq for HarnessProps {
    /// The same drawing, selection and runs
    fn eq(&self, other: &Self) -> bool {
        Rc::ptr_eq(&self.d, &other.d) && self.sel == other.sel && self.runs == other.runs
    }
}

/// Draws the diagram as the canvas does, with nothing under the pointer
///
/// # Arguments
///
/// * `props` - The drawing, the selection and the runs
#[allow(non_snake_case)]
fn Harness(props: HarnessProps) -> Element {
    // the runs as a plan's page shares them, none for a view with no run
    let runs = use_signal(|| props.runs.clone());
    use_context_provider(|| BoxRuns(runs.into()));
    let d = props.d.clone();
    let shown = use_memo(move || Some(Shown(d.clone())));
    let at = props.sel;
    let sel = use_memo(move || at);
    let lit = use_memo(|| None::<HashSet<usize>>);
    let hits = use_hits();
    rsx! {
        Diagram { shown, sel, lit, uid: UID.to_string(), hits }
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
    let mut dom = VirtualDom::new_with_props(Harness, HarnessProps { d, sel, runs });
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
            &g,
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
            &g,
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

/// The trees with each test run's bar left out, which reef-view never draws
///
/// # Arguments
///
/// * `trees` - The trees
fn without_runs(trees: Vec<Tree>) -> Vec<Tree> {
    trees
        .into_iter()
        .filter(|tree| {
            !matches!(tree, Tree::El(name, attrs, _) if name == "g"
                && attrs.get("class").is_some_and(|class| is_run_bar(class)))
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
        &g,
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
