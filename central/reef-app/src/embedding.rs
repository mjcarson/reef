//! The embedding page: how deep each project's embedding queue is, how fast the worker drains it
//! and how long its batches take, as Grafana's panels draw them, read again every few seconds
//! (C207)
//!
//! - **Tiles** give what waits now, the rate over the last minute, the time left at that rate and
//!   the newest batch's time, summed over the queues shown.
//! - **Panels** chart each queue's windows and documents waiting, its windows embedded a second
//!   and its batch time over a range picked from 15 minutes to 24 hours, with reef-draw's time
//!   series charts: a crosshair naming every series' figure, a legend that hides one, and a drag
//!   that zooms every panel to the times it covered, read again finer.
//! - **Read again every few seconds,** as often as the service samples, rather than over the
//!   change stream every plan page follows, which a sample every few seconds would flood.
//! - **Every project the reader may read,** or the one they pick: every signed-in reader may read
//!   every project, as the front page lists them.

use std::cell::Cell;
use std::rc::Rc;

use dioxus::prelude::*;
use reef_api::embedding::{Left, Model, Point, Progress, SAMPLE_EVERY_MS, SPANS_MIN, ZOOM_MIN_MS};
use reef_draw::perf::ChartView;
use reef_draw::series::{self, Series, TimeChart};
use reef_model::perf::number;

use crate::account::utc_minute;
use crate::app::Route;
use crate::calls;
use crate::canvas::dom::{self, El};
use crate::sign_in::{CallFailed, SignedInAs};

/// How far a drag must go across a chart, in its SVG units, to zoom
const MIN_DRAG: f64 = 6.0;

/// How wide a tooltip is reckoned, to keep it inside the window
const TIP_W: f64 = 280.0;

/// The embedding page: what the reader picked, read on the server first, then again on each pick
/// and every few seconds
#[component]
pub fn EmbeddingPage() -> Element {
    // what the reader picked: one project or every one, the minutes shown, and a zoom
    let mut project = use_signal(String::new);
    let mut span = use_signal(|| SPANS_MIN[0]);
    let mut zoom = use_signal(|| None::<(u64, u64)>);
    // read on the server as the page renders, over every project's shortest range
    let first = use_server_future(|| calls::embedding(String::new(), SPANS_MIN[0], 0, 0))?;
    // then again on each pick and each tick, never before the first of them
    let mut reads = use_signal(|| 0u64);
    let again = use_resource(move || async move {
        if reads() == 0 {
            return None;
        }
        let (from, to) = zoom().unwrap_or((0, 0));
        Some(calls::embedding(project(), span(), from, to).await)
    });
    // the newest read that answered, kept while the next one loads or fails
    let mut kept = use_signal(|| None::<Progress>);
    use_effect(move || {
        if let Some(Some(Ok(progress))) = &*again.read() {
            kept.set(Some(progress.clone()));
        }
    });
    // the timer that reads again, kept outside any signal so the page's end can cancel it
    let timer = use_hook(|| Rc::new(Cell::new(None::<i32>)));
    let arming = timer.clone();
    use_effect(move || {
        // each read that lands starts the wait again, unless a zoom holds its times still
        let _ = again.read();
        let zoomed = zoom().is_some();
        if let Some(pending) = arming.take() {
            dom::cancel(pending);
        }
        if !zoomed {
            arming.set(dom::later(SAMPLE_EVERY_MS as i32, move || {
                *reads.write() += 1;
            }));
        }
    });
    // and none reads once the page is left
    use_drop(move || {
        if let Some(pending) = timer.take() {
            dom::cancel(pending);
        }
    });
    // what to draw: the newest answer, else the one kept, else the server's
    let (progress, failed) = match &*again.read() {
        Some(Some(Ok(progress))) => (Some(progress.clone()), None),
        Some(Some(Err(error))) => (kept.read().clone(), Some(error.clone())),
        _ => match (&*kept.read(), &*first.read()) {
            (Some(progress), _) => (Some(progress.clone()), None),
            (None, Some(Ok(progress))) => (Some(progress.clone()), None),
            (None, Some(Err(error))) => (None, Some(error.clone())),
            (None, None) => (None, None),
        },
    };
    rsx! {
        main { class: "reef-app-picker reef-app-embedding",
            header { class: "reef-app-picker-head",
                h1 { "Embedding" }
                Link { to: Route::Explorer {}, "← Plans" }
                SignedInAs {}
            }
            if let Some(error) = failed {
                p { CallFailed { error, doing: "Reading embedding's progress" } }
            }
            match progress {
                Some(progress) => rsx! {
                    EmbeddingView {
                        progress,
                        project: project(),
                        span: span(),
                        zoom: zoom(),
                        on_project: move |picked: String| {
                            project.set(picked);
                            *reads.write() += 1;
                        },
                        on_span: move |minutes: u64| {
                            span.set(minutes);
                            zoom.set(None);
                            *reads.write() += 1;
                        },
                        on_zoom: move |to: Option<(u64, u64)>| {
                            zoom.set(to);
                            *reads.write() += 1;
                        },
                    }
                },
                None => rsx! {
                    p { class: "reef-app-muted", "Loading…" }
                },
            }
        }
    }
}

