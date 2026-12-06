//! The panel of an item selected on the code graph: where it is, the sections and notes that
//! tie it, the tests that reach it, its edges and its source, read from the code central reef
//! keeps
//!
//! A section opens in the docs beside the graph, as a note or a search hit does, and a test or
//! an edge's other end opens its crate and module in place, closing nothing, with it selected
//! (C203). Its heading marks an async, const or unsafe fn as its box does (C205). A fn's
//! **Calls** draws every fn it reaches by its calls, and in a calls graph **Open its calls**
//! draws those its box doesn't yet, in place (C208).

use dioxus::prelude::*;
use reef_api::{CodeBinding, CodeItemView, EdgeEnd, EdgeKind, ItemKind, ItemSection, ItemTest};

use super::{CodeView, marks};
use crate::calls;
use crate::code::short;
use crate::panes::Open;
use crate::sign_in::CallFailed;

/// An item's file and its name in it, from its id, `<file>::<name>`
///
/// # Arguments
///
/// * `id` - The item's id
///
/// # Examples
///
/// ```
/// use reef_app::code_graph::split_id;
///
/// assert_eq!(split_id("src/lib.rs::<S as T>::m"), ("src/lib.rs", "<S as T>::m"));
/// assert_eq!(split_id("src/lib.rs"), ("src/lib.rs", ""));
/// ```
pub fn split_id(id: &str) -> (&str, &str) {
    id.split_once("::").unwrap_or((id, ""))
}

impl CodeView {
    /// Goes to an item of the answer's commit, opening its crate and module, as an edge's other
    /// end in the panel asks
    ///
    /// # Arguments
    ///
    /// * `file` - The item's file
    /// * `name` - Its name in the file
    fn goto_item(self, file: String, name: String) {
        let Some(commit) = self.boxes_now().map(|boxes| boxes.graph.commit.clone()) else {
            return;
        };
        let (project, plan) = (self.project.peek().clone(), self.plan.peek().clone());
        spawn(async move {
            let id = format!("{file}::{name}");
            if let Ok(view) = calls::code_item(project, plan, commit, file, name).await {
                self.goto(id, view.krate, view.module);
            }
        });
    }

    /// Opens a section or a note that ties an item in the docs beside the graph
    ///
    /// # Arguments
    ///
    /// * `section` - The section
    fn open_section(self, section: &ItemSection) {
        if let Some(panes) = self.panes {
            panes.open_docs(Open {
                path: section.page.clone(),
                anchor: section.anchor.clone(),
            });
        }
    }
}

/// The panel of the item selected: read when it is selected, from the commit the level was
/// read at
#[component]
pub fn ItemPanel() -> Element {
    let code = use_context::<CodeView>();
    // read again for each item selected, at the level's commit
    let item = use_resource(move || async move {
        let id = code.selected.read().clone();
        let commit = code
            .boxes
            .read()
            .as_ref()
            .map(|boxed| boxed.0.graph.commit.clone());
        let (Some(id), Some(commit)) = (id, commit) else {
            std::future::pending::<()>().await;
            unreachable!("a pending future never ends");
        };
        let (file, name) = split_id(&id);
        calls::code_item(
            code.project.peek().clone(),
            code.plan.peek().clone(),
            commit,
            file.to_string(),
            name.to_string(),
        )
        .await
    });
    let selected = code.selected.read().clone().unwrap_or_default();
    let title = match code.boxes.read().as_ref().and_then(|boxed| {
        let boxes = &boxed.0;
        boxes
            .ids
            .get(&selected)
            .map(|&i| boxes.node(i).path.clone())
    }) {
        Some(path) => path,
        None => split_id(&selected).1.to_string(),
    };
    // the words its signature marks it with, once it is read, as its box's pills mark it
    let marked: Vec<(&'static str, &'static str)> = match &*item.read() {
        Some(Ok(view)) => view.item.signature.as_ref().map(marks).unwrap_or_default(),
        _ => Vec::new(),
    };
    // whether it is a fn, whose calls can be drawn, once it is read (C208)
    let is_fn = matches!(&*item.read(), Some(Ok(view)) if view.item.kind == ItemKind::Fn);
    // and in a calls graph, its box, and whether it opens or closes its calls in place
    let opens: Option<(usize, bool)> = code.boxes.read().as_ref().and_then(|boxed| {
        let boxes = &boxed.0;
        boxes.calls()?;
        let node = *boxes.ids.get(&selected)?;
        let opened = boxes.is_opened(node);
        (opened || boxes.node(node).more > 0).then_some((node, opened))
    });
    let from = selected.clone();
    let opens_title = match opens {
        Some((_, true)) => "Draw only what the walk drew of its calls",
        _ => "Draw every fn it calls here, past the depth or the cap",
    };
    rsx! {
        aside { class: "reef-app-code-item", "data-item": selected.clone(),
            div { class: "reef-app-code-head",
                span { class: "reef-app-code-label", "Item" }
                for (word, said) in marked {
                    span {
                        class: "reef-app-code-mark k-{word}",
                        "data-mark": word,
                        title: said,
                        {word}
                    }
                }
                strong { class: "reef-app-code-title", title: title.clone(), {title.clone()} }
                if is_fn {
                    button {
                        class: "reef-button reef-app-code-act",
                        "data-act": "calls-from",
                        title: "Graph every fn it calls to a depth picked, or right-click its box",
                        onclick: move |_| code.calls_from(from.clone()),
                        "Calls"
                    }
                }
                if let Some((node, opened)) = opens {
                    button {
                        class: "reef-button reef-app-code-act",
                        "data-act": "calls-open",
                        "aria-pressed": "{opened}",
                        title: opens_title,
                        onclick: move |_| code.calls_flip(node),
                        if opened { "Close its calls" } else { "Open its calls" }
                    }
                }
                button {
                    class: "reef-close",
                    "data-act": "close-item",
                    title: "Close (Esc)",
                    onclick: move |_| code.select(None),
                    "×"
                }
            }
            div { class: "reef-app-code-body",
                match &*item.read() {
                    Some(Ok(view)) => rsx! {
                        ItemBody { view: view.clone() }
                    },
                    Some(Err(error)) => rsx! {
                        CallFailed { error: error.clone(), doing: "Reading the item" }
                    },
                    None => rsx! {
                        p { class: "reef-app-muted", "Loading…" }
                    },
                }
            }
        }
    }
}

