//! BM25 and a model's ranking fused into one, by Reciprocal Rank Fusion
//!
//! RRF scores each document by the sum of `1 / (k + rank)` over the rankings that hold it, so
//! it needs neither engine's scores, which aren't on one scale, and has one knob, `k`, left at
//! the 60 its paper found works across collections.

use std::collections::HashMap;

use x7_search::Hit;

/// RRF's constant, the paper's
pub const K: f32 = 60.0;

/// Rankings fused into one, best first, ties to the better best rank, then the link
///
/// # Arguments
///
/// * `rankings` - Each engine's hits, best first
/// * `k` - RRF's constant
/// * `limit` - How many hits to return at most
pub fn fuse(rankings: &[&[Hit]], k: f32, limit: usize) -> Vec<Hit> {
    // each link's summed reciprocal rank, and its best rank in any ranking
    let mut scores: HashMap<&str, (f32, usize)> = HashMap::new();
    for ranking in rankings {
        for (rank, hit) in ranking.iter().enumerate() {
            let entry = scores.entry(hit.link.as_str()).or_insert((0.0, usize::MAX));
            entry.0 += 1.0 / (k + (rank + 1) as f32);
            entry.1 = entry.1.min(rank);
        }
    }
    // best first
    let mut fused: Vec<(&str, (f32, usize))> = scores.into_iter().collect();
    fused.sort_by(|a, b| {
        b.1.0
            .total_cmp(&a.1.0)
            .then(a.1.1.cmp(&b.1.1))
            .then(a.0.cmp(b.0))
    });
    fused
        .into_iter()
        .take(limit)
        .map(|(link, (score, _))| Hit {
            link: link.to_string(),
            score,
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Hits for links, best first
    ///
    /// # Arguments
    ///
    /// * `links` - The links
    fn hits(links: &[&str]) -> Vec<Hit> {
        links
            .iter()
            .map(|link| Hit {
                link: link.to_string(),
                score: 0.0,
            })
            .collect()
    }

    /// A document both rankings hold beats one only one holds, and higher ranks win
    #[test]
    fn fusion_rewards_agreement_and_rank() {
        // a: 1/61 + 1/62, c: 1/63 + 1/61, b: 1/62, d: 1/63
        let bm25 = hits(&["a", "b", "c"]);
        let model = hits(&["c", "a", "d"]);
        let fused = fuse(&[&bm25, &model], K, 10);
        let links: Vec<&str> = fused.iter().map(|hit| hit.link.as_str()).collect();
        assert_eq!(links, ["a", "c", "b", "d"]);
        assert!((fused[0].score - (1.0 / 61.0 + 1.0 / 62.0)).abs() < 1e-6);
        // a limit keeps the best
        assert_eq!(fuse(&[&bm25, &model], K, 2).len(), 2);
    }
}
