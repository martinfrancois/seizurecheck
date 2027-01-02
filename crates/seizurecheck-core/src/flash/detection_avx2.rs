//! The detection of turning points with AVX2: every pixel of a half block is worked out with the same
//! instructions, and no branch depends on a single pixel.
//!
//! Film grain changes nearly every pixel of every frame, so a loop over the pixels that may turn runs for most
//! of them and mispredicts on many. Here a pixel that keeps its state is a pixel whose old state is blended back.
//!
//! The state of a pixel is the pair `(active, other)` of [`super::detection::ExtremaVec`]. What follows from it,
//! with `step` the 20 cd/m2 of the absolute rule:
//! - A pixel with a direction has an extreme: its highest sample while it rises, its lowest while it falls. A changed
//!   sample at the extreme or beyond it goes on in that direction. One that lies `step` or more on the other side
//!   turns the pixel, unless the rule has a cutoff and the darker sample of the two is too bright. Every other
//!   sample is no transition. Each transition has the direction of the change from the frame before.
//! - A pixel without a direction holds its lowest and highest sample. A rising change is measured from the lowest,
//!   as if the pixel were falling, and a falling change from the highest, as if it were rising.
//!
//! A half block is done in two steps. The first finds the pixels with a transition. Where there is none, which is
//! so in a quarter to half of the half blocks of a film, the second has nothing to do.
//!
//! The processors with two kinds of cores have small ones that take four times as long for a blend instruction
//! as for a logical one, so [`select`] is made of those.

use super::detection::{ExtremaSliceMut, TurningBandBits, TurnsAndJointOut, compare_turns};
use crate::photometry::LUMINANCE_UNITS_PER_CD_M2;
#[expect(unused_imports, reason = "the macro reads the name, not the type")]
use crate::simd::Avx2;
use bytemuck::{cast, cast_slice, cast_slice_mut};
use core::arch::x86_64::{
    __m256i, _mm256_abs_epi32, _mm256_add_epi32, _mm256_and_si256, _mm256_andnot_si256,
    _mm256_castsi256_ps, _mm256_cmpeq_epi32, _mm256_cmpgt_epi32, _mm256_max_epi32,
    _mm256_max_epu32, _mm256_min_epi32, _mm256_min_epu32, _mm256_movemask_epi8, _mm256_movemask_ps,
    _mm256_or_si256, _mm256_packs_epi16, _mm256_packs_epi32, _mm256_permutevar8x32_epi32,
    _mm256_set1_epi32, _mm256_setr_epi32, _mm256_setzero_si256, _mm256_sign_epi32,
    _mm256_srai_epi32, _mm256_srli_epi32, _mm256_sub_epi32, _mm256_xor_si256,
};

/// Pixels per block, one bit of a mask each.
const BLOCK: usize = 64;
/// The pixels worked out together, four registers of eight.
const HALF: usize = BLOCK / 2;
/// The least change of the absolute rule, 20 cd/m2.
const STEP: i32 = (20 * LUMINANCE_UNITS_PER_CD_M2).cast_signed();
/// Where the absolute rule with a cutoff ends: the darker sample lies below 160 cd/m2.
const CUTOFF: i32 = (160 * LUMINANCE_UNITS_PER_CD_M2).cast_signed();
/// Both quarters of a half block have a direction.
const ALL_DIRECTED: u8 = 0b11;

/// The active and the other values of half a block.
type State<'a> = [&'a mut [i32; HALF]; 2];

/// Eight values of a half block, `group` in `0..4`.
#[inline]
#[target_feature(enable = "avx2,bmi1,bmi2,lzcnt,popcnt")]
fn load(values: &[i32; HALF], group: usize) -> __m256i {
    cast(values.as_chunks::<8>().0[group])
}

#[inline]
#[target_feature(enable = "avx2,bmi1,bmi2,lzcnt,popcnt")]
fn load_light(values: &[u32; HALF], group: usize) -> __m256i {
    cast(values.as_chunks::<8>().0[group])
}

#[inline]
#[target_feature(enable = "avx2,bmi1,bmi2,lzcnt,popcnt")]
fn store(values: &mut [i32; HALF], group: usize, value: __m256i) {
    values.as_chunks_mut::<8>().0[group] = cast(value);
}

/// What `work` returns for each of the four groups. Written out, because the compiler keeps the loop otherwise
/// and sends every value through memory.
#[inline]
#[target_feature(enable = "avx2,bmi1,bmi2,lzcnt,popcnt")]
fn each<T>(mut work: impl FnMut(usize) -> T) -> [T; 4] {
    [work(0), work(1), work(2), work(3)]
}

/// `yes` where the mask is set, else `no`.
#[inline]
#[target_feature(enable = "avx2,bmi1,bmi2,lzcnt,popcnt")]
fn select(mask: __m256i, yes: __m256i, no: __m256i) -> __m256i {
    _mm256_xor_si256(no, _mm256_and_si256(_mm256_xor_si256(no, yes), mask))
}

/// `yes` where the mask is not set, else `no`.
#[inline]
#[target_feature(enable = "avx2,bmi1,bmi2,lzcnt,popcnt")]
fn select_not(mask: __m256i, yes: __m256i, no: __m256i) -> __m256i {
    _mm256_xor_si256(no, _mm256_andnot_si256(mask, _mm256_xor_si256(no, yes)))
}

/// Whether every bit is set in all four masks.
#[inline]
#[target_feature(enable = "avx2,bmi1,bmi2,lzcnt,popcnt")]
fn is_everywhere(masks: [__m256i; 4]) -> bool {
    let all = _mm256_and_si256(
        _mm256_and_si256(masks[0], masks[1]),
        _mm256_and_si256(masks[2], masks[3]),
    );
    _mm256_movemask_epi8(all) == -1
}

/// The highest bits of the values `pick` takes from the four groups.
#[inline]
#[target_feature(enable = "avx2,bmi1,bmi2,lzcnt,popcnt")]
fn bits<T>(groups: &[T; 4], pick: impl Fn(&T) -> __m256i) -> u32 {
    let low = _mm256_packs_epi32(pick(&groups[0]), pick(&groups[1]));
    let high = _mm256_packs_epi32(pick(&groups[2]), pick(&groups[3]));
    // The packing instructions work on each half of a register, so the groups of four come out of order.
    let bytes = _mm256_permutevar8x32_epi32(
        _mm256_packs_epi16(low, high),
        _mm256_setr_epi32(0, 4, 1, 5, 2, 6, 3, 7),
    );
    _mm256_movemask_epi8(bytes).cast_unsigned()
}

/// The eight bits of a mask from `group` on, each over a whole value.
#[inline]
#[target_feature(enable = "avx2,bmi1,bmi2,lzcnt,popcnt")]
fn spread(mask: u32, group: usize) -> __m256i {
    let bit = _mm256_setr_epi32(1, 2, 4, 8, 16, 32, 64, 128);
    let all = _mm256_set1_epi32((mask >> (group * 8)).cast_signed());
    _mm256_cmpeq_epi32(_mm256_and_si256(all, bit), bit)
}

/// What the first step finds out about eight pixels.
#[derive(Clone, Copy)]
struct Found {
    /// Where the frame brings no transition.
    quiet: __m256i,
    /// Where the pixel takes another direction or its first one.
    turned: __m256i,
    /// The extreme a turn is measured from, as the active value of the state.
    from: __m256i,
}

