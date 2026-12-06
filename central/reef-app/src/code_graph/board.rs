//! The code graph's board: its SVG, panned, zoomed and clicked, drawing the graph through the
//! canvas's own `Diagram`
//!
//! Its arrowhead is named `reef-arrow-code`, apart from the plan's `reef-arrow-app`, since both
//! boards can be on the page at once, one in each pane. A selected item's arrows and the boxes
//! at their ends are drawn full and the rest faded (C203), through the `sifted` set the plan's
//! filters light, under the board's own `reef-picked` class. A right-click on a fn's box, or a
//! long press, draws its calls, and in a calls graph a press on a fn's `+N calls` pill opens
//! them in place (C208).

use dioxus::prelude::*;
use std::collections::HashSet;

use super::CodeView;
use crate::canvas::dom;
use crate::canvas::{Diagram, Hit, use_hits};

/// The name the board's arrowhead marker is drawn under
const UID: &str = "code";

/// A pointer pressed on the board: where, whether it has moved, and what it was pressed on
#[derive(Debug, Clone, PartialEq)]
struct Press {
    /// Where it went down, in client pixels
    x: f64,
    /// Where it went down, in client pixels
    y: f64,
    /// Whether it has moved far enough to be a pan
    moved: bool,
    /// The box, group or toggle it went down on, if any
    hit: Option<Hit>,
    /// Whether it went down on a fn's `+N calls` pill, which opens its calls in place (C208)
    pill: bool,
}

/// The code graph's SVG: pan, pinch, wheel, clicks and hover, over the graph
#[component]
pub fn CodeBoard() -> Element {
    let mut code = use_context::<CodeView>();
    // what each box's own handlers say the pointer is on, and the pointers down
    let hits = use_hits();
    let mut press = use_signal(|| None::<Press>);
    let mut pointers = use_signal(Vec::<(i32, f64, f64)>::new);
    let mut pinch = use_signal(|| None::<f64>);
    let mut panning = use_signal(|| false);
    // what a press with another button than the main one went down on, for a context menu
    let mut context = use_signal(|| None::<Hit>);
    // the item selected, and the lineage the hover lights
    let sel = use_memo(move || {
        let id = code.selected.read().clone()?;
        let d = code.shown.read().clone()?;
        d.0.graph.index_of(&id).and_then(|n| d.0.scene.item_of(n))
    });
    let lit = use_memo(move || {
        let (item, at) = (*code.hover.read())?;
        let d = code.shown.read().clone()?;
        (d.0.draws == at && item < d.0.scene.vis.items.len()).then(|| d.0.scene.lineage(item))
    });
    // the selected item, the boxes at the ends of its arrows, and the open groups holding them,
    // drawn full while the rest fades (C203)
    let sifted = use_memo(move || {
        let item = sel()?;
        let d = code.shown.read().clone()?;
        Some(picked(&d.0.scene.vis, item))
    });
    let class = format!(
        "reef-svg{}{}{}",
        if lit.read().is_some() {
            " reef-dim"
        } else {
            ""
        },
        if sifted.read().is_some() {
            " reef-picked"
        } else {
            ""
        },
        if panning() { " reef-panning" } else { "" },
    );
    let transform = code.camera.read().transform();
    rsx! {
        svg {
            class,
            xmlns: "http://www.w3.org/2000/svg",
            role: "img",
            "aria-label": "Code graph",
            onmounted: move |event| {
                // measured in its font from now on, and laid out for its size
                let Some(el) = dom::mounted(&event.data()) else {
                    return;
                };
                code.measure.set(Some(std::rc::Rc::new(dom::Measure::new(&el))));
                code.svg.set(Some(el));
            },
            onresize: move |_| code.resized(),
            onpointerdown: move |event| {
                let c = event.client_coordinates();
                let (x, y) = (c.x, c.y);
                let id = event.pointer_id();
                // a mouse presses with its main button alone, another's kept for its context menu
                if event.pointer_type() == "mouse"
                    && event.trigger_button() != Some(dioxus::html::input_data::MouseButton::Primary)
                {
                    context.set(hits.take_press());
                    return;
                }
                // whether it went down on a fn's `+N calls` pill (C208)
                let pill = dom::target(&*event.data())
                    .is_some_and(|el| dom::closest(&el, ".k-calls").is_some());
                if let Some(svg) = code.svg.peek().as_ref() {
                    dom::capture(svg, id);
                }
                pointers.with_mut(|p| {
                    p.retain(|q| q.0 != id);
                    p.push((id, x, y));
                });
                let hit = hits.take_press();
                if pointers.peek().len() == 1 {
                    press.set(Some(Press { x, y, moved: false, hit, pill }));
                } else {
                    press.set(None);
                    pinch.set(None);
                }
            },
            onpointermove: move |event| {
                let c = event.client_coordinates();
                let (x, y) = (c.x, c.y);
                let id = event.pointer_id();
                // the box the pointer moved over, if it said so
                let over = hits.take_over();
                let Some(at) = pointers.peek().iter().position(|p| p.0 == id) else {
                    // with nothing pressed, the box under the pointer lights its lineage
                    let now = over.zip(code.drawn().map(|d| d.draws));
                    if *code.hover.peek() != now {
                        code.hover.set(now);
                    }
                    return;
                };
                let (_, px, py) = pointers.peek()[at];
                pointers.write()[at] = (id, x, y);
                // two pointers pinch to zoom about their middle
                if pointers.peek().len() >= 2 {
                    let (a, b) = (pointers.peek()[0], pointers.peek()[1]);
                    let d = ((a.1 - b.1).powi(2) + (a.2 - b.2).powi(2)).sqrt();
                    let (mx, my) = code.local((a.1 + b.1) / 2.0, (a.2 + b.2) / 2.0);
                    if let Some(prev) = *pinch.peek()
                        && prev > 0.0
                    {
                        code.camera.write().zoom_at(d / prev, mx, my);
                    }
                    pinch.set(Some(d));
                    return;
                }
                // one pointer pans, once it has moved past a click's wobble
                let Some(mut p) = press.peek().clone() else {
                    return;
                };
                if !p.moved && ((x - p.x).powi(2) + (y - p.y).powi(2)).sqrt() > 4.0 {
                    p.moved = true;
                    press.set(Some(p.clone()));
                    panning.set(true);
                }
                if p.moved {
                    let mut cam = code.camera.write();
                    cam.tx += x - px;
                    cam.ty += y - py;
                }
            },
            onpointerup: move |event| {
                released(code, event.pointer_id(), false, press, pointers, pinch, panning);
            },
            onpointercancel: move |event| {
                released(code, event.pointer_id(), true, press, pointers, pinch, panning);
            },
            oncontextmenu: move |event| {
                // a right-click, or a long press, on a box asks for no menu: a fn's draws its
                // calls, or opens them in place in a calls graph (C208)
                let pressed = press.peek().as_ref().and_then(|p| p.hit);
                let hit = context.take().or(pressed);
                let Some(Hit::Item(item)) = hit else {
                    return;
                };
                event.prevent_default();
                // a long press is no click once its menu is asked for
                press.set(None);
                code.context(item);
            },
            onpointerleave: move |_| {
                if code.hover.peek().is_some() {
                    code.hover.set(None);
                }
            },
            onwheel: move |event| {
                // the board fills its pane, so a plain wheel zooms
                event.prevent_default();
                let dy = match event.delta() {
                    dioxus::html::geometry::WheelDelta::Pixels(v) => v.y,
                    dioxus::html::geometry::WheelDelta::Lines(v) => v.y * 16.0,
                    dioxus::html::geometry::WheelDelta::Pages(v) => v.y * 400.0,
                }
                .clamp(-120.0, 120.0);
                let c = event.client_coordinates();
                let (sx, sy) = code.local(c.x, c.y);
                code.camera.write().zoom_at((-dy * 0.004).exp(), sx, sy);
                code.keep();
            },
            defs {
                marker {
                    id: "reef-arrow-{UID}",
                    view_box: "0 0 10 10",
                    ref_x: "9",
                    ref_y: "5",
                    marker_units: "userSpaceOnUse",
                    marker_width: "9",
                    marker_height: "9",
                    orient: "auto-start-reverse",
                    path { class: "reef-arrowhead", d: "M0,0 L10,5 L0,10 z" }
                }
            }
            g { class: "reef-viewport", transform,
                Diagram { shown: code.shown, sel, lit, sifted, uid: UID.to_string(), hits }
            }
        }
    }
}

