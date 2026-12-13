//! The shared work list. Pure, so ordering and cancellation are tested without threads.

use std::collections::HashSet;

use quire_core::TileKey;

/// Wanted tiles, most important first, plus the ones taken but not yet received by the main
/// thread: being rendered, or finished and waiting in the results channel.
#[derive(Default, Debug)]
pub struct Queue {
    wanted: Vec<TileKey>,
    in_flight: HashSet<TileKey>,
    /// Every tile of the last wanted list, in flight or not.
    current: HashSet<TileKey>,
}

impl Queue {
    /// Replace the wanted list. Tiles already being rendered are not queued again, and
    /// tiles no longer listed are dropped (cancelled) unless already in flight.
    pub fn want(&mut self, tiles: Vec<TileKey>) {
        self.current = tiles.iter().copied().collect();
        let mut seen = HashSet::with_capacity(tiles.len());
        self.wanted = tiles.into_iter().filter(|k| !self.in_flight.contains(k) && seen.insert(*k)).collect();
    }

    /// The most important tile nobody is rendering; it is marked in flight.
    pub fn take(&mut self) -> Option<TileKey> {
        if self.wanted.is_empty() {
            return None;
        }
        let k = self.wanted.remove(0);
        self.in_flight.insert(k);
        Some(k)
    }

    /// The main thread received `key` from a worker. Returns whether it is still wanted.
    pub fn finish(&mut self, key: &TileKey) -> bool {
        self.in_flight.remove(key);
        self.current.contains(key)
    }

    pub fn pending(&self) -> usize {
        self.wanted.len()
    }

    pub fn in_flight(&self) -> usize {
        self.in_flight.len()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn k(page: u32) -> TileKey {
        TileKey { doc: 0, page, scale_milli: 1000, col: 0, row: 0 }
    }

    #[test]
    fn takes_in_priority_order() {
        let mut q = Queue::default();
        q.want(vec![k(3), k(1), k(2)]);
        assert_eq!((q.take(), q.take(), q.take(), q.take()), (Some(k(3)), Some(k(1)), Some(k(2)), None));
    }

    #[test]
    fn replacing_the_wanted_list_cancels_tiles_no_longer_wanted() {
        let mut q = Queue::default();
        q.want(vec![k(1), k(2), k(3)]);
        q.want(vec![k(7), k(3)]);
        assert_eq!((q.take(), q.take(), q.take()), (Some(k(7)), Some(k(3)), None));
    }

    #[test]
    fn tiles_in_flight_are_not_handed_out_twice() {
        let mut q = Queue::default();
        q.want(vec![k(1), k(2)]);
        assert_eq!(q.take(), Some(k(1)));
        q.want(vec![k(1), k(2)]); // k(1) is still being rendered
        assert_eq!((q.take(), q.take()), (Some(k(2)), None));
        assert_eq!(q.in_flight(), 2);
    }

    #[test]
    fn a_taken_tile_is_not_rendered_again_after_it_finishes() {
        let mut q = Queue::default();
        q.want(vec![k(1)]);
        let t = q.take().unwrap();
        q.finish(&t);
        assert_eq!(q.take(), None);
        assert_eq!(q.in_flight(), 0);
    }

    #[test]
    fn finishing_reports_whether_the_tile_is_still_wanted() {
        let mut q = Queue::default();
        q.want(vec![k(1), k(2)]);
        let (a, b) = (q.take().unwrap(), q.take().unwrap());
        q.want(vec![k(2), k(3)]); // the view moved on from k(1)
        assert!(!q.finish(&a), "k(1) is no longer wanted");
        assert!(q.finish(&b), "k(2) is still wanted");
    }

    #[test]
    fn a_tile_in_flight_is_not_queued_again_by_later_lists() {
        let mut q = Queue::default();
        q.want(vec![k(1)]);
        let t = q.take().unwrap();
        // Rendered, but not received yet: every new wanted list still names it.
        for _ in 0..3 {
            q.want(vec![k(1)]);
            assert_eq!(q.take(), None);
        }
        assert!(q.finish(&t));
    }

    #[test]
    fn duplicate_keys_in_one_list_are_queued_once() {
        let mut q = Queue::default();
        q.want(vec![k(1), k(1), k(2)]);
        assert_eq!(q.pending(), 2);
    }
}