/// The extreme of each pixel as the active value of the state. Without `UNDIRECTED` each must have a direction.
#[inline]
#[target_feature(enable = "avx2,bmi1,bmi2,lzcnt,popcnt")]
fn extreme<const UNDIRECTED: bool>(
    [active, other]: [__m256i; 2],
    now: __m256i,
    before: __m256i,
) -> __m256i {
    if !UNDIRECTED {
        return active;
    }
    // A pixel without a direction that gets darker counts as rising from its highest sample. With the sign that is
    // above its lowest one.
    let has_direction = _mm256_srai_epi32::<31>(_mm256_or_si256(active, other));
    _mm256_max_epu32(
        active,
        _mm256_andnot_si256(
            _mm256_or_si256(has_direction, _mm256_cmpgt_epi32(now, before)),
            _mm256_or_si256(other, _mm256_set1_epi32(i32::MIN)),
        ),
    )
}

/// Where the darker sample of a turn lies at the cutoff or above. A rising extreme has the sign, so the lesser of
/// the two is the darker one.
#[inline]
#[target_feature(enable = "avx2,bmi1,bmi2,lzcnt,popcnt")]
fn is_too_bright(from: __m256i, now: __m256i) -> __m256i {
    _mm256_cmpgt_epi32(_mm256_min_epu32(from, now), _mm256_set1_epi32(CUTOFF - 1))
}

/// Finds the transitions of eight pixels. Without `UNDIRECTED` each of them must have a direction. With `LIMITED`
/// the darker sample of a turn lies below [`CUTOFF`].
#[inline]
#[target_feature(enable = "avx2,bmi1,bmi2,lzcnt,popcnt")]
fn find<const UNDIRECTED: bool, const LIMITED: bool>(
    state: [__m256i; 2],
    now: __m256i,
    before: __m256i,
) -> Found {
    let from = extreme::<UNDIRECTED>(state, now, before);
    // How far the sample lies above the extreme. A rising pixel has the sign there, which moves the difference by half
    // the range of numbers, and no two samples are more than a quarter of it apart. So this is 0 or less where the
    // pixel goes on, and `STEP` or more away from both ends of the positive numbers where it turns. One comparison
    // tests both ends, because the sum wraps around.
    let above = _mm256_sub_epi32(now, from);
    let turned = _mm256_cmpgt_epi32(
        _mm256_set1_epi32(1 - 2 * STEP),
        _mm256_add_epi32(above, _mm256_set1_epi32(i32::MAX - (STEP - 1))),
    );
    let turned = if LIMITED {
        _mm256_andnot_si256(is_too_bright(from, now), turned)
    } else {
        turned
    };
    let quiet = _mm256_or_si256(
        _mm256_andnot_si256(turned, _mm256_cmpgt_epi32(above, _mm256_setzero_si256())),
        _mm256_cmpeq_epi32(now, before),
    );
    Found {
        quiet,
        turned,
        from,
    }
}

/// Moves the ends of the pixels without a direction out to the new sample. What this does to a pixel with a
/// transition doesn't matter, because [`advance`] replaces it.
#[inline]
#[target_feature(enable = "avx2,bmi1,bmi2,lzcnt,popcnt")]
fn widen([active, other]: [__m256i; 2], now: __m256i) -> [__m256i; 2] {
    let has_direction = _mm256_srai_epi32::<31>(_mm256_or_si256(active, other));
    [
        // A rising value has the sign and is the least of all, and a quiet sample of a falling pixel isn't below it.
        _mm256_min_epi32(active, now),
        _mm256_max_epu32(other, _mm256_andnot_si256(has_direction, now)),
    ]
}

/// The state of eight pixels after the frame. Without `UNDIRECTED` each of them must have a direction.
#[inline]
#[target_feature(enable = "avx2,bmi1,bmi2,lzcnt,popcnt")]
fn advance<const UNDIRECTED: bool>(
    state: [__m256i; 2],
    found: &Found,
    change: Change,
) -> [__m256i; 2] {
    // Without `UNDIRECTED` the extreme is the active value, which needs no place of its own.
    let from = if UNDIRECTED { found.from } else { state[0] };
    let [active, other] = if UNDIRECTED {
        widen(state, change.now)
    } else {
        state
    };
    let extreme = _mm256_or_si256(
        change.now,
        _mm256_and_si256(change.back, _mm256_set1_epi32(i32::MIN)),
    );
    [
        select_not(found.quiet, extreme, active),
        select(found.turned, from, other),
    ]
}

/// The state of a half block after a frame without a transition.
#[inline]
#[target_feature(enable = "avx2,bmi1,bmi2,lzcnt,popcnt")]
fn stay<const UNDIRECTED: bool>([active, other]: State<'_>, now: &[u32; HALF]) {
    if UNDIRECTED {
        each(|group| {
            let state = [load(active, group), load(other, group)];
            let [low, high] = widen(state, load_light(now, group));
            store(active, group, low);
            store(other, group, high);
        });
    }
}

/// Takes in the frame where no pixel of the half block has a direction and none gets one, and returns whether that
/// is so. Otherwise nothing is written. A pixel gets its first direction once its samples are [`STEP`] apart.
#[inline]
#[target_feature(enable = "avx2,bmi1,bmi2,lzcnt,popcnt")]
fn stays_undirected([active, other]: State<'_>, now: &[u32; HALF]) -> bool {
    let wider = each(|group| {
        let (low, high, now) = (
            load(active, group),
            load(other, group),
            load_light(now, group),
        );
        let has_direction = _mm256_or_si256(low, high);
        let (low, high) = (_mm256_min_epi32(low, now), _mm256_max_epi32(high, now));
        // The sign stands for a change of a step or more, or for a direction.
        let room = _mm256_sub_epi32(_mm256_set1_epi32(STEP - 1), _mm256_sub_epi32(high, low));
        (low, high, _mm256_or_si256(room, has_direction))
    });
    let ends = _mm256_or_si256(
        _mm256_or_si256(wider[0].2, wider[1].2),
        _mm256_or_si256(wider[2].2, wider[3].2),
    );
    let stays = _mm256_movemask_ps(_mm256_castsi256_ps(ends)) == 0;
    if stays {
        for (group, (low, high, _)) in wider.into_iter().enumerate() {
            store(active, group, low);
            store(other, group, high);
        }
    }
    stays
}

/// The change of eight pixels from the frame before.
#[derive(Clone, Copy)]
struct Change {
    now: __m256i,
    before: __m256i,
    /// Before minus now, so that a rising pixel has the sign.
    back: __m256i,
    /// How far the sample is from the one further away of the two frames before, 0 without a change.
    by: __m256i,
}

/// The luminance of a half block in the frame, in the one before and in the one before that. Where a change
/// counts from the frame before alone, that frame is `older` as well.
#[derive(Clone, Copy)]
struct Light<'a> {
    now: &'a [u32; HALF],
    before: &'a [u32; HALF],
    older: &'a [u32; HALF],
}

impl Light<'_> {
    #[inline]
    #[target_feature(enable = "avx2,bmi1,bmi2,lzcnt,popcnt")]
    fn change(&self, group: usize) -> Change {
        let now = load_light(self.now, group);
        let before = load_light(self.before, group);
        let back = _mm256_sub_epi32(before, now);
        let older = _mm256_sub_epi32(load_light(self.older, group), now);
        Change {
            now,
            before,
            back,
            by: _mm256_max_epi32(_mm256_abs_epi32(back), _mm256_sign_epi32(older, back)),
        }
    }

    /// The first step for the half block.
    #[inline]
    #[target_feature(enable = "avx2,bmi1,bmi2,lzcnt,popcnt")]
    fn find<const UNDIRECTED: bool, const LIMITED: bool>(
        &self,
        [active, other]: [&[i32; HALF]; 2],
    ) -> [Found; 4] {
        each(|group| {
            find::<UNDIRECTED, LIMITED>(
                [load(active, group), load(other, group)],
                load_light(self.now, group),
                load_light(self.before, group),
            )
        })
    }
}

