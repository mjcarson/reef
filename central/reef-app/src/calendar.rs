//! A plan's activity calendar, atop its timeline: its node changes a cell a day, or a cell an
//! hour (C142)
//!
//! - **By day as GitHub draws it.** A column a week and a row a weekday, Sunday first, over the
//!   last 53 weeks, the months named above the columns they start in and Mon, Wed and Fri beside
//!   their rows.
//! - **By hour, to see when in the day.** A column a day and a row an hour of it over the last
//!   28 days, so the hours work happens in show as bands.
//! - **Counted on the server in the browser's zone.** The cells come from the counts route, each
//!   naming its day, hour and weekday, so the calendar lays them out with no time zone sums of
//!   its own, and each cell's span is the one the timeline's filter reads.
//! - **Five shades from blue to bright green.** A cell with no change is empty, and the rest
//!   step at the quartiles of the window's cells with any, the brightest kept for those past
//!   Q3 + 1.5×IQR, so one import's day shows alone rather than washing the rest out.
//! - **Each cell says itself on hover,** its count and its day or hour exactly, and pressing it
//!   shows only its writes below, pressing it again all of them.
//! - **The browser keeps Days or Hours,** one choice for every plan.

use dioxus::prelude::*;
use reef_api::{ActivityCell, ActivityCounts, CountBy};

use crate::canvas::dom;

/// The key the browser keeps the calendar's Days or Hours under, the same for every plan
const KEPT: &str = "reef-app-calendar";

/// How many shades a cell with changes may take, from blue to bright green
pub const STEPS: u8 = 5;

/// The months' short names, January first
const MONTHS: [&str; 12] = [
    "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
];

/// The weekdays' short names, Sunday first
const WEEKDAYS: [&str; 7] = ["Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"];

/// How few columns may part two of the calendar's column labels before the first is left out
const LABEL_GAP: usize = 3;

/// Where a window's counts are cut into the shades: its non-empty cells' quartiles, and the
/// fence past which a count is an outlier
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Steps {
    /// The first quartile
    q1: f64,
    /// The median
    q2: f64,
    /// The third quartile
    q3: f64,
    /// Q3 + 1.5×IQR, past which a count takes the brightest shade
    fence: f64,
    /// Whether every non-empty cell holds the same count, so none is more than another
    flat: bool,
}

impl Steps {
    /// The steps of a window's counts, from those of its cells with any
    ///
    /// # Arguments
    ///
    /// * `counts` - Each cell's count
    ///
    /// # Examples
    ///
    /// ```
    /// use reef_app::calendar::Steps;
    ///
    /// let steps = Steps::of([0, 1, 2, 3, 4, 5, 6, 7, 8, 90]);
    /// assert_eq!(steps.step(0), 0);
    /// assert_eq!(steps.step(1), 1);
    /// assert_eq!(steps.step(90), 5);
    /// ```
    pub fn of(counts: impl IntoIterator<Item = u64>) -> Steps {
        // the counts of the cells with any, smallest first
        let mut any: Vec<u64> = counts.into_iter().filter(|count| *count > 0).collect();
        any.sort_unstable();
        // each quartile between the counts it falls among, and the fence past the third
        let (q1, q2, q3) = (
            quantile(&any, 0.25),
            quantile(&any, 0.5),
            quantile(&any, 0.75),
        );
        let fence = q3 + 1.5 * (q3 - q1);
        // a window of one count throughout has no more or less
        let flat = any.first() == any.last();
        Steps {
            q1,
            q2,
            q3,
            fence,
            flat,
        }
    }

    /// The shade a cell's count takes: 0 for none, then 1 to [`STEPS`], a count on a cut taking
    /// the lower step
    ///
    /// # Arguments
    ///
    /// * `count` - The cell's count
    pub fn step(&self, count: u64) -> u8 {
        // none is empty, and one count throughout sits in the middle
        if count == 0 {
            return 0;
        }
        if self.flat {
            return STEPS.div_ceil(2);
        }
        // else by where it falls among the cuts
        let count = count as f64;
        match count {
            _ if count <= self.q1 => 1,
            _ if count <= self.q2 => 2,
            _ if count <= self.q3 => 3,
            _ if count <= self.fence => 4,
            _ => 5,
        }
    }
}

