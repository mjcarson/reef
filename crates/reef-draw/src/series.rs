//! Time series charts: each series' figures over a range of time, drawn as the Performance
//! section's line charts are (C207)
//!
//! A chart is inline SVG whose colours come from CSS alone: each series is `reef-series-{k}`,
//! of [`COLOURS`] kinds, which the page sets `--reef-series` for. Its pointer is the viewer's to
//! follow, as perf's charts' is: [`hover`] answers a crosshair snapped to the nearest sample
//! with every shown series' figure there, a click on a legend item changes the [`ChartView`]
//! by [`ChartView::legend_click`], and a drag along the plot ([`plot_area`]) zooms to the times
//! [`x_at`] reads at its ends. perf's class names are kept, so its styles and the viewers'
//! handlers serve both.
//!
//! Times are milliseconds since the epoch, drawn in UTC, so a server's render and a browser's
//! agree. A sample with no figure, `None`, breaks its series' line.

use crate::markup::esc;
use crate::perf::{ChartView, Hover, nice_ticks, tick};
use reef_model::perf::number;
use std::fmt::Write;

/// A chart's width in SVG units
pub const W: f64 = 560.0;

/// The plot's height in SVG units, below the legend
const PLOT_H: f64 = 170.0;

/// The room under the plot for the time ticks' labels
const BELOW: f64 = 22.0;

/// How wide a character of a label is reckoned, in SVG units
const CHAR_W: f64 = 6.0;

/// How many colours series take in turn
pub const COLOURS: usize = 8;

/// The width kept at the legend's first row's end for the reset button
const RESET_W: f64 = 86.0;

/// The plot's left edge, past the figures' ticks
const LEFT: f64 = 52.0;

/// The plot's right edge's margin
const RIGHT: f64 = 14.0;

/// The overlay the pointer draws in, last so it is on top
const OVERLAY: &str = r#"<g class="reef-perf-overlay"></g>"#;

/// The steps time ticks are spaced by, in milliseconds: 10 seconds to 12 hours
const TIME_STEPS: [f64; 14] = [
    10_000.0,
    15_000.0,
    30_000.0,
    60_000.0,
    120_000.0,
    300_000.0,
    600_000.0,
    900_000.0,
    1_800_000.0,
    3_600_000.0,
    7_200_000.0,
    10_800_000.0,
    21_600_000.0,
    43_200_000.0,
];

/// The most time ticks a chart labels
const TIME_TICKS_MAX: f64 = 6.0;

/// One series of a time series chart
#[derive(Debug, Clone, PartialEq)]
pub struct Series {
    /// What its legend and tooltip call it
    pub label: String,
    /// Its samples, oldest first: each one's time in milliseconds since the epoch and its
    /// figure, or `None` where it had none
    pub points: Vec<(f64, Option<f64>)>,
}

/// A time series chart's data, before any view is applied
#[derive(Debug, Clone, PartialEq)]
pub struct TimeChart {
    /// What a screen reader calls it
    pub aria: String,
    /// The unit its figures are in, such as `ms`, if any
    pub unit: Option<String>,
    /// When its range starts, in milliseconds since the epoch
    pub from: f64,
    /// When its range ends
    pub to: f64,
    /// Its series, each coloured by its place
    pub series: Vec<Series>,
}

/// A plot area and its scales
#[derive(Debug, Clone, PartialEq)]
struct Plot {
    /// Its left edge
    l: f64,
    /// Its right edge
    r: f64,
    /// Its top edge
    t: f64,
    /// Its bottom edge
    b: f64,
    /// The time at its left edge
    x_lo: f64,
    /// The time at its right edge
    x_hi: f64,
    /// The figure at its bottom
    y_lo: f64,
    /// The figure at its top
    y_hi: f64,
}

impl Plot {
    /// Where a time falls across the plot
    ///
    /// # Arguments
    ///
    /// * `v` - The time, in milliseconds since the epoch
    fn x(&self, v: f64) -> f64 {
        self.l + (v - self.x_lo) / (self.x_hi - self.x_lo) * (self.r - self.l)
    }