/// An item as read: where it is, the sections and notes that tie it, the tests that reach it,
/// its edges and its source
///
/// # Arguments
///
/// * `view` - The item as read
#[component]
pub fn ItemBody(view: CodeItemView) -> Element {
    let lines = format!(
        "{}:{}\u{2013}{}",
        view.file.path, view.item.span.start, view.item.span.end
    );
    let at = short(&view.commit).to_string();
    let more = view.tests_found.saturating_sub(view.tests.len());
    let id = format!("{}::{}", view.file.path, view.item.name);
    rsx! {
        p { class: "reef-app-code-where",
            span { class: "reef-app-tied-kind", "{view.item.kind.label()}" }
            " "
            code { "{view.path}" }
            " in {lines} at "
            code { {at} }
        }
        if !view.values.is_empty() {
            section { class: "reef-app-code-part", "data-part": "values",
                h3 { "Values" span { class: "reef-app-code-n", "{view.values.len()}" } }
                p { class: "reef-app-muted",
                    "Follow a param or a "
                    code { "let" }
                    " through the calls it is passed to."
                }
                ul { class: "reef-app-code-list reef-app-code-values",
                    for binding in view.values.iter().cloned() {
                        ValueRow { key: "{binding.name}", id: id.clone(), binding }
                    }
                }
            }
        }
        section { class: "reef-app-code-part", "data-part": "sections",
            h3 { "Sections" span { class: "reef-app-code-n", "{view.sections.len()}" } }
            if view.sections.is_empty() {
                p { class: "reef-app-muted", "No section or note ties it." }
            } else {
                ul { class: "reef-app-code-list",
                    for section in view.sections.iter().cloned() {
                        SectionRow { key: "{section.page}#{section.anchor}#{section.link}", section }
                    }
                }
            }
        }
        section { class: "reef-app-code-part", "data-part": "tests",
            h3 { "Tests" span { class: "reef-app-code-n", "{view.tests_found}" } }
            if view.tests.is_empty() {
                p { class: "reef-app-muted",
                    "No test reaches it through the calls, maybe calls and uses central reef keeps."
                }
            } else {
                ul { class: "reef-app-code-list",
                    for test in view.tests.iter().cloned() {
                        TestRow { key: "{test.file}::{test.name}", test }
                    }
                }
                if more > 0 {
                    p { class: "reef-app-muted", "and {more} more" }
                }
            }
        }
        section { class: "reef-app-code-part", "data-part": "edges",
            h3 { "Edges" span { class: "reef-app-code-n", "{view.out.len() + view.into.len()}" } }
            if view.out.is_empty() && view.into.is_empty() {
                p { class: "reef-app-muted", "No edge joins it to another item." }
            }
            for kind in EdgeKind::ALL {
                EdgeList { kind, out: true, ends: of_kind(&view.out, kind) }
            }
            for kind in EdgeKind::ALL {
                EdgeList { kind, out: false, ends: of_kind(&view.into, kind) }
            }
        }
        section { class: "reef-app-code-part", "data-part": "source",
            h3 { "Source" }
            match &view.html {
                Some(html) => rsx! {
                    div { class: "reef-app-tied-source", dangerous_inner_html: html.clone() }
                },
                None => rsx! {
                    p { class: "reef-app-muted", "Its file keeps no text to show." }
                },
            }
        }
    }
}

