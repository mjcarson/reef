//! A tied section's mark beside its heading, which opens its code in the app (C191)
//!
//! The app's docs view draws a chapter as runs of HTML, each heading under the id mdbook gives
//! it. A section tied to code gets a button inside its heading, saying how many items it ties and
//! how many of them are flagged, which the docs view opens the section's code from. The text
//! before a page's first heading, a section of its own, gets its mark above the page.

use reef_model::{Run, SectionCode};

use crate::paths;

/// A tied section's mark: a button naming its anchor, how many items it ties and how many of
/// them are flagged
///
/// # Arguments
///
/// * `section` - The section's tied items
///
/// # Examples
///
/// ```
/// use reef_model::{ItemKind, SectionCode, TieChange, TiedItem};
/// use reef_render::tied::mark;
///
/// let item = |name: &str, change| TiedItem { link: format!("code:src/a.rs::{name}"), name: name.into(), kind: ItemKind::Fn, path: "src/a.rs".into(), change };
/// let section = SectionCode { anchor: "calls".into(), title: "Calls".into(), items: vec![item("f", None), item("g", Some(TieChange::Changed))] };
/// let html = mark(&section);
/// assert!(html.starts_with(r#"<button type="button" class="reef-code-mark flagged" data-code="calls""#), "{html}");
/// assert!(html.contains("2 tied items, 1 flagged"), "{html}");
/// ```
pub fn mark(section: &SectionCode) -> String {
    // how many it ties, and how many of those are flagged
    let tied = section.items.len();
    let flagged = section.flagged();
    let class = match flagged {
        0 => "reef-code-mark",
        _ => "reef-code-mark flagged",
    };
    let items = match tied {
        1 => "1 tied item".to_string(),
        n => format!("{n} tied items"),
    };
    let (title, flag) = match flagged {
        0 => (format!("{items}: show the code"), String::new()),
        n => (
            format!("{items}, {n} flagged: show the code"),
            format!("<span class=\"reef-code-flag\">\u{2691} {n}</span>"),
        ),
    };
    // a button, so a click on it is never the heading's, nor a link's
    format!(
        "<button type=\"button\" class=\"{class}\" data-code=\"{}\" title=\"{}\" aria-label=\"{}\">\
         <span class=\"reef-code-glyph\">\u{27e8}\u{27e9}</span> {tied}{flag}</button>",
        paths::escape(&section.anchor),
        paths::escape(&title),
        paths::escape(&title),
    )
}

/// Puts each tied section's mark inside its heading, just before the heading ends, and the mark
/// of the text before the first heading above the page
///
/// A section whose heading isn't in the runs, as one inside a fence's view, gets no mark.
///
/// # Arguments
///
/// * `runs` - The chapter's runs, each heading under the id mdbook gives it
/// * `sections` - Each tied section's items
///
/// # Examples
///
/// ```
/// use reef_model::{ItemKind, Run, SectionCode, TiedItem};
/// use reef_render::tied::mark_headings;
///
/// let item = TiedItem { link: "code:src/a.rs::f".into(), name: "f".into(), kind: ItemKind::Fn, path: "src/a.rs".into(), change: None };
/// let section = SectionCode { anchor: "calls".into(), title: "Calls".into(), items: vec![item] };
/// let mut runs = vec![Run::Html { html: "<h1 id=\"top\">Top</h1>\n<h2 id=\"calls\">Calls</h2>\n".into() }];
/// mark_headings(&mut runs, &[section]);
/// let Run::Html { html } = &runs[0] else { unreachable!() };
/// assert!(html.starts_with("<h1 id=\"top\">Top</h1>\n<h2 id=\"calls\">Calls<button"), "{html}");
/// assert!(html.ends_with("</button></h2>\n"), "{html}");
/// ```
pub fn mark_headings(runs: &mut Vec<Run>, sections: &[SectionCode]) {
    // each run's headings marked where a section of their id is tied
    for run in runs.iter_mut() {
        if let Run::Html { html } = run {
            *html = marked(html, sections);
        }
    }
    // and the text before the first heading marked above the page
    if let Some(lead) = sections.iter().find(|section| section.anchor.is_empty()) {
        let html = format!("<p class=\"reef-code-lead\">{}</p>\n", mark(lead));
        runs.insert(0, Run::Html { html });
    }
}

/// A run's HTML with each tied section's mark inside its heading
///
/// # Arguments
///
/// * `html` - The run's HTML
/// * `sections` - Each tied section's items
fn marked(html: &str, sections: &[SectionCode]) -> String {
    let mut out = String::with_capacity(html.len());
    let mut rest = html;
    // each heading's opening tag in turn: `<hN id="…">`
    while let Some(at) = heading_at(rest) {
        let (before, heading) = rest.split_at(at);
        out.push_str(before);
        let Some((level, id, open_len)) = heading_open(heading) else {
            // not a heading after all, so its `<` is passed over
            out.push('<');
            rest = &heading[1..];
            continue;
        };
        // the heading runs to its closing tag, before which a tied section's mark goes
        let close = format!("</h{level}>");
        let Some(end) = heading[open_len..].find(&close).map(|end| open_len + end) else {
            out.push_str(heading);
            return out;
        };
        out.push_str(&heading[..end]);
        if let Some(section) = sections
            .iter()
            .find(|section| !section.anchor.is_empty() && section.anchor == id)
        {
            out.push_str(&mark(section));
        }
        rest = &heading[end..];
    }
    out.push_str(rest);
    out
}

