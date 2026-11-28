//! Casts played in place: an asciinema player mounted in each place a cast is drawn (C133)
//!
//! The sidebars draw a cast as an empty `.reef-cast` naming its URL in `data-cast`, and a book's
//! page, which mdbook renders, draws one a node's body shows as an image of it. Each is mounted
//! once, by asciinema's player, which both viewers load beside their own script; with no player
//! loaded, a place is a link to the cast instead.

use js_sys::{Function, Object, Reflect};
use wasm_bindgen::{JsCast, JsValue};
use web_sys::Element;

/// The attribute a mounted place is marked with, so it is mounted once
const MOUNTED: &str = "data-reef-mounted";

/// Mounts a player in each place for a cast under an element that has none yet, after turning
/// each image of a cast into a place for one
///
/// # Arguments
///
/// * `root` - The element whose casts to mount, such as the sidebar
pub fn mount_all(root: &Element) {
    // an image of a cast, as mdbook draws a body's, becomes a place for its player
    if let Ok(images) = root.query_selector_all(r#"img[src$=".cast"]"#) {
        for k in 0..images.length() {
            let Some(image) = images
                .item(k)
                .and_then(|node| node.dyn_into::<Element>().ok())
            else {
                continue;
            };
            if let Some(place) = place_for(&image) {
                let _ = image.replace_with_with_node_1(&place);
            }
        }
    }
    // then each place not mounted yet
    let Ok(places) = root.query_selector_all(&format!(".reef-cast:not([{MOUNTED}])")) else {
        return;
    };
    for k in 0..places.length() {
        if let Some(place) = places
            .item(k)
            .and_then(|node| node.dyn_into::<Element>().ok())
        {
            mount(&place);
        }
    }
}

/// A place for the player of the cast an image shows, naming its URL and keeping its alt text
///
/// # Arguments
///
/// * `image` - The image, whose `src` is the cast's URL
fn place_for(image: &Element) -> Option<Element> {
    let url = image.get_attribute("src")?;
    let place = image.owner_document()?.create_element("span").ok()?;
    place.set_class_name("reef-cast");
    place.set_attribute("data-cast", &url).ok()?;
    place
        .set_attribute("title", &image.get_attribute("alt").unwrap_or_default())
        .ok()?;
    Some(place)
}

/// Mounts asciinema's player in a place, fitted to its width, or a link to the cast when no
/// player is loaded
///
/// # Arguments
///
/// * `place` - The place, naming its cast's URL in `data-cast`
fn mount(place: &Element) {
    let Some(url) = place.get_attribute("data-cast") else {
        return;
    };
    // marked first, so a mount that fails is never tried again on every render
    let _ = place.set_attribute(MOUNTED, "");
    // the player's `create`, which its script puts on the window
    let player = web_sys::window()
        .and_then(|window| Reflect::get(&window, &JsValue::from_str("AsciinemaPlayer")).ok())
        .filter(|player| player.is_object());
    let create = player
        .as_ref()
        .and_then(|player| Reflect::get(player, &JsValue::from_str("create")).ok())
        .and_then(|create| create.dyn_into::<Function>().ok());
    match (player, create) {
        (Some(player), Some(create)) => {
            // fitted to the place's width, a long pause cut to two seconds
            let options = Object::new();
            let _ = Reflect::set(&options, &"fit".into(), &"width".into());
            let _ = Reflect::set(&options, &"idleTimeLimit".into(), &2.into());
            if create
                .call3(&player, &JsValue::from_str(&url), place, &options)
                .is_ok()
            {
                return;
            }
            link_to(place, &url);
        }
        // no player loaded, so the cast is a link to download
        _ => link_to(place, &url),
    }
}

/// Fills a place with a link to its cast, for a page that loads no player
///
/// # Arguments
///
/// * `place` - The place
/// * `url` - The cast's URL
fn link_to(place: &Element, url: &str) {
    let title = place
        .get_attribute("title")
        .filter(|title| !title.is_empty());
    let name = title.unwrap_or_else(|| url.rsplit('/').next().unwrap_or(url).to_string());
    let link = format!(
        r#"<a href="{}" download>{} (an asciinema cast)</a>"#,
        crate::markup::esc(url),
        crate::markup::esc(&name)
    );
    place.set_inner_html(&link);
}