/// A span's name on its button, such as `15m` or `24h`
///
/// # Arguments
///
/// * `minutes` - The span in minutes
///
/// # Examples
///
/// ```
/// use reef_app::embedding::span_name;
///
/// assert_eq!(span_name(15), "15m");
/// assert_eq!(span_name(180), "3h");
/// ```
pub fn span_name(minutes: u64) -> String {
    if minutes.is_multiple_of(60) {
        format!("{}h", minutes / 60)
    } else {
        format!("{minutes}m")
    }
}

/// How long is left, as a tile says it
///
/// # Arguments
///
/// * `left` - How long the queues shown have left
///
/// # Examples
///
/// ```
/// use reef_api::embedding::Left;
/// use reef_app::embedding::left_text;
///
/// assert_eq!(left_text(Left::Done), "Done");
/// assert_eq!(left_text(Left::In(45_000)), "45 s");
/// assert_eq!(left_text(Left::In(754_000)), "12 min 34 s");
/// assert_eq!(left_text(Left::In(3_900_000)), "1 h 5 min");
/// ```
pub fn left_text(left: Left) -> String {
    let ms = match left {
        Left::Done => return "Done".to_string(),
        Left::Stalled => return "—".to_string(),
        Left::In(ms) => ms,
    };
    // whole seconds, then the two largest units that say it
    let secs = ms.div_ceil(1000);
    let (h, m, s) = (secs / 3600, secs % 3600 / 60, secs % 60);
    match (h, m) {
        (0, 0) => format!("{s} s"),
        (0, _) if s == 0 => format!("{m} min"),
        (0, _) => format!("{m} min {s} s"),
        (_, 0) => format!("{h} h"),
        _ => format!("{h} h {m} min"),
    }
}

/// A time of day in UTC, as `HH:MM`
///
/// # Arguments
///
/// * `ms` - The time, in milliseconds since the epoch
fn clock(ms: u64) -> String {
    series::clock(ms as f64, false)
}

/// One of the page's charts: what its panel is called and the chart
#[derive(Debug, Clone, PartialEq)]
struct Panel {
    /// The panel's key, which a check finds it by
    key: &'static str,
    /// Its title
    title: &'static str,
    /// The chart
    chart: TimeChart,
}

