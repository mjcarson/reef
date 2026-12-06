//! Times the code graph's layout, as the app lays it out (C194, C203, C205, C208, C209)
//!
//! Reads a graph as `/app/code-graph` answers it, or a fn's calls as `/app/code-calls` does,
//! from a JSON file, and lays it out as the code graph does, every group open, each arrow
//! counting its edges, a label measured at 7 pixels a character, then prints the layout's
//! milliseconds over a number of rounds, with each fn's signature hidden and with it drawn under
//! its pills, and, for a graph answered with code inlined, with each fn's code drawn and each
//! call's arrow leaving from its line.
//!
//! ```sh
//! cargo run --release -p reef-app --example code_layout -- open.json 10
//! cargo run --release -p reef-app --example code_layout -- c208-widest.json 10
//! cargo run --release -p reef-app --example code_layout -- c209-inline.json 10
//! ```

use reef_api::CodeGraph;
use reef_app::code_graph::CodeBoxes;
use reef_draw::markup::BoxCode;
use reef_draw::{BoxRows, Scene};
use reef_layout::Dir;
use reef_model::Shape;
use std::collections::HashSet;
use std::time::Instant;

/// The median, the fastest and the slowest of a number of times, sorted
///
/// # Arguments
///
/// * `times` - The times, in milliseconds
fn spread(times: &mut [f64]) -> String {
    times.sort_by(f64::total_cmp);
    format!(
        "median {:.1} ms, lo {:.1}, hi {:.1}",
        times[times.len() / 2],
        times[0],
        times[times.len() - 1]
    )
}

/// Lays out the graph in a file a number of times, with signatures hidden then drawn, then with
/// code inlined where the graph carries code, printing each round's milliseconds, then the
/// median, the fastest and the slowest of each
fn main() -> anyhow::Result<()> {
    // the graph, and how many rounds to time
    let mut args = std::env::args().skip(1);
    let path = args
        .next()
        .ok_or_else(|| anyhow::anyhow!("name a code graph's JSON file"))?;
    let rounds: usize = args.next().map(|n| n.parse()).transpose()?.unwrap_or(10);
    let graph: CodeGraph = serde_json::from_slice(&std::fs::read(&path)?)?;
    let has_code = graph.nodes.iter().any(|node| node.code.is_some());
    let boxes = CodeBoxes::new(graph);
    // every group open, as the service answered them, with no root and no ghosts
    let open: HashSet<usize> = (0..boxes.len()).filter(|&i| boxes.is_group(i)).collect();
    let pills = |i: usize, deep: bool| boxes.pills(i, deep);
    let measure = |s: &str| s.chars().count() as f64 * 7.0;
    let (mut hidden, mut drawn) = (Vec::with_capacity(rounds), Vec::with_capacity(rounds));
    let mut inlined = Vec::with_capacity(rounds);
    for round in 0..rounds {
        // laid out with signatures hidden, as C203 laid it out
        let started = Instant::now();
        let mut scene = Scene::of(&boxes, None, false, &open, &pills, Dir::TB, &measure);
        boxes.count_arrows(&mut scene);
        let bare = started.elapsed().as_secs_f64() * 1000.0;
        // and with each fn's signature drawn under its pills (C205)
        let started = Instant::now();
        let (mut scene, rows) =
            Scene::with_rows(&boxes, None, false, &open, &pills, Dir::TB, &measure);
        boxes.count_arrows(&mut scene);
        let signed = started.elapsed().as_secs_f64() * 1000.0;
        let listed: usize = rows.iter().map(|rows: &BoxRows| rows.lines.len()).sum();
        println!(
            "round {round}: {bare:.1} ms hidden, {signed:.1} ms drawn, {} boxes, {} arrows, {listed} rows",
            scene.vis.items.len(),
            scene.vis.edges.len()
        );
        hidden.push(bare);
        drawn.push(signed);
        // and with each fn's code drawn, each call's arrow from its line, as C209 lays it out
        if has_code {
            let started = Instant::now();
            let (mut scene, _, code) =
                Scene::with_code(&boxes, None, false, &open, &pills, Dir::TB, &measure, true);
            boxes.count_arrows(&mut scene);
            for (edge, line) in scene.vis.edges.iter_mut().zip(&code.lines) {
                if let Some((_, calls)) = line {
                    edge.count = *calls;
                }
            }
            let took = started.elapsed().as_secs_f64() * 1000.0;
            let lines: usize = code
                .code
                .iter()
                .map(|code: &BoxCode| code.lines.len())
                .sum();
            println!(
                "round {round}: {took:.1} ms inlined, {} boxes, {} arrows, {lines} lines of code",
                scene.vis.items.len(),
                scene.vis.edges.len()
            );
            inlined.push(took);
        }
    }
    // the median, the fastest and the slowest of each
    println!("signatures hidden: {}", spread(&mut hidden));
    println!("signatures drawn: {}", spread(&mut drawn));
    if has_code {
        println!("code inlined: {}", spread(&mut inlined));
    }
    Ok(())
}
