//! Random numbers. The same seed always gives the same row of numbers, so tests and screenshots
//! repeat exactly.

use std::ops::Range;

pub struct Random(u64);

impl Random {
    pub fn new(seed: u64) -> Self {
        Self(seed)
    }

    /// SplitMix64: counts up in large odd steps and mixes the bits of the count thoroughly.
    pub(crate) fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        z ^ (z >> 31)
    }

    /// From 0 up to but not including 1.
    pub fn unit(&mut self) -> f32 {
        // An f32 holds 24 bits exactly.
        (self.next() >> 40) as f32 / (1 << 24) as f32
    }

    pub fn range(&mut self, range: Range<f32>) -> f32 {
        range.start + (range.end - range.start) * self.unit()
    }

    /// Any of the items, or None if there are none.
    pub fn choose<'a, T>(&mut self, items: &'a [T]) -> Option<&'a T> {
        let index = self.next().checked_rem(items.len() as u64)?;
        items.get(index as usize)
    }

    /// One of the items. One with twice the weight is chosen twice as often. None if no weight is
    /// above 0.
    pub fn weighted<'a, T>(&mut self, items: &'a [T], weight: impl Fn(&T) -> f32) -> Option<&'a T> {
        let total: f32 = items.iter().map(|item| weight(item).max(0.0)).sum();
        // Goes along a line on which every item is as long as its weight.
        let mut left = self.unit() * total;
        let possible = items.iter().filter(|item| weight(item) > 0.0);
        let mut last = None;
        for item in possible {
            last = Some(item);
            left -= weight(item);
            if left < 0.0 {
                break;
            }
        }
        last
    }

    pub fn shuffle<T>(&mut self, items: &mut [T]) {
        for last in (1..items.len()).rev() {
            let other = self.next() % (last as u64 + 1);
            items.swap(last, other as usize);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_repeat_and_stay_in_their_range() {
        let row = |seed| {
            let mut random = Random::new(seed);
            [(); 100].map(|()| random.range(2.0..5.0))
        };
        assert_eq!(row(3), row(3));
        assert_ne!(row(3), row(4));
        assert!(row(3).iter().all(|n| (2.0..5.0).contains(n)));
    }

    #[test]
    fn every_item_gets_chosen_sometimes() {
        let mut random = Random::new(1);
        let mut chosen: Vec<_> = (0..100)
            .filter_map(|_| random.choose(&["a", "b", "c"]))
            .collect();
        chosen.sort();
        chosen.dedup();
        assert_eq!(chosen.len(), 3);
        assert_eq!(random.choose::<u8>(&[]), None);
    }

    #[test]
    fn heavier_items_come_more_often() {
        let mut random = Random::new(3);
        let items = [("never", 0.0), ("sometimes", 1.0), ("often", 3.0)];
        let mut counts = [0; 3];
        for _ in 0..4000 {
            let chosen = random.weighted(&items, |item| item.1).unwrap();
            counts[items.iter().position(|item| item == chosen).unwrap()] += 1;
        }
        assert_eq!(counts[0], 0);
        assert!((2800..3200).contains(&counts[2]), "{counts:?}");
        assert_eq!(random.weighted(&items[..1], |item| item.1), None);
    }
}
