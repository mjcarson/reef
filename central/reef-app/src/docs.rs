//! A plan's docs as a book, drawn as mdbook draws one (C123)
//!
//! The chapter bar on the left lists the book's chapters, numbered as mdbook numbers them, each
//! section folding its chapters, the open chapter marked. The chapter is drawn in mdbook's
//! content column, from runs of HTML and views the service answers it as, so a
//! ```` ```reef ```` fence draws as a live view of the plan, and its previous and next chapters
//! follow it. A link to another chapter opens it here, at the heading its anchor names, and a
//! link naming a node opens that node, as the view's owner says. The book and its open chapter
//! are read again after each change to the plan, a page edited or its branch fetched among them.
//!
//! The book ends with the plan's notes, its own, its project's and the reader's, a section for
//! each type and a page for each note, read again after each change to them, and a link naming a
//! note opens its page here as a chapter (C173).
//!
//! On its own route a chapter opened is the route's, while in a pane of the plan's page it is
//! the pane's, which keeps it (C124). A toggle at the page's top left slides the chapter bar out
//! from the left and back, as mdbook's does, and each pane keeps whether it is open (C179). In
//! the sidebar the bar opens within it while the sidebar is at least twice the bar's width, and
//! past that to the sidebar's left, over the graph, kept inside the stage or the window.
//!
//! A section tied to code carries a mark in its heading, which opens the section's code in a
//! panel at the pane's right edge, and a note's page lists its code below it (C191). A confirm
//! there reads the chapter again, its marks with it.

use dioxus::prelude::*;
use reef_model::{Book, BookItem, Chapter, ChapterText, Layout, Run};
use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

use crate::app::Route;
use crate::calls;
use crate::canvas::{Canvas, Keyed, dom};
use crate::code::TiedItems;
use crate::live::{use_changes, use_note_changes};
use crate::notes::{is_note_path, note_path};
use crate::panes::{self, Main, Open};
use crate::sign_in::{CallFailed, SignedInAs};

/// A chapter the view can open: one of the plan's docs by its path, or a node's body by its id
#[derive(Debug, Clone, PartialEq, Eq)]
enum Target {
    /// One of the plan's docs, by its path from the root of its docs
    Doc(String),
    /// A node's body, as a plan that names no docs opens with its root node's
    Node(String),
}

impl Target {
    /// The chapter a book's entry opens, if it opens one: a draft or a section with no page of
    /// its own opens none
    ///
    /// # Arguments
    ///
    /// * `chapter` - The book's entry
    fn of(chapter: &Chapter) -> Option<Target> {
        // its doc, else its node
        match (&chapter.path, &chapter.node) {
            (Some(path), _) => Some(Target::Doc(path.clone())),
            (None, Some(id)) => Some(Target::Node(id.clone())),
            (None, None) => None,
        }
    }

    /// The chapter as a pane keeps it: its doc's path, or empty for a node's, which is only ever
    /// the book's first
    ///
    /// # Arguments
    ///
    /// * `anchor` - The heading to open it at, or empty for its top
    fn open(&self, anchor: String) -> Open {
        // a doc's path, or the book's first chapter
        let path = match self {
            Target::Doc(path) => path.clone(),
            Target::Node(_) => String::new(),
        };
        Open { path, anchor }
    }

    /// The route that opens the chapter, at a heading in it
    ///
    /// A node's chapter is only ever the book's first, so it opens at the book's own route.
    ///
    /// # Arguments
    ///
    /// * `project` - The project the plan belongs to
    /// * `plan` - The plan's name within it
    /// * `anchor` - The heading to open it at, or empty for its top
    fn route(&self, project: String, plan: String, anchor: String) -> Route {
        // a doc's path is the route's own, a segment a folder
        let path = match self {
            Target::Doc(path) => path.split('/').map(str::to_string).collect(),
            Target::Node(_) => Vec::new(),
        };
        Route::DocsPage {
            project,
            plan,
            path,
            anchor,
        }
    }
}

/// Every chapter of a book the view can open, in the order the book lists them
///
/// # Arguments
///
/// * `book` - The book
fn openable(book: &Book) -> Vec<(Target, &Chapter)> {
    // each chapter in turn, those with a doc or a node
    book.chapters()
        .into_iter()
        .filter_map(|chapter| Target::of(chapter).map(|target| (target, chapter)))
        .collect()
}