/// The darker sample of a change within two frames.
#[inline]
#[target_feature(enable = "avx2,bmi1,bmi2,lzcnt,popcnt")]
fn darker(change: Change) -> __m256i {
    let up = _mm256_srai_epi32::<31>(change.back);
    _mm256_sub_epi32(change.now, _mm256_and_si256(change.by, up))
}

/// Where `value` is at least `least`.
#[inline]
#[target_feature(enable = "avx2,bmi1,bmi2,lzcnt,popcnt")]
fn is_at_least(value: __m256i, least: i32) -> __m256i {
    _mm256_cmpgt_epi32(value, _mm256_set1_epi32(least - 1))
}

/// Whether the last transition of a pixel is measured from the sample of the frame before.
#[inline]
#[target_feature(enable = "avx2,bmi1,bmi2,lzcnt,popcnt")]
fn is_from_before(other: __m256i, before: __m256i) -> __m256i {
    _mm256_cmpeq_epi32(
        _mm256_andnot_si256(_mm256_set1_epi32(i32::MIN), other),
        before,
    )
}

/// The quarters of a half block in which the mask has a bit.
#[inline]
fn quarters(mask: u32) -> u8 {
    u8::from(mask & 0xFFFF != 0) | u8::from(mask >> 16 != 0) << 1
}

/// The quarters of half a block in which every pixel has a direction.
#[inline]
fn directed_quarters(all_directed: &[u8], half: usize) -> u8 {
    all_directed
        .get(half / 2)
        .map_or(0, |quarters| quarters >> (half % 2 * 2) & ALL_DIRECTED)
}

#[inline]
fn add_directed_quarters(all_directed: &mut [u8], half: usize, quarters: u8) {
    if let Some(slot) = all_directed.get_mut(half / 2) {
        *slot |= quarters << (half % 2 * 2);
    }
}

/// Rising and falling transitions out of a mask of transitions.
#[inline]
fn by_direction(transitions: u32, up: u32) -> [u32; 2] {
    [transitions & up, transitions & !up]
}

/// The transitions of half a block for the lookback without an end and the one over two frames.
struct ShortBits {
    rise: [u32; 2],
    fall: [u32; 2],
    /// A transition is measured from another sample than the one of the frame before. Only with `GRADUAL`.
    gradual: bool,
    /// Pixels that still have no direction. Only with `UNDIRECTED` and where there is a transition.
    undirected: u32,
}

/// What the second step finds out about eight pixels for [`short_half`].
struct ShortGroup {
    quiet: __m256i,
    up: __m256i,
    short: __m256i,
    steady: __m256i,
    directed: __m256i,
}

#[inline]
#[target_feature(enable = "avx2,bmi1,bmi2,lzcnt,popcnt")]
fn short_half<const UNDIRECTED: bool, const LIMITED: bool, const GRADUAL: bool>(
    [active, other]: State<'_>,
    light: Light<'_>,
) -> Option<ShortBits> {
    let found = light.find::<UNDIRECTED, LIMITED>([active, other]);
    if is_everywhere([
        found[0].quiet,
        found[1].quiet,
        found[2].quiet,
        found[3].quiet,
    ]) {
        stay::<UNDIRECTED>([active, other], light.now);
        return None;
    }
    let groups = each(|group| {
        let found = &found[group];
        let change = light.change(group);
        let state = [load(active, group), load(other, group)];
        let [low, high] = advance::<UNDIRECTED>(state, found, change);
        store(active, group, low);
        store(other, group, high);
        let mut short = is_at_least(change.by, STEP);
        if LIMITED {
            short = _mm256_andnot_si256(is_at_least(darker(change), CUTOFF), short);
        }
        ShortGroup {
            quiet: found.quiet,
            up: change.back,
            short,
            steady: if GRADUAL {
                _mm256_or_si256(found.quiet, is_from_before(high, change.before))
            } else {
                found.quiet
            },
            directed: _mm256_or_si256(low, high),
        }
    });
    let up = bits(&groups, |group| group.up);
    let short = bits(&groups, |group| group.short);
    let [rise, fall] = by_direction(!bits(&groups, |group| group.quiet), up);
    Some(ShortBits {
        rise: [rise, rise & short],
        fall: [fall, fall & short],
        gradual: GRADUAL
            && !is_everywhere([
                groups[0].steady,
                groups[1].steady,
                groups[2].steady,
                groups[3].steady,
            ]),
        undirected: if UNDIRECTED {
            !bits(&groups, |group| group.directed)
        } else {
            0
        },
    })
}

/// Values shorter than half a block, filled up with pixels that never change.
fn padded<T: Copy + Default>(values: &[T]) -> [T; HALF] {
    let mut half = [T::default(); HALF];
    half[..values.len()].copy_from_slice(values);
    half
}

/// The whole half blocks among `len` pixels, and where the pixels after them start.
macro_rules! halves {
    ($values:expr, $len:expr) => {
        $values[..$len].as_chunks::<HALF>()
    };
    (mut $values:expr, $len:expr) => {
        $values[..$len].as_chunks_mut::<HALF>()
    };
}

fearless_simd::kernel! {
    /// As [`super::detection::detect_short_turns_bits`].
    #[expect(clippy::too_many_arguments, reason = "the arguments of the plain form")]
    pub(super) fn detect_short_turns<const LIMITED: bool>(
        avx2: Avx2,
        states: ExtremaSliceMut<'_>,
        rise: [&mut [u64]; 2],
        fall: [&mut [u64]; 2],
        older: &[u32],
        before: &[u32],
        now: &[u32],
        changed: Option<&[u64]>,
        need_gradual: bool,
    ) -> (bool, bool, bool) {
        let len = states.active.len().min(before.len()).min(now.len()).min(older.len());
        let halves = len.div_ceil(HALF);
        let changed = changed.map(|changed| half_words(changed, halves));
        let blocks = len.div_ceil(BLOCK);
        let masks = [rise, fall].map(|masks| {
            masks.map(|bits| {
                bits[..blocks].fill(0);
                half_words_mut(bits, halves)
            })
        });
        let [[rise, rise_short], [fall, fall_short]] = masks;
        let (active, last_active) = halves!(mut states.active, len);
        let (other, last_other) = halves!(mut states.other, len);
        let (now, last_now) = halves!(now, len);
        let (before, last_before) = halves!(before, len);
        let (older, last_older) = halves!(older, len);
        let mut gradual = false;
        let mut any = [0_u32; 2];
        for half in 0..halves {
            if changed.is_some_and(|changed| changed[half] == 0) {
                continue;
            }
            let found = if half < now.len() {
                let light = Light { now: &now[half], before: &before[half], older: &older[half] };
                let directed = directed_quarters(states.all_directed, half);
                if directed == 0
                    && stays_undirected([&mut active[half], &mut other[half]], light.now)
                {
                    continue;
                }
                let state = [&mut active[half], &mut other[half]];
                let found = match (directed == ALL_DIRECTED, need_gradual && !gradual) {
                    (true, false) => short_half::<false, LIMITED, false>(state, light),
                    (true, true) => short_half::<false, LIMITED, true>(state, light),
                    (false, false) => short_half::<true, LIMITED, false>(state, light),
                    (false, true) => short_half::<true, LIMITED, true>(state, light),
                };
                if directed != ALL_DIRECTED
                    && let Some(found) = &found
                {
                    let turned = quarters(found.rise[0] | found.fall[0]);
                    let quarters = turned & !quarters(found.undirected);
                    add_directed_quarters(states.all_directed, half, quarters);
                }
                found
            } else {
                let light = Light {
                    now: &padded(last_now),
                    before: &padded(last_before),
                    older: &padded(last_older),
                };
                let (mut full_active, mut full_other) = (padded(last_active), padded(last_other));
                let state = [&mut full_active, &mut full_other];
                let found = short_half::<true, LIMITED, true>(state, light);
                last_active.copy_from_slice(&full_active[..last_active.len()]);
                last_other.copy_from_slice(&full_other[..last_other.len()]);
                found
            };
            let Some(found) = found else {
                continue;
            };
            [rise[half], rise_short[half]] = found.rise;
            [fall[half], fall_short[half]] = found.fall;
            any[0] |= found.rise[0] | found.fall[0];
            any[1] |= found.rise[1] | found.fall[1];
            gradual |= need_gradual && found.gradual;
        }
        (any[0] != 0, gradual, any[1] != 0)
    }
}