/// A param or `let` of a fn its panel offers to follow: its name, what it is and its line,
/// following it through its calls in the graph's place (C210)
///
/// # Arguments
///
/// * `id` - The fn's id
/// * `binding` - The param or `let`
#[component]
fn ValueRow(id: String, binding: CodeBinding) -> Element {
    let code = use_context::<CodeView>();
    let what = match binding.param {
        Some(param) => format!("param {param}, line {}", binding.line),
        None => format!("let, line {}", binding.line),
    };
    let name = binding.name.clone();
    rsx! {
        li { class: "reef-app-code-row", "data-value": "{binding.name}",
            button {
                class: "reef-app-code-open",
                "data-act": "value-from",
                title: "Follow {binding.name} through the calls it is passed to",
                onclick: move |_| code.value_from(id.clone(), name.clone()),
                code { class: "reef-app-code-name", "{binding.name}" }
                span { class: "reef-app-muted", {what} }
            }
        }
    }
}

/// The edges of one kind among an item's ends
///
/// # Arguments
///
/// * `ends` - Its ends
/// * `kind` - The kind
fn of_kind(ends: &[EdgeEnd], kind: EdgeKind) -> Vec<EdgeEnd> {
    ends.iter()
        .filter(|end| end.kind == kind)
        .cloned()
        .collect()
}

/// A section or a note that ties an item: how it changed if it is flagged, its title and where
/// it is, opening it in the docs beside the graph
///
/// # Arguments
///
/// * `section` - The section
#[component]
fn SectionRow(section: ItemSection) -> Element {
    let code = use_context::<CodeView>();
    let place = match (section.note, section.anchor.is_empty()) {
        (true, _) => "a note".to_string(),
        (false, true) => section.page.clone(),
        (false, false) => format!("{}#{}", section.page, section.anchor),
    };
    let flagged = section.change.is_some();
    let opened = section.clone();
    rsx! {
        li {
            class: if flagged { "reef-app-code-row flagged" } else { "reef-app-code-row" },
            "data-page": "{section.page}",
            "data-anchor": "{section.anchor}",
            button {
                r#type: "button",
                class: "reef-app-code-open",
                title: "Open it in the docs: {section.link}",
                onclick: move |_| code.open_section(&opened),
                if let Some(change) = &section.change {
                    span { class: "reef-app-tied-flag", "data-change": "{change}", "\u{2691} {change}" }
                }
                span { class: "reef-app-code-name", "{section.title}" }
                span { class: "reef-app-tied-file", {place} }
            }
        }
    }
}

/// A test that reaches an item: its path and how far it is, opening its crate and module with
/// it selected
///
/// # Arguments
///
/// * `test` - The test
#[component]
fn TestRow(test: ItemTest) -> Element {
    let code = use_context::<CodeView>();
    let steps = match test.steps {
        1 => "calls it".to_string(),
        n => format!("{n} steps"),
    };
    let (krate, module) = (test.krate.clone(), test.module.clone());
    let id = format!("{}::{}", test.file, test.name);
    rsx! {
        li { class: "reef-app-code-row", "data-test": "{test.path}",
            button {
                r#type: "button",
                class: "reef-app-code-open",
                title: "Show it in its module",
                onclick: move |_| code.goto(id.clone(), krate.clone(), module.clone()),
                code { class: "reef-app-code-name", "{test.path}" }
                span { class: "reef-app-tied-file", {steps} }
            }
        }
    }
}

/// An item's edges of one kind, one way: each other end, opening its module with it selected
///
/// # Arguments
///
/// * `kind` - What they say
/// * `out` - Whether they go out of the item, else into it
/// * `ends` - Their other ends
#[component]
fn EdgeList(kind: EdgeKind, out: bool, ends: Vec<EdgeEnd>) -> Element {
    let code = use_context::<CodeView>();
    if ends.is_empty() {
        return rsx! {};
    }
    let label = match out {
        true => kind.out_label(),
        false => kind.into_label(),
    };
    rsx! {
        div { class: "reef-app-code-edges", "data-edges": label,
            h4 { {label} }
            ul { class: "reef-app-code-list",
                for end in ends {
                    {
                        let (file, name) = (end.path.clone(), end.name.clone());
                        rsx! {
                            li { class: "reef-app-code-row",
                                button {
                                    r#type: "button",
                                    class: "reef-app-code-open",
                                    title: "Show it in its module",
                                    onclick: move |_| code.goto_item(file.clone(), name.clone()),
                                    code { class: "reef-app-code-name", "{end.crate_path}" }
                                }
                            }
                        }
                    }
                }
            }
        }
    }
}