/// A plan's docs, full-window: a bar naming the plan, with a way back to its graph, over the
/// docs view
///
/// A `node:` link in the docs opens the plan's page with that node shown, and its chapter bar is
/// the main area's, open or closed as the plan's page keeps it.
///
/// # Arguments
///
/// * `project` - The project the plan belongs to
/// * `plan` - The plan's name within it
/// * `path` - The open chapter's doc, by its path's segments, or none for the book's first
/// * `anchor` - The heading to open the chapter at, or empty for its top
#[component]
pub fn DocsPage(
    project: ReadSignal<String>,
    plan: ReadSignal<String>,
    path: ReadSignal<Vec<String>>,
    anchor: ReadSignal<String>,
) -> Element {
    // the plan's changes, which read its book and its open chapter again
    let changes = use_changes(project, plan);
    // the chapter the route opens, by its doc's path, or empty for the book's first
    let open = use_memo(move || path.read().join("/"));
    // a link naming a node opens the plan's page with it shown
    let nav = navigator();
    let on_node = move |id: String| {
        nav.push(Route::PlanPage {
            project: project(),
            plan: plan(),
            node: id,
        });
    };
    let graph = Route::PlanPage {
        project: project(),
        plan: plan(),
        node: String::new(),
    };
    // the graph's link opens the plan's page on its graph, whatever its main area showed last
    let on_graph =
        move |_| panes::keep_main(&format!("{}/{}", project.peek(), plan.peek()), Main::Graph);
    // the chapter bar is the main area's, kept with the plan's panes, as no node is named here
    let no_node = use_signal(String::new);
    let kept = panes::use_panes(project, plan, no_node.into());
    let bar = use_memo(move || kept.main_bar());
    rsx! {
        div { class: "reef-app-plan",
            header { class: "reef-app-bar",
                Link { to: Route::Explorer {}, "← Plans" }
                strong { class: "reef-app-plan-name", "{project}/{plan}" }
                Link { class: "reef-app-pane-link", to: graph, onclick: on_graph, "Graph" }
                SignedInAs {}
            }
            div { class: "reef-app-stage",
                // another plan starts the view afresh, its folded sections with it
                {
                    rsx! {
                        DocsView {
                            key: "{project}/{plan}",
                            project,
                            plan,
                            path: open,
                            anchor,
                            changes,
                            on_node,
                            bar,
                            on_bar: move |open: bool| kept.set_main_bar(open),
                        }
                    }
                }
            }
        }
    }
}

