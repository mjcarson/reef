//! The sidebar floating free of the stage's right edge, as a panel over the plan's page (C125)
//!
//! The panel's place and size are in the window's pixels, kept inside the window and no smaller
//! than its least size. Its head moves it, its edges and corners resize it, and the arrow keys do
//! either from a grip with the focus. Its *Dock*, or its head dropped on the stage's right edge,
//! docks it again at the width it had docked. The browser keeps its place and size beside the
//! docked width, and the sidebar is drawn in the same slot either way, so floating it or docking
//! it keeps its tabs' state.

use super::dom::{self, Bounds, El};
use super::{SIDE_MIN_W, SIDE_STEP, View};
use dioxus::html::input_data::MouseButton;
use dioxus::prelude::*;
use serde::{Deserialize, Serialize};

/// The key the browser keeps the floating panel's place and size under, beside the docked width's
pub const FLOAT_KEY: &str = "reef:side-float:page";
/// The narrowest the floating panel can be, as narrow as the docked sidebar can be dragged
pub const FLOAT_MIN_W: f64 = SIDE_MIN_W;
/// The shortest the floating panel can be
pub const FLOAT_MIN_H: f64 = 160.0;
/// How near the stage's right edge a pointer dragging the panel's head docks it on a drop
pub const DOCK_NEAR: f64 = 48.0;

/// The floating panel's place and size, in the window's pixels
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Rect {
    /// Its left edge, from the window's
    pub x: f64,
    /// Its top edge, from the window's
    pub y: f64,
    /// Its width
    pub w: f64,
    /// Its height
    pub h: f64,
}

/// The least size a panel can have in a window: its own, or the window's where that is smaller
///
/// # Arguments
///
/// * `win_w` - The window's width
/// * `win_h` - The window's height
fn least(win_w: f64, win_h: f64) -> (f64, f64) {
    (FLOAT_MIN_W.min(win_w), FLOAT_MIN_H.min(win_h))
}

impl Rect {
    /// The panel kept inside a window: no smaller than its least size, unless the window is, and
    /// moved back inside it where it reaches past an edge
    ///
    /// A window with no size, as the server has, leaves it as it is.
    ///
    /// # Arguments
    ///
    /// * `win_w` - The window's width
    /// * `win_h` - The window's height
    ///
    /// # Examples
    ///
    /// ```
    /// use reef_app::canvas::float::Rect;
    ///
    /// // a panel reaching past the window's right edge comes back inside it
    /// let rect = Rect { x: 900.0, y: 10.0, w: 300.0, h: 400.0 };
    /// assert_eq!(rect.kept_in(1000.0, 800.0), Rect { x: 700.0, y: 10.0, w: 300.0, h: 400.0 });
    /// ```
    pub fn kept_in(self, win_w: f64, win_h: f64) -> Rect {
        // a window with no size has nothing to keep the panel in
        if win_w <= 0.0 || win_h <= 0.0 {
            return self;
        }
        // no smaller than the least size and no bigger than the window
        let (min_w, min_h) = least(win_w, win_h);
        let w = self.w.max(min_w).min(win_w);
        let h = self.h.max(min_h).min(win_h);
        // then moved back inside it
        let x = self.x.min(win_w - w).max(0.0);
        let y = self.y.min(win_h - h).max(0.0);
        Rect { x, y, w, h }
    }

