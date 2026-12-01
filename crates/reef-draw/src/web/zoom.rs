//! A node's picture expanded in a pop-up over the page (C166)
//!
//! A criterion's thumbnail is marked for the pop-up as it is drawn, and a picture in a node's
//! text is marked as it is mounted, since mdbook draws a node page's body itself. One click
//! listener and one key listener on the window hear every event first, in the capture phase,
//! so a plain click on a marked picture opens the pop-up before the page's own handlers see it,
//! and Escape closes only the pop-up, never the sidebar under it. The app's sidebar and a book's
//! viewer and pages share it.

use crate::zoom::{MARK, is_picture, name_of, popup};
use std::cell::RefCell;
use wasm_bindgen::JsCast;
use wasm_bindgen::closure::Closure;
use web_sys::{Element, HtmlElement, KeyboardEvent, MouseEvent};

/// The attribute the page's root is marked with once its listeners are wired, so a page that
/// loads two viewers wires them once
const WIRED: &str = "data-reef-zoom-wired";

/// The pop-up open now, and what had the focus before it opened
struct Open {
    /// The pop-up's backdrop, which holds the rest of it
    popup: Element,
    /// What had the focus before it opened, given it back once it closes
    focused: Option<HtmlElement>,
}

thread_local! {
    /// The pop-up open now, if one is
    static OPEN: RefCell<Option<Open>> = const { RefCell::new(None) };
}

/// Wires the page's pop-up once, then marks each of a node's pictures under an element as one a
/// plain click expands
///
/// A picture is marked when no link is around it and its URL is one of a node's attachments.
///
/// # Arguments
///
/// * `root` - The element whose pictures to mark, such as the sidebar or a book's page
pub fn mount_all(root: &Element) {
    // the page's listeners, once
    wire(root);
    // each image not marked yet, the pop-up's own aside
    let Ok(images) = root.query_selector_all(&format!("img:not([{MARK}]):not(.reef-zoom-img)"))
    else {
        return;
    };
    for k in 0..images.length() {
        let Some(image) = images
            .item(k)
            .and_then(|node| node.dyn_into::<Element>().ok())
        else {
            continue;
        };
        // an image inside a link follows it, as a thumbnail marked already does
        if image.closest("a").ok().flatten().is_some() {
            continue;
        }
        // one of a node's pictures, by its URL
        if image
            .get_attribute("src")
            .is_some_and(|src| is_picture(&src))
        {
            let _ = image.set_attribute(MARK, "");
        }
    }
}

/// Adds the page's click and key listeners to its window, in the capture phase, unless they are
/// there already
///
/// # Arguments
///
/// * `root` - An element of the page, whose root is marked once it is wired
fn wire(root: &Element) {
    // the page's root, marked once its listeners are wired
    let Some(html) = root
        .owner_document()
        .and_then(|document| document.document_element())
    else {
        return;
    };
    if html.has_attribute(WIRED) {
        return;
    }
    let _ = html.set_attribute(WIRED, "");
    let Some(window) = web_sys::window() else {
        return;
    };
    // a click, heard before any of the page's own handlers
    let click = Closure::<dyn FnMut(MouseEvent)>::new(on_click);
    let _ = window.add_event_listener_with_callback_and_bool(
        "click",
        click.as_ref().unchecked_ref(),
        true,
    );
    // a key, heard the same way
    let key = Closure::<dyn FnMut(KeyboardEvent)>::new(on_key);
    let _ = window.add_event_listener_with_callback_and_bool(
        "keydown",
        key.as_ref().unchecked_ref(),
        true,
    );
    // both last as long as the page
    click.forget();
    key.forget();
}