/// A chart of one figure of every queue shown over the range read
///
/// # Arguments
///
/// * `progress` - What was read
/// * `title` - What the chart shows, which a screen reader is told
/// * `unit` - The unit its figures are in
/// * `pick` - The figure a bucket gives
fn chart(
    progress: &Progress,
    title: &str,
    unit: &str,
    pick: fn(&Point) -> Option<f64>,
) -> TimeChart {
    TimeChart {
        aria: title.to_string(),
        unit: Some(unit.to_string()),
        from: progress.from as f64,
        to: progress.to as f64,
        series: progress
            .series
            .iter()
            .map(|series| Series {
                label: series.queue.label(),
                points: series
                    .points
                    .iter()
                    .map(|point| (point.at as f64, pick(point)))
                    .collect(),
            })
            .collect(),
    }
}

/// The page's four panels: windows and documents waiting, the rate and the batch time
///
/// # Arguments
///
/// * `progress` - What was read
fn panels(progress: &Progress) -> Vec<Panel> {
    vec![
        Panel {
            key: "windows",
            title: "Windows waiting",
            chart: chart(progress, "Windows waiting", "windows", |point| {
                point.windows.map(|windows| windows as f64)
            }),
        },
        Panel {
            key: "documents",
            title: "Documents waiting",
            chart: chart(progress, "Documents waiting", "documents", |point| {
                point.documents.map(|documents| documents as f64)
            }),
        },
        Panel {
            key: "rate",
            title: "Windows embedded a second",
            chart: chart(
                progress,
                "Windows embedded a second",
                "windows/s",
                |point| point.rate,
            ),
        },
        Panel {
            key: "batch",
            title: "Batch time",
            chart: chart(progress, "Batch time", "ms", |point| point.batch_ms),
        },
    ]
}

