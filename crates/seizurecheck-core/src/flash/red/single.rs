//! The red share of one detector on 8-bit video of BT.709 whose light has
//! [`CodeSteps`](crate::photometry::CodeSteps), for processors with AVX2: vector tests settle most
//! pixels, and the rest are looked at one by one.

use super::packed::{CELL, NO_LOWEST, after_red, lowest_from_ratio};
use std::sync::OnceLock;

use super::{
    BLOCKS_AT_ONCE, BeyondCache, BlockMeta, ColdShare8, HotShare8, PHASE_AFTER_FALLING,
    PHASE_AFTER_FALLING_COUNTERED, PHASE_AFTER_RISING, PHASE_AFTER_RISING_COUNTERED,
    PHASE_BEFORE_ZERO_RED, PHASE_FOLDED_FALL_BIT, PHASE_TURNING_SAFE_RED_BIT, PHASE_VALUE_MASK,
    SEPARATE_COLOURS, SHARE_BMR_UNINIT, SHARE_DARK, SHARE_RATIO_SENTINEL, SHARE_WAS_TURNING_BIT,
    ShareBand, SharePairTables, avx2, bt709_fifth_fast_pair, bt709_safe_16, light_8, pack_flags_64,
    ratio_upper_bound_4096, share_pair_red_one_soa, share_pair_todo_nonred_soa,
};
use crate::colour::Primaries;
use crate::flash::clock::FrameNumber;
use crate::flash::detection::Direction;
use crate::photometry::CodeSteps;
use crate::simd::Avx2;

/// The 64 pixels from `base` on of each plane.
#[inline]
fn block_of_planes(planes: [&[u8]; 3], base: usize) -> [&[u8; 64]; 3] {
    planes.map(|plane| plane[base..base + 64].try_into().expect("64-pixel block"))
}

/// The state of the 64 pixels from `base` on.
#[inline]
fn block_of<T>(states: &mut [T], base: usize) -> &mut [T; 64] {
    (&mut states[base..base + 64])
        .try_into()
        .expect("64-pixel block")
}

/// The places of the bits that are set, from the lowest up.
fn bits(mut mask: u64) -> impl Iterator<Item = usize> {
    core::iter::from_fn(move || {
        let bit = (mask != 0).then(|| (mask.trailing_zeros() & 63) as usize);
        mask &= mask.wrapping_sub(1);
        bit
    })
}

/// A pixel without light starts again from nothing.
fn start_dark(
    hot: &mut HotShare8,
    cold: &mut ColdShare8,
    origin: &mut FrameNumber,
    word: &mut u16,
    number: FrameNumber,
) {
    *hot = HotShare8::default();
    *origin = 0;
    *cold = ColdShare8 {
        continuous_from: number,
        ..ColdShare8::default()
    };
    *word = SHARE_DARK;
}

/// Looks at `open` pixels of a block that have shown no red since they had light or since their
/// last transition fell, and are not red now: each has a new lowest red share, or is above the
/// lowest one by too little for the vector test.
#[inline(never)]
fn look_before_a_red(
    band: &mut ShareBand<'_>,
    base: usize,
    open: u64,
    [red, green, blue]: [&[u8; 64]; 3],
    number: FrameNumber,
    steps: &CodeSteps,
) {
    let table = band.table;
    let hot = block_of(band.hot, base);
    let origins = block_of(band.origins, base);
    let words = block_of(band.min_ratio, base);
    for k in bits(open) {
        let now = [red[k], green[k], blue[k]];
        let [r, g, b] = light_8(table, now);
        let other = g + b;
        if r == 0 {
            if other == 0 {
                start_dark(
                    &mut hot[k],
                    &mut band.cold[base + k],
                    &mut origins[k],
                    &mut words[k],
                    number,
                );
            } else {
                hot[k] = HotShare8 {
                    turning: now,
                    phase: (hot[k].phase & PHASE_FOLDED_FALL_BIT) | PHASE_BEFORE_ZERO_RED,
                };
                origins[k] = number;
                words[k] = SHARE_WAS_TURNING_BIT;
            }
            continue;
        }
        let HotShare8 { turning, phase } = hot[k];
        let [tr, tg, tb] = light_8(table, turning);
        let lower = r * (tg + tb) <= tr * other;
        let word = words[k];
        let ratio = usize::from(ratio_upper_bound_4096(r, other));
        let of_now = steps
            .steps
            .get(ratio)
            .map_or(SHARE_RATIO_SENTINEL, |step| step | SHARE_WAS_TURNING_BIT);
        // The mark says that the frame before showed the turning point.
        let kept = if word & SHARE_WAS_TURNING_BIT != 0 {
            number - 1
        } else {
            origins[k]
        };
        hot[k] = HotShare8 {
            turning: if lower { now } else { turning },
            phase,
        };
        origins[k] = if lower { number } else { kept };
        words[k] = if lower {
            of_now
        } else {
            word & !SHARE_WAS_TURNING_BIT
        };
    }
}