/// A plan's docs as a book: the chapter bar, the open chapter and its previous and next, read
/// again after each change to the plan
///
/// A toggle at the page's top left opens and closes the chapter bar, sliding it out from the
/// left and back as mdbook's does (C179). Beside the page it takes its own width from the page.
/// In a sidebar narrower than twice the bar it opens to the sidebar's left instead, over the
/// graph, as the container query on `.reef-app-side-docs` in the app's styles (`app.rs`) has it,
/// kept inside the stage by `--reef-stage-w` or the window by a floating panel's `--reef-float-x`.
///
/// # Arguments
///
/// * `project` - The project the plan belongs to
/// * `plan` - The plan's name within it
/// * `path` - The open chapter's doc, by its path, or empty for the book's first
/// * `anchor` - The heading to open the chapter at, or empty for its top
/// * `changes` - How many changes to the plan have come, which read the book and chapter again
/// * `on_node` - What a link naming a node does, given the node's id
/// * `on_open` - What opening a chapter does, for a pane that keeps its own, or none to push the
///   chapter's route
/// * `bar` - Whether the chapter bar is open
/// * `on_bar` - What the toggle does, given whether the bar is to be open, for whoever keeps it
/// * `side` - Whether the docs are the sidebar's, where the bar opens over the graph past half
///   the sidebar's width
#[component]
pub fn DocsView(
    project: ReadSignal<String>,
    plan: ReadSignal<String>,
    path: ReadSignal<String>,
    anchor: ReadSignal<String>,
    changes: ReadSignal<u64>,
    on_node: EventHandler<String>,
    #[props(default)] on_open: Option<EventHandler<Open>>,
    bar: ReadSignal<bool>,
    on_bar: EventHandler<bool>,
    #[props(default)] side: bool,
) -> Element {
    // the notes it reads, which its book ends with, changing apart from the plan (C173)
    let notes = use_note_changes();
    // the plan's book, read in the client after each change, the last one read standing meanwhile
    let book = use_resource(move || async move {
        let _ = (changes(), notes());
        calls::book(project(), plan()).await
    });
    // the chapter open: the one the route names, else the book's first it can open
    let target = use_memo(move || {
        let path = path();
        if !path.is_empty() {
            return Some(Target::Doc(path));
        }
        match &*book.read() {
            Some(Ok(book)) => openable(book).into_iter().next().map(|(target, _)| target),
            _ => None,
        }
    });
    // how many ties were confirmed here, each of which reads the chapter again (C191)
    let mut confirmed = use_signal(|| 0_u64);
    // the section whose code is open beside the chapter, by its chapter and anchor
    let mut code_open = use_signal(|| None::<(Target, String)>);
    // its text, read again after each change, a note's page after each to the notes, named for
    // the chapter it is of
    let text = use_resource(move || async move {
        let _ = (changes(), notes(), confirmed());
        let target = target()?;
        let read = match &target {
            Target::Doc(path) => calls::chapter(project(), plan(), path.clone()).await,
            Target::Node(id) => calls::node_chapter(project(), plan(), id.clone()).await,
        };
        Some((target, read))
    });
    // the page's column, which scrolls, and what it was last scrolled to
    let mut column = use_signal(|| None::<dom::El>);
    let scrolled = use_hook(|| Rc::new(RefCell::new(None::<(Target, String)>)));
    // a chapter come in, or a heading named, scrolls to the heading or else to the chapter's top,
    // while a chapter read again after a change stays where it was
    let on_shown = scrolled.clone();
    use_effect(move || {
        let shown = match &*text.read() {
            Some(Some((target, Ok(_)))) => target.clone(),
            _ => return,
        };
        let at = (shown, anchor());
        if on_shown.borrow().as_ref() == Some(&at) {
            return;
        }
        if let Some(el) = column.peek().as_ref() {
            scroll(el, &at.1);
        }
        *on_shown.borrow_mut() = Some(at);
    });
    // a click on a link: a node's opens it, a chapter's or a note's opens it here, and any other
    // is the browser's, as are the clicks inside a view of the plan, whose sidebar has links of
    // its own
    let on_click = move |event: MouseEvent| {
        let mods = event.modifiers();
        if mods.ctrl() || mods.meta() || mods.shift() || mods.alt() {
            return;
        }
        let Some(clicked) = dom::target(&*event.data()) else {
            return;
        };
        if dom::closest(&clicked, ".reef-app-fence").is_some() {
            return;
        }
        // a tied section's mark opens its code beside the chapter, or closes it again (C191)
        if let Some(anchor) =
            dom::closest(&clicked, "[data-code]").and_then(|mark| dom::attr(&mark, "data-code"))
        {
            event.prevent_default();
            let open = target.peek().clone().map(|chapter| (chapter, anchor));
            let shown = code_open.peek().clone();
            code_open.set(if shown == open { None } else { open });
            return;
        }
        if let Some(id) =
            dom::closest(&clicked, "[data-goto]").and_then(|a| dom::attr(&a, "data-goto"))
        {
            event.prevent_default();
            on_node.call(id);
            return;
        }
        let Some(link) = dom::closest(&clicked, "a[href]") else {
            return;
        };
        let href = dom::attr(&link, "href").unwrap_or_default();
        let (page, anchor) = href.split_once('#').unwrap_or((&href, ""));
        // a note's page, which its link names, else the chapter the link's page is served as, if
        // the book lists it
        let chapter = match dom::attr(&link, "data-note") {
            Some(name) => Some(Target::Doc(note_path(&name))),
            None => match &*book.peek() {
                Some(Ok(book)) => book
                    .chapters()
                    .into_iter()
                    .find(|chapter| chapter.page.as_deref() == Some(page))
                    .and_then(Target::of),
                _ => None,
            },
        };
        let Some(chapter) = chapter else { return };
        event.prevent_default();
        // the chapter shown already scrolls to the heading now, as no new chapter comes
        if target.peek().as_ref() == Some(&chapter)
            && let Some(el) = column.peek().as_ref()
        {
            scroll(el, anchor);
            *scrolled.borrow_mut() = Some((chapter.clone(), anchor.to_string()));
        }
        // a pane keeps the chapter as its own, and the docs' own route is the browser's
        match on_open {
            Some(on_open) => on_open.call(chapter.open(anchor.to_string())),
            None => {
                navigator().push(chapter.route(project(), plan(), anchor.to_string()));
            }
        }
    };
    // a view filling the page takes the whole column, as reef.css has it take mdbook's
    let fills = match &*text.read() {
        Some(Some((_, Ok(Some(text))))) => text
            .runs
            .iter()
            .any(|run| matches!(run, Run::View { spec } if spec.layout == Layout::Page)),
        _ => false,
    };
    let open = target();
    // whether the bar is open, and whether it has been toggled here, which alone slides it, so
    // the kept state read after hydration, or a sidebar resized past half, never animates
    let mut slides = use_signal(|| false);
    let opened = bar();
    let class = [
        Some("reef-app-book"),
        side.then_some("side"),
        opened.then_some("open"),
        slides().then_some("slides"),
    ]
    .into_iter()
    .flatten()
    .collect::<Vec<_>>()
    .join(" ");
    // the toggle names the bar it opens, one for each pane
    let bar_id = if side {
        "reef-app-chapters-side"
    } else {
        "reef-app-chapters-main"
    };
    let on_toggle = move |_| {
        slides.set(true);
        on_bar.call(!opened);
    };
    rsx! {
        div { class,
            // the chapter bar, its box sliding in and out, and its chapters scrolling within it
            nav {
                id: bar_id,
                class: "reef-app-book-bar",
                "aria-label": "The plan's chapters",
                div { class: "reef-app-book-bar-in",
                    match &*book.read() {
                        // keyed by the open chapter, so the sections folded by hand unfold
                        // again for the next one, as mdbook draws each page's bar afresh
                        Some(Ok(book)) => rsx! {
                            ChapterBar {
                                key: "{open:?}",
                                book: book.clone(),
                                open: open.clone(),
                                project: project(),
                                plan: plan(),
                                on_open,
                            }
                        },
                        Some(Err(error)) => rsx! {
                            CallFailed { error: error.clone(), doing: "Reading the plan's docs" }
                        },
                        None => rsx! {
                            p { class: "reef-app-muted", "Loading…" }
                        },
                    }
                }
            }
            div { class: "reef-app-book-pane",
                // the page's menu bar, its toggle at the top left, as mdbook's has it
                div { class: "reef-app-book-menu",
                    button {
                        class: "reef-app-book-toggle",
                        "aria-expanded": "{opened}",
                        "aria-controls": bar_id,
                        title: if opened { "Hide the chapters" } else { "Show the chapters" },
                        "aria-label": if opened { "Hide the chapters" } else { "Show the chapters" },
                        onclick: on_toggle,
                        svg {
                            class: "reef-app-book-toggle-icon",
                            view_box: "0 0 16 16",
                            "aria-hidden": "true",
                            path { d: "M2 4h12M2 8h12M2 12h12" }
                        }
                    }
                }
                div {
                    class: "reef-app-book-page",
                    onmounted: move |event| column.set(dom::mounted(&event.data())),
                    onclick: on_click,
                    main { class: if fills { "reef-app-book-main fills" } else { "reef-app-book-main" },
                        match &*text.read() {
                            Some(Some((_, Ok(Some(text))))) => rsx! {
                                ChapterBody {
                                    project: project(),
                                    plan: plan(),
                                    path: match &open {
                                        Some(Target::Doc(path)) => path.clone(),
                                        _ => String::new(),
                                    },
                                    text: text.clone(),
                                    changes,
                                    on_confirmed: move |_| confirmed += 1,
                                }
                            },
                            Some(Some((Target::Doc(path), Ok(None)))) => rsx! {
                                p { class: "reef-app-muted", "This plan's docs have no doc at " code { "{path}" } "." }
                            },
                            Some(Some((Target::Node(id), Ok(None)))) => rsx! {
                                p { class: "reef-app-muted", "This plan has no node " code { "{id}" } "." }
                            },
                            Some(Some((_, Err(error)))) => rsx! {
                                CallFailed { error: error.clone(), doing: "Reading the chapter" }
                            },
                            Some(None) if matches!(&*book.read(), Some(Ok(_))) => rsx! {
                                p { class: "reef-app-muted", "This plan's book has no chapter to open." }
                            },
                            _ => rsx! {
                                p { class: "reef-app-muted", "Loading…" }
                            },
                        }
                        if !fills {
                            if let Some(Ok(book)) = &*book.read() {
                                PrevNext {
                                    book: book.clone(),
                                    open: open.clone(),
                                    project: project(),
                                    plan: plan(),
                                    on_open,
                                }
                            }
                        }
                    }
                }
                // the open section's code, beside the page, while its chapter shows (C191)
                if let Some(section) = open_code(&text.read(), code_open().as_ref()) {
                    CodeSide {
                        key: "{section.anchor}",
                        project: project(),
                        plan: plan(),
                        path: match &open {
                            Some(Target::Doc(path)) => path.clone(),
                            _ => String::new(),
                        },
                        section,
                        on_close: move |_| code_open.set(None),
                        on_confirmed: move |_| confirmed += 1,
                    }
                }
            }
        }
    }
}