/// Opens the pop-up on a plain click on a marked picture, or closes the open one on a click
/// anywhere but its picture
///
/// # Arguments
///
/// * `event` - The click
fn on_click(event: MouseEvent) {
    // the element clicked
    let Some(target) = event
        .target()
        .and_then(|target| target.dyn_into::<Element>().ok())
    else {
        return;
    };
    // while a pop-up is open, a click anywhere but its picture closes it, and the page under it
    // hears none
    if is_open() {
        if !target.class_list().contains("reef-zoom-img") {
            close();
        }
        event.prevent_default();
        event.stop_immediate_propagation();
        return;
    }
    // only a plain click of the main button, so a modified one still opens a new tab
    if event.button() != 0
        || event.ctrl_key()
        || event.meta_key()
        || event.shift_key()
        || event.alt_key()
    {
        return;
    }
    // on a marked picture, or inside one
    let Some(marked) = target.closest(&format!("[{MARK}]")).ok().flatten() else {
        return;
    };
    // a thumbnail's link names the picture, and an image its own source
    let Some(url) = marked
        .get_attribute("href")
        .or_else(|| marked.get_attribute("src"))
    else {
        return;
    };
    // its alt text, the image's own or the thumbnail's image's
    let image = match marked.tag_name().eq_ignore_ascii_case("img") {
        true => Some(marked.clone()),
        false => marked.query_selector("img").ok().flatten(),
    };
    let alt = image
        .and_then(|image| image.get_attribute("alt"))
        .unwrap_or_default();
    // the click opens the pop-up rather than the link
    event.prevent_default();
    event.stop_immediate_propagation();
    open(&marked, &url, &alt);
}

/// Closes the open pop-up on Escape and keeps the focus in it on Tab, while the page under it
/// hears no key
///
/// # Arguments
///
/// * `event` - The key pressed
fn on_key(event: KeyboardEvent) {
    // with no pop-up open, every key is the page's
    if !is_open() {
        return;
    }
    match event.key().as_str() {
        // Escape closes the pop-up alone
        "Escape" => {
            event.prevent_default();
            close();
        }
        // the focus stays on its close button
        "Tab" => event.prevent_default(),
        _ => {}
    }
    // the canvas, the sidebar and the book's own keys hear none of it
    event.stop_immediate_propagation();
}

/// Opens the pop-up over the page, showing a picture
///
/// # Arguments
///
/// * `marked` - The element clicked to open it
/// * `url` - The picture's URL
/// * `alt` - Its alt text
fn open(marked: &Element, url: &str, alt: &str) {
    let Some(document) = marked.owner_document() else {
        return;
    };
    // over a view shown full screen, which alone shows then, or else over the whole page
    let host = document
        .fullscreen_element()
        .or_else(|| document.body().map(Element::from));
    let Some(host) = host else {
        return;
    };
    // the pop-up's markup, made an element
    let Ok(holder) = document.create_element("div") else {
        return;
    };
    holder.set_inner_html(&popup(url, name_of(url), alt));
    let Some(element) = holder.first_element_child() else {
        return;
    };
    // what had the focus, to give it back once it closes
    let focused = document
        .active_element()
        .and_then(|active| active.dyn_into::<HtmlElement>().ok());
    if host.append_child(&element).is_err() {
        return;
    }
    // the focus on its close button, so Escape and Enter reach the pop-up
    if let Some(button) = element
        .query_selector(".reef-zoom-close")
        .ok()
        .flatten()
        .and_then(|button| button.dyn_into::<HtmlElement>().ok())
    {
        let _ = button.focus();
    }
    OPEN.with(|open| {
        *open.borrow_mut() = Some(Open {
            popup: element,
            focused,
        })
    });
}

/// Whether a pop-up is open, forgetting one something else took off the page
fn is_open() -> bool {
    OPEN.with(|open| {
        let mut open = open.borrow_mut();
        // one no longer on the page is open no more
        if open.as_ref().is_some_and(|open| !open.popup.is_connected()) {
            *open = None;
        }
        open.is_some()
    })
}

/// Closes the open pop-up, giving the focus back to what had it
fn close() {
    let Some(open) = OPEN.with(|open| open.borrow_mut().take()) else {
        return;
    };
    open.popup.remove();
    // the focus back where it was, if that is still on the page
    if let Some(focused) = open.focused
        && focused.is_connected()
    {
        let _ = focused.focus();
    }
}
