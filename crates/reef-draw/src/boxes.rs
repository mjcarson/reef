//! What a view draws each box of a graph with (C193): its id, label, kind, state and count,
//! from any graph that implements [`Boxes`], the plan among them
//!
//! [`Scene::of`](crate::Scene::of) lays out any such graph, [`markup::diagram`](crate::markup::diagram)
//! and the app's `Diagram` draw it, and [`search`](crate::search) finds its boxes, so a graph
//! that isn't a plan, such as C194's code graph, is drawn with the plan's layout, camera, groups
//! and search. A box's pills come apart from its graph, as a closure, since a view may filter
//! them, as the plan's acceptance filter does.

use crate::markup::status_class;
use reef_model::{Graph, Shape, Status, Visible};

/// A pill a box shows in the row under its label, as its graph gives it, before it is measured
#[derive(Debug, Clone, PartialEq)]
pub struct Pill {
    /// Its whole class, such as `reef-acc-pill k-unit full`
    pub class: String,
    /// Its tooltip
    pub title: String,
    /// Its text
    pub text: String,
}

/// A graph whose boxes give their own id, label, kind and state, which a view lays out and draws
pub trait Boxes: Shape {
    /// A box's id, which a search matches and the app's badges are keyed by
    ///
    /// # Arguments
    ///
    /// * `i` - The box
    fn id(&self, i: usize) -> &str;

    /// The box with an id, if there is one
    ///
    /// # Arguments
    ///
    /// * `id` - Its id
    fn index_of(&self, id: &str) -> Option<usize>;

    /// A box's label, wrapped to fit its box, or an open group's title
    ///
    /// # Arguments
    ///
    /// * `i` - The box
    fn label(&self, i: usize) -> &str;

    /// A box's label as a text list names it, which a search matches too
    ///
    /// # Arguments
    ///
    /// * `i` - The box
    fn listed(&self, i: usize) -> String {
        self.label(i).to_string()
    }

    /// The key a box's kind is named by in its `kind-<key>` class, which mutes it with its kind
    ///
    /// # Arguments
    ///
    /// * `i` - The box
    fn kind(&self, i: usize) -> &'static str;

    /// A box's kind as its badge draws it, its name and its number if it has one, or `None` for
    /// a box with no badge
    ///
    /// # Arguments
    ///
    /// * `i` - The box
    fn badge(&self, i: usize) -> Option<(&'static str, Option<u32>)>;

    /// The class a box's state draws it with, such as a plan node's `s-ready`
    ///
    /// # Arguments
    ///
    /// * `i` - The box
    fn state(&self, i: usize) -> &'static str;

    /// Whether a box is drawn as optional
    ///
    /// # Arguments
    ///
    /// * `i` - The box
    fn optional(&self, i: usize) -> bool {
        let _ = i;
        false
    }

    /// Whether a box is ticked as done
    ///
    /// # Arguments
    ///
    /// * `i` - The box
    fn done(&self, i: usize) -> bool {
        let _ = i;
        false
    }

    /// What a group counts, as a collapsed group's bar and an open group's frame show it: how
    /// many of what it holds are done, and of how many
    ///
    /// # Arguments
    ///
    /// * `i` - The group
    fn count(&self, i: usize) -> (usize, usize);

    /// The rows a box lists under its pills, such as a fn's params and return type, or none,
    /// as a plan's boxes have (C205)
    ///
    /// Only [`Scene::with_rows`](crate::Scene::with_rows) sizes and places them, so a view laid
    /// out with [`Scene::of`](crate::Scene::of) draws its boxes as it always has.
    ///
    /// # Arguments
    ///
    /// * `i` - The box
    fn rows(&self, i: usize) -> Vec<Row> {
        let _ = i;
        Vec::new()
    }

    /// The code a box draws inlined under its pills, such as a fn's source, or none, as a
    /// plan's boxes have (C209)
    ///
    /// Only [`Scene::with_code`](crate::Scene::with_code) sizes and places it, so a view laid
    /// out any other way draws its boxes as it always has.
    ///
    /// # Arguments
    ///
    /// * `i` - The box
    fn code(&self, i: usize) -> Option<Code> {
        let _ = i;
        None
    }

    /// The lines of its box's code each arrow a view shows leaves from, by the arrow's index
    /// among the view's, in order, a line twice for two calls on it, or none for an arrow that
    /// leaves its box as a whole, as each of a plan's does (C209)
    ///
    /// # Arguments
    ///
    /// * `vis` - What the view shows
    fn call_lines(&self, vis: &Visible) -> Vec<Vec<u32>> {
        vec![Vec::new(); vis.edges.len()]
    }
}

/// The plan's boxes: each node's id, title, kind and status
impl Boxes for Graph {
    /// The node's id
    ///
    /// # Arguments
    ///
    /// * `i` - The node
    fn id(&self, i: usize) -> &str {
        &self.node(i).id
    }

    /// The node with an id
    ///
    /// # Arguments
    ///
    /// * `id` - Its id
    fn index_of(&self, id: &str) -> Option<usize> {
        Graph::index_of(self, id)
    }

    /// The node's title
    ///
    /// # Arguments
    ///
    /// * `i` - The node
    fn label(&self, i: usize) -> &str {
        &self.node(i).title
    }

