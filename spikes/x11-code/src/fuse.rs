//! BM25's ranking and a model's fused by Reciprocal Rank Fusion, as knowledge search fuses them
//! (`reef_service::index::fuse::fuse`, C178)
//!
//! Each item scores the sum of `1 / (k + rank)` over the rankings that hold it. Ties go to the
//! item ranked best in any ranking, then to the one an earlier ranking holds, BM25's, then to
//! the lesser link.

use std::collections::HashMap;

use x7_search::Hit;

/// RRF's constant, the paper's, as knowledge search uses
pub const K: f32 = 60.0;

/// Rankings fused into one, best first
///
/// # Arguments
///
/// * `rankings` - Each ranking, best first, the one ties lean to first
/// * `k` - The constant each rank is offset by
/// * `limit` - How many hits to return at most
pub fn fuse(rankings: &[&[Hit]], k: f32, limit: usize) -> Vec<Hit> {
    // each link's summed score, its best rank in any ranking, and the first ranking it is in
    let mut scores: HashMap<&str, (f32, usize, usize)> = HashMap::new();
    for (which, ranking) in rankings.iter().enumerate() {
        for (rank, hit) in ranking.iter().enumerate() {
            let entry = scores
                .entry(hit.link.as_str())
                .or_insert((0.0, usize::MAX, which));
            entry.0 += 1.0 / (k + (rank + 1) as f32);
            entry.1 = entry.1.min(rank);
        }
    }
    // best first: by score, then by best rank, then by the first ranking, then by link
    let mut fused: Vec<(&str, (f32, usize, usize))> = scores.into_iter().collect();
    fused.sort_by(|a, b| {
        b.1.0
            .total_cmp(&a.1.0)
            .then(a.1.1.cmp(&b.1.1))
            .then(a.1.2.cmp(&b.1.2))
            .then(a.0.cmp(b.0))
    });
    fused
        .into_iter()
        .take(limit)
        .map(|(link, (score, _, _))| Hit {
            link: link.to_string(),
            score,
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Hits by link, scored 0
    ///
    /// # Arguments
    ///
    /// * `links` - The links, best first
    fn hits(links: &[&str]) -> Vec<Hit> {
        links
            .iter()
            .map(|link| Hit {
                link: link.to_string(),
                score: 0.0,
            })
            .collect()
    }

    /// An item both rankings hold beats one only one ranks first, and a tie leans to BM25's
    #[test]
    fn both_beat_one_and_ties_lean_to_bm25() {
        let words = hits(&["a", "b", "c"]);
        let meaning = hits(&["d", "b", "e"]);
        let fused = fuse(&[&words, &meaning], K, 10);
        let links: Vec<&str> = fused.iter().map(|hit| hit.link.as_str()).collect();
        // b is in both; a and d are each first in one, a BM25's
        assert_eq!(links, ["b", "a", "d", "c", "e"]);
    }
}