/// Where the next heading's opening tag may start in HTML: a `<h` followed by its level
///
/// # Arguments
///
/// * `html` - The HTML to look in
fn heading_at(html: &str) -> Option<usize> {
    html.match_indices("<h").map(|(at, _)| at).find(|at| {
        html.as_bytes()
            .get(at + 2)
            .is_some_and(|level| (b'1'..=b'6').contains(level))
    })
}

/// A heading's opening tag at the start of HTML: its level, its id unescaped, and the tag's
/// length, or `None` where it isn't one with an id
///
/// # Arguments
///
/// * `html` - The HTML, starting at the tag
fn heading_open(html: &str) -> Option<(char, String, usize)> {
    // `<hN id="…"`, as pulldown-cmark writes a heading given an id
    let level = html[2..].chars().next()?;
    let after = html.get(3..)?.strip_prefix(" id=\"")?;
    let quote = after.find('"')?;
    let id = unescape(&after[..quote]);
    // the tag ends at its `>`, past any classes or attributes after the id
    let close = after[quote..].find('>')?;
    Some((level, id, 3 + " id=\"".len() + quote + close + 1))
}

/// An attribute value as written in HTML, read back: the entities pulldown-cmark escapes
///
/// # Arguments
///
/// * `value` - The escaped value
fn unescape(value: &str) -> String {
    value
        .replace("&quot;", "\"")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&#39;", "'")
        .replace("&amp;", "&")
}

#[cfg(test)]
mod tests {
    use super::{mark_headings, marked};
    use reef_model::{ItemKind, Run, SectionCode, TieChange, TiedItem};

    /// A section tying the items named, the first one flagged where asked
    ///
    /// # Arguments
    ///
    /// * `anchor` - The section's anchor
    /// * `names` - The names of the items it ties
    /// * `flagged` - Whether its first item is flagged
    fn section(anchor: &str, names: &[&str], flagged: bool) -> SectionCode {
        let items = names
            .iter()
            .enumerate()
            .map(|(index, name)| TiedItem {
                link: format!("code:src/lib.rs::{name}"),
                name: name.to_string(),
                kind: ItemKind::Fn,
                path: "src/lib.rs".to_string(),
                change: (flagged && index == 0).then_some(TieChange::Changed),
            })
            .collect();
        SectionCode {
            anchor: anchor.to_string(),
            title: anchor.to_string(),
            items,
        }
    }

    /// Each tied section's mark goes inside its own heading, whatever the heading holds, and a
    /// heading of a section with no ties, or of another level of the same text, is left alone
    #[test]
    fn marks_go_in_their_headings() {
        let html = "<h1 id=\"top\">Top</h1>\n<p>a <code>&lt;h2</code></p>\n\
                    <h2 id=\"calls\">Calling <code>f</code></h2>\n<h3 id=\"a&amp;b\">A &amp; B</h3>\n\
                    <h2 id=\"plain\">Plain</h2>\n";
        let sections = [
            section("calls", &["f", "g"], true),
            section("a&b", &["h"], false),
        ];
        let out = marked(html, &sections);
        // the flagged section's mark ends its heading, saying both counts
        let calls = out
            .find("<h2 id=\"calls\">Calling <code>f</code><button")
            .unwrap();
        let calls_end = calls + out[calls..].find("</h2>").unwrap();
        let mark = &out[calls..calls_end];
        assert!(
            mark.contains("class=\"reef-code-mark flagged\" data-code=\"calls\""),
            "{mark}"
        );
        assert!(
            mark.contains("</span> 2<span class=\"reef-code-flag\">\u{2691} 1</span></button>"),
            "{mark}"
        );
        // an id with an entity in it is matched as it reads, and its mark names it escaped
        assert!(out.contains("<h3 id=\"a&amp;b\">A &amp; B<button type=\"button\" class=\"reef-code-mark\" data-code=\"a&amp;b\""), "{out}");
        // and nothing else changed
        assert!(
            out.starts_with("<h1 id=\"top\">Top</h1>\n<p>a <code>&lt;h2</code></p>\n"),
            "{out}"
        );
        assert!(out.ends_with("<h2 id=\"plain\">Plain</h2>\n"), "{out}");
        assert_eq!(out.matches("<button").count(), 2, "{out}");
    }

    /// The text before a page's first heading gets its mark above the page, before its first
    /// run, even where that run is a view
    #[test]
    fn the_leads_mark_goes_above_the_page() {
        let mut runs = vec![
            Run::Unread {
                error: "x".to_string(),
            },
            Run::Html {
                html: "<h1 id=\"top\">Top</h1>\n".to_string(),
            },
        ];
        mark_headings(&mut runs, &[section("", &["f"], false)]);
        assert_eq!(runs.len(), 3);
        let Run::Html { html } = &runs[0] else {
            panic!("the lead's mark is no run of HTML: {runs:?}");
        };
        assert!(html.starts_with("<p class=\"reef-code-lead\"><button type=\"button\" class=\"reef-code-mark\" data-code=\"\""), "{html}");
        // while the heading of anchor `top` holds no mark
        assert_eq!(
            runs[2],
            Run::Html {
                html: "<h1 id=\"top\">Top</h1>\n".to_string()
            }
        );
    }
}
