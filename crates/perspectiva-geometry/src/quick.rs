//! Tables looked up a hundred thousand times for one drawing.

use std::collections::{HashMap, HashSet};
use std::hash::{BuildHasherDefault, Hasher};

/// Mixes numbers with a multiplication each. The keys are places and ranks of the model itself, never
/// text someone could choose to slow a table down.
#[derive(Clone, Copy, Default)]
pub struct Quick(u64);

impl Quick {
    fn mix(&mut self, n: u64) {
        self.0 = (self.0.rotate_left(26) ^ n).wrapping_mul(0x9E37_79B9_7F4A_7C15);
    }
}

impl Hasher for Quick {
    fn finish(&self) -> u64 {
        // Tables look at both ends of the number, and a multiplication only mixes upwards.
        self.0 ^ (self.0 >> 32)
    }

    fn write(&mut self, bytes: &[u8]) {
        for part in bytes.chunks(8) {
            let mut n = [0; 8];
            n.iter_mut().zip(part).for_each(|(a, b)| *a = *b);
            self.mix(u64::from_le_bytes(n));
        }
    }

    fn write_u8(&mut self, n: u8) {
        self.mix(n.into());
    }

    fn write_u32(&mut self, n: u32) {
        self.mix(n.into());
    }

    fn write_u64(&mut self, n: u64) {
        self.mix(n);
    }

    fn write_i64(&mut self, n: i64) {
        self.mix(n.cast_unsigned());
    }

    fn write_usize(&mut self, n: usize) {
        self.mix(n as u64);
    }

    fn write_isize(&mut self, n: isize) {
        self.mix(n.cast_unsigned() as u64);
    }
}

pub type QuickMap<K, V> = HashMap<K, V, BuildHasherDefault<Quick>>;
pub type QuickSet<K> = HashSet<K, BuildHasherDefault<Quick>>;

#[cfg(test)]
mod tests {
    use super::*;
    use std::hash::BuildHasher;

    /// Neighbouring places must not fall together, at either end of the number.
    #[test]
    fn places_are_told_apart() {
        let table = QuickSet::<[i64; 3]>::default();
        let (mut low, mut high) = (QuickSet::default(), QuickSet::default());
        let side = -8..8;
        for x in side.clone() {
            for y in side.clone() {
                for z in side.clone() {
                    let h = table.hasher().hash_one([x * 1000, y * 1000, z * 1000]);
                    low.insert(h & 0xfff);
                    high.insert(h >> 52);
                }
            }
        }
        // 4096 balls in as many boxes fill 63 % of them by chance.
        assert!(
            low.len() > 2300 && high.len() > 2300,
            "{} {}",
            low.len(),
            high.len()
        );
    }
}