/// A quantile of some counts, smallest first, between the two it falls among: 0 for none
///
/// # Arguments
///
/// * `sorted` - The counts, smallest first
/// * `q` - The quantile, from 0 to 1
fn quantile(sorted: &[u64], q: f64) -> f64 {
    // none has no quantile to speak of
    let Some(last) = sorted.len().checked_sub(1) else {
        return 0.0;
    };
    // where it falls, and the share of the way to the next count
    let at = q * last as f64;
    let below = at.floor() as usize;
    let above = at.ceil() as usize;
    let share = at - below as f64;
    sorted[below] as f64 + share * (sorted[above] as f64 - sorted[below] as f64)
}

/// A cell the calendar picked, whose writes alone the timeline shows
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Picked {
    /// When it starts, in milliseconds since the epoch
    pub start: u64,
    /// When it ends, not in it, in milliseconds since the epoch
    pub end: u64,
    /// Its day, and its hour if it is one, as the timeline's heading names it
    pub label: String,
}

impl Picked {
    /// The pick of a cell
    ///
    /// # Arguments
    ///
    /// * `cell` - The cell
    pub fn of(cell: &ActivityCell) -> Picked {
        Picked {
            start: cell.start,
            end: cell.end,
            label: label(cell),
        }
    }
}

/// A cell's day, and its hour if it is one, such as `Sun 29 Nov 2026, 14:00–15:00`
///
/// # Arguments
///
/// * `cell` - The cell
///
/// # Examples
///
/// ```
/// use reef_api::ActivityCell;
/// use reef_app::calendar::label;
///
/// let mut cell = ActivityCell { day: "2026-11-29".to_string(), ..ActivityCell::default() };
/// assert_eq!(label(&cell), "Sun 29 Nov 2026");
/// cell.hour = Some(23);
/// assert_eq!(label(&cell), "Sun 29 Nov 2026, 23:00–24:00");
/// ```
pub fn label(cell: &ActivityCell) -> String {
    // its weekday, then its day, month and year
    let weekday = WEEKDAYS[usize::from(cell.weekday) % 7];
    let day = match ymd(&cell.day) {
        Some((year, month, day)) => format!("{weekday} {day} {} {year}", MONTHS[month - 1]),
        None => format!("{weekday} {}", cell.day),
    };
    // and its hour, if it is one
    match cell.hour {
        Some(hour) => format!("{day}, {hour:02}:00–{:02}:00", hour + 1),
        None => day,
    }
}

/// What hovering a cell says: its count of node changes, and its day or hour
///
/// # Arguments
///
/// * `cell` - The cell
///
/// # Examples
///
/// ```
/// use reef_api::ActivityCell;
/// use reef_app::calendar::title;
///
/// let mut cell = ActivityCell { day: "2026-11-30".to_string(), weekday: 1, ..ActivityCell::default() };
/// assert_eq!(title(&cell), "No node changes on Mon 30 Nov 2026");
/// cell.count = 1;
/// assert_eq!(title(&cell), "1 node change on Mon 30 Nov 2026");
/// cell.count = 12;
/// assert_eq!(title(&cell), "12 node changes on Mon 30 Nov 2026");
/// ```
pub fn title(cell: &ActivityCell) -> String {
    // none, one or many, then the cell itself
    let count = match cell.count {
        0 => "No node changes".to_string(),
        1 => "1 node change".to_string(),
        many => format!("{many} node changes"),
    };
    format!("{count} on {}", label(cell))
}

/// A day's year, month and day of the month, from `YYYY-MM-DD`
///
/// # Arguments
///
/// * `day` - The day
fn ymd(day: &str) -> Option<(i32, usize, u32)> {
    // three parts, the month one of the twelve
    let mut parts = day.splitn(3, '-');
    let year = parts.next()?.parse().ok()?;
    let month: usize = parts.next()?.parse().ok()?;
    let day = parts.next()?.parse().ok()?;
    (1..=12).contains(&month).then_some((year, month, day))
}