/// What the page draws from a read: where the model stands, the picks, the tiles and the panels
///
/// # Arguments
///
/// * `progress` - What was read
/// * `project` - The project picked, or empty for every one
/// * `span` - The minutes picked
/// * `zoom` - The times a zoom holds, if one does, which the charts show at once from what they
///   hold, before the read of the zoom lands
/// * `on_project` - Called with a project picked, or empty for every one
/// * `on_span` - Called with the minutes picked
/// * `on_zoom` - Called with the times a drag zoomed to, or `None` to go back
#[component]
pub fn EmbeddingView(
    progress: Progress,
    project: String,
    span: u64,
    zoom: Option<(u64, u64)>,
    on_project: EventHandler<String>,
    on_span: EventHandler<u64>,
    on_zoom: EventHandler<Option<(u64, u64)>>,
) -> Element {
    // the tiles' figures, summed over the queues shown
    let (windows, documents, unread) =
        (progress.windows(), progress.documents(), progress.unread());
    let rate = progress.rate();
    let left = progress.left();
    let left_attr = match left {
        Left::Done => "done".to_string(),
        Left::Stalled => "stalled".to_string(),
        Left::In(ms) => ms.to_string(),
    };
    let mut waiting_note = format!("{} documents", number(documents as f64));
    if unread > 0 {
        waiting_note.push_str(&format!(", {} still to read", number(unread as f64)));
    }
    if progress.estimated() {
        waiting_note.push_str(", some windows estimated");
    }
    let batch = progress.last_batch_ms();
    let sampled = match progress.sampled_since {
        Some(since) => format!(
            "Sampled every {} s since {}",
            SAMPLE_EVERY_MS / 1000,
            utc_minute(since)
        ),
        None => "Nothing sampled yet".to_string(),
    };
    let panels = panels(&progress);
    let quiet = progress.series.is_empty();
    let zoomed = zoom.is_some();
    let shown = zoom.map(|(from, to)| (from as f64, to as f64));
    rsx! {
        match progress.model {
            Model::Off => rsx! {
                p { class: "reef-app-embedding-model", "data-model": "off",
                    "Search by meaning is turned off, so nothing is embedded."
                }
            },
            Model::Loading => rsx! {
                p { class: "reef-app-embedding-model", "data-model": "loading",
                    "The model is loading, so nothing is embedded yet."
                }
            },
            Model::On => rsx! {},
        }
        div { class: "reef-app-embedding-bar", "data-project": project.clone(),
            select {
                class: "reef-app-embedding-project",
                "aria-label": "Project",
                // the pick held by the page, not by the browser's own choice
                value: project.clone(),
                onchange: move |event: FormEvent| on_project.call(event.value()),
                option { value: "", selected: project.is_empty(), "Every project" }
                for name in progress.projects.clone() {
                    option { selected: name == project, value: name.clone(), {name.clone()} }
                }
            }
            div { class: "reef-app-embedding-spans", role: "group", "aria-label": "Range",
                for minutes in SPANS_MIN {
                    button {
                        class: if minutes == span && !zoomed { "reef-button reef-app-embedding-span on" } else { "reef-button reef-app-embedding-span" },
                        "data-span": "{minutes}",
                        onclick: move |_| on_span.call(minutes),
                        {span_name(minutes)}
                    }
                }
            }
            if let Some((from, to)) = zoom {
                span { class: "reef-app-embedding-zoomed",
                    {format!("Zoomed to {}–{} UTC", clock(from), clock(to))}
                    button {
                        class: "reef-button",
                        "data-act": "unzoom",
                        onclick: move |_| on_zoom.call(None),
                        "Reset"
                    }
                }
            }
            span { class: "reef-app-muted reef-app-embedding-sampled", {sampled} }
        }
        div { class: "reef-app-embedding-tiles",
            div {
                class: "reef-app-embedding-tile",
                "data-tile": "waiting",
                "data-windows": "{windows}",
                "data-documents": "{documents}",
                div { class: "reef-app-embedding-tile-name", "Waiting" }
                div { class: "reef-app-embedding-tile-value", {format!("{} windows", number(windows as f64))} }
                div { class: "reef-app-embedding-tile-note", {waiting_note} }
            }
            div {
                class: "reef-app-embedding-tile",
                "data-tile": "rate",
                "data-rate": "{rate}",
                div { class: "reef-app-embedding-tile-name", "Rate" }
                div { class: "reef-app-embedding-tile-value", {format!("{} windows/s", number(rate))} }
                div { class: "reef-app-embedding-tile-note", "over the last minute" }
            }
            div {
                class: "reef-app-embedding-tile",
                "data-tile": "left",
                "data-left": left_attr,
                div { class: "reef-app-embedding-tile-name", "Time left" }
                div { class: "reef-app-embedding-tile-value", {left_text(left)} }
                div { class: "reef-app-embedding-tile-note",
                    {if left == Left::Stalled { "nothing embedded lately" } else { "at the rate lately" }}
                }
            }
            div {
                class: "reef-app-embedding-tile",
                "data-tile": "batch",
                div { class: "reef-app-embedding-tile-name", "Last batch" }
                div { class: "reef-app-embedding-tile-value",
                    {batch.map_or("—".to_string(), |ms| format!("{} ms", number(ms)))}
                }
                div { class: "reef-app-embedding-tile-note", "up to 16 documents" }
            }
        }
        if quiet {
            p { class: "reef-app-muted reef-app-embedding-quiet",
                "Nothing waited or was embedded in this range."
            }
        }
        div { class: "reef-app-embedding-panels",
            for panel in panels {
                section {
                    key: "{panel.key}",
                    class: "reef-app-embedding-panel",
                    "data-panel": panel.key,
                    h2 { {panel.title} }
                    SeriesChart { chart: panel.chart, zoom: shown, on_zoom }
                }
            }
        }
    }
}

/// A drag across a chart, from where it went down to where it is now
#[derive(Debug, Clone, Copy, PartialEq)]
struct Drag {
    /// The pointer's id
    pointer: i32,
    /// Where it went down, in the chart's SVG units
    from: f64,
    /// Where it is now
    to: f64,
}

/// Where the pointer rests over a chart: in its SVG units, then the client's, if it does
type Rested = Option<(f64, f64, f64, f64)>;