/// The tied section whose code is open beside a chapter, if the chapter shown is the one it was
/// opened in and still ties it
///
/// # Arguments
///
/// * `text` - The chapter shown, as read
/// * `open` - The chapter and anchor whose code was opened, if any was
#[allow(clippy::type_complexity)]
fn open_code(
    text: &Option<Option<(Target, Result<Option<ChapterText>, ServerFnError>)>>,
    open: Option<&(Target, String)>,
) -> Option<reef_model::SectionCode> {
    let (chapter, anchor) = open?;
    match text {
        Some(Some((shown, Ok(Some(text))))) if shown == chapter => text
            .code
            .iter()
            .find(|section| section.anchor == *anchor)
            .cloned(),
        _ => None,
    }
}

/// A tied section's code in a panel at the docs pane's right edge: its head, then its items,
/// each opening its source (C191)
///
/// Escape or its × closes it, and its × takes the focus as it opens.
///
/// # Arguments
///
/// * `project` - The project the plan belongs to
/// * `plan` - The plan's name within it
/// * `path` - The chapter's path from the root of the plan's docs
/// * `section` - The section's tied items
/// * `on_close` - What closing it does
/// * `on_confirmed` - What a confirm that stamped one of its ties does
#[component]
fn CodeSide(
    project: String,
    plan: String,
    path: String,
    section: reef_model::SectionCode,
    on_close: EventHandler<()>,
    on_confirmed: EventHandler<()>,
) -> Element {
    // the section's heading, or the page's lead for the text before its first heading
    let title = match section.title.as_str() {
        "" => "Before the first heading".to_string(),
        title => title.to_string(),
    };
    let flagged = section.flagged();
    let anchor = section.anchor.clone();
    rsx! {
        aside {
            class: "reef-app-code-side",
            "aria-label": "The section's code",
            "data-anchor": "{anchor}",
            onkeydown: move |event| {
                // Escape closes it, and nothing past it, such as the sidebar it sits in
                if event.key() == Key::Escape {
                    event.prevent_default();
                    event.stop_propagation();
                    on_close.call(());
                }
            },
            div { class: "reef-app-code-head",
                span { class: "reef-app-code-label", "Code" }
                span { class: "reef-app-code-title", "{title}" }
                if flagged > 0 {
                    span { class: "reef-app-code-count", "\u{2691} {flagged} flagged" }
                }
                button {
                    r#type: "button",
                    class: "reef-close",
                    title: "Close the section's code",
                    "aria-label": "Close the section's code",
                    onmounted: move |event| {
                        if let Some(el) = dom::mounted(&event.data()) {
                            dom::focus(&el);
                        }
                    },
                    onclick: move |_| on_close.call(()),
                    "\u{00d7}"
                }
            }
            div { class: "reef-app-code-body",
                TiedItems { project, plan, path, section, on_confirmed }
            }
        }
    }
}