/// Where a window's cell sits on the calendar: its column and its row, from 0
///
/// By day a column is a week and a row a weekday, Sunday first; by hour a column is a day and a
/// row an hour of it.
///
/// # Arguments
///
/// * `by` - What each cell spans
/// * `cells` - The window's cells, oldest first
/// * `i` - The cell's place among them
///
/// # Examples
///
/// ```
/// use reef_api::{ActivityCell, CountBy};
/// use reef_app::calendar::place;
///
/// // a window starting on a Wednesday
/// let cells: Vec<ActivityCell> = (0..10)
///     .map(|i| ActivityCell { weekday: ((3 + i) % 7) as u8, ..ActivityCell::default() })
///     .collect();
/// assert_eq!(place(CountBy::Day, &cells, 0), (0, 3));
/// assert_eq!(place(CountBy::Day, &cells, 4), (1, 0));
/// let hours: Vec<ActivityCell> = (0..48)
///     .map(|i| ActivityCell { hour: Some((i % 24) as u8), ..ActivityCell::default() })
///     .collect();
/// assert_eq!(place(CountBy::Hour, &hours, 30), (1, 6));
/// ```
pub fn place(by: CountBy, cells: &[ActivityCell], i: usize) -> (usize, usize) {
    match by {
        // the first week's column starts on its Sunday, before the window's first day
        CountBy::Day => {
            let first = cells.first().map_or(0, |cell| usize::from(cell.weekday));
            let row = cells.get(i).map_or(0, |cell| usize::from(cell.weekday));
            ((i + first) / 7, row)
        }
        // 24 cells a day, each its hour's row
        CountBy::Hour => {
            let row = cells
                .get(i)
                .and_then(|cell| cell.hour)
                .map_or(i % 24, usize::from);
            (i / 24, row)
        }
    }
}

/// The labels above the calendar's columns, each with its column: a month above the week it
/// starts in by day, a Monday's date above its day by hour
///
/// A label too close to the next is left out, so none overlap.
///
/// # Arguments
///
/// * `by` - What each cell spans
/// * `cells` - The window's cells, oldest first
fn column_labels(by: CountBy, cells: &[ActivityCell]) -> Vec<(usize, String)> {
    // each column a label might name, in order
    let mut wanted: Vec<(usize, String)> = Vec::new();
    for (i, cell) in cells.iter().enumerate() {
        let (col, _) = place(by, cells, i);
        let Some((_, month, day)) = ymd(&cell.day) else {
            continue;
        };
        let name = match by {
            // the month of each week's first day, where it differs from the week before's
            CountBy::Day => MONTHS[month - 1].to_string(),
            // each Monday's date, at its first hour
            CountBy::Hour if cell.weekday == 1 && cell.hour == Some(0) => {
                format!("{day} {}", MONTHS[month - 1])
            }
            CountBy::Hour => continue,
        };
        let new = match wanted.last() {
            Some((last_col, last)) => *last_col != col && *last != name,
            None => true,
        };
        if new {
            wanted.push((col, name));
        }
    }
    // each kept unless the next comes too soon after it
    let mut labels = Vec::with_capacity(wanted.len());
    for (i, (col, name)) in wanted.iter().enumerate() {
        let crowded = wanted
            .get(i + 1)
            .is_some_and(|(next, _)| next - col < LABEL_GAP);
        if !crowded {
            labels.push((*col, name.clone()));
        }
    }
    labels
}

/// The labels beside the calendar's rows, each with its row: Mon, Wed and Fri by day, every six
/// hours by hour
///
/// # Arguments
///
/// * `by` - What each cell spans
fn row_labels(by: CountBy) -> Vec<(usize, String)> {
    match by {
        CountBy::Day => [1, 3, 5]
            .into_iter()
            .map(|row| (row, WEEKDAYS[row].to_string()))
            .collect(),
        CountBy::Hour => [0, 6, 12, 18]
            .into_iter()
            .map(|row| (row, format!("{row:02}:00")))
            .collect(),
    }
}

/// The calendar's Days or Hours as the browser kept it, read once the page is live, since the
/// server's markup draws none
pub fn use_calendar_by() -> Signal<CountBy> {
    // by day until the browser says otherwise
    let mut by = use_signal(CountBy::default);
    use_effect(move || {
        if let Some(kept) = dom::load(KEPT) {
            by.set(kept_by(&kept));
        }
    });
    by
}

/// What a calendar's kept choice says: by hour, or by day for anything else
///
/// # Arguments
///
/// * `kept` - What the browser kept
fn kept_by(kept: &str) -> CountBy {
    match kept {
        "hour" => CountBy::Hour,
        _ => CountBy::Day,
    }
}

/// Keeps the calendar's Days or Hours for every plan's timeline to open with
///
/// # Arguments
///
/// * `by` - The choice
pub fn keep_by(by: CountBy) {
    dom::store(KEPT, by.as_str());
}