/// A tooltip shown beside the pointer
#[derive(Debug, Clone, PartialEq)]
struct Tip {
    /// Its markup
    html: String,
    /// The pointer's client x
    x: f64,
    /// The pointer's client y
    y: f64,
}

/// The view a chart is drawn in: the series hidden by their labels, and the page's zoom, drawn
/// with its reset
///
/// # Arguments
///
/// * `chart` - The chart
/// * `hidden` - The labels of the series hidden
/// * `zoom` - The times the page is zoomed to, if it is
fn view_of(chart: &TimeChart, hidden: &[String], zoom: Option<(f64, f64)>) -> ChartView {
    ChartView {
        hidden: chart
            .series
            .iter()
            .enumerate()
            .filter(|(_, series)| hidden.contains(&series.label))
            .map(|(k, _)| k)
            .collect(),
        x: zoom,
    }
}

/// A client point in a chart's SVG units, with the chart's SVG element
///
/// # Arguments
///
/// * `wrap` - What holds the chart's SVG
/// * `x` - The point's client x
/// * `y` - The point's client y
fn to_svg(wrap: &El, x: f64, y: f64) -> Option<(El, f64, f64)> {
    let svg = dom::query(wrap, "svg.reef-perf-chart")?;
    let bounds = dom::bounds(&svg);
    // the chart keeps its aspect, so one scale serves both axes
    let k = if bounds.width > 0.0 {
        series::W / bounds.width
    } else {
        1.0
    };
    Some((svg, (x - bounds.left) * k, (y - bounds.top) * k))
}