    /// The panel dragged by one of its grips, from where it was as the drag began
    ///
    /// Its head moves all of it, and an edge or a corner moves its own sides only. Either stops
    /// at the window's edges, and a side stops short of making the panel smaller than its least
    /// size. The pointer's move is measured from where the drag began, so a stop never drifts.
    ///
    /// # Arguments
    ///
    /// * `handle` - The grip dragged
    /// * `dx` - How far right the pointer has moved since the drag began
    /// * `dy` - How far down it has moved
    /// * `win_w` - The window's width
    /// * `win_h` - The window's height
    ///
    /// # Examples
    ///
    /// ```
    /// use reef_app::canvas::float::{Handle, Rect};
    ///
    /// let rect = Rect { x: 100.0, y: 100.0, w: 400.0, h: 500.0 };
    /// // its left edge dragged left widens it, its right edge staying put
    /// assert_eq!(rect.dragged(Handle::W, -50.0, 30.0, 1200.0, 800.0),
    ///            Rect { x: 50.0, y: 100.0, w: 450.0, h: 500.0 });
    /// // its head dragged far past the window stops at its edge
    /// assert_eq!(rect.dragged(Handle::Head, 5000.0, 0.0, 1200.0, 800.0),
    ///            Rect { x: 800.0, y: 100.0, w: 400.0, h: 500.0 });
    /// ```
    pub fn dragged(self, handle: Handle, dx: f64, dy: f64, win_w: f64, win_h: f64) -> Rect {
        // a window with no size has nothing to drag the panel in
        if win_w <= 0.0 || win_h <= 0.0 {
            return self;
        }
        // the head moves the whole panel, kept in the window
        if handle == Handle::Head {
            let moved = Rect {
                x: self.x + dx,
                y: self.y + dy,
                ..self
            };
            return moved.kept_in(win_w, win_h);
        }
        // each side the grip holds moves, short of the least size and inside the window
        let (min_w, min_h) = least(win_w, win_h);
        let sides = handle.sides();
        let (mut left, mut right) = (self.x, self.x + self.w);
        let (mut top, mut bottom) = (self.y, self.y + self.h);
        if sides.left {
            left = (left + dx).min(right - min_w).max(0.0);
        }
        if sides.right {
            right = (right + dx).max(left + min_w).min(win_w);
        }
        if sides.top {
            top = (top + dy).min(bottom - min_h).max(0.0);
        }
        if sides.bottom {
            bottom = (bottom + dy).max(top + min_h).min(win_h);
        }
        Rect {
            x: left,
            y: top,
            w: right - left,
            h: bottom - top,
        }
    }

    /// The panel as the browser kept it, if what it kept is a place and a size
    ///
    /// # Arguments
    ///
    /// * `stored` - What the browser kept
    ///
    /// # Examples
    ///
    /// ```
    /// use reef_app::canvas::float::Rect;
    ///
    /// let rect = Rect { x: 40.0, y: 60.0, w: 320.0, h: 480.0 };
    /// assert_eq!(Rect::from_stored(&rect.to_stored()), Some(rect));
    /// assert_eq!(Rect::from_stored("docked"), None);
    /// assert_eq!(Rect::from_stored(r#"{"x":0,"y":0,"w":0,"h":300}"#), None);
    /// ```
    pub fn from_stored(stored: &str) -> Option<Rect> {
        serde_json::from_str::<Rect>(stored)
            .ok()
            .filter(|rect| rect.w > 0.0 && rect.h > 0.0)
    }

    /// The panel as the browser keeps it
    pub fn to_stored(&self) -> String {
        serde_json::to_string(self).unwrap_or_default()
    }
}

/// A grip of the floating panel: its head, which moves it, or an edge or a corner, which resize it
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Handle {
    /// The panel's head, which moves all of it
    Head,
    /// Its top edge
    N,
    /// Its bottom edge
    S,
    /// Its right edge
    E,
    /// Its left edge
    W,
    /// Its top right corner
    NE,
    /// Its top left corner
    NW,
    /// Its bottom right corner
    SE,
    /// Its bottom left corner
    SW,
}

/// The sides of the panel a grip moves
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Sides {
    /// Its left edge
    pub left: bool,
    /// Its right edge
    pub right: bool,
    /// Its top edge
    pub top: bool,
    /// Its bottom edge
    pub bottom: bool,
}

impl Handle {
    /// Every edge and corner, in the order the panel draws their grips
    pub const EDGES: [Handle; 8] = [
        Handle::N,
        Handle::S,
        Handle::E,
        Handle::W,
        Handle::NE,
        Handle::NW,
        Handle::SE,
        Handle::SW,
    ];