    /// The time at a place across the plot, held to its edges
    ///
    /// # Arguments
    ///
    /// * `px` - The place, in SVG units
    fn x_inv(&self, px: f64) -> f64 {
        self.x_lo
            + (px.clamp(self.l, self.r) - self.l) / (self.r - self.l) * (self.x_hi - self.x_lo)
    }

    /// Where a figure falls up the plot
    ///
    /// # Arguments
    ///
    /// * `v` - The figure
    fn y(&self, v: f64) -> f64 {
        self.b - (v - self.y_lo) / (self.y_hi - self.y_lo) * (self.b - self.t)
    }
}

/// A series' unbroken runs of samples, each its times and figures
type Runs = Vec<Vec<(f64, f64)>>;

/// A chart laid out for a view: its legend's items' places, its plot, its figures' ticks and
/// each shown series' runs of samples cut to the range
struct Layout {
    /// Each legend item's left edge and row
    legend: Vec<(f64, usize)>,
    /// How tall the whole chart is
    h: f64,
    /// The plot and its scales
    plot: Plot,
    /// The figures' ticks
    ticks: Vec<f64>,
    /// Per series, its unbroken runs cut to the range, or `None` when it is hidden
    runs: Vec<Option<Runs>>,
}

/// Whether a view shows a series
///
/// # Arguments
///
/// * `v` - The view
/// * `k` - The series' place
fn shows(v: &ChartView, k: usize) -> bool {
    !v.hidden.contains(&k)
}

/// A label cut to fit a width, with an ellipsis
///
/// # Arguments
///
/// * `text` - The label
/// * `width` - The width it must fit, in SVG units
fn fit(text: &str, width: f64) -> String {
    // as many characters as fit, the last of a cut label an ellipsis
    let max = (width / CHAR_W).floor().max(1.0) as usize;
    if text.chars().count() <= max {
        return text.to_string();
    }
    let mut out: String = text.chars().take(max.saturating_sub(1)).collect();
    out.push('…');
    out
}

/// How wide a legend item is: its swatch, its label and the gap after it
///
/// # Arguments
///
/// * `label` - Its label, already fitted
fn legend_w(label: &str) -> f64 {
    14.0 + label.chars().count() as f64 * CHAR_W + 14.0
}

/// A series' samples split at each gap into unbroken runs, each cut to a range, interpolating
/// where a run crosses an edge
///
/// # Arguments
///
/// * `points` - The series' samples, oldest first
/// * `lo` - The range's start
/// * `hi` - The range's end
fn runs(points: &[(f64, Option<f64>)], lo: f64, hi: f64) -> Runs {
    // the runs between gaps
    let mut whole: Runs = Vec::new();
    let mut run: Vec<(f64, f64)> = Vec::new();
    for &(x, y) in points {
        match y {
            Some(y) if y.is_finite() => run.push((x, y)),
            _ => {
                if !run.is_empty() {
                    whole.push(std::mem::take(&mut run));
                }
            }
        }
    }
    if !run.is_empty() {
        whole.push(run);
    }
    // each cut to the range, a segment crossing an edge ending at it
    let mut out = Vec::new();
    for run in whole {
        let mut cut = Vec::new();
        for (k, &(x, y)) in run.iter().enumerate() {
            if x >= lo && x <= hi {
                cut.push((x, y));
            }
            if let Some(&(x2, y2)) = run.get(k + 1) {
                for edge in [lo, hi] {
                    if x < edge && edge < x2 {
                        cut.push((edge, y + (edge - x) / (x2 - x) * (y2 - y)));
                    }
                }
            }
        }
        // a segment crossing both edges gives them in time order
        cut.sort_by(|a, b| a.0.total_cmp(&b.0));
        cut.dedup_by(|a, b| a.0 == b.0);
        if !cut.is_empty() {
            out.push(cut);
        }
    }
    out
}

