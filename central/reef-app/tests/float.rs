//! The floating sidebar's geometry (C125): kept in the window and no smaller than its least size,
//! moved by its head, resized from each edge and corner, docked by a drop near the stage's right
//! edge, and kept by the browser

use reef_app::canvas::dom::Bounds;
use reef_app::canvas::float::{
    DOCK_NEAR, FLOAT_MIN_H, FLOAT_MIN_W, Handle, Rect, Sides, near_dock,
};

/// The window every case drags in
const WIN: (f64, f64) = (1400.0, 900.0);

/// A panel in the middle of the window, with room to grow and shrink every way
fn panel() -> Rect {
    Rect {
        x: 400.0,
        y: 200.0,
        w: 500.0,
        h: 400.0,
    }
}

/// A panel dragged by a grip in the window every case drags in
///
/// # Arguments
///
/// * `rect` - The panel as the drag began
/// * `handle` - The grip dragged
/// * `dx` - How far right the pointer moved
/// * `dy` - How far down it moved
fn drag(rect: Rect, handle: Handle, dx: f64, dy: f64) -> Rect {
    rect.dragged(handle, dx, dy, WIN.0, WIN.1)
}

/// Each side's position, left, right, top and bottom, to tell which sides a drag moved
///
/// # Arguments
///
/// * `rect` - The panel
fn edges(rect: Rect) -> [f64; 4] {
    [rect.x, rect.x + rect.w, rect.y, rect.y + rect.h]
}

#[test]
fn a_panel_is_kept_in_the_window() {
    // a panel past each edge comes back inside, its size kept
    let past = Rect {
        x: -80.0,
        y: 850.0,
        w: 500.0,
        h: 400.0,
    };
    assert_eq!(
        past.kept_in(WIN.0, WIN.1),
        Rect {
            x: 0.0,
            y: 500.0,
            w: 500.0,
            h: 400.0
        }
    );
    // one bigger than the window shrinks to it
    let big = Rect {
        x: 100.0,
        y: 100.0,
        w: 2000.0,
        h: 1200.0,
    };
    assert_eq!(
        big.kept_in(WIN.0, WIN.1),
        Rect {
            x: 0.0,
            y: 0.0,
            w: WIN.0,
            h: WIN.1
        }
    );
    // one smaller than its least size grows to it
    let small = Rect {
        x: 10.0,
        y: 10.0,
        w: 50.0,
        h: 20.0,
    };
    let grown = small.kept_in(WIN.0, WIN.1);
    assert_eq!((grown.w, grown.h), (FLOAT_MIN_W, FLOAT_MIN_H));
    // a window smaller than the least size holds the panel at its own size
    assert_eq!(
        small.kept_in(200.0, 100.0),
        Rect {
            x: 0.0,
            y: 0.0,
            w: 200.0,
            h: 100.0
        }
    );
    // a panel inside the window stays as it is, and a window with no size leaves it be
    assert_eq!(panel().kept_in(WIN.0, WIN.1), panel());
    assert_eq!(past.kept_in(0.0, 0.0), past);
}

#[test]
fn the_head_moves_the_whole_panel_inside_the_window() {
    // moved as far as the pointer, its size kept
    let moved = drag(panel(), Handle::Head, -150.0, 60.0);
    assert_eq!(
        moved,
        Rect {
            x: 250.0,
            y: 260.0,
            ..panel()
        }
    );
    // and stopped at each edge of the window
    assert_eq!(drag(panel(), Handle::Head, -5000.0, -5000.0).x, 0.0);
    assert_eq!(drag(panel(), Handle::Head, -5000.0, -5000.0).y, 0.0);
    let far = drag(panel(), Handle::Head, 5000.0, 5000.0);
    assert_eq!((far.x + far.w, far.y + far.h), WIN);
    assert_eq!((far.w, far.h), (panel().w, panel().h));
}

#[test]
fn each_edge_and_corner_moves_only_its_own_sides() {
    let before = edges(panel());
    for handle in Handle::EDGES {
        let sides = handle.sides();
        let moved = [sides.left, sides.right, sides.top, sides.bottom];
        // dragged out, each side the grip holds moves 30 out, and the others stay
        let dx = if sides.left { -30.0 } else { 30.0 };
        let dy = if sides.top { -30.0 } else { 30.0 };
        let grown = edges(drag(panel(), handle, dx, dy));
        let outward = [-30.0, 30.0, -30.0, 30.0];
        for side in 0..4 {
            let want = if moved[side] {
                before[side] + outward[side]
            } else {
                before[side]
            };
            assert_eq!(grown[side], want, "{handle:?} grown, side {side}");
        }
        // and dragged in, each moves 30 in
        let shrunk = edges(drag(panel(), handle, -dx, -dy));
        for side in 0..4 {
            let want = if moved[side] {
                before[side] - outward[side]
            } else {
                before[side]
            };
            assert_eq!(shrunk[side], want, "{handle:?} shrunk, side {side}");
        }
    }
}