    /// The sides the grip moves: all four together for the head, which moves the whole panel
    ///
    /// # Examples
    ///
    /// ```
    /// use reef_app::canvas::float::{Handle, Sides};
    ///
    /// assert_eq!(Handle::NE.sides(), Sides { right: true, top: true, ..Sides::default() });
    /// ```
    pub fn sides(self) -> Sides {
        // what each grip holds
        let (left, right, top, bottom) = match self {
            Handle::Head => (true, true, true, true),
            Handle::N => (false, false, true, false),
            Handle::S => (false, false, false, true),
            Handle::E => (false, true, false, false),
            Handle::W => (true, false, false, false),
            Handle::NE => (false, true, true, false),
            Handle::NW => (true, false, true, false),
            Handle::SE => (false, true, false, true),
            Handle::SW => (true, false, false, true),
        };
        Sides {
            left,
            right,
            top,
            bottom,
        }
    }

    /// The grip's name, as its `data-grip` says it
    pub fn key(self) -> &'static str {
        match self {
            Handle::Head => "head",
            Handle::N => "n",
            Handle::S => "s",
            Handle::E => "e",
            Handle::W => "w",
            Handle::NE => "ne",
            Handle::NW => "nw",
            Handle::SE => "se",
            Handle::SW => "sw",
        }
    }

    /// The pointer's cursor over the grip, and while it drags it
    pub fn cursor(self) -> &'static str {
        match self {
            Handle::Head => "grabbing",
            Handle::N | Handle::S => "ns-resize",
            Handle::E | Handle::W => "ew-resize",
            Handle::NE | Handle::SW => "nesw-resize",
            Handle::NW | Handle::SE => "nwse-resize",
        }
    }

    /// What the grip is named to a screen reader
    pub fn label(self) -> &'static str {
        match self {
            Handle::Head => "Move the sidebar",
            Handle::N => "Resize the sidebar from its top",
            Handle::S => "Resize the sidebar from its bottom",
            Handle::E => "Resize the sidebar from its right",
            Handle::W => "Resize the sidebar from its left",
            Handle::NE => "Resize the sidebar from its top right corner",
            Handle::NW => "Resize the sidebar from its top left corner",
            Handle::SE => "Resize the sidebar from its bottom right corner",
            Handle::SW => "Resize the sidebar from its bottom left corner",
        }
    }

    /// What the grip says over it
    pub fn title(self) -> &'static str {
        match self {
            Handle::Head => "Drag to move · drop on the right edge to dock · arrows move it",
            _ => "Drag to resize · arrows resize it",
        }
    }

    /// An edge's orientation as a separator: a top or bottom edge lies across, a side upright,
    /// and a corner or the head has none
    pub fn orientation(self) -> Option<&'static str> {
        match self {
            Handle::N | Handle::S => Some("horizontal"),
            Handle::E | Handle::W => Some("vertical"),
            _ => None,
        }
    }
}

/// Whether a pointer dragging the panel's head is near enough the stage's right edge to dock it
/// there on a drop: within [`DOCK_NEAR`] of the edge or past it, beside the stage
///
/// # Arguments
///
/// * `x` - The pointer's client x
/// * `y` - The pointer's client y
/// * `stage` - The stage's box
///
/// # Examples
///
/// ```
/// use reef_app::canvas::dom::Bounds;
/// use reef_app::canvas::float::near_dock;
///
/// let stage = Bounds { left: 0.0, top: 50.0, width: 1000.0, height: 700.0 };
/// assert!(near_dock(980.0, 300.0, &stage));
/// assert!(!near_dock(900.0, 300.0, &stage));
/// assert!(!near_dock(980.0, 20.0, &stage));
/// ```
pub fn near_dock(x: f64, y: f64, stage: &Bounds) -> bool {
    x >= stage.right() - DOCK_NEAR && y >= stage.top && y <= stage.top + stage.height
}