/// What [`look_after_a_red`] has found in a block.
#[derive(Clone, Copy, Default)]
struct Found {
    /// The pixels with a falling transition.
    fell: u64,
    /// The pixels that it leaves as they were, for the code that serves every video.
    left: u64,
}

/// Looks at `open` pixels of a block that have shown a red and are not red now. `near` are those
/// surely within 1/5 of it, `were_red` those that were red in the frame before.
#[inline(never)]
#[expect(
    clippy::too_many_arguments,
    clippy::too_many_lines,
    reason = "one loop over the phases after a red, kept apart from the vector tests"
)]
fn look_after_a_red(
    band: &mut ShareBand<'_>,
    base: usize,
    open: u64,
    near: u64,
    were_red: u64,
    before: [&[u8; 64]; 3],
    now: [&[u8; 64]; 3],
    number: FrameNumber,
    tables: &SharePairTables,
) -> Found {
    let table = band.table;
    let hot = block_of(band.hot, base);
    let origins = block_of(band.origins, base);
    let words = block_of(band.min_ratio, base);
    let cold = block_of(band.cold, base);
    let mut found = Found::default();
    for k in bits(open) {
        let bit = 1_u64 << k;
        let word = words[k];
        let now = now.map(|plane| plane[k]);
        let before = before.map(|plane| plane[k]);
        let [r, g, b] = light_8(table, now);
        let other = g + b;
        if r + other == 0 {
            start_dark(
                &mut hot[k],
                &mut cold[k],
                &mut origins[k],
                &mut words[k],
                number,
            );
            continue;
        }
        let HotShare8 { turning, phase } = hot[k];
        let of_phase = phase & PHASE_VALUE_MASK;
        let counters_a_fall = of_phase == PHASE_AFTER_FALLING_COUNTERED;
        let red = if counters_a_fall {
            turning
        } else {
            cold[k].extreme
        };
        let far = if (word & !SHARE_WAS_TURNING_BIT) >= SHARE_BMR_UNINIT {
            // No red to be near to: the pixel has just had a falling transition, or its lowest
            // share is that of a red.
            None
        } else if near & bit != 0 {
            Some(false)
        } else {
            bt709_fifth_fast_pair(table, red, now).map(|(far, _)| far)
        };
        let Some(far) = far else {
            found.left |= bit;
            continue;
        };
        let was_red = were_red & bit != 0;
        if counters_a_fall {
            if was_red && before == turning {
                origins[k] = number - 1;
            }
            let [lr, lg, lb] = light_8(table, cold[k].extreme);
            let lower = r * (lg + lb) <= lr * other;
            if !lower && !far {
                continue;
            }
            if !lower {
                band.restarts
                    .note_8(base + k, Direction::Falling, cold[k], before, number);
                cold[k].continuous_from = origins[k];
                found.fell |= bit;
            }
            cold[k].extreme = now;
            cold[k].extreme_frame = number;
            hot[k].phase = PHASE_AFTER_FALLING;
            words[k] = SHARE_RATIO_SENTINEL;
            continue;
        }
        if was_red && before == red {
            cold[k].extreme_frame = number - 1;
        }
        if far {
            hot[k] = HotShare8 {
                turning: red,
                phase: PHASE_AFTER_FALLING,
            };
            origins[k] = cold[k].extreme_frame;
            cold[k].extreme = now;
            cold[k].extreme_frame = number;
            found.fell |= bit;
            words[k] = SHARE_RATIO_SENTINEL;
            continue;
        }
        let rising = of_phase == PHASE_AFTER_RISING;
        let [tr, tg, tb] = light_8(table, turning);
        if rising || r * (tg + tb) <= tr * other {
            let [codes_r, codes_g, codes_b] = now.map(usize::from);
            let safe = bt709_safe_16(
                tables.lo32_a[codes_r],
                tables.hi32_a[codes_g],
                tables.hi32_a[codes_b],
                now[0] > now[1] && now[0] > now[2],
            );
            hot[k] = HotShare8 {
                turning: now,
                phase: if rising {
                    PHASE_AFTER_RISING_COUNTERED
                } else {
                    of_phase
                } | if safe { PHASE_TURNING_SAFE_RED_BIT } else { 0 },
            };
            origins[k] = number;
            let lowest = lowest_from_ratio(ratio_upper_bound_4096(r, other));
            let mark = if lowest < NO_LOWEST {
                SHARE_WAS_TURNING_BIT
            } else {
                0
            };
            words[k] = after_red(lowest, word & CELL) | mark;
        } else {
            if before == turning {
                origins[k] = number - 1;
            }
            words[k] = word & !SHARE_WAS_TURNING_BIT;
        }
    }
    found
}