/// Scrolls the page's column to a heading in its chapter, or to its top for none
///
/// # Arguments
///
/// * `column` - The column, which scrolls
/// * `anchor` - The heading's id, or empty for the top
fn scroll(column: &dom::El, anchor: &str) {
    // a heading named, if the chapter has it, else the top
    let heading = (!anchor.is_empty())
        .then(|| dom::query(column, &format!("[id=\"{}\"]", anchor.replace('"', "\\\""))))
        .flatten();
    match heading {
        Some(heading) => dom::scroll_to_start(&heading),
        None => dom::scroll_to_top(column),
    }
}

/// The chapter bar: the book's title, then its chapters, parts and separators, each section
/// folding the chapters under it
///
/// A section starts folded unless it holds the open chapter, and a fold or unfold stands until
/// another chapter opens.
///
/// # Arguments
///
/// * `book` - The book
/// * `open` - The chapter open, if one is
/// * `project` - The project the plan belongs to
/// * `plan` - The plan's name within it
/// * `on_open` - What opening a chapter does, or none to push its route
#[component]
fn ChapterBar(
    book: Book,
    open: Option<Target>,
    project: String,
    plan: String,
    on_open: Option<EventHandler<Open>>,
) -> Element {
    // each section folded or unfolded by hand, by its place in the book
    let folds = use_signal(HashMap::<String, bool>::new);
    rsx! {
        if let Some(title) = &book.title {
            p { class: "reef-app-book-title", "{title}" }
        }
        ChapterList {
            items: book.items,
            at: String::new(),
            open,
            project,
            plan,
            folds,
            on_open,
        }
    }
}