#[test]
fn a_resize_stops_at_the_least_size_and_the_window() {
    // shrunk far past the least size, from each corner, it stops there
    for handle in [Handle::NE, Handle::NW, Handle::SE, Handle::SW] {
        let sides = handle.sides();
        let dx = if sides.left { 5000.0 } else { -5000.0 };
        let dy = if sides.top { 5000.0 } else { -5000.0 };
        let shrunk = drag(panel(), handle, dx, dy);
        assert_eq!(
            (shrunk.w, shrunk.h),
            (FLOAT_MIN_W, FLOAT_MIN_H),
            "{handle:?}"
        );
        // its other corner stays where it was
        let stay_x = if sides.left {
            panel().x + panel().w
        } else {
            panel().x
        };
        let stay_y = if sides.top {
            panel().y + panel().h
        } else {
            panel().y
        };
        let kept_x = if sides.left {
            shrunk.x + shrunk.w
        } else {
            shrunk.x
        };
        let kept_y = if sides.top {
            shrunk.y + shrunk.h
        } else {
            shrunk.y
        };
        assert_eq!((kept_x, kept_y), (stay_x, stay_y), "{handle:?}");
    }
    // grown far past the window, from each edge, it stops at the window's edge
    let [left, right, top, bottom] = edges(panel());
    assert_eq!(
        edges(drag(panel(), Handle::W, -5000.0, 0.0)),
        [0.0, right, top, bottom]
    );
    assert_eq!(
        edges(drag(panel(), Handle::E, 5000.0, 0.0)),
        [left, WIN.0, top, bottom]
    );
    assert_eq!(
        edges(drag(panel(), Handle::N, 0.0, -5000.0)),
        [left, right, 0.0, bottom]
    );
    assert_eq!(
        edges(drag(panel(), Handle::S, 0.0, 5000.0)),
        [left, right, top, WIN.1]
    );
}

#[test]
fn the_handles_say_what_they_hold() {
    // the head holds all four sides, and each edge its own
    let all = Sides {
        left: true,
        right: true,
        top: true,
        bottom: true,
    };
    assert_eq!(Handle::Head.sides(), all);
    assert_eq!(
        Handle::W.sides(),
        Sides {
            left: true,
            ..Sides::default()
        }
    );
    assert_eq!(
        Handle::SE.sides(),
        Sides {
            right: true,
            bottom: true,
            ..Sides::default()
        }
    );
    // the edges are separators across or upright, and the corners and the head are neither
    assert_eq!(Handle::N.orientation(), Some("horizontal"));
    assert_eq!(Handle::E.orientation(), Some("vertical"));
    assert_eq!(Handle::NE.orientation(), None);
    assert_eq!(Handle::Head.orientation(), None);
    // every grip has a name of its own
    let mut keys: Vec<&str> = Handle::EDGES.iter().map(|h| h.key()).collect();
    keys.push(Handle::Head.key());
    keys.sort();
    keys.dedup();
    assert_eq!(keys.len(), 9);
}

#[test]
fn a_drop_near_the_right_edge_docks() {
    // a stage under the plan's bar, filling the window's width
    let stage = Bounds {
        left: 0.0,
        top: 48.0,
        width: WIN.0,
        height: WIN.1 - 48.0,
    };
    // within the zone, or past the edge, docks
    assert!(near_dock(WIN.0 - DOCK_NEAR, 400.0, &stage));
    assert!(near_dock(WIN.0 - 1.0, 400.0, &stage));
    assert!(near_dock(WIN.0 + 20.0, 400.0, &stage));
    // short of it, or above the stage, doesn't
    assert!(!near_dock(WIN.0 - DOCK_NEAR - 1.0, 400.0, &stage));
    assert!(!near_dock(WIN.0 - 10.0, 20.0, &stage));
}

#[test]
fn the_browser_keeps_the_place_and_size() {
    // what is kept reads back as it was
    let rect = Rect {
        x: 12.5,
        y: 80.0,
        w: 360.0,
        h: 520.0,
    };
    assert_eq!(Rect::from_stored(&rect.to_stored()), Some(rect));
    // anything else reads as docked
    for stored in ["", "docked", "{}", r#"{"x":1,"y":2,"w":-3,"h":4}"#] {
        assert_eq!(Rect::from_stored(stored), None, "{stored}");
    }
}