/// Notes the falling transitions of a block.
fn emit(band: &mut ShareBand<'_>, block: usize, fell: u64) {
    if let Some(fall) = band.fall.as_deref_mut() {
        fall[block] |= fell;
    } else {
        for k in bits(fell) {
            band.transitions[block * 64 + k] = Some(Direction::Falling);
        }
    }
}

/// [`share_single_with_tables_soa`](super::share_single_with_tables_soa) for the full blocks of a
/// band of BT.709 whose light has [`CodeSteps`]: vector tests settle most pixels, and the rest are
/// looked at one by one.
#[expect(
    clippy::too_many_arguments,
    clippy::too_many_lines,
    reason = "the inputs of share_single_with_tables_soa, which alone calls it, and those of the two functions for the pixels that are left"
)]
pub(super) fn share_blocks(
    token: Avx2,
    number: FrameNumber,
    before: [&[u8]; 3],
    now: [&[u8]; 3],
    changed: &[u64],
    band: &mut ShareBand<'_>,
    tables: &SharePairTables,
    steps: &CodeSteps,
    cache: &mut BeyondCache,
) -> bool {
    let uvd = band.photometer.uvd_matrix();
    let min_u8 = tables.min_a_u8;
    let strict = u8::try_from(tables.strict_a).unwrap_or(u8::MAX);
    let blocks = now[0].len() / 64;
    let mut any = false;
    for start in (0..blocks).step_by(BLOCKS_AT_ONCE) {
        let count = (blocks - start).min(BLOCKS_AT_ONCE);
        let mut tested = [0_u64; BLOCKS_AT_ONCE];
        let mut red = [0_u64; BLOCKS_AT_ONCE];
        let mut were_red = [0_u64; BLOCKS_AT_ONCE];
        for of in 0..count {
            let block = start + of;
            let changed = changed[block];
            if !band.no_red_now && changed != 0 {
                red[of] = changed & band.red_block_now(block);
            }
            if !band.no_red_prev && changed != 0 {
                were_red[of] = band.red_block_prev(block);
            }
            tested[of] = changed & !red[of];
        }
        let range = start * 64..(start + count) * 64;
        let [r, g, b] = now.map(|plane| &plane[range.clone()]);
        let planes = avx2::Planes {
            red: r,
            green: g,
            blue: b,
            tested: &tested[..count],
            were_red: (!band.no_red_prev).then_some(&were_red[..count]),
        };
        let mut open = [avx2::Open::default(); BLOCKS_AT_ONCE];
        avx2::settle(
            token,
            steps,
            planes,
            &mut band.min_ratio[range.clone()],
            &mut band.origins[range],
            number,
            &mut open[..count],
        );
        for of in 0..count {
            let avx2::Open {
                pixels,
                marked,
                dark,
                near,
                changed,
            } = open[of];
            if (pixels | red[of]) == 0 {
                if changed && let Some(most) = band.block_max_ratio.as_deref_mut() {
                    most[start + of] = SHARE_BMR_UNINIT;
                }
                continue;
            }
            let base = (start + of) * 64;
            let before = block_of_planes(before, base);
            let now = block_of_planes(now, base);
            let lit = pixels & !marked;
            if lit != 0 {
                look_before_a_red(band, base, lit, now, number, steps);
            }
            let mut left = pixels & dark;
            let after = pixels & marked & !dark;
            if after != 0 {
                let found = look_after_a_red(
                    band,
                    base,
                    after,
                    near,
                    were_red[of],
                    before,
                    now,
                    number,
                    tables,
                );
                left |= found.left;
                if found.fell != 0 {
                    any = true;
                    emit(band, start + of, found.fell);
                }
            }
            let mut meta = BlockMeta {
                bmr: 0,
                dm: dark,
                um: marked & !dark,
                changed: false,
                bmr_rescan: false,
                full_rescan: false,
            };
            if left != 0 {
                any |= share_pair_todo_nonred_soa(
                    band,
                    base,
                    left,
                    near,
                    false,
                    before[0],
                    before[1],
                    before[2],
                    now[0],
                    now[1],
                    now[2],
                    number,
                    tables.min_a,
                    min_u8,
                    strict,
                    &tables.lo32_a,
                    &tables.hi32_a,
                    &tables.uvd_bt709_a,
                    &tables.safe_uv_gb_a,
                    &uvd,
                    true,
                    true,
                    tables.flat_low_a,
                    &tables.clamped_red_uv_a,
                    cache,
                    &mut meta,
                );
            }
            if red[of] != 0 {
                any |= share_pair_red_one_soa(
                    band,
                    base,
                    red[of],
                    before[0],
                    before[1],
                    before[2],
                    now[0],
                    now[1],
                    now[2],
                    number,
                    tables.min_a,
                    min_u8,
                    &uvd,
                    true,
                    true,
                    tables.flat_low_a,
                    &tables.clamped_red_uv_a,
                    &tables.q_far_excl_a,
                    cache,
                    &mut meta,
                );
            }
            // The functions above keep the summary of the block only where they are given one.
            if let Some(most) = band.block_max_ratio.as_deref_mut() {
                most[start + of] = SHARE_BMR_UNINIT;
            }
        }
    }
    any
}