/// One list of a book's chapters, each section's own list under it while it is unfolded
///
/// # Arguments
///
/// * `items` - The list's chapters, parts and separators
/// * `at` - The list's place in the book, which each of its items' places start with
/// * `open` - The chapter open, if one is
/// * `project` - The project the plan belongs to
/// * `plan` - The plan's name within it
/// * `folds` - Each section folded or unfolded by hand, by its place
/// * `on_open` - What opening a chapter does, or none to push its route
#[component]
fn ChapterList(
    items: Vec<BookItem>,
    at: String,
    open: Option<Target>,
    project: String,
    plan: String,
    folds: Signal<HashMap<String, bool>>,
    on_open: Option<EventHandler<Open>>,
) -> Element {
    // the list at the book's root, or a section's under it
    let class = if at.is_empty() {
        "reef-app-chapters"
    } else {
        "reef-app-chapters reef-app-section"
    };
    rsx! {
        ol { class,
            for (i, item) in items.into_iter().enumerate() {
                match item {
                    BookItem::Chapter(chapter) => rsx! {
                        ChapterEntry {
                            key: "{i}",
                            chapter,
                            at: format!("{at}{i}."),
                            open: open.clone(),
                            project: project.clone(),
                            plan: plan.clone(),
                            folds,
                            on_open,
                        }
                    },
                    BookItem::Part { title } => rsx! {
                        li { key: "{i}", class: "reef-app-part", "{title}" }
                    },
                    BookItem::Separator => rsx! {
                        li { key: "{i}", class: "reef-app-spacer" }
                    },
                }
            }
        }
    }
}

