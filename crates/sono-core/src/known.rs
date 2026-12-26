//! The best-known artists, built into Sono: who a search means is clear at once, before
//! any library answers and even when none does.
//!
//! `data/artists.tsv` is ListenBrainz's list of the most listened-to artists, of all time
//! and lately (name, listens), free to copy (CC0).

use std::sync::LazyLock;

use crate::search::{ArtistHit, Query, closeness};

static ARTISTS: LazyLock<Vec<ArtistHit>> = LazyLock::new(|| {
    include_str!("../data/artists.tsv")
        .lines()
        .filter_map(|l| l.split_once('\t'))
        .map(|(name, listens)| ArtistHit { name: name.into(), verified: true, listens: listens.trim().parse().unwrap_or(0), ..Default::default() })
        .collect()
});

/// The well-known artists a search could mean: named exactly, nearly, or by the start of
/// their name.
pub fn like(q: &Query) -> Vec<ArtistHit> {
    if q.squashed.chars().count() < 2 {
        return Vec::new();
    }
    ARTISTS.iter().filter(|a| closeness(q, &a.name).is_some()).take(8).cloned().collect()
}

/// The best known of all, most listened-to first.
pub fn top(n: usize) -> Vec<ArtistHit> {
    ARTISTS.iter().take(n).cloned().collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_list_reads() {
        assert!(ARTISTS.len() > 900);
        assert!(ARTISTS.iter().all(|a| !a.name.is_empty() && a.listens > 1000));
        assert!(ARTISTS.iter().any(|a| a.name == "Kanye West"), "not under the name he took later");
    }

    #[test]
    fn finds_who_was_meant() {
        for typed in ["KANYE WEST", "kanyewest", "kayne west", "kanya west", "kanye wst", "kanye"] {
            assert!(like(&Query::new(typed)).iter().any(|a| a.name == "Kanye West"), "{typed}");
        }
        assert_eq!(like(&Query::new("creed"))[0].name, "Creed");
        assert!(like(&Query::new("ac/dc")).iter().any(|a| a.name == "AC/DC"));
        assert!(like(&Query::new("my grocery list")).is_empty());
    }
}