/// What makes a transition strong: a change by more than this, [`i32::MAX`] where nobody asks.
#[derive(Clone, Copy)]
struct Strong {
    turns: i32,
    /// The same for a transition within two frames.
    joint: i32,
}

/// The transitions of half a block under BT.1886. `all` follows the absolute rule without a cutoff, `limited` the
/// one with it.
struct TurnBits {
    limited: [u32; 2],
    all: [u32; 2],
    /// Transitions measured from another sample than the one of the frame before.
    gradual_limited: u32,
    gradual_all: u32,
    /// Transitions within two frames: without a cutoff, with it, and under the rule of Trace.
    joint: [u32; 2],
    joint_cut: [u32; 2],
    trace: [u32; 2],
    strong_turns: u32,
    strong_joint: u32,
    /// Pixels whose state differs between the two rules.
    split: u32,
    /// Pixels without a direction under each rule. Only with `UNDIRECTED`.
    undirected: [u32; 2],
}

/// What both rules ask about the change within two frames of eight pixels.
struct Joint {
    /// Before minus now, so that a rising pixel has the sign.
    up: __m256i,
    any: __m256i,
    cut: __m256i,
    trace: __m256i,
    strong: __m256i,
}

/// The change within two frames under each rule. Without `BRIGHT` every sample must lie below the cutoff. `origins`
/// gets the sample the change is measured from.
#[inline]
#[target_feature(enable = "avx2,bmi1,bmi2,lzcnt,popcnt")]
fn joint<const BRIGHT: bool>(
    change: Change,
    strong: Strong,
    group: usize,
    origins: &mut [u32; HALF],
) -> Joint {
    let origin = _mm256_add_epi32(change.now, _mm256_sign_epi32(change.by, change.back));
    origins.as_chunks_mut::<8>().0[group] = cast(origin);
    let any = is_at_least(change.by, STEP);
    let (cut, trace) = if BRIGHT {
        let dark = darker(change);
        let cut = _mm256_cmpgt_epi32(_mm256_set1_epi32(CUTOFF), dark);
        // At the cutoff and above, a contrast of 1/17 counts for Trace: an eighth of the darker sample.
        let eighth = _mm256_srli_epi32::<3>(_mm256_add_epi32(dark, _mm256_set1_epi32(7)));
        let too_little = _mm256_andnot_si256(cut, _mm256_cmpgt_epi32(eighth, change.by));
        (cut, _mm256_andnot_si256(too_little, any))
    } else {
        (any, any)
    };
    Joint {
        up: change.back,
        any,
        cut,
        trace,
        strong: _mm256_cmpgt_epi32(change.by, _mm256_set1_epi32(strong.joint)),
    }
}

/// Where the last transition of a pixel is a strong one.
#[inline]
#[target_feature(enable = "avx2,bmi1,bmi2,lzcnt,popcnt")]
fn is_strong_turn(other: __m256i, now: __m256i, strong: Strong) -> __m256i {
    let origin = _mm256_andnot_si256(_mm256_set1_epi32(i32::MIN), other);
    _mm256_cmpgt_epi32(
        _mm256_abs_epi32(_mm256_sub_epi32(now, origin)),
        _mm256_set1_epi32(strong.turns),
    )
}

/// What the second step finds out about eight pixels under one rule.
struct TurnGroup {
    quiet: __m256i,
    steady: __m256i,
    directed: __m256i,
}

/// What the second step finds out about eight pixels for [`shared_half`].
struct SharedGroup {
    turns: TurnGroup,
    joint: Joint,
    strong: __m256i,
}

/// What a frame does to half a block.
enum Outcome {
    /// It brings no transition under any rule.
    Quiet,
    /// It makes the two rules part, and nothing is written yet.
    Parts,
    Turns(TurnBits),
}

/// A half block in which both rules hold the same state. Without `BRIGHT` every sample must lie below the cutoff,
/// and then no frame makes the rules part.
#[inline]
#[target_feature(enable = "avx2,bmi1,bmi2,lzcnt,popcnt")]
fn shared_half<const UNDIRECTED: bool, const BRIGHT: bool>(
    [active, other]: State<'_>,
    light: Light<'_>,
    strong: Strong,
    origins: &mut [u32; HALF],
) -> Outcome {
    let found = light.find::<UNDIRECTED, false>([active, other]);
    if is_everywhere([
        found[0].quiet,
        found[1].quiet,
        found[2].quiet,
        found[3].quiet,
    ]) {
        stay::<UNDIRECTED>([active, other], light.now);
        return Outcome::Quiet;
    }
    if BRIGHT {
        let same = each(|group| {
            let Found { turned, from, .. } = found[group];
            let parts = _mm256_and_si256(turned, is_too_bright(from, load_light(light.now, group)));
            _mm256_cmpeq_epi32(parts, _mm256_setzero_si256())
        });
        if !is_everywhere(same) {
            return Outcome::Parts;
        }
    }
    let groups = each(|group| {
        let found = &found[group];
        let change = light.change(group);
        let state = [load(active, group), load(other, group)];
        let [low, high] = advance::<UNDIRECTED>(state, found, change);
        store(active, group, low);
        store(other, group, high);
        SharedGroup {
            turns: TurnGroup {
                quiet: found.quiet,
                steady: is_from_before(high, change.before),
                directed: _mm256_or_si256(low, high),
            },
            joint: joint::<BRIGHT>(change, strong, group, origins),
            strong: is_strong_turn(high, change.now, strong),
        }
    });
    let up = bits(&groups, |group| group.joint.up);
    let transitions = !bits(&groups, |group| group.turns.quiet);
    let joint = transitions & bits(&groups, |group| group.joint.any);
    let gradual = transitions & !bits(&groups, |group| group.turns.steady);
    let all = by_direction(transitions, up);
    let joint_all = by_direction(joint, up);
    let [joint_cut, trace] = if BRIGHT {
        [
            by_direction(joint & bits(&groups, |group| group.joint.cut), up),
            by_direction(joint & bits(&groups, |group| group.joint.trace), up),
        ]
    } else {
        [joint_all; 2]
    };
    let undirected = if UNDIRECTED {
        !bits(&groups, |group| group.turns.directed)
    } else {
        0
    };
    Outcome::Turns(TurnBits {
        limited: all,
        all,
        gradual_limited: gradual,
        gradual_all: gradual,
        joint: joint_all,
        joint_cut,
        trace,
        strong_turns: transitions & bits(&groups, |group| group.strong),
        strong_joint: joint & bits(&groups, |group| group.joint.strong),
        split: 0,
        undirected: [undirected; 2],
    })
}

