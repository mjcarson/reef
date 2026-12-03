//! Reciprocal Rank Fusion of BM25's ranking and the vectors', as X8's spike fused them (C178)
//!
//! Each ranking gives a document `1 / (k + rank)`, its rank counted from 1, and a document's
//! score is the sum over the rankings it is in. No score has to be put on another's scale, which
//! BM25's and a cosine's never share. k is 60, the paper's, which X8 measured: a document only
//! one ranking holds first scores 1/61, below any both rank near their top 60, so a model's lone
//! win can be given up, which X8 left as an open question.

use std::collections::HashMap;
use std::hash::Hash;

/// The constant each rank is offset by
pub const K: f32 = 60.0;

/// How deep each ranking is read before it is fused
pub const DEPTH: usize = 100;

/// The best documents of several rankings fused, best first, each with its fused score
///
/// Ties go to the document ranked best in any ranking, then to the one an earlier ranking holds,
/// so a document BM25 alone found, such as one not embedded yet, isn't passed over for one only
/// the vectors found, then to the lesser key.
///
/// # Arguments
///
/// * `rankings` - Each ranking, best first, the one ties lean to first
/// * `k` - The constant each rank is offset by
/// * `limit` - How many documents to return at most
pub fn fuse<T: Clone + Eq + Hash + Ord>(rankings: &[&[T]], k: f32, limit: usize) -> Vec<(T, f32)> {
    // each document's summed score, its best rank in any ranking, and the first ranking it is in
    let mut scores: HashMap<&T, (f32, usize, usize)> = HashMap::new();
    for (which, ranking) in rankings.iter().enumerate() {
        for (rank, key) in ranking.iter().enumerate() {
            let entry = scores.entry(key).or_insert((0.0, usize::MAX, which));
            entry.0 += 1.0 / (k + (rank + 1) as f32);
            entry.1 = entry.1.min(rank);
        }
    }
    // best first: by score, then by best rank, then by the first ranking, then by key
    let mut fused: Vec<(&T, (f32, usize, usize))> = scores.into_iter().collect();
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
        .map(|(key, (score, _, _))| (key.clone(), score))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::{K, fuse};

    /// A document both rankings hold beats one ranked first by only one, and ranks order the rest
    #[test]
    fn fusion_rewards_agreement_and_rank() {
        // c is in both; a and b each lead one ranking
        let words = ["a", "c", "d"];
        let meaning = ["b", "c"];
        let fused = fuse(&[&words, &meaning], K, 10);
        let order: Vec<&str> = fused.iter().map(|(key, _)| *key).collect();
        assert_eq!(order, ["c", "a", "b", "d"]);
        assert!((fused[0].1 - (2.0 / 62.0)).abs() < 1e-6);
        // a tie leans to the first ranking, whatever the keys' order
        let tied = fuse(&[&["z"][..], &["a"][..]], K, 10);
        let order: Vec<&str> = tied.iter().map(|(key, _)| *key).collect();
        assert_eq!(order, ["z", "a"]);
        // a limit cuts it, and nothing fuses to nothing
        assert_eq!(fuse(&[&words, &meaning], K, 2).len(), 2);
        assert!(fuse::<&str>(&[&[], &[]], K, 10).is_empty());
    }
}
