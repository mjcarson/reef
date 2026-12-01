//! A node's picture expanded in a pop-up over the page (C166)
//!
//! A criterion's evidence draws a screenshot as a thumbnail, and a node's text draws one inline
//! at the sidebar's width. A plain click on either expands it in a pop-up over the same page,
//! which the `web` feature's `web::zoom` wires; this is what it decides from, apart from the DOM,
//! so it is tested natively.

use crate::markup::esc;
use reef_model::AttachmentKind;

/// The attribute marking an element a plain click expands in the pop-up
pub const MARK: &str = "data-reef-zoom";

/// The folder a node's attachments are served from, in the app and in a book alike
const FOLDER: &str = "attachments";

/// Whether a URL is one of a node's pictures: its path ends with the folder of attachments, a
/// node's id and an image's name, as the app serves them and a book keeps them
///
/// # Arguments
///
/// * `src` - The URL, as an image's `src` names it
///
/// # Examples
///
/// ```
/// use reef_draw::zoom::is_picture;
///
/// assert!(is_picture("/api/v1/projects/p/plans/central/attachments/C1/shot.png"));
/// assert!(is_picture("../attachments/C1/shot.jpg"));
/// assert!(!is_picture("../attachments/C1/run.cast"));
/// assert!(!is_picture("images/shot.png"));
/// ```
pub fn is_picture(src: &str) -> bool {
    // the path alone, without its query or fragment
    let path = src.split(['?', '#']).next().unwrap_or(src);
    // its last three segments: the folder, the node's id and the picture's name
    let mut segments = path.rsplit('/');
    let (Some(name), Some(id), Some(folder)) = (segments.next(), segments.next(), segments.next())
    else {
        return false;
    };
    // the name says it is an image, rather than a cast
    folder == FOLDER
        && !id.is_empty()
        && AttachmentKind::of_name(name).is_some_and(AttachmentKind::is_image)
}

/// A picture's name: its URL's last segment, without a query or fragment
///
/// # Arguments
///
/// * `url` - The picture's URL
///
/// # Examples
///
/// ```
/// use reef_draw::zoom::name_of;
///
/// assert_eq!(name_of("../attachments/C1/shot.png?v=2"), "shot.png");
/// assert_eq!(name_of("shot.png"), "shot.png");
/// ```
pub fn name_of(url: &str) -> &str {
    // the path alone, then what follows its last `/`
    let path = url.split(['?', '#']).next().unwrap_or(url);
    path.rsplit('/').next().unwrap_or(path)
}

/// The pop-up's markup: a dimmed backdrop holding the picture, and under it its name and a
/// button that closes it
///
/// # Arguments
///
/// * `url` - The picture's URL
/// * `name` - Its name, as the pop-up says it
/// * `alt` - Its alt text, as the image it expands had it
///
/// # Examples
///
/// ```
/// use reef_draw::zoom::popup;
///
/// let html = popup("../attachments/C1/shot.png", "shot.png", "the canvas");
/// assert!(html.contains(r#"<img class="reef-zoom-img" src="../attachments/C1/shot.png" alt="the canvas">"#));
/// ```
pub fn popup(url: &str, name: &str, alt: &str) -> String {
    // every value escaped, since each comes from the page
    let (url, name, alt) = (esc(url), esc(name), esc(alt));
    format!(
        concat!(
            r#"<div class="reef-zoom" role="dialog" aria-modal="true" aria-label="{name}">"#,
            r#"<figure class="reef-zoom-frame">"#,
            r#"<img class="reef-zoom-img" src="{url}" alt="{alt}">"#,
            r#"<figcaption class="reef-zoom-head"><span class="reef-zoom-name">{name}</span>"#,
            r#"<button type="button" class="reef-zoom-close" title="Close (Esc)" aria-label="Close">×</button>"#,
            r#"</figcaption></figure></div>"#,
        ),
        url = url,
        name = name,
        alt = alt,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_nodes_pictures_are_told_by_their_url() {
        // the app's and a book's, an id percent-encoded, a JPEG in any case
        assert!(is_picture(
            "/api/v1/projects/p/plans/central/attachments/C1/shot.png"
        ));
        assert!(is_picture("attachments/Item%20346/shot.JPEG"));
        assert!(is_picture("../../attachments/C1/shot.png?v=3#top"));
        // a cast, a file of another folder, one with no node, or no image at all is none
        assert!(!is_picture("../attachments/C1/run.cast"));
        assert!(!is_picture("../images/C1/shot.png"));
        assert!(!is_picture("attachments//shot.png"));
        assert!(!is_picture("attachments/shot.png"));
        assert!(!is_picture("shot.png"));
        assert!(!is_picture(""));
    }

    #[test]
    fn the_popup_holds_the_picture_its_name_and_a_close_button() {
        let html = popup("a\"b/attachments/C1/x.png", "x.png", "<the canvas>");
        // its values escaped
        assert!(
            html.contains(r#"src="a&quot;b/attachments/C1/x.png""#),
            "{html}"
        );
        assert!(html.contains(r#"alt="&lt;the canvas&gt;""#), "{html}");
        // a dialog named by the picture, its name said under it, and a close button
        assert!(
            html.starts_with(
                r#"<div class="reef-zoom" role="dialog" aria-modal="true" aria-label="x.png">"#
            ),
            "{html}"
        );
        assert!(
            html.contains(r#"<span class="reef-zoom-name">x.png</span>"#),
            "{html}"
        );
        assert!(
            html.contains(r#"<button type="button" class="reef-zoom-close""#),
            "{html}"
        );
        assert_eq!(name_of("a/b/c.png#x"), "c.png");
    }
}
