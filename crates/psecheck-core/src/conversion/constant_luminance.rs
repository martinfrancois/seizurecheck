//! H.273 matrix 10 with the smooth BT.709-family reconstruction curve.
//!
//! Restore R' and B' before recovering linear green. Clipping them at nominal
//! white first changes green, including for quantized nominal RGB inputs.
//! See docs/adr/0279-bt2020-constant-luminance-keeps-its-reconstruction-curve.md.

use std::sync::OnceLock;

use crate::colour::{BT2020_LUMA_WEIGHTS, LUMA_WEIGHT_DENOMINATOR, Range};
use crate::frame::BitDepth;

const SIGNAL_BITS: u32 = 40;
const LIGHT_BITS: u32 = 28;
const SIGNAL_ONE: i64 = 1 << SIGNAL_BITS;
const GRID_BITS: u32 = 15;
const TABLE_STEP_BITS: u32 = SIGNAL_BITS - GRID_BITS;
const TABLE_ENTRIES: u32 = (2 << GRID_BITS) + 1;

// H.273 V4 section 8.3, equations 66 to 75, evaluated independently at 80 digits.
// Undoubled factors f(1-Kb), 1-f(Kb), f(1-Kr), 1-f(Kr), rounded to Q40.
const NB: i64 = 1_066_715_013_211;
const PB: i64 = 869_697_671_803;
const NR: i64 = 944_613_520_682;
const PR: i64 = 546_363_598_013;

pub(super) struct Tables {
    pub(super) forward: Vec<u32>,
    pub(super) inverse: Vec<u32>,
}

pub(super) fn tables() -> &'static Tables {
    static TABLES: OnceLock<Tables> = OnceLock::new();
    TABLES.get_or_init(build_tables)
}

#[expect(
    clippy::float_arithmetic,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "only table construction uses floats; independent digests pin all rounded Q28 entries"
)]
fn build_tables() -> Tables {
    // The small smooth root, beta^.55 = .55*beta + .1; alpha = 1 + 5.5*beta.
    const BETA: f64 = 0.018_053_968_510_807_807;
    const ALPHA: f64 = 1.0 + 5.5 * BETA;
    let mut forward = Vec::with_capacity(TABLE_ENTRIES as usize);
    let mut inverse = Vec::with_capacity(TABLE_ENTRIES as usize);
    for index in 0..TABLE_ENTRIES {
        let x = f64::from(index) / f64::from(1_u32 << GRID_BITS);
        let encoded = if x < BETA {
            4.5 * x
        } else {
            ALPHA * libm::pow(x, 0.45) - (ALPHA - 1.0)
        };
        let linear = if x < 4.5 * BETA {
            x / 4.5
        } else {
            libm::pow((x + ALPHA - 1.0) / ALPHA, 1.0 / 0.45)
        };
        forward.push((encoded * f64::from(1_u32 << LIGHT_BITS) + 0.5) as u32);
        inverse.push((linear * f64::from(1_u32 << LIGHT_BITS) + 0.5) as u32);
    }
    Tables { forward, inverse }
}

/// Nearest rounding, with a tie toward positive infinity, including negative inputs.
fn rounded_div(numerator: i128, denominator: i128) -> i64 {
    i64::try_from((numerator + denominator / 2).div_euclid(denominator))
        .expect("CL normalized values fit signed 64-bit storage")
}

fn normalized(code: i64, offset: i64, span: i64) -> i64 {
    rounded_div(i128::from(code - offset) << SIGNAL_BITS, i128::from(span))
}

fn restored(y: i64, chroma: i64, negative: i64, positive: i64) -> i64 {
    let factor = if chroma <= 0 { negative } else { positive };
    y + rounded_div(
        2 * i128::from(factor) * i128::from(chroma),
        i128::from(SIGNAL_ONE),
    )
}

// All stored 8-16-bit triples give inverse inputs below 1.999891 and a green
// forward input below 1.784661. Keep the upper continuation; clamping at one
// changes green. The independent domain/error proof is in the research note.
fn lookup(table: &[u32], signal: i64) -> i64 {
    let signal = signal.max(0);
    let index = usize::try_from(signal >> TABLE_STEP_BITS).expect("nonnegative table index");
    let fraction = signal & ((1 << TABLE_STEP_BITS) - 1);
    let lower = i64::from(table[index]);
    if fraction == 0 {
        return lower;
    }
    let difference = i64::from(table[index + 1]) - lower;
    lower
        + rounded_div(
            i128::from(difference) * i128::from(fraction),
            1 << TABLE_STEP_BITS,
        )
}

pub(super) struct Converter {
    tables: &'static Tables,
    black: i64,
    span: i64,
    chroma_span: i64,
    chroma_zero: i64,
    max_code: i64,
}

impl Converter {
    pub(super) fn new(range: Range, depth: BitDepth) -> Self {
        let black = i64::from(range.black(depth));
        let span = i64::from(range.white(depth)) - black;
        let max_code = i64::from(depth.max_code());
        Self {
            tables: tables(),
            black,
            span,
            chroma_span: match range {
                Range::Full => max_code,
                Range::Narrow => {
                    i64::from(crate::colour::NARROW_RANGE_CHROMA_SPAN_8_BIT) << (depth.bits() - 8)
                }
            },
            chroma_zero: 1 << (depth.bits() - 1),
            max_code,
        }
    }

    pub(super) fn convert(&self, [y, cb, cr]: [u16; 3]) -> [u16; 3] {
        let y = normalized(i64::from(y), self.black, self.span);
        let cb = normalized(i64::from(cb), self.chroma_zero, self.chroma_span);
        let cr = normalized(i64::from(cr), self.chroma_zero, self.chroma_span);
        let red = restored(y, cr, NR, PR).max(0);
        let blue = restored(y, cb, NB, PB).max(0);
        let linear_y = lookup(&self.tables.inverse, y);
        let linear_red = lookup(&self.tables.inverse, red);
        let linear_blue = lookup(&self.tables.inverse, blue);
        let whole = i128::from(LUMA_WEIGHT_DENOMINATOR);
        let kr = i128::from(BT2020_LUMA_WEIGHTS.red);
        let kb = i128::from(BT2020_LUMA_WEIGHTS.blue);
        let green = rounded_div(
            whole * i128::from(linear_y)
                - kr * i128::from(linear_red)
                - kb * i128::from(linear_blue),
            whole - kr - kb,
        )
        .max(0);
        let green = lookup(&self.tables.forward, green << (SIGNAL_BITS - LIGHT_BITS));
        [
            self.stored(red, SIGNAL_BITS),
            self.stored(green, LIGHT_BITS),
            self.stored(blue, SIGNAL_BITS),
        ]
    }

    fn stored(&self, value: i64, bits: u32) -> u16 {
        let code = self.black + rounded_div(i128::from(value) * i128::from(self.span), 1 << bits);
        u16::try_from(code.clamp(0, self.max_code)).expect("clipped code fits u16")
    }
}