    /// The node's title after its kind's tag, as a text list prints it (`Feature 138 …`)
    ///
    /// # Arguments
    ///
    /// * `i` - The node
    fn listed(&self, i: usize) -> String {
        let n = self.node(i);
        n.kind.listed(&n.title)
    }

    /// The node's kind, `generic` for an untyped node
    ///
    /// # Arguments
    ///
    /// * `i` - The node
    fn kind(&self, i: usize) -> &'static str {
        self.node(i).kind.as_str()
    }

    /// The node's kind's name and number, or `None` for a generic node, which draws no badge
    ///
    /// # Arguments
    ///
    /// * `i` - The node
    fn badge(&self, i: usize) -> Option<(&'static str, Option<u32>)> {
        let kind = &self.node(i).kind;
        // a generic node is drawn with no badge
        (!kind.is_generic()).then(|| (kind.label(), kind.number()))
    }

    /// The node's status, ready counted as a status of its own
    ///
    /// # Arguments
    ///
    /// * `i` - The node
    fn state(&self, i: usize) -> &'static str {
        status_class(self, i)
    }

    /// Whether the node is optional
    ///
    /// # Arguments
    ///
    /// * `i` - The node
    fn optional(&self, i: usize) -> bool {
        self.node(i).optional
    }

    /// Whether the node is marked done, or is a group whose members add up to done
    ///
    /// A box is collapsed exactly when it is a group, so a collapsed group is ticked by what its
    /// members add up to, as it always was.
    ///
    /// # Arguments
    ///
    /// * `i` - The node
    fn done(&self, i: usize) -> bool {
        self.node(i).status == Some(Status::Done)
            || (self.is_group(i) && self.status(i) == Status::Done)
    }

    /// The work done under a node, and how much there is
    ///
    /// # Arguments
    ///
    /// * `i` - The node
    fn count(&self, i: usize) -> (usize, usize) {
        self.progress(i)
    }
}

/// A row a box lists under its pills, as its graph gives it, before it is cut to fit: a name
/// and what it says of it, such as a fn's param and its type (C205)
#[derive(Debug, Clone, PartialEq)]
pub struct Row {
    /// Its class beside `reef-row`, such as `k-param` or `k-returns`
    pub class: String,
    /// What it names, drawn first, such as `path: ` or `→ `
    pub name: String,
    /// What it says of it, drawn after, such as `&Path`, or nothing
    pub value: String,
}