/// One chapter in the bar: its number and title, a link unless it is a draft or a section with
/// no page, marked if it is open, with a toggle folding the chapters under it
///
/// # Arguments
///
/// * `chapter` - The chapter
/// * `at` - Its place in the book
/// * `open` - The chapter open, if one is
/// * `project` - The project the plan belongs to
/// * `plan` - The plan's name within it
/// * `folds` - Each section folded or unfolded by hand, by its place
/// * `on_open` - What opening a chapter does, or none to push its route
#[component]
fn ChapterEntry(
    chapter: Chapter,
    at: String,
    open: Option<Target>,
    project: String,
    plan: String,
    folds: Signal<HashMap<String, bool>>,
    on_open: Option<EventHandler<Open>>,
) -> Element {
    let mut folds = folds;
    // whether it is open, and whether its section holds the open chapter
    let target = Target::of(&chapter);
    let is_open = open.is_some() && target == open;
    let holds_open = is_open
        || open
            .as_ref()
            .is_some_and(|open| holds(&chapter.items, open));
    // a section is unfolded if it was by hand, else if it holds the open chapter
    let section = !chapter.items.is_empty();
    let unfolded = section && folds.read().get(&at).copied().unwrap_or(holds_open);
    let number = chapter.shown_number();
    let title = chapter.title.clone();
    let class = match (is_open, unfolded) {
        (true, true) => "reef-app-chapter active expanded",
        (true, false) => "reef-app-chapter active",
        (false, true) => "reef-app-chapter expanded",
        (false, false) => "reef-app-chapter",
    };
    let place = at.clone();
    rsx! {
        li { class,
            div { class: "reef-app-chapter-line",
                match target {
                    Some(target) => rsx! {
                        Link {
                            class: if is_open { "active" } else { "" },
                            to: target.route(project.clone(), plan.clone(), String::new()),
                            // a pane opens it as its own, while a click with a modifier still
                            // opens its route in a tab of its own
                            onclick_only: on_open.is_some(),
                            onclick: move |_| {
                                if let Some(on_open) = on_open {
                                    on_open.call(target.open(String::new()));
                                }
                            },
                            if !number.is_empty() {
                                strong { "{number} " }
                            }
                            "{title}"
                        }
                    },
                    None => rsx! {
                        span { class: "reef-app-chapter-draft",
                            if !number.is_empty() {
                                strong { "{number} " }
                            }
                            "{title}"
                        }
                    },
                }
                if section {
                    button {
                        class: "reef-app-fold",
                        "aria-expanded": if unfolded { "true" } else { "false" },
                        title: if unfolded { "Fold {title}" } else { "Unfold {title}" },
                        onclick: move |_| {
                            folds.write().insert(place.clone(), !unfolded);
                        },
                        "❱"
                    }
                }
            }
            if unfolded {
                ChapterList {
                    items: chapter.items,
                    at,
                    open,
                    project,
                    plan,
                    folds,
                    on_open,
                }
            }
        }
    }
}

/// Whether a list of chapters holds one, at any depth
///
/// # Arguments
///
/// * `items` - The list
/// * `target` - The chapter looked for
fn holds(items: &[BookItem], target: &Target) -> bool {
    // a chapter of the list is it, or holds it
    items.iter().any(|item| match item {
        BookItem::Chapter(chapter) => {
            Target::of(chapter).as_ref() == Some(target) || holds(&chapter.items, target)
        }
        BookItem::Part { .. } | BookItem::Separator => false,
    })
}

/// The open chapter's previous and next in the book, as mdbook's arrows lead to them
///
/// # Arguments
///
/// * `book` - The book
/// * `open` - The chapter open, if one is
/// * `project` - The project the plan belongs to
/// * `plan` - The plan's name within it
/// * `on_open` - What opening a chapter does, or none to push its route
#[component]
fn PrevNext(
    book: Book,
    open: Option<Target>,
    project: String,
    plan: String,
    on_open: Option<EventHandler<Open>>,
) -> Element {
    // the chapters it can open, in order, and where the open one is among them
    let chapters = openable(&book);
    let at = open
        .as_ref()
        .and_then(|open| chapters.iter().position(|(target, _)| target == open));
    let Some(at) = at else {
        return rsx! {};
    };
    let route = |(target, chapter): &(Target, &Chapter)| {
        (
            target.route(project.clone(), plan.clone(), String::new()),
            chapter.title.clone(),
            target.open(String::new()),
        )
    };
    let prev = at.checked_sub(1).and_then(|i| chapters.get(i)).map(route);
    let next = chapters.get(at + 1).map(route);
    rsx! {
        nav { class: "reef-app-book-nav", "aria-label": "The chapters before and after",
            if let Some((to, title, at)) = prev {
                Link {
                    class: "reef-app-book-prev",
                    to,
                    title: "Previous chapter: {title}",
                    onclick_only: on_open.is_some(),
                    onclick: move |_| {
                        if let Some(on_open) = on_open {
                            on_open.call(at.clone());
                        }
                    },
                    span { class: "reef-app-book-arrow", "‹" }
                    span { class: "reef-app-book-near", "{title}" }
                }
            }
            if let Some((to, title, at)) = next {
                Link {
                    class: "reef-app-book-next",
                    to,
                    title: "Next chapter: {title}",
                    onclick_only: on_open.is_some(),
                    onclick: move |_| {
                        if let Some(on_open) = on_open {
                            on_open.call(at.clone());
                        }
                    },
                    span { class: "reef-app-book-near", "{title}" }
                    span { class: "reef-app-book-arrow", "›" }
                }
            }
        }
    }
}