/// The calendar's switch between a cell a day and a cell an hour
///
/// # Arguments
///
/// * `by` - What each cell spans now
/// * `on_by` - Switches to the other
#[component]
pub fn CalendarSwitch(by: CountBy, on_by: EventHandler<CountBy>) -> Element {
    rsx! {
        div {
            class: "reef-app-mode reef-app-calendar-by",
            role: "group",
            "aria-label": "What each cell of the calendar spans",
            button {
                class: "reef-app-mode-pick",
                "data-by": "day",
                "aria-pressed": "{by == CountBy::Day}",
                title: "A cell a day, over the last 53 weeks",
                onclick: move |_| on_by.call(CountBy::Day),
                "Days"
            }
            button {
                class: "reef-app-mode-pick",
                "data-by": "hour",
                "aria-pressed": "{by == CountBy::Hour}",
                title: "A cell an hour of each day, over the last 28 days",
                onclick: move |_| on_by.call(CountBy::Hour),
                "Hours"
            }
        }
    }
}

/// A plan's activity calendar: a cell a day or an hour, each shaded by its node changes, with a
/// legend from less to more
///
/// # Arguments
///
/// * `counts` - The window's counts
/// * `picked` - The cell whose writes alone the timeline shows, if one is picked
/// * `on_pick` - Picks a cell, or none for a picked cell pressed again
#[component]
pub fn Calendar(
    counts: ActivityCounts,
    picked: Option<Picked>,
    on_pick: EventHandler<Option<Picked>>,
) -> Element {
    // where each count falls, and how wide and tall the grid is
    let by = counts.by;
    let cells = &counts.cells;
    let steps = Steps::of(cells.iter().map(|cell| cell.count));
    let cols = cells
        .len()
        .checked_sub(1)
        .map_or(0, |last| place(by, cells, last).0 + 1);
    let rows = match by {
        CountBy::Day => 7,
        CountBy::Hour => 24,
    };
    let grid = format!(
        "grid-template-columns: max-content repeat({cols}, var(--reef-cal-w)); \
         grid-template-rows: auto repeat({rows}, var(--reef-cal-h));"
    );
    // how many node changes the window holds, and over what
    let total: u64 = cells.iter().map(|cell| cell.count).sum();
    let over = match by {
        CountBy::Day => "in the last year",
        CountBy::Hour => "in the last 28 days",
    };
    let total = match total {
        1 => format!("1 node change {over}"),
        many => format!("{many} node changes {over}"),
    };
    rsx! {
        div {
            class: "reef-app-calendar",
            "data-by": by.as_str(),
            "data-tz": "{counts.tz}",
            p { class: "reef-app-muted reef-app-calendar-total", "{total}" }
            div { class: "reef-app-calendar-scroll",
                div { class: "reef-app-calendar-grid", style: "{grid}",
                    for (col, name) in column_labels(by, cells) {
                        span {
                            key: "col-{col}",
                            class: "reef-app-calendar-col",
                            style: "grid-row: 1; grid-column: {col + 2} / span {LABEL_GAP};",
                            "{name}"
                        }
                    }
                    for (row, name) in row_labels(by) {
                        span {
                            key: "row-{row}",
                            class: "reef-app-calendar-row",
                            style: "grid-row: {row + 2}; grid-column: 1;",
                            "{name}"
                        }
                    }
                    for (i, cell) in cells.iter().enumerate() {
                        {day_cell(by, cells, i, cell, steps, picked.as_ref(), on_pick)}
                    }
                }
            }
            div { class: "reef-app-calendar-legend", "aria-hidden": "true",
                span { class: "reef-app-muted", "Less" }
                for step in 0..=STEPS {
                    span { key: "{step}", class: "reef-app-cell-key", "data-step": "{step}" }
                }
                span { class: "reef-app-muted", "More" }
            }
        }
    }
}