/// How far an arrow key steps a grip, right and down
///
/// # Arguments
///
/// * `key` - The key pressed
fn step(key: &Key) -> Option<(f64, f64)> {
    match key {
        Key::ArrowLeft => Some((-SIDE_STEP, 0.0)),
        Key::ArrowRight => Some((SIDE_STEP, 0.0)),
        Key::ArrowUp => Some((0.0, -SIDE_STEP)),
        Key::ArrowDown => Some((0.0, SIDE_STEP)),
        _ => None,
    }
}

/// The window's size, which the panel is kept in
fn window() -> (f64, f64) {
    (dom::viewport_width(), dom::viewport_height())
}

/// The panel's place and size as the browser kept them, kept in the window as it is now
pub(super) fn load() -> Option<Rect> {
    // read once the page is live, since the server's markup had none of it
    let (win_w, win_h) = window();
    dom::load(FLOAT_KEY)
        .and_then(|stored| Rect::from_stored(&stored))
        .map(|rect| rect.kept_in(win_w, win_h))
}

/// A pointer dragging one of the floating panel's grips
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FloatDrag {
    /// The pointer
    pointer: i32,
    /// The grip it holds
    handle: Handle,
    /// Where it went down, in client pixels
    x: f64,
    /// Where it went down, in client pixels
    y: f64,
    /// The panel as it was then
    from: Rect,
    /// Whether it has moved since
    moved: bool,
}

impl FloatDrag {
    /// The pointer's cursor while it drags, wherever it goes
    pub(super) fn cursor(&self) -> &'static str {
        self.handle.cursor()
    }
}

impl View {
    /// Whether the sidebar can float: on the plan's page only, since a fence's view sits in a
    /// chapter's text
    pub fn floats(self) -> bool {
        self.panes.is_some()
    }

    /// Whether the sidebar floats now, for an event or a timer, which draws nothing
    pub(super) fn floating_now(self) -> bool {
        self.floating.peek().is_some()
    }

    /// Floats the sidebar where it is docked: at the stage's right edge, as wide as it is drawn
    /// there and as tall as the stage
    pub fn detach(mut self) {
        // the docked sidebar's own box
        let Some(stage) = self.stage.peek().as_ref().map(dom::bounds) else {
            return;
        };
        let w = self.side_width(stage.width);
        let (win_w, win_h) = window();
        let rect = Rect {
            x: stage.right() - w,
            y: stage.top,
            w,
            h: stage.height,
        }
        .kept_in(win_w, win_h);
        // floated there, and kept for the next view
        self.floating.set(Some(rect));
        self.save_float();
    }

    /// Docks the floating sidebar at the stage's right edge again, at the width it had docked
    pub fn dock(mut self) {
        self.floating.set(None);
        if *self.dock_near.peek() {
            self.dock_near.set(false);
        }
        dom::forget(FLOAT_KEY);
    }

    /// Keeps the floating panel inside the window, as the window changes size
    pub(super) fn keep_float_in(mut self) {
        let Some(rect) = *self.floating.peek() else {
            return;
        };
        let (win_w, win_h) = window();
        let kept = rect.kept_in(win_w, win_h);
        if kept != rect {
            self.floating.set(Some(kept));
        }
    }

    /// Keeps the floating panel's place and size, for the next view
    fn save_float(self) {
        if let Some(rect) = *self.floating.peek() {
            dom::store(FLOAT_KEY, &rect.to_stored());
        }
    }
}