/// What the second step finds out about eight pixels for [`apart_half`].
struct ApartGroup {
    limited: TurnGroup,
    all: TurnGroup,
    joint: Joint,
    strong: __m256i,
    same: __m256i,
}

/// A half block in which the two rules may part or have parted. `all` holds the state without the cutoff where
/// `split` has a bit. Elsewhere it is the same as in `limited`, and what `all` holds there means nothing. `None`
/// where the frame brings no transition.
#[inline]
#[target_feature(enable = "avx2,bmi1,bmi2,lzcnt,popcnt")]
fn apart_half<const UNDIRECTED: bool>(
    [active, other]: State<'_>,
    [all_active, all_other]: State<'_>,
    split: u32,
    light: Light<'_>,
    strong: Strong,
    origins: &mut [u32; HALF],
) -> Option<TurnBits> {
    // The state without the cutoff, brought together from both.
    let all_state = each(|group| {
        let differs = spread(split, group);
        [
            select(differs, load(all_active, group), load(active, group)),
            select(differs, load(all_other, group), load(other, group)),
        ]
    });
    let found_all = each(|group| {
        let (now, before) = (
            load_light(light.now, group),
            load_light(light.before, group),
        );
        find::<UNDIRECTED, false>(all_state[group], now, before)
    });
    let found_limited = light.find::<UNDIRECTED, true>([active, other]);
    if is_everywhere(each(|group| {
        _mm256_and_si256(found_all[group].quiet, found_limited[group].quiet)
    })) {
        // Without a transition no state parts from the other and none comes back to it.
        stay::<UNDIRECTED>([active, other], light.now);
        stay::<UNDIRECTED>([all_active, all_other], light.now);
        return None;
    }
    let groups = each(|group| {
        let change = light.change(group);
        let Change { now, before, .. } = change;
        let limited = [load(active, group), load(other, group)];
        let (found_limited, found_all) = (found_limited[group], found_all[group]);
        let limited = advance::<UNDIRECTED>(limited, &found_limited, change);
        let all = advance::<UNDIRECTED>(all_state[group], &found_all, change);
        store(active, group, limited[0]);
        store(other, group, limited[1]);
        store(all_active, group, all[0]);
        store(all_other, group, all[1]);
        ApartGroup {
            limited: TurnGroup {
                quiet: found_limited.quiet,
                steady: is_from_before(limited[1], before),
                directed: _mm256_or_si256(limited[0], limited[1]),
            },
            all: TurnGroup {
                quiet: found_all.quiet,
                steady: is_from_before(all[1], before),
                directed: _mm256_or_si256(all[0], all[1]),
            },
            joint: joint::<true>(change, strong, group, origins),
            strong: is_strong_turn(all[1], now, strong),
            same: _mm256_and_si256(
                _mm256_cmpeq_epi32(limited[0], all[0]),
                _mm256_cmpeq_epi32(limited[1], all[1]),
            ),
        }
    });
    let split = !bits(&groups, |group| group.same);
    let transitions = !bits(&groups, |group| group.all.quiet);
    let limited = !bits(&groups, |group| group.limited.quiet);
    let up = bits(&groups, |group| group.joint.up);
    let joint = transitions & bits(&groups, |group| group.joint.any);
    Some(TurnBits {
        limited: by_direction(limited, up),
        all: by_direction(transitions, up),
        gradual_limited: limited & !bits(&groups, |group| group.limited.steady),
        gradual_all: transitions & !bits(&groups, |group| group.all.steady),
        joint: by_direction(joint, up),
        joint_cut: by_direction(joint & bits(&groups, |group| group.joint.cut), up),
        trace: by_direction(joint & bits(&groups, |group| group.joint.trace), up),
        strong_turns: transitions & bits(&groups, |group| group.strong),
        strong_joint: joint & bits(&groups, |group| group.joint.strong),
        split,
        undirected: if UNDIRECTED {
            [
                !bits(&groups, |group| group.limited.directed),
                !bits(&groups, |group| group.all.directed),
            ]
        } else {
            [0; 2]
        },
    })
}

/// Whether every sample of half a block lies below the cutoff.
#[inline]
#[target_feature(enable = "avx2,bmi1,bmi2,lzcnt,popcnt")]
fn is_below_cutoff(now: &[u32; HALF]) -> bool {
    is_everywhere(each(|group| {
        _mm256_cmpgt_epi32(_mm256_set1_epi32(CUTOFF), load_light(now, group))
    }))
}

/// A limit of the plain form. No two samples are further apart than `i32::MAX`, so that stands for no limit.
fn strong_above(limit: Option<u32>) -> i32 {
    limit.map_or(i32::MAX, |limit| i32::try_from(limit).unwrap_or(i32::MAX))
}

/// Where the masks of [`detect_turns_and_joint`] go, one word per block. The words of the joint and the strong
/// transitions are 0 on entry.
pub(super) struct TurnMasks<'a> {
    pub(super) gradual: &'a mut [u64],
    pub(super) joint: [&'a mut [u64]; 2],
    pub(super) joint_cut: [&'a mut [u64]; 2],
    pub(super) trace: [&'a mut [u64]; 2],
    pub(super) strong_turns: Option<&'a mut [u64]>,
    pub(super) strong_joint: Option<&'a mut [u64]>,
}

/// The samples of a tile in the frame, in the one before and in the one before that.
#[derive(Clone, Copy)]
pub(super) struct TileLight<'a> {
    pub(super) now: &'a [u32],
    pub(super) before: &'a [u32],
    pub(super) older: Option<&'a [u32]>,
}

/// The transitions of half a block under BT.1886, found with the form its state and its samples allow. `None` where
/// the frame brings none.
#[inline]
#[target_feature(enable = "avx2,bmi1,bmi2,lzcnt,popcnt")]
#[expect(
    clippy::too_many_arguments,
    reason = "the states of both rules and what the caller asks for"
)]
fn turn_half(
    [active, other]: State<'_>,
    [all_active, all_other]: State<'_>,
    [limited_directed, all_directed]: [&mut [u8]; 2],
    half: usize,
    split: u32,
    light: Light<'_>,
    strong: Strong,
    below_cutoff: bool,
    origins: &mut [u32; HALF],
) -> Option<TurnBits> {
    let directed = directed_quarters(limited_directed, half);
    let is_directed = directed == ALL_DIRECTED;
    let outcome = if split == 0 {
        if directed == 0 && stays_undirected([&mut *active, &mut *other], light.now) {
            return None;
        }
        let state = [&mut *active, &mut *other];
        let below = below_cutoff || is_below_cutoff(light.now);
        match (is_directed, below) {
            (true, true) => shared_half::<false, false>(state, light, strong, origins),
            (true, false) => shared_half::<false, true>(state, light, strong, origins),
            (false, true) => shared_half::<true, false>(state, light, strong, origins),
            (false, false) => shared_half::<true, true>(state, light, strong, origins),
        }
    } else {
        Outcome::Parts
    };
    let found = match outcome {
        Outcome::Quiet => return None,
        Outcome::Turns(found) => found,
        Outcome::Parts => {
            let states = [active, other];
            let all_states = [all_active, all_other];
            let directed_apart = directed_quarters(all_directed, half);
            let found = if is_directed && quarters(split) & !directed_apart == 0 {
                apart_half::<false>(states, all_states, split, light, strong, origins)?
            } else {
                apart_half::<true>(states, all_states, split, light, strong, origins)?
            };
            let now_directed = quarters(found.split) & !quarters(found.split & found.undirected[1]);
            add_directed_quarters(all_directed, half, now_directed);
            found
        }
    };
    if !is_directed {
        let turned = quarters(found.limited[0] | found.limited[1]);
        add_directed_quarters(
            limited_directed,
            half,
            turned & !quarters(found.undirected[0]),
        );
    }
    Some(found)
}

