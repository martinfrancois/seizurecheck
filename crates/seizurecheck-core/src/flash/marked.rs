//! Which blocks of a tile have a transition.
//!
//! Most blocks of a film have none, and the stages after the detections go from one that has to the
//! next.

#[cfg(target_arch = "x86_64")]
mod avx2;

/// The blocks with a bit in `rise` or `fall`, one bit for each of at most 64 blocks.
#[inline]
pub(crate) fn marked_blocks(rise: &[u64], fall: &[u64]) -> u64 {
    debug_assert!(rise.len() <= 64 && rise.len() == fall.len());
    #[cfg(target_arch = "x86_64")]
    if let Some(avx2) = crate::simd::avx2() {
        return avx2::marked_blocks(avx2, rise, fall);
    }
    marked_blocks_plain(rise, fall)
}

/// The form of [`marked_blocks`] that runs on every processor.
fn marked_blocks_plain(rise: &[u64], fall: &[u64]) -> u64 {
    let blocks = rise.iter().zip(fall).enumerate();
    blocks.fold(0, |marked, (block, (&rise, &fall))| {
        marked | u64::from(rise | fall != 0) << block
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn both_forms_find_the_blocks_with_a_transition() {
        let mut state = 0x9E37_79B9_7F4A_7C15_u64;
        let mut next = || {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            state
        };
        for blocks in 0..=64 {
            for _ in 0..50 {
                let mut words = || -> Vec<u64> {
                    let word = |_| match next() % 4 {
                        0 => 1 << (next() % 64),
                        1 => next(),
                        _ => 0,
                    };
                    (0..blocks).map(word).collect()
                };
                let (rise, fall) = (words(), words());
                let expected: Vec<usize> = (0..blocks)
                    .filter(|&block| rise[block] != 0 || fall[block] != 0)
                    .collect();
                for marked in [
                    marked_blocks(&rise, &fall),
                    marked_blocks_plain(&rise, &fall),
                ] {
                    let found: Vec<usize> =
                        (0..64).filter(|&block| marked >> block & 1 != 0).collect();
                    assert_eq!(found, expected, "{blocks} blocks");
                }
            }
        }
    }
}