/// The sidebar's slot: the floating panel, with its head and its grips, or nothing of its own
/// while the sidebar is docked
///
/// The sidebar is drawn in this one place either way, so floating it or docking it keeps its
/// tabs' state, such as the Changes tab's open files and the editor's unsaved YAML.
///
/// # Arguments
///
/// * `children` - The sidebar, or nothing when none shows
#[component]
pub(super) fn SideSlot(children: Element) -> Element {
    let view = use_context::<View>();
    // floating only while there is a sidebar to float
    let rect = (*view.floating.read()).filter(|_| view.side_shown());
    let floating = rect.is_some();
    // its place and size, and its left edge again for a chapter bar opened to its left from the
    // docs in it, which stops at the window's edge (C179)
    let style = rect.map(|r| {
        format!(
            "left: {:.0}px; top: {:.0}px; width: {:.0}px; height: {:.0}px; --reef-float-x: {:.0}px",
            r.x, r.y, r.w, r.h, r.x
        )
    });
    rsx! {
        div {
            class: if floating { "reef-float" } else { "reef-side-slot" },
            style,
            if floating {
                FloatGrip { handle: Handle::Head }
            }
            {children}
            if floating {
                for handle in Handle::EDGES {
                    FloatGrip { key: "{handle.key()}", handle }
                }
            }
        }
    }
}

/// A grip of the floating panel: dragged, or stepped by the arrow keys, to move or resize it
///
/// # Arguments
///
/// * `handle` - Which grip it is
#[component]
fn FloatGrip(handle: Handle) -> Element {
    let mut view = use_context::<View>();
    let mut grip = use_signal(|| None::<El>);
    let head = handle == Handle::Head;
    // a grip gone mid-drag, as the sidebar closes, never hears its pointer let go, so its drag
    // ends here, or the canvas would keep its cursor and the dock's zone
    use_drop(move || forget_drag(view, handle));
    rsx! {
        div {
            class: if head { "reef-float-head" } else { "reef-float-grip" },
            "data-grip": handle.key(),
            role: (!head).then_some("separator"),
            "aria-orientation": handle.orientation(),
            "aria-label": handle.label(),
            tabindex: "0",
            title: handle.title(),
            onmounted: move |event| grip.set(dom::mounted(&event.data())),
            onpointerdown: move |event| {
                // the main button alone drags, from where the panel is now
                if event.trigger_button() != Some(MouseButton::Primary) {
                    return;
                }
                let Some(from) = *view.floating.peek() else {
                    return;
                };
                event.prevent_default();
                if let Some(el) = grip.peek().as_ref() {
                    dom::capture(el, event.pointer_id());
                    dom::focus(el);
                }
                let (x, y) = super::point(&event);
                view.float_drag.set(Some(FloatDrag { pointer: event.pointer_id(), handle, x, y, from, moved: false }));
            },
            onpointermove: move |event| dragged(view, &event),
            onpointerup: move |event| let_go(view, grip, event.pointer_id(), false),
            onpointercancel: move |event| let_go(view, grip, event.pointer_id(), true),
            onkeydown: move |event| {
                // an arrow steps the grip, as a drag of that far would
                let Some((dx, dy)) = step(&event.key()) else {
                    return;
                };
                let Some(rect) = *view.floating.peek() else {
                    return;
                };
                event.prevent_default();
                event.stop_propagation();
                let (win_w, win_h) = window();
                view.floating.set(Some(rect.dragged(handle, dx, dy, win_w, win_h)));
                view.save_float();
            },
        }
    }
}

/// A pointer dragging a grip moved: the panel follows it, and a head near the stage's right edge
/// lights the dock's zone
///
/// # Arguments
///
/// * `view` - The view
/// * `event` - The pointer's move
fn dragged(mut view: View, event: &PointerEvent) {
    // only the pointer that pressed the grip drags it
    let Some(mut drag) = *view.float_drag.peek() else {
        return;
    };
    if drag.pointer != event.pointer_id() {
        return;
    }
    if !drag.moved {
        drag.moved = true;
        view.float_drag.set(Some(drag));
    }
    // the panel as it was when the drag began, moved as far as the pointer has
    let (x, y) = super::point(event);
    let (win_w, win_h) = window();
    let rect = drag
        .from
        .dragged(drag.handle, x - drag.x, y - drag.y, win_w, win_h);
    if *view.floating.peek() != Some(rect) {
        view.floating.set(Some(rect));
    }
    // a head dragged near the stage's right edge lights where it would dock
    if drag.handle == Handle::Head {
        let stage = view
            .stage
            .peek()
            .as_ref()
            .map(dom::bounds)
            .unwrap_or_default();
        let near = near_dock(x, y, &stage);
        if *view.dock_near.peek() != near {
            view.dock_near.set(near);
        }
    }
}