/// Every bit that is set in one of the words.
#[inline]
#[target_feature(enable = "avx2,bmi1,bmi2,lzcnt,popcnt")]
fn union(words: &[u64]) -> u64 {
    words.iter().fold(0, |union, word| union | word)
}

/// How many bits are set in both masks.
#[inline]
#[target_feature(enable = "avx2,bmi1,bmi2,lzcnt,popcnt")]
fn count_common(one: &[u64], another: &[u64]) -> u32 {
    let pairs = one.iter().zip(another);
    pairs
        .map(|(one, another)| (one & another).count_ones())
        .sum()
}

/// The words of blocks as the words of their halves, the first half in the lower part of each.
fn half_words(blocks: &[u64], halves: usize) -> &[u32] {
    &cast_slice(blocks)[..halves]
}

fn half_words_mut(blocks: &mut [u64], halves: usize) -> &mut [u32] {
    &mut cast_slice_mut(blocks)[..halves]
}

fearless_simd::kernel! {
    /// As [`super::detection::detect_turns_and_joint_bits`] where no origin of a turning point is asked for and
    /// strong transitions have one limit each, `limits` for the turning points and for the joint transitions.
    /// `joint_origins` gets a value for every pixel of a half block with a change, and it means something only
    /// where there is a joint transition.
    #[expect(clippy::too_many_arguments, reason = "the arguments of the plain form")]
    pub(super) fn detect_turns_and_joint(
        avx2: Avx2,
        bands: [TurningBandBits<'_>; 2],
        split: &mut [u64],
        first: bool,
        light: TileLight<'_>,
        changed: &[u64],
        masks: TurnMasks<'_>,
        joint_origins: Option<&mut [u32]>,
        limits: [Option<u32>; 2],
        below_cutoff: bool,
    ) -> TurnsAndJointOut {
        let [limited, all] = bands;
        if first {
            compare_turns(&limited.extrema, &all.extrema, split);
        }
        let strong = Strong { turns: strong_above(limits[0]), joint: strong_above(limits[1]) };
        let len = light.now.len();
        let blocks = len.div_ceil(BLOCK);
        let changed = &changed[..blocks];
        let split = &mut split[..blocks];
        let mut limited_bits = [limited.rise, limited.fall].map(|bits| &mut bits[..blocks]);
        let mut all_bits = [all.rise, all.fall].map(|bits| &mut bits[..blocks]);
        let gradual = &mut masks.gradual[..blocks];
        let mut joint_bits = masks.joint.map(|bits| &mut bits[..blocks]);
        let mut cut_bits = masks.joint_cut.map(|bits| &mut bits[..blocks]);
        let mut trace_bits = masks.trace.map(|bits| &mut bits[..blocks]);
        let mut unread = [&mut [][..], &mut [][..]];
        let [unread_turns, unread_joint] = &mut unread;
        let strong_turns = masks.strong_turns.map_or(&mut **unread_turns, |bits| &mut bits[..blocks]);
        let strong_joint = masks.strong_joint.map_or(&mut **unread_joint, |bits| &mut bits[..blocks]);
        for bits in limited_bits.iter_mut().chain(&mut all_bits) {
            bits.fill(0);
        }
        gradual.fill(0);

        let mut any_gradual_all = 0_u32;
        {
            let halves = len.div_ceil(HALF);
            let changed = half_words(changed, halves);
            let split = half_words_mut(split, halves);
            let gradual = half_words_mut(gradual, halves);
            let [limited_rise, limited_fall] = limited_bits.each_mut().map(|bits| half_words_mut(bits, halves));
            let [all_rise, all_fall] = all_bits.each_mut().map(|bits| half_words_mut(bits, halves));
            let [joint_rise, joint_fall] = joint_bits.each_mut().map(|bits| half_words_mut(bits, halves));
            let [cut_rise, cut_fall] = cut_bits.each_mut().map(|bits| half_words_mut(bits, halves));
            let [trace_rise, trace_fall] = trace_bits.each_mut().map(|bits| half_words_mut(bits, halves));
            let strong_turns: &mut [u32] = cast_slice_mut(strong_turns);
            let strong_joint: &mut [u32] = cast_slice_mut(strong_joint);

            let (limited, all) = (limited.extrema, all.extrema);
            let (active, last_active) = halves!(mut limited.active, len);
            let (other, last_other) = halves!(mut limited.other, len);
            let (all_active, last_all_active) = halves!(mut all.active, len);
            let (all_other, last_all_other) = halves!(mut all.other, len);
            let (now, last_now) = halves!(light.now, len);
            let (before, last_before) = halves!(light.before, len);
            let (older, last_older) = halves!(light.older.unwrap_or(light.before), len);
            let (mut origins, mut last_origins) = match joint_origins {
                Some(origins) => {
                    let (origins, last) = halves!(mut origins, len);
                    (Some(origins), Some(last))
                }
                None => (None, None),
            };
            // Where the origins go that nobody asked for.
            let mut unread = [0_u32; HALF];

            for half in 0..halves {
                if changed[half] == 0 {
                    continue;
                }
                let parted = split[half];
                let found = if half < now.len() {
                    turn_half(
                        [&mut active[half], &mut other[half]],
                        [&mut all_active[half], &mut all_other[half]],
                        [&mut *limited.all_directed, &mut *all.all_directed],
                        half,
                        parted,
                        Light { now: &now[half], before: &before[half], older: &older[half] },
                        strong,
                        below_cutoff,
                        origins.as_deref_mut().map_or(&mut unread, |origins| &mut origins[half]),
                    )
                } else {
                    let light = Light {
                        now: &padded(last_now),
                        before: &padded(last_before),
                        older: &padded(last_older),
                    };
                    let mut full = [padded(last_active), padded(last_other)];
                    let mut full_all = [padded(last_all_active), padded(last_all_other)];
                    let (states, all_states) = (full.each_mut(), full_all.each_mut());
                    let found =
                        apart_half::<true>(states, all_states, parted, light, strong, &mut unread);
                    last_active.copy_from_slice(&full[0][..last_active.len()]);
                    last_other.copy_from_slice(&full[1][..last_other.len()]);
                    last_all_active.copy_from_slice(&full_all[0][..last_all_active.len()]);
                    last_all_other.copy_from_slice(&full_all[1][..last_all_other.len()]);
                    if let Some(last) = last_origins.as_deref_mut() {
                        last.copy_from_slice(&unread[..last.len()]);
                    }
                    found
                };
                let Some(found) = found else {
                    continue;
                };
                split[half] = found.split;
                [limited_rise[half], limited_fall[half]] = found.limited;
                [all_rise[half], all_fall[half]] = found.all;
                [joint_rise[half], joint_fall[half]] = found.joint;
                [cut_rise[half], cut_fall[half]] = found.joint_cut;
                [trace_rise[half], trace_fall[half]] = found.trace;
                gradual[half] = found.gradual_limited;
                if let Some(bits) = strong_turns.get_mut(half) {
                    *bits = found.strong_turns;
                }
                if let Some(bits) = strong_joint.get_mut(half) {
                    *bits = found.strong_joint;
                }
                any_gradual_all |= found.gradual_all;
            }
        }

        let any = |bits: &[&mut [u64]; 2]| union(bits[0]) | union(bits[1]) != 0;
        let count = |one: &[&mut [u64]; 2], another: &[&mut [u64]; 2]| {
            [count_common(one[0], another[0]), count_common(one[1], another[1])]
        };
        let counts = count(&trace_bits, &trace_bits);
        let differs = limited_bits.iter().zip(&all_bits).any(|(limited, all)| limited != all);
        let strong_counts = |bits: &[u64], transitions: &[&mut [u64]; 2]| {
            transitions.each_ref().map(|transitions| u64::from(count_common(bits, transitions)))
        };
        TurnsAndJointOut {
            found_tcut: (any(&limited_bits), union(gradual) != 0),
            found_tall: (any(&all_bits), any_gradual_all != 0),
            any_jall: any(&joint_bits),
            any_jcut: any(&cut_bits),
            any_trace: counts != [0; 2],
            tcut_counts: count(&limited_bits, &limited_bits).map(|count| count as usize),
            trace_counts: counts.map(|count| count as usize),
            turns_scene: strong_counts(strong_turns, &all_bits),
            joint_scene: strong_counts(strong_joint, &joint_bits),
            any_strong_turns: union(strong_turns) != 0,
            any_strong_joint: union(strong_joint) != 0,
            tall_differs_from_tcut: differs,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::flash::detection::{
        ExtremaVec, detect_short_turns_bits_inner, detect_turns_and_joint_bits_inner,
    };
    use crate::rule_set::{Comparison, StrengthLimit};

    const CD: u32 = LUMINANCE_UNITS_PER_CD_M2;

    /// Numbers that look random and are the same in every run.
    struct Numbers(u64);

    impl Numbers {
        fn next(&mut self) -> u32 {
            self.0 = self
                .0
                .wrapping_mul(6_364_136_223_846_793_005)
                .wrapping_add(1_442_695_040_888_963_407);
            (self.0 >> 33) as u32
        }
    }

    /// The luminances around every limit of the rules, and the ends of the range.
    fn ends(brightest: u32) -> Vec<u32> {
        let mut ends = vec![0, 1, 2, 19 * CD, 40 * CD, 80 * CD, 100 * CD, 200 * CD];
        for limit in [
            20 * CD,
            140 * CD,
            160 * CD,
            180 * CD,
            225 * CD / 2,
            255 * CD,
        ] {
            ends.extend([limit - 1, limit, limit + 1]);
        }
        ends.extend([brightest - 1, brightest]);
        ends.retain(|&value| value <= brightest);
        ends
    }

    /// The next frame: jumps between the limits, steps by exactly the least change and one unit beside it,
    /// returns to the sample two frames before, grain, and pixels and whole blocks that stay as they are.
    fn next_frame(
        numbers: &mut Numbers,
        frame: usize,
        older: &[u32],
        before: &[u32],
        brightest: u32,
    ) -> Vec<u32> {
        let ends = ends(brightest);
        before
            .iter()
            .zip(older)
            .enumerate()
            .map(|(pixel, (&before, &older))| {
                if (pixel / BLOCK + frame).is_multiple_of(7) {
                    return before;
                }
                let value = numbers.next();
                let amount = match value >> 8 & 3 {
                    0 => 20 * CD - 1,
                    1 => 20 * CD,
                    2 => 20 * CD + 1,
                    _ => value >> 10 & 0xF_FFFF,
                };
                // Calm rows come first, so that some blocks keep pixels without a direction for long.
                let kinds = if pixel % (4 * BLOCK) < BLOCK { 5 } else { 8 };
                match value % kinds {
                    0 => before,
                    1 => (before + (value >> 24)).min(brightest),
                    2 => before.saturating_sub(value >> 24),
                    3 => older,
                    4 => (before + (value >> 12 & 0xFFFF)).min(brightest),
                    5 => (before + amount).min(brightest),
                    6 => before.saturating_sub(amount),
                    _ => ends[(value >> 8) as usize % ends.len()],
                }
            })
            .collect()
    }

    fn changed_words(before: &[u32], now: &[u32]) -> Vec<u64> {
        before
            .chunks(BLOCK)
            .zip(now.chunks(BLOCK))
            .map(|(before, now)| {
                let pairs = before.iter().zip(now).enumerate();
                pairs.fold(0, |word, (pixel, (before, now))| {
                    word | u64::from(before != now) << pixel
                })
            })
            .collect()
    }

    /// Every length of the last block, one block and several.
    const LENGTHS: [usize; 9] = [1, 7, 8, 63, 64, 65, 129, 320, 511];
    /// Below the cutoff, above it, and the brightest luminance of all.
    const BRIGHTEST: [u32; 3] = [160 * CD - 1, 255 * CD - 1, 10_000 * CD];

    #[test]
    fn short_turns_are_the_same_as_in_the_plain_form() {
        let Some(avx2) = crate::simd::avx2() else {
            return;
        };
        let mut seen = [0_u64; 4];
        for (length, brightest) in LENGTHS
            .into_iter()
            .flat_map(|length| BRIGHTEST.map(|brightest| (length, brightest)))
        {
            let below = brightest < 160 * CD;
            let mut numbers = Numbers(0x5eed ^ length as u64 ^ u64::from(brightest) << 20);
            let words = length.div_ceil(BLOCK);
            let mut states = [ExtremaVec::default(), ExtremaVec::default()];
            for state in &mut states {
                state.resize(length);
            }
            let (mut older, mut before) = (vec![0; length], vec![0; length]);
            for frame in 0..400 {
                let now = next_frame(&mut numbers, frame, &older, &before, brightest);
                let changed = changed_words(&before, &now);
                let changed = (frame % 4 != 0).then_some(&changed[..]);
                let need_gradual = frame % 3 != 0;
                let mut found = Vec::new();
                for (form, state) in states.iter_mut().enumerate() {
                    let mut bits = [0; 4].map(|_: i32| vec![!0_u64; words]);
                    let [rise, rise_short, fall, fall_short] = &mut bits;
                    let (rise, fall) = ([&mut rise[..], rise_short], [&mut fall[..], fall_short]);
                    let any = if form == 0 {
                        let detect = if below {
                            detect_short_turns_bits_inner::<false>
                        } else {
                            detect_short_turns_bits_inner::<true>
                        };
                        detect(
                            state.as_mut_slice(),
                            rise,
                            fall,
                            &older,
                            &before,
                            &now,
                            None,
                            changed,
                            need_gradual,
                        )
                    } else {
                        let detect = if below {
                            detect_short_turns::<false>
                        } else {
                            detect_short_turns::<true>
                        };
                        detect(
                            avx2,
                            state.as_mut_slice(),
                            rise,
                            fall,
                            &older,
                            &before,
                            &now,
                            changed,
                            need_gradual,
                        )
                    };
                    found.push((any, bits));
                }
                assert_eq!(found[0], found[1], "length {length}, frame {frame}");
                let [plain, avx2] = states.each_ref().map(ExtremaVec::as_slice);
                assert_eq!(plain.active, avx2.active, "length {length}, frame {frame}");
                assert_eq!(plain.other, avx2.other, "length {length}, frame {frame}");
                // The plain form looks at whole blocks only.
                let whole = ..length / BLOCK;
                assert_eq!(plain.all_directed[whole], avx2.all_directed[whole]);
                for (seen, bits) in seen.iter_mut().zip(&found[0].1) {
                    *seen += bits
                        .iter()
                        .map(|word| u64::from(word.count_ones()))
                        .sum::<u64>();
                }
                older = before;
                before = now;
            }
        }
        assert!(seen.iter().all(|&seen| seen > 10_000), "{seen:?}");
    }

    /// The plain form with the arguments of the other one.
    #[expect(
        clippy::too_many_arguments,
        reason = "the arguments of the form it is compared with"
    )]
    fn detect_turns_and_joint_plain(
        bands: [TurningBandBits<'_>; 2],
        split: &mut [u64],
        first: bool,
        light: TileLight<'_>,
        changed: &[u64],
        masks: TurnMasks<'_>,
        joint_origins: Option<&mut [u32]>,
        limits: [Option<u32>; 2],
        below_cutoff: bool,
    ) -> TurnsAndJointOut {
        let detect = if below_cutoff {
            detect_turns_and_joint_bits_inner::<true, true>
        } else {
            detect_turns_and_joint_bits_inner::<false, true>
        };
        let [turns, joint] = limits.map(|limit| {
            limit.map(|limit| StrengthLimit {
                change_cd_m2: limit / CD,
                comparison: Comparison::MoreThan,
                bright_state_share: None,
            })
        });
        let [joint_rise, joint_fall] = masks.joint;
        let [cut_rise, cut_fall] = masks.joint_cut;
        let [trace_rise, trace_fall] = masks.trace;
        detect(
            bands,
            split,
            first,
            light.before,
            light.now,
            None,
            light.older,
            changed,
            Some(masks.gradual),
            joint_rise,
            joint_fall,
            joint_origins,
            cut_rise,
            cut_fall,
            trace_rise,
            trace_fall,
            None,
            turns,
            masks.strong_turns,
            joint,
            masks.strong_joint,
            [false; 2],
        )
    }

    /// Everything one call of a detector for both rules returns. `joint_origins` holds 0 without a transition.
    #[derive(Debug, PartialEq)]
    struct Found {
        out: String,
        split: Vec<u64>,
        masks: [Vec<u64>; 13],
        joint_origins: Vec<u32>,
    }

    #[test]
    #[expect(
        clippy::too_many_lines,
        reason = "both forms get the same arguments, which are many"
    )]
    fn turns_and_joint_transitions_are_the_same_as_in_the_plain_form() {
        let Some(avx2) = crate::simd::avx2() else {
            return;
        };
        let mut seen = [0_u64; 13];
        let mut parted = 0;
        for (length, brightest) in LENGTHS
            .into_iter()
            .flat_map(|length| BRIGHTEST.map(|brightest| (length, brightest)))
        {
            let below = brightest < 160 * CD;
            let mut numbers = Numbers(0xfeed ^ length as u64 ^ u64::from(brightest) << 20);
            let words = length.div_ceil(BLOCK);
            let mut states = [0; 2].map(|_| {
                let mut pair = [ExtremaVec::default(), ExtremaVec::default()];
                for state in &mut pair {
                    state.resize(length);
                }
                pair
            });
            let mut splits = [vec![0_u64; words], vec![0_u64; words]];
            let (mut older, mut before) = (vec![0; length], vec![0; length]);
            for frame in 0..400 {
                let now = next_frame(&mut numbers, frame, &older, &before, brightest);
                let changed = changed_words(&before, &now);
                let two_before = (frame % 5 != 0).then_some(&older[..]);
                let limits = [
                    (frame % 4 != 0).then_some(40 * CD),
                    (frame % 3 != 0).then_some(60 * CD),
                ];
                let mut found = Vec::new();
                for (form, (pair, split)) in states.iter_mut().zip(&mut splits).enumerate() {
                    let mut masks = [0; 13].map(|_: i32| vec![0_u64; words]);
                    let mut joint_origins = vec![0; length];
                    let [limited, all] = pair.each_mut().map(ExtremaVec::as_mut_slice);
                    let [
                        rise,
                        fall,
                        all_rise,
                        all_fall,
                        gradual,
                        joint_rise,
                        joint_fall,
                        cut_rise,
                        cut_fall,
                        trace_rise,
                        trace_fall,
                        strong_turns,
                        strong_joint,
                    ] = masks.each_mut().map(|mask| &mut mask[..]);
                    let bands = [
                        TurningBandBits {
                            extrema: limited,
                            rise,
                            fall,
                            origins: None,
                        },
                        TurningBandBits {
                            extrema: all,
                            rise: all_rise,
                            fall: all_fall,
                            origins: None,
                        },
                    ];
                    let light = TileLight {
                        now: &now,
                        before: &before,
                        older: two_before,
                    };
                    let to = TurnMasks {
                        gradual,
                        joint: [joint_rise, joint_fall],
                        joint_cut: [cut_rise, cut_fall],
                        trace: [trace_rise, trace_fall],
                        strong_turns: limits[0].is_some().then_some(strong_turns),
                        strong_joint: limits[1].is_some().then_some(strong_joint),
                    };
                    let detect = |avx2| {
                        if form == 0 {
                            detect_turns_and_joint_plain(
                                bands,
                                split,
                                frame == 0,
                                light,
                                &changed,
                                to,
                                Some(&mut joint_origins),
                                limits,
                                below,
                            )
                        } else {
                            detect_turns_and_joint(
                                avx2,
                                bands,
                                split,
                                frame == 0,
                                light,
                                &changed,
                                to,
                                Some(&mut joint_origins),
                                limits,
                                below,
                            )
                        }
                    };
                    let out = format!("{:?}", detect(avx2));
                    for (pixel, origin) in joint_origins.iter_mut().enumerate() {
                        if (masks[5][pixel / BLOCK] | masks[6][pixel / BLOCK]) >> (pixel % BLOCK)
                            & 1
                            == 0
                        {
                            *origin = 0;
                        }
                    }
                    found.push(Found {
                        out,
                        split: split.clone(),
                        masks,
                        joint_origins,
                    });
                }
                assert_eq!(found[0], found[1], "length {length}, frame {frame}");
                let [plain, avx2] = states
                    .each_ref()
                    .map(|pair| pair.each_ref().map(ExtremaVec::as_slice));
                assert_eq!(
                    plain[0].active, avx2[0].active,
                    "length {length}, frame {frame}"
                );
                assert_eq!(
                    plain[0].other, avx2[0].other,
                    "length {length}, frame {frame}"
                );
                // The plain form looks at whole blocks only.
                let whole = ..length / BLOCK;
                assert_eq!(plain[0].all_directed[whole], avx2[0].all_directed[whole]);
                assert_eq!(plain[1].all_directed[whole], avx2[1].all_directed[whole]);
                for pixel in 0..length {
                    if splits[0][pixel / BLOCK] >> (pixel % BLOCK) & 1 == 1 {
                        parted += 1;
                        assert_eq!(plain[1].active[pixel], avx2[1].active[pixel]);
                        assert_eq!(plain[1].other[pixel], avx2[1].other[pixel]);
                    }
                }
                for (seen, mask) in seen.iter_mut().zip(&found[0].masks) {
                    *seen += mask
                        .iter()
                        .map(|word| u64::from(word.count_ones()))
                        .sum::<u64>();
                }
                older = before;
                before = now;
            }
        }
        assert!(seen.iter().all(|&seen| seen > 10_000), "{seen:?}");
        assert!(parted > 10_000, "{parted}");
    }
}