/// A pointer let go of the board: a press that didn't move opens, selects, toggles or lets go
///
/// # Arguments
///
/// * `code` - The code graph
/// * `id` - The pointer's id
/// * `cancel` - Whether the browser took the pointer away, which is never a click
/// * `press` - The press, if one pointer was down
/// * `pointers` - The pointers down
/// * `pinch` - The pinch's last span
/// * `panning` - Whether the board is being panned
fn released(
    code: CodeView,
    id: i32,
    cancel: bool,
    mut press: Signal<Option<Press>>,
    mut pointers: Signal<Vec<(i32, f64, f64)>>,
    mut pinch: Signal<Option<f64>>,
    mut panning: Signal<bool>,
) {
    // the pointer is up, and a pinch with one finger left is over
    pointers.write().retain(|p| p.0 != id);
    if pointers.peek().len() < 2 {
        pinch.set(None);
    }
    // a pan or a pinch over keeps the camera where it left it
    if *panning.peek() {
        panning.set(false);
        code.keep();
    } else if pointers.peek().is_empty() && press.peek().is_none() {
        code.keep();
    }
    let Some(p) = press.take() else { return };
    if p.moved || cancel {
        return;
    }
    // a click: on a toggle, a fn's `+N calls` pill (C208), a box or a group, or on nothing
    match p.hit {
        Some(Hit::Toggle(item)) => code.toggle(item),
        Some(Hit::Item(item)) if p.pill => code.context(item),
        Some(Hit::Item(item)) => code.clicked(Some(item)),
        None => code.clicked(None),
    }
}

/// The items a selection lights: the selected item, the boxes at the ends of every arrow into or
/// out of it, and the open groups holding any of them (C203)
///
/// # Arguments
///
/// * `vis` - What is drawn
/// * `item` - The selected item's box in the drawing
pub fn picked(vis: &reef_model::Visible, item: usize) -> HashSet<usize> {
    // it, and the other end of each of its arrows
    let mut lit = HashSet::from([item]);
    for edge in &vis.edges {
        if edge.from == item {
            lit.insert(edge.to);
        }
        if edge.to == item {
            lit.insert(edge.from);
        }
    }
    // and the open groups holding any of them, so their frames stay drawn
    let ends: Vec<usize> = lit.iter().copied().collect();
    for end in ends {
        let mut parent = vis.items.get(end).and_then(|it| it.parent);
        while let Some(group) = parent {
            lit.insert(group);
            parent = vis.items[group].parent;
        }
    }
    lit
}