/// A chart laid out for a view
///
/// # Arguments
///
/// * `c` - The chart
/// * `v` - What the reader has done to it
fn layout(c: &TimeChart, v: &ChartView) -> Layout {
    // the legend's items placed in rows, the first row leaving room for the reset button
    let mut legend = Vec::with_capacity(c.series.len());
    let (mut x, mut row) = (4.0, 0);
    for s in &c.series {
        let w = legend_w(&fit(&s.label, 160.0));
        let end = if row == 0 { W - RESET_W } else { W - 4.0 };
        if x > 4.0 && x + w > end {
            x = 4.0;
            row += 1;
        }
        legend.push((x, row));
        x += w;
    }
    let rows = legend.last().map_or(1, |(_, row)| row + 1);
    let t = 8.0 + rows as f64 * 18.0;
    // the range shown: the zoom, else the chart's own
    let (x_lo, x_hi) = v.x.unwrap_or((c.from, c.to));
    let (x_lo, x_hi) = if x_hi > x_lo {
        (x_lo, x_hi)
    } else {
        (x_lo - 1.0, x_hi + 1.0)
    };
    // each shown series' runs, which the figures' scale fits
    let runs: Vec<Option<Runs>> = c
        .series
        .iter()
        .enumerate()
        .map(|(k, s)| shows(v, k).then(|| runs(&s.points, x_lo, x_hi)))
        .collect();
    let hi = runs
        .iter()
        .flatten()
        .flatten()
        .flatten()
        .map(|p| p.1)
        .fold(0.0, f64::max);
    let ticks = nice_ticks(0.0, if hi > 0.0 { hi } else { 1.0 }, 4);
    let y_hi = ticks.last().copied().unwrap_or(1.0);
    let plot = Plot {
        l: LEFT,
        r: W - RIGHT,
        t,
        b: t + PLOT_H,
        x_lo,
        x_hi,
        y_lo: 0.0,
        y_hi,
    };
    Layout {
        legend,
        h: t + PLOT_H + BELOW,
        plot,
        ticks,
        runs,
    }
}

/// A time of day in UTC, as `HH:MM`, or `HH:MM:SS` with its seconds
///
/// # Arguments
///
/// * `ms` - The time, in milliseconds since the epoch
/// * `seconds` - Whether to give its seconds
pub fn clock(ms: f64, seconds: bool) -> String {
    // the seconds into its UTC day
    let secs = (ms / 1000.0).round() as i64;
    let day = secs.rem_euclid(86_400);
    let (h, m, s) = (day / 3600, day % 3600 / 60, day % 60);
    if seconds {
        format!("{h:02}:{m:02}:{s:02}")
    } else {
        format!("{h:02}:{m:02}")
    }
}

/// The time ticks over a range: round times of a step that labels at most a few, each with its
/// label, its seconds given when the step is under a minute
///
/// # Arguments
///
/// * `lo` - The range's start, in milliseconds since the epoch
/// * `hi` - Its end
pub fn time_ticks(lo: f64, hi: f64) -> Vec<(f64, String)> {
    // the narrowest step that labels few enough, else the widest
    let span = (hi - lo).max(1.0);
    let step = TIME_STEPS
        .into_iter()
        .find(|step| span / step <= TIME_TICKS_MAX)
        .unwrap_or(TIME_STEPS[TIME_STEPS.len() - 1]);
    // every multiple of it within the range, which falls on UTC's round times
    let mut out = Vec::new();
    let mut at = (lo / step).ceil() * step;
    while at <= hi {
        out.push((at, clock(at, step < 60_000.0)));
        at += step;
    }
    out
}