/// A chapter's text: each run of HTML as it was rendered, and each fence's view of the plan,
/// which reads the plan's payload once for every view it holds
///
/// # Arguments
///
/// * `project` - The project the plan belongs to
/// * `plan` - The plan's name within it
/// * `path` - The chapter's path from the root of the plan's docs, or empty for a node's body
/// * `text` - The chapter's text
/// * `changes` - How many changes to the plan have come
/// * `on_confirmed` - What a confirm of one of a note's ties does (C191)
#[component]
fn ChapterBody(
    project: String,
    plan: String,
    path: String,
    text: ChapterText,
    changes: ReadSignal<u64>,
    on_confirmed: EventHandler<()>,
) -> Element {
    // a note's page lists its code below its text, where a page's sections open theirs beside
    // it (C191)
    let note_code = match is_note_path(&path) {
        true => text.code.first().cloned(),
        false => None,
    };
    // a chapter with a view of the plan reads its payload, and one with none never does
    let body = match text.has_views() {
        true => rsx! {
            Fenced { project: project.clone(), plan: plan.clone(), runs: text.runs, changes }
        },
        false => rsx! {
            Runs { project: project.clone(), plan: plan.clone(), runs: text.runs, changes, payload: None }
        },
    };
    rsx! {
        {body}
        if let Some(section) = note_code {
            section { class: "reef-app-note-code",
                h2 { "Code" }
                p { class: "reef-app-muted",
                    "The items this note ties, as central reef keeps them. A flagged one changed since the note was written."
                }
                TiedItems { project, plan, path, section, on_confirmed }
            }
        }
    }
}

/// A chapter's text with views of the plan in it, over one read of the plan's payload
///
/// # Arguments
///
/// * `project` - The project the plan belongs to
/// * `plan` - The plan's name within it
/// * `runs` - The chapter's runs
/// * `changes` - How many changes to the plan have come, which read the payload again
#[component]
fn Fenced(project: String, plan: String, runs: Vec<Run>, changes: ReadSignal<u64>) -> Element {
    // the plan's payload, named for its plan, read in the client and again after each change
    let (read_project, read_plan) = (project.clone(), plan.clone());
    let payload = use_resource(move || {
        let (project, plan) = (read_project.clone(), read_plan.clone());
        async move {
            let _ = changes();
            let name = format!("{project}/{plan}");
            calls::payload(project, plan)
                .await
                .map(|payload| -> Keyed { (name, payload) })
        }
    });
    rsx! {
        Runs { project, plan, runs, changes, payload: Some(payload) }
    }
}

/// A chapter's runs in order: HTML as it was rendered, each view as a canvas of the plan at
/// what its fence asks for, and a fence that can't be read saying why
///
/// # Arguments
///
/// * `project` - The project the plan belongs to
/// * `plan` - The plan's name within it
/// * `runs` - The chapter's runs
/// * `changes` - How many changes to the plan have come
/// * `payload` - The plan's payload, read for a chapter with views
#[component]
fn Runs(
    project: String,
    plan: String,
    runs: Vec<Run>,
    changes: ReadSignal<u64>,
    payload: Option<Resource<Result<Keyed, ServerFnError>>>,
) -> Element {
    rsx! {
        for (i, run) in runs.into_iter().enumerate() {
            match run {
                Run::Html { html } => rsx! {
                    div { key: "{i}", class: "reef-app-run", dangerous_inner_html: "{html}" }
                },
                // a view is keyed by what it shows, so an edited fence draws afresh and one
                // read again as it was stays as the reader left it
                Run::View { spec } => {
                    let shows = serde_json::to_string(&spec).unwrap_or_default();
                    let fills = spec.layout == Layout::Page;
                    match payload {
                        Some(payload) => rsx! {
                            div {
                                key: "{i}:{shows}",
                                class: if fills { "reef-app-fence fills" } else { "reef-app-fence" },
                                Canvas {
                                    project: project.clone(),
                                    plan: plan.clone(),
                                    payload,
                                    changes,
                                    spec: Some(spec),
                                }
                            }
                        },
                        None => rsx! {},
                    }
                }
                Run::Unread { error } => rsx! {
                    p { key: "{i}", class: "reef-app-error reef-app-fence-unread",
                        "This view of the plan can't be drawn: {error}"
                    }
                },
            }
        }
    }
}
