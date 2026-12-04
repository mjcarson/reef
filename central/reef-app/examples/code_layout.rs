//! Times the code graph's layout of one level, as the app lays it out (C194)
//!
//! Reads a level as `/app/code-graph` answers it, from a JSON file, and lays it out as the code
//! graph does, its focus open with every group and its neighbours faded, a label measured at 7
//! pixels a character, then prints the layout's milliseconds over a number of rounds.
//!
//! ```sh
//! cargo run --release -p reef-app --example code_layout -- level.json 10
//! ```

use reef_api::CodeGraph;
use reef_app::code_graph::CodeBoxes;
use reef_draw::Scene;
use reef_layout::Dir;
use reef_model::Shape;
use std::collections::HashSet;
use std::time::Instant;

/// Lays out the level in a file a number of times, printing each round's milliseconds, then the
/// median, the fastest and the slowest
fn main() -> anyhow::Result<()> {
    // the level, and how many rounds to time
    let mut args = std::env::args().skip(1);
    let path = args
        .next()
        .ok_or_else(|| anyhow::anyhow!("name a level's JSON file"))?;
    let rounds: usize = args.next().map(|n| n.parse()).transpose()?.unwrap_or(10);
    let graph: CodeGraph = serde_json::from_slice(&std::fs::read(&path)?)?;
    let boxes = CodeBoxes::new(graph);
    // every group open, as a level opens, its focus the root and its neighbours ghosts
    let open: HashSet<usize> = (0..boxes.len()).filter(|&i| boxes.is_group(i)).collect();
    let focus = boxes.graph.focus;
    let pills = |i: usize, deep: bool| boxes.pills(i, deep);
    let measure = |s: &str| s.chars().count() as f64 * 7.0;
    let mut times = Vec::with_capacity(rounds);
    for round in 0..rounds {
        let started = Instant::now();
        let scene = Scene::of(
            &boxes,
            focus,
            focus.is_some(),
            &open,
            &pills,
            Dir::TB,
            &measure,
        );
        let ms = started.elapsed().as_secs_f64() * 1000.0;
        println!(
            "round {round}: {ms:.1} ms, {} boxes, {} arrows",
            scene.vis.items.len(),
            scene.vis.edges.len()
        );
        times.push(ms);
    }
    // the median, the fastest and the slowest
    times.sort_by(f64::total_cmp);
    println!(
        "median {:.1} ms, lo {:.1}, hi {:.1}",
        times[times.len() / 2],
        times[0],
        times[times.len() - 1]
    );
    Ok(())
}
