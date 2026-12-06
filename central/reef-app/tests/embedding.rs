//! The embedding page, drawn on the server: its tiles summed over the queues shown, its picks,
//! and a panel for each figure charting each queue (C207)

use dioxus::prelude::*;
use reef_api::embedding::{Left, Model, Now, Point, Progress, Queue, Series, Source};
use reef_app::embedding::{EmbeddingView, left_text};

/// Noon on 2026-12-05, UTC, in milliseconds since the epoch
const NOON: u64 = 1_796_472_000_000;

/// One queue of the project `reef`
///
/// # Arguments
///
/// * `source` - Its source
fn reef(source: Source) -> Queue {
    Queue {
        project: "reef".to_string(),
        source,
    }
}

/// Where a queue stands at the newest sample
///
/// # Arguments
///
/// * `source` - Its source
/// * `windows` - How many windows wait
/// * `rate` - How many it embedded a second lately
fn now(source: Source, windows: u64, rate: f64) -> Now {
    Now {
        queue: reef(source),
        documents: windows / 2,
        windows,
        estimated: source == Source::Code,
        unread: 0,
        rate,
        last_batch_ms: Some(912.4),
        last_batch_at: Some(NOON + 55_000),
    }
}

/// A queue's buckets over the minute from noon, its depth falling, its rate steady
///
/// # Arguments
///
/// * `source` - Its source
/// * `from` - How many windows waited at noon
fn falling(source: Source, from: u64) -> Series {
    Series {
        queue: reef(source),
        points: (0..12)
            .map(|k| Point {
                at: NOON + k * 5_000,
                documents: Some((from - k * 10) / 2),
                windows: Some(from - k * 10),
                rate: Some(2.0),
                batch_ms: (k < 11).then_some(900.0),
            })
            .collect(),
    }
}

/// A minute of the code and the documents of `reef` embedding, read with every project shown
fn progress() -> Progress {
    Progress {
        model: Model::On,
        at: NOON + 60_000,
        sampled_since: Some(NOON - 3_600_000),
        sampled_at: Some(NOON + 55_000),
        from: NOON,
        to: NOON + 60_000,
        step_ms: 5_000,
        now: vec![
            now(Source::Documents, 40, 2.0),
            now(Source::Code, 1_194, 15.8),
        ],
        series: vec![
            falling(Source::Documents, 150),
            falling(Source::Code, 1_304),
        ],
        projects: vec!["reef".to_string(), "shoal".to_string()],
    }
}

/// What the page below draws the view with
#[derive(Props, Clone, PartialEq)]
struct Drawn {
    /// What was read
    progress: Progress,
    /// The project picked
    project: String,
    /// The times a zoom holds, if one does
    zoom: Option<(u64, u64)>,
}

/// The view as the page draws it, inside the runtime its handlers need
///
/// # Arguments
///
/// * `props` - What to draw it with
#[allow(non_snake_case)]
fn Page(props: Drawn) -> Element {
    rsx! {
        EmbeddingView {
            progress: props.progress,
            project: props.project,
            span: 60,
            zoom: props.zoom,
            on_project: move |_: String| {},
            on_span: move |_: u64| {},
            on_zoom: move |_: Option<(u64, u64)>| {},
        }
    }
}

/// The view drawn natively
///
/// # Arguments
///
/// * `progress` - What was read
/// * `project` - The project picked
/// * `zoom` - The times a zoom holds, if one does
fn native(progress: Progress, project: &str, zoom: Option<(u64, u64)>) -> String {
    let mut dom = VirtualDom::new_with_props(
        Page,
        Drawn {
            progress,
            project: project.to_string(),
            zoom,
        },
    );
    dom.rebuild_in_place();
    dioxus_ssr::render(&dom)
}

/// How many times a piece of markup holds a string
///
/// # Arguments
///
/// * `markup` - The markup
/// * `what` - The string
fn count(markup: &str, what: &str) -> usize {
    markup.matches(what).count()
}

/// The tiles sum every queue shown: what waits, its documents and that some windows are
/// estimated, the rate over the last minute, the time left at it, and the newest batch's time
#[test]
fn the_tiles_sum_the_queues_shown() {
    let progress = progress();
    let left = progress.left();
    let html = native(progress, "", None);
    assert!(html.contains(r#"data-windows="1234""#), "{html}");
    assert!(html.contains(r#"data-documents="617""#), "{html}");
    assert!(html.contains(">1,234 windows<"), "{html}");
    assert!(
        html.contains("617 documents, some windows estimated"),
        "{html}"
    );
    assert!(html.contains(">17.8 windows/s<"), "{html}");
    // 1,234 windows at 17.8 a second, a minute and ten seconds
    assert_eq!(left, Left::In(69_326));
    assert_eq!(left_text(left), "1 min 10 s");
    assert!(html.contains(r#"data-left="69326""#), "{html}");
    assert!(html.contains(">1 min 10 s<"), "{html}");
    assert!(html.contains(">912 ms<"), "{html}");
    // sampled for an hour before, in UTC
    assert!(
        html.contains("Sampled every 5 s since 2026-12-05 11:00 UTC"),
        "{html}"
    );
    // the model is loaded, so no banner says otherwise
    assert!(!html.contains("reef-app-embedding-model"), "{html}");
}

/// Each figure has its panel, charting each queue as a series its legend names, and the range
/// picked is pressed
#[test]
fn each_panel_charts_every_queue() {
    let html = native(progress(), "", None);
    for panel in ["windows", "documents", "rate", "batch"] {
        assert!(
            html.contains(&format!(r#"data-panel="{panel}""#)),
            "{panel} in {html}"
        );
    }
    // two lines a panel, and a legend item for each
    assert_eq!(count(&html, r#"class="reef-series-line reef-series-0""#), 4);
    assert_eq!(count(&html, r#"class="reef-series-line reef-series-1""#), 4);
    assert_eq!(count(&html, ">reef · code</text>"), 4);
    assert_eq!(count(&html, ">reef · documents</text>"), 4);
    // the six ranges, the hour pressed
    assert_eq!(count(&html, "data-span="), 6);
    assert!(html.contains(r#"class="reef-button reef-app-embedding-span on" data-span="60""#));
    // every project the reader may read is offered
    assert!(html.contains(r#"<option value="shoal""#), "{html}");
    // with no zoom, nothing offers to reset one
    assert!(!html.contains("Zoomed to") && !html.contains("reef-perf-reset"));
}

/// A zoom says the times it holds and offers to go back, on the page and on each chart, and no
/// range is pressed
#[test]
fn a_zoom_says_its_times() {
    let html = native(progress(), "reef", Some((NOON + 10_000, NOON + 70_000)));
    assert!(html.contains("Zoomed to 12:00–12:01 UTC"), "{html}");
    assert!(html.contains(r#"data-act="unzoom""#));
    assert_eq!(count(&html, r#"data-chart-act="reset""#), 4);
    assert!(!html.contains("reef-app-embedding-span on"));
}

/// A model off or loading says why nothing is embedded, and a range with nothing in it says so
#[test]
fn a_quiet_page_says_why() {
    let mut progress = progress();
    progress.model = Model::Off;
    progress.series.clear();
    progress.now.clear();
    let html = native(progress.clone(), "", None);
    assert!(html.contains(r#"data-model="off""#), "{html}");
    assert!(html.contains("Nothing waited or was embedded in this range."));
    assert!(html.contains(r#"data-left="done""#) && html.contains(">Done<"));
    progress.model = Model::Loading;
    let html = native(progress, "", None);
    assert!(html.contains(r#"data-model="loading""#), "{html}");
}