/// The tables of a detector that [`share_colours`] serves, for the narrow and for the full range of
/// codes: they depend on nothing else. They take long to work out.
static TABLES: [OnceLock<Box<SharePairTables>>; 2] = [const { OnceLock::new() }; 2];

/// [`detect_share_extrema_8_own`](super::detect_share_extrema_8_own) for the full blocks of a strip,
/// whose colours it splits first. None where [`share_blocks`] does not serve the video or the distance. `band` has its red pixels as flags, not as bits.
pub(super) fn share_colours(
    token: Avx2,
    number: FrameNumber,
    before: &[[u8; 3]],
    now: &[[u8; 3]],
    changed: Option<&[u64]>,
    band: &mut ShareBand<'_>,
) -> Option<bool> {
    let (photometer, distance) = (band.photometer, band.distance);
    let steps = photometer.code_steps()?;
    let fifth = distance.numerator == 1 && distance.denominator == 5;
    if !fifth || photometer.primaries() != Primaries::Bt709 {
        return None;
    }
    debug_assert_eq!(
        &band.table[..],
        photometer.table(),
        "the light of the photometer"
    );
    let tables = TABLES[usize::from(steps.black == 0)].get_or_init(|| {
        let table = band.table;
        Box::new(SharePairTables::new(
            table, table, photometer, photometer, distance, distance, true,
        ))
    });
    if !(tables.fast_16 && tables.min_ok && tables.min_a_u8 == steps.black + 1) {
        return None;
    }
    let found: Vec<u64>;
    let changed = if let Some(masks) = changed {
        masks
    } else {
        found = before
            .chunks(64)
            .zip(now.chunks(64))
            .map(|(before, now)| {
                let mut flags = [0_u8; 64];
                for ((flag, before), now) in flags.iter_mut().zip(before).zip(now) {
                    *flag = u8::from(before != now);
                }
                pack_flags_64(&flags, now.len())
            })
            .collect();
        &found
    };
    Some(SEPARATE_COLOURS.with_borrow_mut(|[of_before, of_now]| {
        of_before.take_changed_blocks(before, Some(changed));
        of_now.take_changed_blocks(now, Some(changed));
        share_blocks(
            token,
            number,
            of_before.channels(),
            of_now.channels(),
            changed,
            band,
            tables,
            steps,
            &mut BeyondCache::new(),
        )
    }))
}