/// One panel's chart, following the pointer as the sidebar's performance charts do: a crosshair
/// and tooltip on hover, a legend click hiding or showing series, and a drag that zooms the page
///
/// # Arguments
///
/// * `chart` - The chart
/// * `zoom` - The times the page is zoomed to, if it is
/// * `on_zoom` - Called with the times a drag zoomed to, or `None` to go back
#[component]
fn SeriesChart(
    chart: TimeChart,
    zoom: Option<(f64, f64)>,
    on_zoom: EventHandler<Option<(u64, u64)>>,
) -> Element {
    // the series the reader hid, by label, so a queue that comes or goes keeps the rest hidden
    let mut hidden = use_signal(Vec::<String>::new);
    let mut drag = use_signal(|| None::<Drag>);
    let mut eat_click = use_signal(|| false);
    let mut wrap = use_signal(|| None::<El>);
    let mut tip = use_signal(|| None::<Tip>);
    // where the pointer rests over the chart: in its SVG units, then the client's
    let mut pointer = use_signal(|| Rested::None);
    let view = view_of(&chart, &hidden.read(), zoom);
    let svg = series::chart(&chart, &view);
    // a chart drawn again under a still pointer, as each read every few seconds draws it, draws
    // its crosshair and tooltip again
    use_effect(use_reactive!(|chart, view| {
        let Some((x, y, cx, cy)) = *pointer.peek() else {
            return;
        };
        if drag.peek().is_some() {
            return;
        }
        let Some(svg) = wrap
            .peek()
            .as_ref()
            .and_then(|el| dom::query(el, "svg.reef-perf-chart"))
        else {
            return;
        };
        let hover = series::hover(&chart, &view, x, y);
        dom::overlay(
            &svg,
            hover.as_ref().map_or("", |hover| hover.overlay.as_str()),
        );
        let next = hover.map(|hover| Tip {
            html: hover.tip,
            x: cx,
            y: cy,
        });
        if *tip.peek() != next {
            tip.set(next);
        }
    }));
    // each handler's own copy of the chart and its view
    let (c1, c2, c3, c4) = (chart.clone(), chart.clone(), chart.clone(), chart.clone());
    let (v1, v2, v3, v4) = (view.clone(), view.clone(), view.clone(), view.clone());
    // what the pointer is over, beside it and kept inside the window
    let shown = tip.read().clone().map(|tip| {
        let x = if tip.x + 14.0 + TIP_W > dom::viewport_width() {
            (tip.x - 14.0 - TIP_W).max(4.0)
        } else {
            tip.x + 14.0
        };
        (tip.html, x, tip.y + 14.0)
    });
    rsx! {
        div {
            class: "reef-app-chart reef-app-embedding-chart",
            onmounted: move |event| wrap.set(dom::mounted(&event.data())),
            onpointermove: move |event| {
                let Some(el) = wrap.peek().clone() else { return };
                let c = event.client_coordinates();
                let Some((svg, x, y)) = to_svg(&el, c.x, c.y) else { return };
                // a drag draws the range it would zoom to
                let dragging = *drag.peek();
                if let Some(mut d) = dragging {
                    d.to = x;
                    drag.set(Some(d));
                    let (l, t, r, b) = series::plot_area(&c1, &v1);
                    let (a, z) = (d.from.min(d.to).clamp(l, r), d.from.max(d.to).clamp(l, r));
                    dom::overlay(&svg, &format!(r#"<rect class="reef-perf-select" x="{a:.1}" y="{t:.1}" width="{:.1}" height="{:.1}"/>"#, z - a, b - t));
                    tip.set(None);
                    return;
                }
                // otherwise the samples under the pointer, over the chart and in the tooltip
                pointer.set(Some((x, y, c.x, c.y)));
                let hover = series::hover(&c1, &v1, x, y);
                dom::overlay(&svg, hover.as_ref().map_or("", |hover| hover.overlay.as_str()));
                let next = hover.map(|hover| Tip { html: hover.tip, x: c.x, y: c.y });
                if *tip.peek() != next {
                    tip.set(next);
                }
            },
            onpointerleave: move |_| {
                if drag.peek().is_none() {
                    clear(wrap, tip, pointer);
                }
            },
            onpointerdown: move |event| {
                eat_click.set(false);
                if event.trigger_button() != Some(dioxus::html::input_data::MouseButton::Primary) {
                    return;
                }
                let Some(el) = wrap.peek().clone() else { return };
                // the legend and the reset button are clicked, not dragged from
                let on_control = dom::target(&*event.data())
                    .is_some_and(|t| dom::closest(&t, ".reef-perf-legend-item, .reef-perf-reset").is_some());
                if on_control {
                    return;
                }
                let c = event.client_coordinates();
                let Some((_, x, y)) = to_svg(&el, c.x, c.y) else { return };
                let (l, t, r, b) = series::plot_area(&c2, &v2);
                if x < l || x > r || y < t || y > b {
                    return;
                }
                event.prevent_default();
                dom::capture(&el, event.pointer_id());
                drag.set(Some(Drag { pointer: event.pointer_id(), from: x, to: x }));
            },
            onpointerup: move |event| {
                released(&c3, &v3, wrap, drag, eat_click, (tip, pointer), on_zoom, event.pointer_id());
            },
            onpointercancel: move |event| {
                released(&c4, &v4, wrap, drag, eat_click, (tip, pointer), on_zoom, event.pointer_id());
            },
            onclick: move |event: MouseEvent| {
                // the click that ends a drag is no click
                if eat_click.take() {
                    event.prevent_default();
                    event.stop_propagation();
                    return;
                }
                let Some(t) = dom::target(&*event.data()) else { return };
                // a legend item shows its series alone, or with ctrl or cmd, toggles it
                if let Some(item) = dom::closest(&t, ".reef-perf-legend-item") {
                    event.prevent_default();
                    event.stop_propagation();
                    let Some(s) = dom::attr(&item, "data-series").and_then(|s| s.parse().ok()) else { return };
                    let mods = event.modifiers();
                    let now = view_of(&chart, &hidden.peek(), None);
                    let next = now.legend_click(s, chart.series.len(), mods.ctrl() || mods.meta());
                    clear(wrap, tip, pointer);
                    hidden.set(
                        next.hidden
                            .iter()
                            .filter_map(|k| chart.series.get(*k).map(|series| series.label.clone()))
                            .collect(),
                    );
                    return;
                }
                // the reset button goes back to the range picked
                if dom::closest(&t, "[data-chart-act=\"reset\"]").is_some() {
                    event.prevent_default();
                    event.stop_propagation();
                    clear(wrap, tip, pointer);
                    on_zoom.call(None);
                }
            },
            ondoubleclick: move |event| {
                // a zoomed page goes back to its range
                if zoom.is_some() {
                    event.prevent_default();
                    clear(wrap, tip, pointer);
                    on_zoom.call(None);
                }
            },
            div { dangerous_inner_html: svg }
            if let Some((html, x, y)) = shown {
                div {
                    class: "reef-tip reef-app-embedding-tip",
                    role: "tooltip",
                    style: "left: {x:.0}px; top: {y:.0}px",
                    dangerous_inner_html: html,
                }
            }
        }
    }
}

/// The pointer left a chart: its overlay and its tooltip go, and where it rested
///
/// # Arguments
///
/// * `wrap` - What holds the chart's SVG
/// * `tip` - Its tooltip
/// * `pointer` - Where the pointer rested over it
fn clear(wrap: Signal<Option<El>>, mut tip: Signal<Option<Tip>>, mut pointer: Signal<Rested>) {
    if let Some(svg) = wrap
        .peek()
        .as_ref()
        .and_then(|el| dom::query(el, "svg.reef-perf-chart"))
    {
        dom::overlay(&svg, "");
    }
    if tip.peek().is_some() {
        tip.set(None);
    }
    if pointer.peek().is_some() {
        pointer.set(None);
    }
}

/// A pointer let go of a chart: a drag far enough across it zooms the page to the times it
/// covered, never narrower than a minute
///
/// # Arguments
///
/// * `chart` - The chart
/// * `view` - The view it is drawn in
/// * `wrap` - What holds the chart's SVG
/// * `drag` - The drag, if one is under way
/// * `eat_click` - Set when the drag zoomed, so the click that follows isn't one
/// * `shown` - Its tooltip, and where the pointer rested over it
/// * `on_zoom` - Called with the times the drag zoomed to
/// * `pointer` - The pointer let go
#[allow(clippy::too_many_arguments)]
fn released(
    chart: &TimeChart,
    view: &ChartView,
    wrap: Signal<Option<El>>,
    mut drag: Signal<Option<Drag>>,
    mut eat_click: Signal<bool>,
    shown: (Signal<Option<Tip>>, Signal<Rested>),
    on_zoom: EventHandler<Option<(u64, u64)>>,
    pointer: i32,
) {
    // only the pointer that started the drag ends it
    let Some(d) = *drag.peek() else { return };
    if d.pointer != pointer {
        return;
    }
    drag.set(None);
    if let Some(el) = wrap.peek().as_ref() {
        dom::release(el, pointer);
        if let Some(svg) = dom::query(el, "svg.reef-perf-chart") {
            dom::overlay(&svg, "");
        }
    }
    if (d.to - d.from).abs() < MIN_DRAG {
        return;
    }
    // the times at both ends, widened about their middle to a minute at least
    let a = series::x_at(chart, view, d.from.min(d.to));
    let b = series::x_at(chart, view, d.from.max(d.to));
    let (mut from, mut to) = (a.max(0.0) as u64, b.max(0.0) as u64);
    if to - from < ZOOM_MIN_MS {
        let middle = from / 2 + to / 2;
        from = middle.saturating_sub(ZOOM_MIN_MS / 2);
        to = from + ZOOM_MIN_MS;
    }
    eat_click.set(true);
    clear(wrap, shown.0, shown.1);
    on_zoom.call(Some((from, to)));
}
