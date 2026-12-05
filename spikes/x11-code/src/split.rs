//! Words split out of names, so BM25 finds `CodeView` by "code" and "view"
//!
//! X7's analyzer splits text at every character that isn't alphanumeric, an underscore among
//! them, so `read_blob` is "read" and "blob" already. A name in camel case is one run of
//! alphanumerics, though, so each such run is kept whole and followed by its parts: `CodeView`
//! is indexed as `codeview`, `code` and `view`, and a query typing either finds it. Queries are
//! split the same way as documents.

/// Text with each camel-case run of alphanumerics followed by its parts
///
/// # Arguments
///
/// * `text` - The text
///
/// # Examples
///
/// ```
/// use x11_code::split::split;
///
/// assert_eq!(split("Index::opened(CodeOpen)"), "Index::opened(CodeOpen Code Open)");
/// ```
pub fn split(text: &str) -> String {
    // each run of alphanumerics, then anything between runs as it was
    let mut out = String::with_capacity(text.len() + text.len() / 4);
    let mut run = String::new();
    for c in text.chars() {
        if c.is_alphanumeric() {
            run.push(c);
            continue;
        }
        push_run(&mut out, &run);
        run.clear();
        out.push(c);
    }
    push_run(&mut out, &run);
    out
}

/// Adds a run of alphanumerics, and its parts after it if it has more than one
///
/// # Arguments
///
/// * `out` - The text being built
/// * `run` - The run
fn push_run(out: &mut String, run: &str) {
    // the run whole, then its parts where it has several
    out.push_str(run);
    let parts = parts(run);
    if parts.len() > 1 {
        for part in parts {
            out.push(' ');
            out.push_str(&part);
        }
    }
}

/// A run's parts, cut where its case changes: before an upper case letter that follows a
/// lower case letter or a digit, and before the last of a run of upper case letters that a
/// lower case letter follows, so `HTTPServer` is `HTTP` and `Server`
///
/// # Arguments
///
/// * `run` - A run of alphanumerics
pub fn parts(run: &str) -> Vec<String> {
    // the run's chars, a cut before each that starts a part
    let chars: Vec<char> = run.chars().collect();
    let mut parts = Vec::new();
    let mut part = String::new();
    for (i, &c) in chars.iter().enumerate() {
        if i > 0 && c.is_uppercase() {
            let prev = chars[i - 1];
            let next_lower = chars.get(i + 1).is_some_and(|n| n.is_lowercase());
            let cut =
                prev.is_lowercase() || prev.is_ascii_digit() || (prev.is_uppercase() && next_lower);
            if cut && !part.is_empty() {
                parts.push(std::mem::take(&mut part));
            }
        }
        part.push(c);
    }
    if !part.is_empty() {
        parts.push(part);
    }
    parts
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Camel case is cut at each change of case, an acronym kept whole
    #[test]
    fn camel_case_is_cut() {
        assert_eq!(parts("CodeView"), vec!["Code", "View"]);
        assert_eq!(parts("HTTPServer"), vec!["HTTP", "Server"]);
        assert_eq!(parts("toJSON"), vec!["to", "JSON"]);
        assert_eq!(parts("Base64Url"), vec!["Base64", "Url"]);
        assert_eq!(parts("opened"), vec!["opened"]);
        assert_eq!(parts("CODE_TEXT"), vec!["CODE_TEXT"]);
    }

    /// A run is kept whole before its parts, and everything else is kept as it was
    #[test]
    fn runs_are_kept_whole() {
        assert_eq!(split("read_blob"), "read_blob");
        assert_eq!(
            split("let x = CodeItem::new();"),
            "let x = CodeItem Code Item::new();"
        );
        assert_eq!(split(""), "");
    }
}
