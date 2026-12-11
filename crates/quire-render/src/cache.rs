//! LRU tile cache with a byte budget. Generic over the stored tile so its logic is tested
//! without a GPU; the app stores GPU textures in it.

use quire_core::{DocId, PageIndex, TileKey};

pub struct TileCache<T> {
    lru: lru::LruCache<TileKey, (T, usize)>,
    bytes: usize,
    budget: usize,
}

impl<T> TileCache<T> {
    pub fn new(budget_bytes: usize) -> Self {
        Self { lru: lru::LruCache::unbounded(), bytes: 0, budget: budget_bytes }
    }

    pub fn bytes(&self) -> usize {
        self.bytes
    }

    pub fn len(&self) -> usize {
        self.lru.len()
    }

    pub fn is_empty(&self) -> bool {
        self.lru.is_empty()
    }

    /// Insert a tile of `bytes` size, evicting least recently used tiles over the budget.
    pub fn insert(&mut self, key: TileKey, tile: T, bytes: usize) {
        self.bytes += bytes;
        if let Some((_, (_, old))) = self.lru.push(key, (tile, bytes)) {
            self.bytes -= old;
        }
        while self.bytes > self.budget && self.lru.len() > 1 {
            match self.lru.pop_lru() {
                Some((_, (_, b))) => self.bytes -= b,
                None => break,
            }
        }
    }

    /// Exact hit; marks the tile recently used.
    pub fn get(&mut self, key: &TileKey) -> Option<&T> {
        self.lru.get(key).map(|(t, _)| t)
    }

    /// Exact hit without touching recency, so a frame can borrow many tiles at once.
    pub fn peek(&self, key: &TileKey) -> Option<&T> {
        self.lru.peek(key).map(|(t, _)| t)
    }

    pub fn contains(&self, key: &TileKey) -> bool {
        self.lru.contains(key)
    }

    /// For a placeholder: the cached scale of this page closest to `target` (by ratio), not
    /// counting `target` itself or `exclude` (the thumbnail scale, drawn separately).
    pub fn nearest_scale(&self, doc: DocId, page: PageIndex, target: u32, exclude: u32) -> Option<u32> {
        let ratio = |s: u32| {
            let r = s as f64 / target.max(1) as f64;
            if r >= 1.0 { r } else { 1.0 / r }
        };
        self.lru
            .iter()
            .map(|(k, _)| k)
            .filter(|k| k.doc == doc && k.page == page && k.scale_milli != target && k.scale_milli != exclude)
            .map(|k| k.scale_milli)
            .min_by(|a, b| ratio(*a).total_cmp(&ratio(*b)))
    }

    /// Cached keys of this page at this scale.
    pub fn keys_at(&self, doc: DocId, page: PageIndex, scale_milli: u32) -> Vec<TileKey> {
        self.lru
            .iter()
            .map(|(k, _)| *k)
            .filter(|k| k.doc == doc && k.page == page && k.scale_milli == scale_milli)
            .collect()
    }

    /// Drop every tile of a document (closed or reloaded).
    pub fn remove_doc(&mut self, doc: DocId) {
        let keys: Vec<_> = self.lru.iter().map(|(k, _)| *k).filter(|k| k.doc == doc).collect();
        for k in keys {
            if let Some((_, b)) = self.lru.pop(&k) {
                self.bytes -= b;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn k(page: u32, scale_milli: u32, col: u16) -> TileKey {
        TileKey { doc: 0, page, scale_milli, col, row: 0 }
    }

    #[test]
    fn insert_then_get() {
        let mut c = TileCache::new(100);
        c.insert(k(0, 1000, 0), "a", 10);
        assert_eq!(c.get(&k(0, 1000, 0)), Some(&"a"));
        assert!(c.contains(&k(0, 1000, 0)));
        assert_eq!((c.len(), c.bytes()), (1, 10));
    }

    #[test]
    fn peek_does_not_change_eviction_order() {
        let mut c = TileCache::new(20);
        c.insert(k(0, 1000, 0), 0, 10);
        c.insert(k(1, 1000, 0), 1, 10);
        assert_eq!(c.peek(&k(0, 1000, 0)), Some(&0));
        c.insert(k(2, 1000, 0), 2, 10);
        assert!(!c.contains(&k(0, 1000, 0)), "peek must not promote page 0");
    }

    #[test]
    fn evicts_least_recently_used_over_budget() {
        let mut c = TileCache::new(30);
        c.insert(k(0, 1000, 0), 0, 10);
        c.insert(k(1, 1000, 0), 1, 10);
        c.insert(k(2, 1000, 0), 2, 10);
        c.get(&k(0, 1000, 0)); // page 0 is now the most recent
        c.insert(k(3, 1000, 0), 3, 10);
        assert!(!c.contains(&k(1, 1000, 0)), "page 1 was least recently used");
        assert!(c.contains(&k(0, 1000, 0)) && c.contains(&k(2, 1000, 0)) && c.contains(&k(3, 1000, 0)));
        assert_eq!(c.bytes(), 30);
    }

    #[test]
    fn replacing_a_key_does_not_double_count_bytes() {
        let mut c = TileCache::new(100);
        c.insert(k(0, 1000, 0), 0, 10);
        c.insert(k(0, 1000, 0), 1, 20);
        assert_eq!((c.len(), c.bytes()), (1, 20));
    }

    #[test]
    fn nearest_scale_prefers_the_closest_ratio_and_skips_target_and_excluded() {
        let mut c = TileCache::new(1000);
        for s in [300, 1000, 4000] {
            c.insert(k(5, s, 0), (), 1);
        }
        c.insert(k(6, 2000, 0), (), 1); // other page
        // 2200/1000 = 2.2, 4000/2200 = 1.82: 4000 is closer by ratio.
        assert_eq!(c.nearest_scale(0, 5, 2200, 300), Some(4000));
        assert_eq!(c.nearest_scale(0, 5, 1100, 300), Some(1000));
        assert_eq!(c.nearest_scale(0, 5, 4000, 300), Some(1000), "the target scale itself is not a placeholder");
        assert_eq!(c.nearest_scale(0, 7, 1000, 300), None);
    }

    #[test]
    fn keys_at_lists_one_page_and_scale() {
        let mut c = TileCache::new(1000);
        c.insert(k(5, 1000, 0), (), 1);
        c.insert(k(5, 1000, 1), (), 1);
        c.insert(k(5, 2000, 0), (), 1);
        let mut keys = c.keys_at(0, 5, 1000);
        keys.sort_by_key(|k| k.col);
        assert_eq!(keys, vec![k(5, 1000, 0), k(5, 1000, 1)]);
    }

    #[test]
    fn remove_doc_drops_its_tiles_and_bytes() {
        let mut c = TileCache::new(1000);
        c.insert(k(0, 1000, 0), (), 10);
        c.insert(TileKey { doc: 9, ..k(0, 1000, 0) }, (), 5);
        c.remove_doc(0);
        assert_eq!((c.len(), c.bytes()), (1, 5));
    }
}