/// The code a box draws inlined, as its graph gives it, before it is cut to fit: its lines,
/// numbered as its file numbers them, each as runs of text with the class each is coloured by
/// (C209)
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Code {
    /// The number its file gives its first line
    pub first: u32,
    /// Which of its lines declares it, from 0, which arrows into its box enter at
    pub head: u32,
    /// Its lines, each as its runs: the class a run is coloured by, such as `k-keyword`, and
    /// its text
    pub lines: Vec<Vec<(String, String)>>,
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::markup::{self, KindBadge};
    use crate::{Scene, search};
    use reef_layout::{Dir, Rect};
    use reef_model::EdgeKind;
    use std::collections::HashSet;

    /// A crate's code as a graph: modules holding fns, each fn's callers drawn as arrows into it,
    /// and the sections tied to each fn as its pills
    struct Code {
        /// Each item's name
        names: Vec<&'static str>,
        /// Each item's kind: `crate`, `mod` or `fn`
        kinds: Vec<&'static str>,
        /// The module or crate each item is in
        parent: Vec<Option<usize>>,
        /// Each item's own items
        children: Vec<Vec<usize>>,
        /// The items in nothing
        roots: Vec<usize>,
        /// The fns that call each item
        callers: Vec<Vec<usize>>,
        /// How many sections are tied to each item
        ties: Vec<usize>,
        /// The rows each item lists under its pills, such as a fn's params (C205)
        rows: Vec<Vec<Row>>,
        /// The code each item draws inlined, such as a fn's source (C209)
        code: Vec<Option<super::Code>>,
        /// The lines of its caller's code each call is written on, by the caller and the
        /// callee (C209)
        call_lines: std::collections::HashMap<(usize, usize), Vec<u32>>,
    }

    impl Code {
        /// A crate `reef` holding `outline` (`parse`, `items`) and `graph` (`draw`, `layout`),
        /// where `items` and `draw` call `parse`, `draw` calls `layout` and `layout` calls
        /// `items`, and two sections are tied to `parse` and one to `draw`
        fn new() -> Code {
            // each item: its name, its kind and its parent
            let items: [(&str, &str, Option<usize>); 7] = [
                ("reef", "crate", None),
                ("outline", "mod", Some(0)),
                ("parse", "fn", Some(1)),
                ("items", "fn", Some(1)),
                ("graph", "mod", Some(0)),
                ("draw", "fn", Some(4)),
                ("layout", "fn", Some(4)),
            ];
            // each call, from its caller to the fn it calls
            let calls = [(3, 2), (5, 2), (5, 6), (6, 3)];
            let mut code = Code {
                names: items.iter().map(|it| it.0).collect(),
                kinds: items.iter().map(|it| it.1).collect(),
                parent: items.iter().map(|it| it.2).collect(),
                children: vec![Vec::new(); items.len()],
                roots: Vec::new(),
                callers: vec![Vec::new(); items.len()],
                ties: vec![0, 0, 2, 0, 0, 1, 0],
                rows: vec![Vec::new(); items.len()],
                code: vec![None; items.len()],
                call_lines: std::collections::HashMap::new(),
            };
            // index each item under its parent, or as a root
            for (i, it) in items.iter().enumerate() {
                match it.2 {
                    Some(p) => code.children[p].push(i),
                    None => code.roots.push(i),
                }
            }
            // and each call under the fn it calls
            for (from, to) in calls {
                code.callers[to].push(from);
            }
            code
        }

        /// The item named so
        ///
        /// # Arguments
        ///
        /// * `name` - Its name
        fn at(&self, name: &str) -> usize {
            self.names.iter().position(|n| *n == name).unwrap()
        }

        /// The sections tied to an item, and to every item under it when it is drawn collapsed
        ///
        /// # Arguments
        ///
        /// * `i` - The item
        /// * `deep` - Whether its members' count too
        fn tied(&self, i: usize, deep: bool) -> usize {
            let under = if deep {
                self.descendants(i)
            } else {
                Vec::new()
            };
            self.ties[i] + under.into_iter().map(|d| self.ties[d]).sum::<usize>()
        }

        /// An item's pill: how many sections are tied to it, if any
        ///
        /// # Arguments
        ///
        /// * `i` - The item
        /// * `deep` - Whether it is drawn collapsed, counting its members' too
        fn pills(&self, i: usize, deep: bool) -> Vec<Pill> {
            let tied = self.tied(i, deep);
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
            self.names.len()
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

        /// What an item is in
        ///
        /// # Arguments
        ///
        /// * `i` - The item
        fn parent(&self, i: usize) -> Option<usize> {
            self.parent[i]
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
        /// An item's path from its crate
        ///
        /// # Arguments
        ///
        /// * `i` - The item
        fn id(&self, i: usize) -> &str {
            self.names[i]
        }

        /// The item named so
        ///
        /// # Arguments
        ///
        /// * `id` - Its name
        fn index_of(&self, id: &str) -> Option<usize> {
            self.names.iter().position(|n| *n == id)
        }

        /// An item's name
        ///
        /// # Arguments
        ///
        /// * `i` - The item
        fn label(&self, i: usize) -> &str {
            self.names[i]
        }

        /// An item's kind
        ///
        /// # Arguments
        ///
        /// * `i` - The item
        fn kind(&self, i: usize) -> &'static str {
            self.kinds[i]
        }

        /// An item's kind's name, with no number
        ///
        /// # Arguments
        ///
        /// * `i` - The item
        fn badge(&self, i: usize) -> Option<(&'static str, Option<u32>)> {
            Some((self.kinds[i], None))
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

        /// How many of a module's fns have sections tied to them, of how many fns
        ///
        /// # Arguments
        ///
        /// * `i` - The module
        fn count(&self, i: usize) -> (usize, usize) {
            let fns: Vec<usize> = self
                .descendants(i)
                .into_iter()
                .filter(|&d| self.kinds[d] == "fn")
                .collect();
            let tied = fns.iter().filter(|&&f| self.ties[f] > 0).count();
            (tied, fns.len())
        }

        /// The rows an item lists, as it was given them
        ///
        /// # Arguments
        ///
        /// * `i` - The item
        fn rows(&self, i: usize) -> Vec<Row> {
            self.rows[i].clone()
        }

        /// The code an item draws, as it was given it
        ///
        /// # Arguments
        ///
        /// * `i` - The item
        fn code(&self, i: usize) -> Option<super::Code> {
            self.code[i].clone()
        }

        /// The lines each arrow shown leaves from, where it joins a caller and a callee each
        /// drawn as itself
        ///
        /// # Arguments
        ///
        /// * `vis` - What the view shows
        fn call_lines(&self, vis: &Visible) -> Vec<Vec<u32>> {
            vis.edges
                .iter()
                .map(|edge| {
                    let (from, to) = (vis.items[edge.from].node, vis.items[edge.to].node);
                    self.call_lines
                        .get(&(from, to))
                        .cloned()
                        .unwrap_or_default()
                })
                .collect()
        }
    }

    /// A row of a class, a name and a value
    ///
    /// # Arguments
    ///
    /// * `class` - Its class
    /// * `name` - What it names
    /// * `value` - What it says of it
    fn row(class: &str, name: &str, value: &str) -> Row {
        Row {
            class: class.to_string(),
            name: name.to_string(),
            value: value.to_string(),
        }
    }

    /// A label's width at 7px a character
    ///
    /// # Arguments
    ///
    /// * `s` - The label
    fn measure(s: &str) -> f64 {
        s.chars().count() as f64 * 7.0
    }

    /// Whether one laid-out box lies inside another
    ///
    /// # Arguments
    ///
    /// * `inner` - The box inside
    /// * `outer` - The frame around it
    fn within(inner: Rect, outer: Rect) -> bool {
        inner.x >= outer.x
            && inner.y >= outer.y
            && inner.right() <= outer.right()
            && inner.bottom() <= outer.bottom()
    }

    /// A code graph, not a plan, is laid out with its modules as groups, open or collapsed, and
    /// drawn with its own labels, kinds, badges, pills, counts and arrows, and searched by its
    /// labels (C193)
    #[test]
    fn a_graph_that_isnt_a_plan_lays_out_and_draws() {
        let code = Code::new();
        let pills = |i: usize, deep: bool| code.pills(i, deep);
        // laid out with the crate and both modules open
        let open = HashSet::from([code.at("reef"), code.at("outline"), code.at("graph")]);
        let scene = Scene::of(&code, None, false, &open, &pills, Dir::TB, &measure);
        let item = |name: &str| scene.own_item(code.at(name)).unwrap();
        // every item is drawn, each with a place, and each fn inside its module's frame
        assert_eq!(scene.vis.items.len(), 7);
        assert!(scene.out.rects.iter().all(|r| r.w > 0.0 && r.h > 0.0));
        for (fname, module) in [
            ("parse", "outline"),
            ("items", "outline"),
            ("draw", "graph"),
            ("layout", "graph"),
        ] {
            let (inner, outer) = (scene.out.rects[item(fname)], scene.out.rects[item(module)]);
            assert!(
                within(inner, outer),
                "{fname} in {module}: {inner:?} {outer:?}"
            );
        }
        // each call is an arrow with a route
        assert_eq!(scene.vis.edges.len(), 4);
        assert!(scene.out.edges.iter().all(|pts| pts.len() >= 2));
        // a fn's box holds its kind's badge, its name alone, and its pill
        let parse = &scene.sizes[item("parse")];
        let badge = parse.kind.as_ref().expect("a fn's badge");
        assert_eq!((badge.key, badge.label, badge.number), ("fn", "fn", None));
        assert_eq!(
            parse
                .pills
                .iter()
                .map(|p| p.0.text.as_str())
                .collect::<Vec<_>>(),
            ["ties 2"]
        );
        assert!(scene.sizes[item("items")].pills.is_empty());
        // drawn: its labels, kinds, badge, pills, frames and arrows, as the graph gives them
        let svg = markup::diagram(
            &code,
            &scene.vis,
            &scene.out,
            &scene.sizes,
            Dir::TB,
            "u",
            None,
        );
        for name in ["parse", "items", "draw", "layout"] {
            assert!(svg.contains(&format!(">{name}</tspan>")), "{name}: {svg}");
        }
        assert!(
            svg.contains(r#"<g class="reef-node s-code kind-fn" data-item="#),
            "{svg}"
        );
        assert!(
            svg.contains(r#"class="reef-group s-code kind-mod" data-item="#),
            "{svg}"
        );
        assert!(
            svg.contains(r#"class="reef-group s-code kind-crate" data-item="#),
            "{svg}"
        );
        assert!(
            svg.contains(r#"<g class="reef-kind kind-fn"><title>fn</title>"#),
            "{svg}"
        );
        assert!(
            !svg.contains("reef-kind-num"),
            "no badge has a number: {svg}"
        );
        assert!(
            svg.contains(r#"<g class="reef-code-pill k-tied"><title>2 sections tied</title>"#),
            "{svg}"
        );
        assert!(svg.contains(">ties 2</text>"), "{svg}");
        assert!(
            svg.contains(r#"class="reef-edge needs kind-from-fn kind-to-fn""#),
            "{svg}"
        );
        assert!(
            svg.contains(">1/2</text>"),
            "the outline's frame counts its tied fns: {svg}"
        );
        assert!(!svg.contains("reef-tick"), "nothing is ticked: {svg}");
        // with the modules collapsed, each stands in for its fns, its pill and count theirs
        let shut = HashSet::from([code.at("reef")]);
        let scene = Scene::of(&code, None, false, &shut, &pills, Dir::TB, &measure);
        assert_eq!(scene.vis.items.len(), 3);
        let outline = scene.own_item(code.at("outline")).unwrap();
        assert!(scene.vis.items[outline].collapsed);
        assert_eq!(scene.item_of(code.at("parse")), Some(outline));
        assert_eq!(
            scene.sizes[outline]
                .pills
                .iter()
                .map(|p| p.0.text.as_str())
                .collect::<Vec<_>>(),
            ["ties 2"]
        );
        // and the calls between the modules are one arrow, drawn as two
        let graph = scene.own_item(code.at("graph")).unwrap();
        let merged: Vec<(usize, usize, usize)> = scene
            .vis
            .edges
            .iter()
            .map(|e| (e.from, e.to, e.count))
            .collect();
        assert_eq!(merged, [(graph, outline, 2)]);
        let svg = markup::diagram(
            &code,
            &scene.vis,
            &scene.out,
            &scene.sizes,
            Dir::TB,
            "u",
            None,
        );
        assert!(
            svg.contains(r#"<g class="reef-node s-code kind-mod collapsed" data-item="#),
            "{svg}"
        );
        assert!(svg.contains("<title>2 arrows</title>"), "{svg}");
        assert!(
            svg.contains(">1/2</text>"),
            "the collapsed outline counts its tied fns: {svg}"
        );
        // a search finds an item by its label, and a view of a module ranks its own first
        assert_eq!(search(&code, None, "par"), [code.at("parse")]);
        let ranked = [
            code.at("draw"),
            code.at("layout"),
            code.at("parse"),
            code.at("graph"),
        ];
        assert_eq!(search(&code, Some(code.at("graph")), "a"), ranked);
        // a badge with no number is as wide as its name's half alone
        let fn_badge = KindBadge::of("fn", "fn", None, &measure);
        assert_eq!(fn_badge.width(), fn_badge.label_w);
    }

    /// A box whose graph lists rows under its pills is made room for them, widened to its
    /// widest row up to the most rows widen a box, each row cut to fit with its whole text
    /// kept, and drawn under its pills, while every other box keeps the size `Scene::of` gives
    /// it (C205)
    #[test]
    fn a_boxs_rows_are_sized_and_drawn_under_its_pills() {
        use crate::markup::{BoxRows, LINE_H, PAD_X, PAD_Y, PILL_H, ROW_CHAR_W, ROW_H, ROW_MAX_W};
        // `parse` takes a path and returns a result, `draw` takes a scene of a long type, and
        // `layout` takes `&self` alone
        let mut code = Code::new();
        let long = "HashMap<String, BTreeMap<u64, Vec<(String, Option<u32>)>>>";
        let (parse, draw, layout) = (code.at("parse"), code.at("draw"), code.at("layout"));
        code.rows[parse] = vec![
            row("k-param", "path: ", "&Path"),
            row("k-returns", "→ ", "Result<Outline, Error>"),
        ];
        code.rows[draw] = vec![row("k-param", "scene: ", long)];
        code.rows[layout] = vec![row("k-param", "&self", "")];
        let pills = |i: usize, deep: bool| code.pills(i, deep);
        // laid out with the crate and both modules open, plain and with the rows
        let open = HashSet::from([code.at("reef"), code.at("outline"), code.at("graph")]);
        let plain = Scene::of(&code, None, false, &open, &pills, Dir::TB, &measure);
        let (scene, rows) = Scene::with_rows(&code, None, false, &open, &pills, Dir::TB, &measure);
        assert_eq!(scene.vis.items.len(), plain.vis.items.len());
        assert_eq!(rows.len(), scene.vis.items.len());
        let item = |name: &str| scene.own_item(code.at(name)).unwrap();
        // a box with no rows, and every group's frame, keeps its size and lists nothing
        for name in ["reef", "outline", "items", "graph"] {
            let i = item(name);
            assert_eq!(scene.sizes[i], plain.sizes[i], "{name}");
            assert!(rows[i].is_empty(), "{name}");
        }
        // `parse` keeps its label, badge and pills, and lists its param and its return type
        // whole, a row apart, under its pills
        let (sized, was) = (&scene.sizes[item("parse")], &plain.sizes[item("parse")]);
        assert_eq!(
            (&sized.lines, &sized.kind, &sized.pills),
            (&was.lines, &was.kind, &was.pills)
        );
        let listed = &rows[item("parse")];
        let lines: Vec<(&str, &str, &str)> = listed
            .lines
            .iter()
            .map(|l| (l.name.as_str(), l.value.as_str(), l.whole.as_str()))
            .collect();
        assert_eq!(
            lines,
            [
                ("path: ", "&Path", "path: &Path"),
                ("→ ", "Result<Outline, Error>", "→ Result<Outline, Error>"),
            ]
        );
        let pills_foot = PAD_Y + was.lines.len() as f64 * LINE_H + 3.0 + PILL_H;
        assert!(listed.rule > pills_foot, "{listed:?} under {pills_foot}");
        assert!(listed.lines[0].y > listed.rule, "{listed:?}");
        assert_eq!(listed.lines[1].y - listed.lines[0].y, ROW_H);
        // made taller for its rows, as wide as its widest row, and laid out at that size
        assert!(sized.h > was.h + 2.0 * ROW_H, "{sized:?} from {was:?}");
        assert!(sized.h > listed.lines[1].y, "{sized:?}");
        assert_eq!(sized.w, (24.0 * ROW_CHAR_W + 2.0 * PAD_X).ceil().max(was.w));
        let laid = scene.out.rects[item("parse")];
        assert_eq!((laid.w, laid.h), (sized.w, sized.h));
        // `draw` is widened only as far as the most rows widen a box, its type cut to fit with
        // an ellipsis and its whole text kept for its tooltip
        let (sized, drawn) = (&scene.sizes[item("draw")], &rows[item("draw")]);
        assert_eq!(sized.w, ROW_MAX_W + 2.0 * PAD_X);
        let cut = &drawn.lines[0];
        assert_eq!(cut.name, "scene: ");
        assert_eq!(cut.value, format!("{}…", &long[..32]));
        assert_eq!(cut.name.chars().count() + cut.value.chars().count(), 40);
        assert_eq!(cut.whole, format!("scene: {long}"));
        // each fn is still laid out inside its module's frame
        for (fname, module) in [("parse", "outline"), ("draw", "graph"), ("layout", "graph")] {
            let (inner, outer) = (scene.out.rects[item(fname)], scene.out.rects[item(module)]);
            assert!(
                within(inner, outer),
                "{fname} in {module}: {inner:?} {outer:?}"
            );
        }
        // drawn as a rule across the box, then each row with its whole text as its tooltip
        let svg = markup::rows_svg(drawn, sized.w);
        assert!(
            svg.starts_with(r#"<g class="reef-rows"><line class="reef-rows-rule" x1="0" y1=""#),
            "{svg}"
        );
        assert!(svg.contains(r#"x2="288.0""#), "{svg}");
        assert!(
            svg.contains(r#"<text class="reef-row k-param" x="12.0" y=""#),
            "{svg}"
        );
        assert!(
            svg.contains("<title>scene: HashMap&lt;String, BTreeMap&lt;u64, Vec&lt;(String, Option&lt;u32&gt;)&gt;&gt;&gt;</title>"),
            "{svg}"
        );
        assert!(
            svg.contains(r#"<tspan class="reef-row-name">scene: </tspan><tspan class="reef-row-value">HashMap&lt;String, BTreeMap&lt;u64, Ve…</tspan>"#),
            "{svg}"
        );
        // a row with no value draws its name alone, and a box with no rows draws none
        let selfish = markup::rows_svg(&rows[item("layout")], scene.sizes[item("layout")].w);
        assert!(
            selfish.contains(r#"<tspan class="reef-row-name">&amp;self</tspan></text>"#),
            "{selfish}"
        );
        assert!(!selfish.contains("reef-row-value"), "{selfish}");
        assert_eq!(markup::rows_svg(&BoxRows::default(), 100.0), "");
        // with the modules collapsed, no box lists a row, and each is sized as before
        let shut = HashSet::from([code.at("reef")]);
        let plain = Scene::of(&code, None, false, &shut, &pills, Dir::TB, &measure);
        let (scene, rows) = Scene::with_rows(&code, None, false, &shut, &pills, Dir::TB, &measure);
        assert!(rows.iter().all(BoxRows::is_empty), "{rows:?}");
        assert_eq!(scene.sizes, plain.sizes);
    }

    /// A plan's boxes list no rows, so a plan laid out to list them draws as it always has,
    /// collapsed and open (C205)
    #[test]
    fn a_plans_boxes_draw_as_before() {
        use crate::accept::{Filter, box_pills};
        use reef_model::Node;
        // a group holding two nodes, one needing the other, and a node needing the group
        let node = |id: &str, parent: Option<&str>, needs: &[&str]| Node {
            id: id.into(),
            title: format!("{id} does its work, more than fits on one line"),
            parent: parent.map(Into::into),
            needs: needs.iter().map(|s| s.to_string()).collect(),
            ..Node::default()
        };
        let (g, problems) = Graph::build(vec![
            node("g", None, &[]),
            node("a", Some("g"), &[]),
            node("b", Some("g"), &["a"]),
            node("c", None, &["g"]),
        ]);
        assert!(problems.is_empty(), "{problems:?}");
        let filter = Filter::default();
        let pills = |i: usize, deep: bool| box_pills(&g, i, &filter, deep);
        let group = g.index_of("g").unwrap();
        for expanded in [HashSet::new(), HashSet::from([group])] {
            // laid out as a plan's view lays it out, and to list rows
            let plain = Scene::build(&g, None, false, &expanded, &filter, Dir::TB, &measure);
            let (scene, rows) =
                Scene::with_rows(&g, None, false, &expanded, &pills, Dir::TB, &measure);
            // no box lists a row, each is the same size in the same place, and it draws alike
            assert!(rows.iter().all(|r| r.is_empty()), "{rows:?}");
            assert_eq!(scene.sizes, plain.sizes);
            assert_eq!(scene.out.rects, plain.out.rects);
            assert_eq!(scene.out.edges, plain.out.edges);
            let drawn =
                |s: &Scene| markup::diagram(&g, &s.vis, &s.out, &s.sizes, Dir::TB, "u", None);
            assert_eq!(drawn(&scene), drawn(&plain));
        }
    }

    /// A fn's code of some lines, each a keyword's run then a plain one, numbered from a line
    /// of its file, declared on its second
    ///
    /// # Arguments
    ///
    /// * `first` - The number its file gives its first line
    /// * `texts` - Each line's text after its keyword
    fn code_of(first: u32, texts: &[&str]) -> super::Code {
        super::Code {
            first,
            head: 1,
            lines: texts
                .iter()
                .map(|text| {
                    vec![
                        ("k-keyword".to_string(), "let".to_string()),
                        ("k-plain".to_string(), text.to_string()),
                    ]
                })
                .collect(),
        }
    }

    /// A box whose graph gives it code is made room for it under its pills: widened to its
    /// numbers and its widest line, up to the most a line draws, each line numbered as its file
    /// numbers it, a long one cut, with each line's middle a port, while every other box keeps
    /// the size `Scene::with_rows` gives it, and its code drawn as numbers and runs (C209)
    #[test]
    fn a_boxs_code_is_sized_numbered_and_ported() {
        use crate::markup::{BoxCode, CODE_MAX_CHARS, PAD_X, ROW_CHAR_W, ROW_H};
        // `draw` is ten lines from line 95 of its file, one of them past the widest drawn
        let mut code = Code::new();
        let draw = code.at("draw");
        let long = "x".repeat(150);
        let mut texts = vec![" a = 1;"; 10];
        texts[4] = &long;
        code.code[draw] = Some(code_of(95, &texts));
        let pills = |i: usize, deep: bool| code.pills(i, deep);
        let open = HashSet::from([code.at("reef"), code.at("outline"), code.at("graph")]);
        let (plain, _) = Scene::with_rows(&code, None, false, &open, &pills, Dir::TB, &measure);
        let (scene, rows, inlined) =
            Scene::with_code(&code, None, false, &open, &pills, Dir::TB, &measure, true);
        assert_eq!(rows.len(), scene.vis.items.len());
        assert_eq!(inlined.code.len(), scene.vis.items.len());
        let item = |name: &str| scene.own_item(code.at(name)).unwrap();
        // every other box keeps its size and draws no code
        for name in ["reef", "outline", "parse", "items", "graph", "layout"] {
            assert_eq!(scene.sizes[item(name)], plain.sizes[item(name)], "{name}");
            assert!(inlined.code[item(name)].is_empty(), "{name}");
        }
        // `draw`'s lines numbered from 95, its numbers as wide as `104`, its code after them
        let drawn = &inlined.code[item("draw")];
        let numbers: Vec<u32> = drawn.lines.iter().map(|line| line.number).collect();
        assert_eq!(numbers, (95..=104).collect::<Vec<u32>>());
        assert_eq!(drawn.numbers, PAD_X + 3.0 * ROW_CHAR_W);
        assert!(drawn.text > drawn.numbers);
        assert_eq!(drawn.lines[1].y - drawn.lines[0].y, ROW_H);
        // its long line cut to the most a line draws, ending in `…`
        let cut: String = drawn.lines[4]
            .runs
            .iter()
            .map(|(_, text)| text.as_str())
            .collect();
        assert_eq!(cut.chars().count(), CODE_MAX_CHARS);
        assert!(cut.ends_with('…'), "{cut}");
        assert_eq!(
            drawn.lines[4].runs[0],
            ("k-keyword".to_string(), "let".to_string())
        );
        // widened to that line, and made taller for its rule and its lines, laid out so
        let sized = &scene.sizes[item("draw")];
        let was = &plain.sizes[item("draw")];
        assert_eq!(
            sized.w,
            (drawn.text + CODE_MAX_CHARS as f64 * ROW_CHAR_W + PAD_X).ceil()
        );
        assert!(drawn.rule > was.h - 10.0, "{drawn:?} under {was:?}");
        assert!(
            sized.h > drawn.lines[9].y && sized.h > was.h + 9.0 * ROW_H,
            "{sized:?}"
        );
        let laid = scene.out.rects[item("draw")];
        assert_eq!((laid.w, laid.h), (sized.w, sized.h));
        // each line's middle is a port, the line declaring it the head's, a line it lacks none
        assert_eq!(drawn.port(95), Some(drawn.lines[0].y - 3.5));
        assert_eq!(drawn.head_port(), drawn.port(96));
        assert_eq!(drawn.port(94), None);
        assert_eq!(BoxCode::default().head_port(), None);
        // drawn as a rule across the box, then each line's number and its runs
        let svg = markup::code_svg(drawn, sized.w);
        assert!(
            svg.starts_with(r#"<g class="reef-code"><line class="reef-rows-rule" x1="0" y1=""#),
            "{svg}"
        );
        assert!(
            svg.contains(&format!(
                r#"<text class="reef-code-no" x="{:.1}" y="{:.1}">95</text><text class="reef-code-line" data-line="95" x="{:.1}" y="{:.1}"><tspan class="k-keyword">let</tspan><tspan class="k-plain"> a = 1;</tspan></text>"#,
                drawn.numbers, drawn.lines[0].y, drawn.text, drawn.lines[0].y
            )),
            "{svg}"
        );
        assert_eq!(markup::code_svg(&BoxCode::default(), 100.0), "");
        // with the modules collapsed no box draws code, and each is sized as before
        let shut = HashSet::from([code.at("reef")]);
        let (plain, _) = Scene::with_rows(&code, None, false, &shut, &pills, Dir::TB, &measure);
        let (scene, _, inlined) =
            Scene::with_code(&code, None, false, &shut, &pills, Dir::TB, &measure, true);
        assert!(inlined.code.iter().all(BoxCode::is_empty));
        assert_eq!(scene.sizes, plain.sizes);
    }

    /// Two calls on two lines of a box drawing code draw two arrows, each leaving the box's side
    /// level with its line, and an arrow into a box drawing code enters it level with the line
    /// declaring it, while an arrow from a box drawing none leaves it as before (C209)
    #[test]
    fn two_calls_on_two_lines_draw_two_arrows() {
        // `draw` calls `parse` on lines 12 and 14 and `layout` on 13; `parse` declares itself on
        // its second line
        let mut code = Code::new();
        let (parse, items, draw, layout) = (
            code.at("parse"),
            code.at("items"),
            code.at("draw"),
            code.at("layout"),
        );
        code.code[draw] = Some(code_of(10, &[" a;"; 6]));
        code.code[parse] = Some(code_of(1, &[" b;"; 3]));
        code.call_lines.insert((draw, parse), vec![14, 12]);
        code.call_lines.insert((draw, layout), vec![13]);
        let pills = |i: usize, deep: bool| code.pills(i, deep);
        let open = HashSet::from([code.at("reef"), code.at("outline"), code.at("graph")]);
        let (scene, _, inlined) =
            Scene::with_code(&code, None, false, &open, &pills, Dir::TB, &measure, false);
        assert_eq!(inlined.lines.len(), scene.vis.edges.len());
        assert_eq!(scene.out.edges.len(), scene.vis.edges.len());
        let item = |i: usize| scene.own_item(i).unwrap();
        // each arrow by its ends, with the line it leaves from
        let arrows = |from: usize, to: usize| -> Vec<(usize, Option<(u32, usize)>)> {
            scene
                .vis
                .edges
                .iter()
                .enumerate()
                .filter(|(_, e)| e.from == item(from) && e.to == item(to))
                .map(|(k, _)| (k, inlined.lines[k]))
                .collect()
        };
        // `draw` to `parse` is two arrows, one a line in order, each one call
        let to_parse = arrows(draw, parse);
        let lines: Vec<Option<(u32, usize)>> = to_parse.iter().map(|(_, line)| *line).collect();
        assert_eq!(lines, [Some((12, 1)), Some((14, 1))]);
        assert_eq!(
            arrows(draw, layout)
                .iter()
                .map(|(_, line)| *line)
                .collect::<Vec<_>>(),
            [Some((13, 1))]
        );
        // each leaves `draw`'s side level with its line
        let (rect, drawn) = (scene.out.rects[item(draw)], &inlined.code[item(draw)]);
        for (k, line) in &to_parse {
            let start = scene.out.edges[*k][0];
            assert!(
                start.x == rect.x || start.x == rect.right(),
                "{start:?} off {rect:?}"
            );
            assert_eq!(start.y, rect.y + drawn.port(line.unwrap().0).unwrap());
            assert_eq!(scene.vis.edges[*k].count, 1);
        }
        let (a, b) = (
            scene.out.edges[to_parse[0].0][0],
            scene.out.edges[to_parse[1].0][0],
        );
        assert_eq!(b.y - a.y, 2.0 * crate::markup::ROW_H);
        // and enters `parse` level with the line declaring it, as does `items`' arrow, which
        // leaves `items` from its bottom as before
        let (target, head) = (
            scene.out.rects[item(parse)],
            inlined.code[item(parse)].head_port().unwrap(),
        );
        let from_items = arrows(items, parse);
        assert_eq!(
            from_items.iter().map(|(_, line)| *line).collect::<Vec<_>>(),
            [None]
        );
        for (k, _) in to_parse.iter().chain(&from_items) {
            let end = *scene.out.edges[*k].last().unwrap();
            assert!(
                end.x == target.x || end.x == target.right(),
                "{end:?} off {target:?}"
            );
            assert_eq!(end.y, target.y + head);
        }
        let start = scene.out.edges[from_items[0].0][0];
        assert_eq!(start.y, scene.out.rects[item(items)].bottom());
    }

    /// A plan's boxes draw no code and leave from no line, so a plan laid out with code inlined
    /// lays out as it always has, collapsed and open (C209)
    #[test]
    fn a_plans_boxes_lay_out_as_before_with_code() {
        use crate::accept::{Filter, box_pills};
        use reef_model::Node;
        // a group holding two nodes, one needing the other, and a node needing the group
        let node = |id: &str, parent: Option<&str>, needs: &[&str]| Node {
            id: id.into(),
            title: format!("{id} does its work, more than fits on one line"),
            parent: parent.map(Into::into),
            needs: needs.iter().map(|s| s.to_string()).collect(),
            ..Node::default()
        };
        let (g, problems) = Graph::build(vec![
            node("g", None, &[]),
            node("a", Some("g"), &[]),
            node("b", Some("g"), &["a"]),
            node("c", None, &["g"]),
        ]);
        assert!(problems.is_empty(), "{problems:?}");
        let filter = Filter::default();
        let pills = |i: usize, deep: bool| box_pills(&g, i, &filter, deep);
        let group = g.index_of("g").unwrap();
        for expanded in [HashSet::new(), HashSet::from([group])] {
            let plain = Scene::build(&g, None, false, &expanded, &filter, Dir::TB, &measure);
            let (scene, _, inlined) =
                Scene::with_code(&g, None, false, &expanded, &pills, Dir::TB, &measure, true);
            // no box draws code, no arrow leaves from a line, and it lays out and draws alike
            assert!(inlined.code.iter().all(|c| c.is_empty()));
            assert!(inlined.lines.iter().all(Option::is_none));
            assert_eq!(scene.vis.edges, plain.vis.edges);
            assert_eq!(scene.sizes, plain.sizes);
            assert_eq!(scene.out.rects, plain.out.rects);
            assert_eq!(scene.out.edges, plain.out.edges);
            let drawn =
                |s: &Scene| markup::diagram(&g, &s.vis, &s.out, &s.sizes, Dir::TB, "u", None);
            assert_eq!(drawn(&scene), drawn(&plain));
        }
    }
}