/// The chart drawn as a view says
///
/// # Arguments
///
/// * `c` - The chart
/// * `v` - What the reader has done to it: series hidden and a range zoomed to
pub fn chart(c: &TimeChart, v: &ChartView) -> String {
    let lay = layout(c, v);
    let p = &lay.plot;
    // the chart and the view it was drawn in, which the viewer reads back
    let mut s = format!(
        r#"<svg class="reef-perf-chart reef-perf-zoomable reef-series-chart" viewBox="0 0 {W} {h:.0}" role="img" aria-label="{}""#,
        esc(&c.aria),
        h = lay.h,
    );
    if !v.hidden.is_empty() {
        let hidden: Vec<String> = v.hidden.iter().map(|k| k.to_string()).collect();
        let _ = write!(s, r#" data-hidden="{}""#, hidden.join(","));
    }
    if let Some((a, b)) = v.x {
        let _ = write!(s, r#" data-x0="{a}" data-x1="{b}""#);
    }
    s.push('>');
    // the legend, whose items hide and show their series
    for (k, (series, &(x, row))) in c.series.iter().zip(&lay.legend).enumerate() {
        let label = fit(&series.label, 160.0);
        let y = 4.0 + row as f64 * 18.0;
        let _ = write!(
            s,
            r#"<g class="reef-perf-legend-item{off}" data-series="{k}"><title>Click to show only this; ctrl-click to hide or show it</title><rect class="reef-perf-hit-area" x="{hx:.1}" y="{hy:.1}" width="{hw:.1}" height="16"/><rect class="reef-series-swatch reef-series-{colour}" x="{x:.1}" y="{y:.1}" width="10" height="10" rx="2"/><text class="reef-perf-legend" x="{tx:.1}" y="{ty:.1}">{}</text></g>"#,
            esc(&label),
            off = if shows(v, k) { "" } else { " off" },
            colour = k % COLOURS,
            hx = x - 3.0,
            hy = y - 3.0,
            hw = legend_w(&label) - 8.0,
            tx = x + 14.0,
            ty = y + 9.0,
        );
    }
    // the figures' ticks and grid
    for &t in &lay.ticks {
        let y = p.y(t);
        let cls = if t == p.y_lo {
            "reef-perf-baseline"
        } else {
            "reef-perf-grid"
        };
        let _ = write!(
            s,
            r#"<line class="{cls}" x1="{l:.1}" y1="{y:.1}" x2="{r:.1}" y2="{y:.1}"/><text class="reef-perf-axis-text" x="{tx:.1}" y="{ty:.1}" text-anchor="end">{}</text>"#,
            tick(t),
            l = p.l,
            r = p.r,
            tx = p.l - 5.0,
            ty = y + 3.5,
        );
    }
    // the time ticks, each label kept clear of the one before
    let mut last_end = f64::NEG_INFINITY;
    for (t, label) in time_ticks(p.x_lo, p.x_hi) {
        let x = p.x(t);
        let w = label.chars().count() as f64 * CHAR_W;
        let _ = write!(
            s,
            r#"<line class="reef-perf-tick" x1="{x:.1}" y1="{b:.1}" x2="{x:.1}" y2="{b2:.1}"/>"#,
            b = p.b,
            b2 = p.b + 4.0,
        );
        if x - w / 2.0 < last_end + 4.0 {
            continue;
        }
        last_end = x + w / 2.0;
        let _ = write!(
            s,
            r#"<text class="reef-perf-axis-text" x="{x:.1}" y="{ty:.1}" text-anchor="middle">{label}</text>"#,
            ty = p.b + 15.0,
        );
    }
    // the plot area, which takes the pointer: hover and drag to zoom
    let _ = write!(
        s,
        r#"<rect class="reef-perf-plot" x="{l:.1}" y="{t:.1}" width="{w:.1}" height="{h:.1}"/>"#,
        l = p.l,
        t = p.t,
        w = p.r - p.l,
        h = p.b - p.t,
    );
    // each shown series: its runs as lines, a lone sample as a dot
    for (k, runs) in lay.runs.iter().enumerate() {
        let Some(runs) = runs else { continue };
        let colour = k % COLOURS;
        for run in runs {
            if run.len() >= 2 {
                let d: String = run
                    .iter()
                    .enumerate()
                    .map(|(j, &(x, y))| {
                        format!(
                            "{}{:.1},{:.1}",
                            if j == 0 { "M" } else { "L" },
                            p.x(x),
                            p.y(y)
                        )
                    })
                    .collect();
                let _ = write!(
                    s,
                    r#"<path class="reef-series-line reef-series-{colour}" data-series="{k}" d="{d}"/>"#
                );
            } else if let Some(&(x, y)) = run.first() {
                let _ = write!(
                    s,
                    r#"<circle class="reef-series-dot reef-series-{colour}" data-series="{k}" cx="{:.1}" cy="{:.1}" r="2.5"/>"#,
                    p.x(x),
                    p.y(y),
                );
            }
        }
    }
    // the button that resets a zoom
    if v.x.is_some() {
        let (bw, bx) = (78.0, W - 82.0);
        let _ = write!(
            s,
            r#"<g class="reef-perf-reset" data-chart-act="reset"><rect x="{bx:.1}" y="2" width="{bw}" height="16" rx="3"/><text x="{tx:.1}" y="13.5" text-anchor="middle">Reset zoom</text></g>"#,
            tx = bx + bw / 2.0,
        );
    }
    s.push_str(OVERLAY);
    s.push_str("</svg>");
    s
}

/// The plot area as `(left, top, right, bottom)` in SVG units, where a drag zooms
///
/// # Arguments
///
/// * `c` - The chart
/// * `v` - What the reader has done to it
pub fn plot_area(c: &TimeChart, v: &ChartView) -> (f64, f64, f64, f64) {
    let p = layout(c, v).plot;
    (p.l, p.t, p.r, p.b)
}

/// How tall the chart is drawn in SVG units, which grows with its legend's rows
///
/// # Arguments
///
/// * `c` - The chart
/// * `v` - What the reader has done to it
pub fn height(c: &TimeChart, v: &ChartView) -> f64 {
    layout(c, v).h
}

/// The time at a place across the plot, held to its edges, which a drag's ends zoom to
///
/// # Arguments
///
/// * `c` - The chart
/// * `v` - What the reader has done to it
/// * `px` - The place, in SVG units
pub fn x_at(c: &TimeChart, v: &ChartView, px: f64) -> f64 {
    layout(c, v).plot.x_inv(px)
}

/// What to show for the pointer over the chart: a crosshair at the shown sample nearest it,
/// a ring on each shown series' figure there, and a tooltip with the sample's time and every
/// shown series' figure, `—` where it had none
///
/// # Arguments
///
/// * `c` - The chart
/// * `v` - What the reader has done to it
/// * `x` - The pointer across the chart, in SVG units
/// * `y` - The pointer down the chart, in SVG units
pub fn hover(c: &TimeChart, v: &ChartView, x: f64, y: f64) -> Option<Hover> {
    let lay = layout(c, v);
    let p = &lay.plot;
    // only over the plot, give or take a little
    if x < p.l - 8.0 || x > p.r + 8.0 || y < p.t - 8.0 || y > p.b + 8.0 {
        return None;
    }
    // the shown sample nearest the pointer, among those with a figure in the range
    let at = c
        .series
        .iter()
        .enumerate()
        .filter(|(k, _)| shows(v, *k))
        .flat_map(|(_, s)| s.points.iter())
        .filter(|(t, val)| val.is_some() && *t >= p.x_lo && *t <= p.x_hi)
        .map(|(t, _)| *t)
        .min_by(|a, b| (p.x(*a) - x).abs().total_cmp(&(p.x(*b) - x).abs()))?;
    // the crosshair there, then each shown series' figure: a ring on the plot, a row in the tip
    let px = p.x(at);
    let mut overlay = format!(
        r#"<line class="reef-perf-cross" x1="{px:.1}" y1="{t:.1}" x2="{px:.1}" y2="{b:.1}"/>"#,
        t = p.t,
        b = p.b,
    );
    let mut tip = format!(
        r#"<div class="reef-tip-head">{} UTC</div>"#,
        clock(at, true)
    );
    let unit = c.unit.as_deref().map_or(String::new(), |u| format!(" {u}"));
    for (k, s) in c.series.iter().enumerate() {
        if !shows(v, k) {
            continue;
        }
        let colour = k % COLOURS;
        let val = s
            .points
            .iter()
            .find(|(t, _)| *t == at)
            .and_then(|(_, val)| *val);
        if let Some(val) = val {
            let _ = write!(
                overlay,
                r#"<circle class="reef-series-ring reef-series-{colour}" cx="{px:.1}" cy="{:.1}" r="5"/>"#,
                p.y(val),
            );
        }
        let shown = val.map_or("—".to_string(), |val| format!("{}{unit}", number(val)));
        let _ = write!(
            tip,
            r#"<div class="reef-tip-row" data-series="{k}"><span class="reef-swatch reef-series-{colour}"></span><span class="reef-tip-name">{}</span><span class="reef-tip-val">{shown}</span></div>"#,
            esc(&s.label),
        );
    }
    Some(Hover {
        tip,
        overlay,
        metric: None,
        goto: None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Noon on 2026-12-05, UTC, in milliseconds since the epoch
    const NOON: f64 = 1_796_472_000_000.0;

    /// A chart of two queues' depths over five minutes, sampled every 30 seconds, the code's
    /// last sample missing
    fn queues() -> TimeChart {
        let docs = (0..=10)
            .map(|k| (NOON + k as f64 * 30_000.0, Some(100.0 - k as f64 * 10.0)))
            .collect();
        let code = (0..=10)
            .map(|k| {
                let at = NOON + k as f64 * 30_000.0;
                (at, (k < 10).then_some(4_000.0 - k as f64 * 300.0))
            })
            .collect();
        TimeChart {
            aria: "Windows waiting".to_string(),
            unit: Some("windows".to_string()),
            from: NOON,
            to: NOON + 300_000.0,
            series: vec![
                Series {
                    label: "reef · documents".to_string(),
                    points: docs,
                },
                Series {
                    label: "reef · code".to_string(),
                    points: code,
                },
            ],
        }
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

    #[test]
    fn a_time_series_draws_each_series_its_legend_and_its_times() {
        let svg = chart(&queues(), &ChartView::default());
        // a line for each series, coloured by its place, and a legend item for each
        assert_eq!(count(&svg, r#"class="reef-series-line reef-series-0""#), 1);
        assert_eq!(count(&svg, r#"class="reef-series-line reef-series-1""#), 1);
        assert!(svg.contains(r#"data-series="0""#) && svg.contains(r#"data-series="1""#));
        assert!(svg.contains(">reef · code</text>"));
        // the times in UTC, a minute apart over five minutes
        for label in ["12:00", "12:01", "12:05"] {
            assert!(
                svg.contains(&format!(">{label}</text>")),
                "{label} in {svg}"
            );
        }
        // the figures from zero to past the highest, compactly
        assert!(svg.contains(">0</text>") && svg.contains(">4,000</text>"));
        // no zoom, so no reset, and the overlay last
        assert!(!svg.contains("reef-perf-reset"));
        assert!(svg.ends_with(r#"<g class="reef-perf-overlay"></g></svg>"#));
    }

    #[test]
    fn hovering_snaps_a_crosshair_and_names_every_series() {
        let c = queues();
        let v = ChartView::default();
        let (l, t, r, b) = plot_area(&c, &v);
        // the pointer a little past the second sample snaps to it
        let at = l + (r - l) * (30_000.0 / 300_000.0) + 3.0;
        let hover = hover(&c, &v, at, (t + b) / 2.0).expect("a hover over the plot");
        assert_eq!(count(&hover.overlay, "reef-perf-cross"), 1);
        assert_eq!(count(&hover.overlay, "reef-series-ring"), 2);
        assert!(hover.tip.contains("12:00:30 UTC"), "{}", hover.tip);
        assert!(hover.tip.contains("reef · documents") && hover.tip.contains(">90 windows<"));
        assert!(hover.tip.contains("reef · code") && hover.tip.contains(">3,700 windows<"));
        // at the last sample the code had no figure: a dash in the tip and no ring
        let hover = super::hover(&c, &v, r, (t + b) / 2.0).expect("a hover at the end");
        assert_eq!(count(&hover.overlay, "reef-series-ring"), 1);
        assert!(hover.tip.contains(">—<"), "{}", hover.tip);
        // off the plot nothing shows
        assert!(super::hover(&c, &v, l - 30.0, t).is_none());
    }

    #[test]
    fn a_hidden_series_is_left_out() {
        let c = queues();
        // the legend's plain click on the documents shows them alone
        let v = ChartView::default().legend_click(0, 2, false);
        assert_eq!(v.hidden, vec![1]);
        let svg = chart(&c, &v);
        assert_eq!(count(&svg, "reef-series-line"), 1);
        assert!(svg.contains(r#"<g class="reef-perf-legend-item off" data-series="1">"#));
        assert!(svg.contains(r#"data-hidden="1""#));
        // the figures fit what is shown, so the code's thousands no longer set the scale
        assert!(!svg.contains(">4,000</text>") && svg.contains(">100</text>"));
        // the tip names only what is shown
        let (l, t, _, b) = plot_area(&c, &v);
        let hover = hover(&c, &v, l, (t + b) / 2.0).expect("a hover");
        assert!(hover.tip.contains("reef · documents") && !hover.tip.contains("reef · code"));
    }

    #[test]
    fn a_zoom_draws_its_range_and_a_reset() {
        let c = queues();
        // the reader's drag, from one minute in to two
        let full = ChartView::default();
        let (l, _, r, _) = plot_area(&c, &full);
        let a = x_at(&c, &full, l + (r - l) * 0.2).round();
        let b = x_at(&c, &full, l + (r - l) * 0.4).round();
        assert_eq!((a, b), (NOON + 60_000.0, NOON + 120_000.0));
        // the ends of the plot are the ends of its range, held there past them
        assert_eq!(x_at(&c, &full, l - 50.0), NOON);
        assert_eq!(x_at(&c, &full, r + 50.0), NOON + 300_000.0);
        let v = ChartView {
            hidden: Vec::new(),
            x: Some((a, b)),
        };
        let svg = chart(&c, &v);
        // the zoom is kept on the chart, a reset is offered and the ticks step finer
        assert!(svg.contains(&format!(r#"data-x0="{a}" data-x1="{b}""#)));
        assert!(svg.contains(r#"data-chart-act="reset""#));
        assert!(svg.contains(">12:01:00</text>") && svg.contains(">12:01:30</text>"));
        assert!(!svg.contains(">12:05"));
        // a zoomed plot maps the same edges to the zoom's ends
        assert_eq!(x_at(&c, &v, l), a);
        assert_eq!(x_at(&c, &v, r), b);
    }

    #[test]
    fn a_gap_breaks_the_line() {
        // a figure, a gap, two figures, a gap and a lone figure
        let c = TimeChart {
            aria: "Batch time".to_string(),
            unit: Some("ms".to_string()),
            from: NOON,
            to: NOON + 60_000.0,
            series: vec![Series {
                label: "reef · code".to_string(),
                points: vec![
                    (NOON, Some(10.0)),
                    (NOON + 10_000.0, Some(12.0)),
                    (NOON + 20_000.0, None),
                    (NOON + 30_000.0, Some(11.0)),
                    (NOON + 40_000.0, Some(13.0)),
                    (NOON + 50_000.0, None),
                    (NOON + 60_000.0, Some(9.0)),
                ],
            }],
        };
        let svg = chart(&c, &ChartView::default());
        // two lines and a dot
        assert_eq!(count(&svg, "reef-series-line"), 2);
        assert_eq!(count(&svg, "reef-series-dot"), 1);
    }

    #[test]
    fn runs_are_cut_at_the_range_edges() {
        // a line from 0 to 100 over 0..100 s, cut to 25..50 s
        let points = vec![(0.0, Some(0.0)), (100_000.0, Some(100.0))];
        assert_eq!(
            runs(&points, 25_000.0, 50_000.0),
            vec![vec![(25_000.0, 25.0), (50_000.0, 50.0)]]
        );
    }

    #[test]
    fn time_ticks_suit_every_span() {
        // a minute steps by ten seconds, given with their seconds
        let ticks = time_ticks(NOON, NOON + 60_000.0);
        assert_eq!(ticks.first().map(|t| t.1.as_str()), Some("12:00:00"));
        assert_eq!(ticks.len(), 7);
        // fifteen minutes steps by five, a day by six hours, both on round times
        let ticks: Vec<String> = time_ticks(NOON, NOON + 900_000.0)
            .into_iter()
            .map(|t| t.1)
            .collect();
        assert_eq!(ticks, ["12:00", "12:05", "12:10", "12:15"]);
        let ticks: Vec<String> = time_ticks(NOON - 86_400_000.0 + 1.0, NOON)
            .into_iter()
            .map(|t| t.1)
            .collect();
        assert_eq!(ticks, ["18:00", "00:00", "06:00", "12:00"]);
        // every span a reader picks labels at most six
        for minutes in [15.0, 60.0, 180.0, 360.0, 720.0, 1440.0] {
            let n = time_ticks(NOON, NOON + minutes * 60_000.0).len();
            assert!((2..=7).contains(&n), "{minutes} min gives {n} ticks");
        }
    }
}