/// One cell of the calendar: a button shaded by its count, saying itself on hover, which picks
/// it, or unpicks it if picked
///
/// # Arguments
///
/// * `by` - What each cell spans
/// * `cells` - The window's cells, oldest first
/// * `i` - The cell's place among them
/// * `cell` - The cell
/// * `steps` - Where the window's counts are cut into shades
/// * `picked` - The cell picked, if one is
/// * `on_pick` - Picks a cell, or none
fn day_cell(
    by: CountBy,
    cells: &[ActivityCell],
    i: usize,
    cell: &ActivityCell,
    steps: Steps,
    picked: Option<&Picked>,
    on_pick: EventHandler<Option<Picked>>,
) -> Element {
    // where it sits, its shade, what it says, and whether it is the one picked
    let (col, row) = place(by, cells, i);
    let step = steps.step(cell.count);
    let said = title(cell);
    let pick = Picked::of(cell);
    let pressed = picked.is_some_and(|picked| picked.start == pick.start && picked.end == pick.end);
    let hour = cell.hour.map(|hour| hour.to_string());
    rsx! {
        button {
            key: "{cell.start}-{i}",
            class: "reef-app-cell",
            r#type: "button",
            style: "grid-row: {row + 2}; grid-column: {col + 2};",
            "data-day": "{cell.day}",
            "data-hour": hour,
            "data-count": "{cell.count}",
            "data-step": "{step}",
            "aria-pressed": "{pressed}",
            "aria-label": "{said}",
            title: "{said}",
            // a picked cell pressed again shows every write once more
            onclick: move |_| on_pick.call((!pressed).then(|| pick.clone())),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{STEPS, Steps, column_labels, kept_by};
    use reef_api::{ActivityCell, CountBy};

    /// A cell with no change shades empty, and the rest in five steps from blue to bright green
    /// by the window's quartiles, an import's outlier alone in the brightest
    #[test]
    fn cells_shade_in_five_steps_by_the_windows_quartiles() {
        // no change is empty, whatever else the window holds
        assert_eq!(Steps::of([]).step(0), 0);
        assert_eq!(Steps::of([0, 0, 0]).step(0), 0);
        assert_eq!(Steps::of([0, 3, 9]).step(0), 0);
        // 1 to 20: Q1 5.75, the median 10.5, Q3 15.25 and the fence 29.5, so none past it
        let spread = Steps::of(1..=20);
        let shades: Vec<u8> = (1..=20).map(|count| spread.step(count)).collect();
        assert_eq!(shades[..5], [1; 5]);
        assert_eq!(shades[5..10], [2; 5]);
        assert_eq!(shades[10..15], [3; 5]);
        assert_eq!(shades[15..], [4; 5]);
        assert!(shades.windows(2).all(|pair| pair[0] <= pair[1]));
        // an import's day past the fence takes the brightest alone, the rest still spread
        let imported = Steps::of((1..=20).chain([500]));
        assert_eq!(imported.step(500), STEPS);
        let rest: Vec<u8> = (1..=20).map(|count| imported.step(count)).collect();
        assert_eq!((rest[0], rest[19]), (1, 4));
        assert!(rest.iter().all(|step| (1..STEPS).contains(step)));
        assert_eq!(
            [1, 2, 3, 4].map(|step| rest.iter().filter(|s| **s == step).count()),
            [6, 5, 5, 4]
        );
        // empty cells don't move the cuts
        assert_eq!(Steps::of((1..=20).chain([0; 50])), spread);
        // a count on a cut takes the lower step: 2 is Q1, 3 the median and 4 Q3
        let cuts = Steps::of([1, 2, 3, 4, 5]);
        assert_eq!(
            [1, 2, 3, 4, 5].map(|count| cuts.step(count)),
            [1, 1, 2, 3, 4]
        );
        // and one count throughout sits in the middle, none more than another
        assert_eq!(Steps::of([3]).step(3), 3);
        assert_eq!(Steps::of([0, 7, 7, 7]).step(7), 3);
    }

    /// A month is named above the week it starts in, unless the next comes too soon after
    #[test]
    fn months_are_named_above_the_weeks_they_start_in() {
        // 2026-01-25 (a Sunday) to 2026-03-14: February starts in the second week, March in
        // the sixth
        let mut cells = Vec::new();
        let mut weekday = 0;
        for (month, days) in [(1, 25..=31), (2, 1..=28), (3, 1..=14)] {
            for day in days {
                cells.push(ActivityCell {
                    day: format!("2026-{month:02}-{day:02}"),
                    weekday,
                    ..ActivityCell::default()
                });
                weekday = (weekday + 1) % 7;
            }
        }
        // January's lone week is too close to February's to be named
        let labels = column_labels(CountBy::Day, &cells);
        assert_eq!(labels, [(1, "Feb".to_string()), (5, "Mar".to_string())]);
    }

    /// Hours kept is by hour, and anything else by day
    #[test]
    fn the_kept_choice_reads_back() {
        assert_eq!(kept_by("hour"), CountBy::Hour);
        assert_eq!(kept_by("day"), CountBy::Day);
        assert_eq!(kept_by("by the minute"), CountBy::Day);
    }
}