/// A grip let go: a head dropped on the stage's right edge docks the panel, and any other drag
/// that moved it keeps where it was let go
///
/// # Arguments
///
/// * `view` - The view
/// * `grip` - The grip's element
/// * `pointer` - The pointer let go
/// * `cancel` - Whether the browser took the pointer away, which never docks
fn let_go(mut view: View, grip: Signal<Option<El>>, pointer: i32, cancel: bool) {
    // only the pointer that pressed the grip lets it go
    let Some(drag) = *view.float_drag.peek() else {
        return;
    };
    if drag.pointer != pointer {
        return;
    }
    view.float_drag.set(None);
    if let Some(el) = grip.peek().as_ref() {
        dom::release(el, pointer);
    }
    // the zone goes out, docking the panel if it was lit
    let near = *view.dock_near.peek();
    if near {
        view.dock_near.set(false);
    }
    if drag.handle == Handle::Head && near && !cancel {
        view.dock();
    } else if drag.moved {
        view.save_float();
    }
}

/// Ends a grip's drag, if it holds one, for a grip gone before its pointer let go
///
/// The view may be gone too, as the whole canvas is, so nothing is written then.
///
/// # Arguments
///
/// * `view` - The view
/// * `handle` - The grip gone
fn forget_drag(view: View, handle: Handle) {
    // only a drag this grip holds, of a view still there
    let held = view
        .float_drag
        .try_peek()
        .is_ok_and(|drag| drag.is_some_and(|drag| drag.handle == handle));
    if !held {
        return;
    }
    let mut float_drag = view.float_drag;
    let mut dock_near = view.dock_near;
    let _ = float_drag.try_write().map(|mut drag| *drag = None);
    let _ = dock_near.try_write().map(|mut near| *near = false);
}

/// Where a drop of the panel's head docks it, at the stage's right edge: shown while the head is
/// dragged, and lit, as wide as the docked sidebar, while the pointer is near it
#[component]
pub(super) fn DockZone() -> Element {
    let view = use_context::<View>();
    // shown only while the head is dragged
    let shown = view
        .float_drag
        .read()
        .is_some_and(|drag| drag.handle == Handle::Head);
    if !shown {
        return rsx! {};
    }
    let near = *view.dock_near.read();
    rsx! {
        div {
            class: if near { "reef-dock-zone on" } else { "reef-dock-zone" },
            "aria-hidden": "true",
        }
    }
}

/// The sidebar's button that floats it free of the stage's edge, or docks it there again, on the
/// plan's page
#[component]
pub fn DockToggle() -> Element {
    let view = use_context::<View>();
    // a fence's view keeps its sidebar docked
    if !view.floats() {
        return rsx! {};
    }
    let floating = view.floating.read().is_some();
    let (act, title) = if floating {
        ("dock", "Dock the sidebar at the right edge")
    } else {
        ("detach", "Detach the sidebar to float it")
    };
    rsx! {
        button {
            class: "reef-dock",
            "data-act": act,
            title,
            "aria-label": title,
            onclick: move |_| {
                if floating {
                    view.dock();
                } else {
                    view.detach();
                }
            },
            svg {
                class: "reef-dock-icon",
                view_box: "0 0 16 16",
                "aria-hidden": "true",
                if floating {
                    // a window with its right side filled: docked there
                    rect { x: "1.5", y: "2.5", width: "13", height: "11", rx: "1.5" }
                    rect { class: "reef-dock-fill", x: "9.5", y: "2.5", width: "5", height: "11" }
                } else {
                    // a window with an arrow leaving it: floated free
                    rect { x: "1.5", y: "4.5", width: "10", height: "10", rx: "1.5" }
                    path { d: "M7 9 L14.5 1.5 M10 1.5 H14.5 V6" }
                }
            }
        }
    }
}
