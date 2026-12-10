//! Draws the frames of a pattern test.
//!
//! Every pattern but `sine`, `radial` and `spiral` is integer arithmetic. Those three use floating
//! point through the `libm` crate, so they give the same frames on every platform. The format asks
//! only the integer patterns to match the prototype that measured the set, but every video
//! matches its digest, which `tests/pattern_frames.rs` checks.

use core::f64::consts::PI;
use std::iter::FusedIterator;

use super::format::{Motion, Pattern, PatternLayer, PatternTest, Shape, Wave};
use crate::definition::{ColourEncoding, Rational};
use crate::frame::{Frame, SharedFrame, SharedSamples};

/// What a motion does to its layer at one frame.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct LayerState {
    /// The offset added to the pattern's coordinate.
    offset: i64,
    /// Whether the layer is drawn.
    visible: bool,
    /// Whether light and dark swap.
    inverted: bool,
}

impl LayerState {
    fn at(motion: Option<&Motion>, frame: i64) -> Self {
        let mut state = Self {
            offset: 0,
            visible: true,
            inverted: false,
        };
        match motion {
            None | Some(&Motion::Still) => {}
            Some(&Motion::Drift { num, den }) => state.offset = (frame * num).div_euclid(den),
            Some(&Motion::Oscillate { amp, period }) => {
                let phase = frame.rem_euclid(period);
                let half = period.div_euclid(2);
                let triangle = if phase <= half { phase } else { period - phase };
                state.offset = (2 * amp * triangle).div_euclid(half) - amp;
            }
            Some(&Motion::Reverse { every }) => {
                state.inverted = frame.div_euclid(every).rem_euclid(2) == 1;
            }
            Some(&Motion::Flash { on, off }) => state.visible = frame.rem_euclid(on + off) < on,
            Some(&Motion::Jump { num, turn }) => {
                state.offset = if frame < turn {
                    frame * num
                } else {
                    (2 * turn - frame) * num
                };
            }
        }
        state
    }
}

/// The integer hash of the definition format, in unsigned 32-bit arithmetic.
#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "the format reduces every value modulo 2^32, which is what the cast does"
)]
fn hash(x: i64, y: i64, seed: i64) -> u32 {
    let wrap = |value: i64| value as u32;
    let mut h = wrap(x).wrapping_mul(73_856_093)
        ^ wrap(y).wrapping_mul(19_349_663)
        ^ wrap(seed).wrapping_mul(83_492_791);
    h ^= h >> 16;
    h = h.wrapping_mul(0x045D_9F3B);
    h ^= h >> 16;
    h = h.wrapping_mul(0x045D_9F3B);
    h ^ (h >> 16)
}

/// What a pattern puts at one pixel: the light or the dark code value, or a grey of its own
/// that a reversal leaves as it is.
enum Value {
    Light,
    Dark,
    Grey(u16),
    /// A grey from a sine profile, before rounding, so that a reversal can mirror it.
    Wave(f64),
}

fn light_if(light: bool) -> Value {
    if light { Value::Light } else { Value::Dark }
}

/// The value of `pattern` at column `x` and row `y` of frame `frame`, with the motion's offset.
#[expect(
    clippy::too_many_lines,
    reason = "one arm per pattern of the format, each a few lines of its formula"
)]
#[expect(
    clippy::cast_precision_loss,
    reason = "the coordinates and lengths of the float patterns are far below 2^52"
)]
fn value(pattern: &Pattern, x: i64, y: i64, offset: i64, frame: i64, width: i64) -> Value {
    match *pattern {
        Pattern::Stripes {
            a,
            b,
            period,
            duty,
            light,
            dark,
            wave,
        } => {
            let phase = (a * x + b * y + offset).rem_euclid(period);
            match wave {
                None => light_if(phase < duty),
                Some(Wave::Sine) => {
                    let share = phase as f64 / period as f64;
                    let swing = f64::from(light) - f64::from(dark);
                    Value::Wave(f64::from(dark) + swing * (1.0 + libm::cos(2.0 * PI * share)) / 2.0)
                }
            }
        }
        Pattern::Bars {
            a, b, ref widths, ..
        } => {
            let total: i64 = widths.iter().sum();
            let phase = (a * x + b * y + offset).rem_euclid(total);
            let passed = widths
                .iter()
                .scan(0, |end, &width| {
                    *end += width;
                    Some(*end)
                })
                .filter(|&end| end <= phase)
                .count();
            light_if(passed % 2 == 0)
        }
        Pattern::Concentric {
            cx,
            cy,
            period,
            duty,
            ..
        } => {
            let squared = (x - cx) * (x - cx) + (y - cy) * (y - cy);
            let radius16 = i64::try_from(
                u64::try_from(256 * squared)
                    .expect("a square is not negative")
                    .isqrt(),
            )
            .expect("a root fits");
            light_if((radius16 - 16 * offset).rem_euclid(16 * period) < 16 * duty)
        }
        Pattern::Radial { cx, cy, spokes, .. } => {
            let angle = libm::atan2((y - cy) as f64, (x - cx) as f64);
            let sector =
                libm::floor((angle + PI) / (2.0 * PI) * 2.0 * spokes as f64 + offset as f64 / 64.0);
            light_if(sector.rem_euclid(2.0) == 0.0)
        }
        Pattern::Spiral {
            cx,
            cy,
            period,
            duty,
            arms,
            ..
        } => {
            let dx = (x - cx) as f64;
            let dy = (y - cy) as f64;
            let radius = (dx * dx + dy * dy).sqrt();
            let angle = libm::atan2(dy, dx);
            let along = radius + angle / (2.0 * PI) * period as f64 * arms as f64 - offset as f64;
            light_if(along.rem_euclid(period as f64) < duty as f64)
        }
        Pattern::Dots {
            a,
            b,
            pitch_u,
            pitch_v,
            diam,
            hex,
            square,
            ..
        } => {
            let mut u = a * x + b * y + offset;
            let v = -b * x + a * y;
            if hex {
                u += v.div_euclid(pitch_v).rem_euclid(2) * pitch_u.div_euclid(2);
            }
            let cu = u.rem_euclid(pitch_u) - pitch_u.div_euclid(2);
            let cv = v.rem_euclid(pitch_v) - pitch_v.div_euclid(2);
            if square {
                light_if(2 * cu.abs() <= diam && 2 * cv.abs() <= diam)
            } else {
                light_if(4 * (cu * cu + cv * cv) <= diam * diam)
            }
        }
        Pattern::Checker { a, b, size, .. } => {
            let u = a * x + b * y + offset;
            let v = -b * x + a * y;
            light_if((u.div_euclid(size) + v.div_euclid(size)).rem_euclid(2) == 0)
        }
        Pattern::Grid { pitch, line, .. } => {
            light_if(x.rem_euclid(pitch) < line || y.rem_euclid(pitch) < line)
        }
        Pattern::Bricks {
            bh,
            bl,
            mortar,
            vary,
            seed,
            lo,
            hi,
            mortar_grey,
            ..
        } => {
            let row = y.div_euclid(bh);
            let shifted = x + row.rem_euclid(2) * bl.div_euclid(2);
            let joint = y.rem_euclid(bh) < mortar || shifted.rem_euclid(bl) < mortar;
            if !vary {
                light_if(joint)
            } else if joint {
                Value::Grey(mortar_grey)
            } else {
                Value::Grey(hashed_grey(shifted.div_euclid(bl), row, seed, lo, hi))
            }
        }
        Pattern::Text {
            pitch,
            glyph,
            cell,
            seed,
            ink,
            ..
        } => {
            let in_line = y.rem_euclid(pitch) < glyph;
            let inked = i64::from(hash(x.div_euclid(cell), y.div_euclid(pitch), seed) % 100) < ink;
            let stroke = hash(
                x.div_euclid((cell / 3).max(1)),
                y.div_euclid((glyph / 3).max(1)),
                seed + 7,
            ) % 100
                < 60;
            light_if(in_line && inked && stroke)
        }
        Pattern::Noise {
            seed,
            cell,
            binary,
            live,
            lo,
            hi,
            ..
        } => {
            let seed = if live { seed + frame } else { seed };
            let column = x.div_euclid(cell);
            let row = y.div_euclid(cell);
            if binary {
                light_if(hash(column, row, seed) % 2 == 1)
            } else {
                Value::Grey(hashed_grey(column, row, seed, lo, hi))
            }
        }
        Pattern::Flat { grey, .. } => Value::Grey(grey),
        Pattern::Ramp { lo, hi, .. } => {
            let step = x * (i64::from(hi) - i64::from(lo));
            let grey = i64::from(lo) + step.div_euclid(width - 1);
            Value::Grey(u16::try_from(grey).expect("a ramp between two code values"))
        }
    }
}

/// A grey from `lo` to `hi` by the hash of a position.
fn hashed_grey(x: i64, y: i64, seed: i64, lo: u16, hi: u16) -> u16 {
    let span = u32::from(hi - lo) + 1;
    lo + u16::try_from(hash(x, y, seed) % span).expect("below the span of two code values")
}

/// The light and the dark code value of a pattern. `flat` and `ramp` carry two they never draw.
fn light_and_dark(pattern: &Pattern) -> (u16, u16) {
    match *pattern {
        Pattern::Stripes { light, dark, .. }
        | Pattern::Bars { light, dark, .. }
        | Pattern::Concentric { light, dark, .. }
        | Pattern::Radial { light, dark, .. }
        | Pattern::Spiral { light, dark, .. }
        | Pattern::Dots { light, dark, .. }
        | Pattern::Checker { light, dark, .. }
        | Pattern::Grid { light, dark, .. }
        | Pattern::Bricks { light, dark, .. }
        | Pattern::Text { light, dark, .. }
        | Pattern::Noise { light, dark, .. }
        | Pattern::Flat { light, dark, .. }
        | Pattern::Ramp { light, dark, .. } => (light, dark),
    }
}

/// The columns and rows a shape covers on a frame of `width` x `height`, as half-open ranges.
fn extent(shape: Shape, width: u32, height: u32) -> (core::ops::Range<u32>, core::ops::Range<u32>) {
    match shape {
        Shape::Full => (0..width, 0..height),
        Shape::Rect { x, y, w, h } => (
            x.min(width)..x.saturating_add(w).min(width),
            y.min(height)..y.saturating_add(h).min(height),
        ),
    }
}

/// The columns and rows of a draw call, preconverted for slicing into the frame buffer.
struct DrawRegion {
    columns: core::ops::Range<u32>,
    rows: core::ops::Range<u32>,
    row_length: usize,
    col_start: usize,
    col_end: usize,
}

fn draw_bars(
    (a, b): (i64, i64),
    widths: &[i64],
    (light, dark): (u16, u16),
    offset: i64,
    region: DrawRegion,
    values: &mut [u16],
) {
    let total: i64 = widths.iter().sum();
    let mut sum = 0_i64;
    let ends: Vec<i64> = widths
        .iter()
        .map(|&width| {
            sum += width;
            sum
        })
        .collect();
    let lut: Option<Vec<u16>> = usize::try_from(total)
        .ok()
        .filter(|&len| len <= 16_384)
        .map(|len| {
            (0..len)
                .map(|phase| {
                    let phase = i64::try_from(phase).expect("below 16384");
                    let passed = ends.iter().filter(|&&end| end <= phase).count();
                    if passed % 2 == 0 { light } else { dark }
                })
                .collect()
        });
    let a_mod = a.rem_euclid(total);
    let until_wrap = total - a_mod;
    let row_start = i128::from(a) * i128::from(region.columns.start) + i128::from(offset);
    for y in region.rows {
        let row = usize::try_from(y).expect("a row fits in usize") * region.row_length;
        let phase = (row_start + i128::from(b) * i128::from(y)).rem_euclid(i128::from(total));
        let mut phase = i64::try_from(phase).expect("a phase is below the total");
        if let Some(lut) = &lut {
            for slot in &mut values[row + region.col_start..row + region.col_end] {
                *slot = lut[usize::try_from(phase).expect("a non-negative phase")];
                phase = if phase >= until_wrap {
                    phase - until_wrap
                } else {
                    phase + a_mod
                };
            }
        } else {
            for slot in &mut values[row + region.col_start..row + region.col_end] {
                let passed = ends.iter().filter(|&&end| end <= phase).count();
                *slot = if passed % 2 == 0 { light } else { dark };
                phase = if phase >= until_wrap {
                    phase - until_wrap
                } else {
                    phase + a_mod
                };
            }
        }
    }
}

#[expect(
    clippy::cast_precision_loss,
    reason = "the period is at most 16,384, far below 2^52"
)]
fn draw_sine_stripes(
    (a, b, period): (i64, i64, i64),
    (orig_light, orig_dark): (u16, u16),
    state: LayerState,
    region: DrawRegion,
    values: &mut [u16],
) {
    let len = usize::try_from(period).expect("checked period fits");
    let swing = f64::from(orig_light) - f64::from(orig_dark);
    let mirror = f64::from(orig_light) + f64::from(orig_dark);
    let lut: Vec<u16> = (0..len)
        .map(|phase| {
            let share = phase as f64 / period as f64;
            let grey = f64::from(orig_dark) + swing * (1.0 + libm::cos(2.0 * PI * share)) / 2.0;
            rounded(if state.inverted { mirror - grey } else { grey })
        })
        .collect();
    let a_mod = a.rem_euclid(period);
    let until_wrap = period - a_mod;
    let row_start = i128::from(a) * i128::from(region.columns.start) + i128::from(state.offset);
    for y in region.rows {
        let row = usize::try_from(y).expect("a row fits in usize") * region.row_length;
        let phase = (row_start + i128::from(b) * i128::from(y)).rem_euclid(i128::from(period));
        let mut phase = i64::try_from(phase).expect("a phase is below the period");
        for slot in &mut values[row + region.col_start..row + region.col_end] {
            *slot = lut[usize::try_from(phase).expect("a non-negative phase")];
            phase = if phase >= until_wrap {
                phase - until_wrap
            } else {
                phase + a_mod
            };
        }
    }
}

fn draw_square_stripes(
    (a, b, period, duty): (i64, i64, i64, i64),
    (light, dark): (u16, u16),
    offset: i64,
    region: DrawRegion,
    values: &mut [u16],
) {
    let a_mod = a.rem_euclid(period);
    let until_wrap = period - a_mod;
    let row_start = i128::from(a) * i128::from(region.columns.start) + i128::from(offset);
    for y in region.rows {
        let row = usize::try_from(y).expect("a row fits in usize") * region.row_length;
        let phase = (row_start + i128::from(b) * i128::from(y)).rem_euclid(i128::from(period));
        let mut phase = i64::try_from(phase).expect("a phase is below the period");
        for slot in &mut values[row + region.col_start..row + region.col_end] {
            *slot = if phase < duty { light } else { dark };
            phase = if phase >= until_wrap {
                phase - until_wrap
            } else {
                phase + a_mod
            };
        }
    }
}

/// Draws `layer` in state `state` over `values`, one code value per pixel, row by row.
fn draw(
    layer: &PatternLayer,
    state: LayerState,
    frame: i64,
    width: u32,
    height: u32,
    values: &mut [u16],
) {
    let (light, dark) = light_and_dark(&layer.pattern);
    let (light, dark) = if state.inverted {
        (dark, light)
    } else {
        (light, dark)
    };
    let (columns, rows) = extent(layer.shape, width, height);
    if columns.is_empty() || rows.is_empty() {
        return;
    }
    let row_length = usize::try_from(width).expect("a width fits in usize");
    let col_start = usize::try_from(columns.start).expect("a column fits in usize");
    let col_end = usize::try_from(columns.end).expect("a column fits in usize");
    let region = DrawRegion {
        columns: columns.clone(),
        rows: rows.clone(),
        row_length,
        col_start,
        col_end,
    };
    match layer.pattern {
        Pattern::Flat { grey, .. } => {
            for y in rows {
                let row = usize::try_from(y).expect("a row fits in usize") * row_length;
                values[row + col_start..row + col_end].fill(grey);
            }
            return;
        }
        Pattern::Stripes {
            a,
            b,
            period,
            duty,
            wave: None,
            ..
        } => {
            draw_square_stripes(
                (a, b, period, duty),
                (light, dark),
                state.offset,
                region,
                values,
            );
            return;
        }
        Pattern::Stripes {
            a,
            b,
            period,
            light: orig_light,
            dark: orig_dark,
            wave: Some(Wave::Sine),
            ..
        } if period <= 16_384 => {
            draw_sine_stripes(
                (a, b, period),
                (orig_light, orig_dark),
                state,
                region,
                values,
            );
            return;
        }
        Pattern::Bars {
            a, b, ref widths, ..
        } => {
            draw_bars((a, b), widths, (light, dark), state.offset, region, values);
            return;
        }
        _ => {}
    }
    for y in rows {
        let row = usize::try_from(y).expect("a row fits in usize") * row_length;
        for x in columns.clone() {
            let code = match value(
                &layer.pattern,
                i64::from(x),
                i64::from(y),
                state.offset,
                frame,
                i64::from(width),
            ) {
                Value::Light => light,
                Value::Dark => dark,
                Value::Grey(grey) => grey,
                Value::Wave(grey) => {
                    let grey = if state.inverted {
                        f64::from(light) + f64::from(dark) - grey
                    } else {
                        grey
                    };
                    rounded(grey)
                }
            };
            values[row + usize::try_from(x).expect("a column fits in usize")] = code;
        }
    }
}

/// A grey rounded half up to a code value.
#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "the grey lies between two code values, so it fits"
)]
fn rounded(grey: f64) -> u16 {
    libm::floor(grey + 0.5) as u16
}

impl PatternTest {
    /// The frame rate as a fraction.
    #[must_use]
    pub fn frame_rate(&self) -> Rational {
        Rational {
            numerator: self.fps[0],
            denominator: self.fps[1],
        }
    }

    /// The code values of frame `frame`, one per pixel, row by row from the top left.
    ///
    /// # Panics
    ///
    /// When the test is one that [`Self::frames`] refuses, such as a period of 0.
    #[must_use]
    pub fn code_values(&self, frame: u32) -> Vec<u16> {
        let states: Vec<LayerState> = self.states(frame);
        self.draw_states(&states, frame)
    }

    fn states(&self, frame: u32) -> Vec<LayerState> {
        self.layers
            .iter()
            .map(|layer| LayerState::at(layer.motion.as_ref(), i64::from(frame)))
            .collect()
    }

    fn draw_states(&self, states: &[LayerState], frame: u32) -> Vec<u16> {
        let mut values = Vec::new();
        self.draw_states_into(states, frame, &mut values);
        values
    }

    fn draw_states_into(&self, states: &[LayerState], frame: u32, values: &mut Vec<u16>) {
        let pixels = usize::try_from(u64::from(self.width) * u64::from(self.height))
            .expect("a frame fits in memory");
        values.resize(pixels, self.background);
        values.fill(self.background);
        for (layer, &state) in self.layers.iter().zip(states) {
            if state.visible {
                draw(
                    layer,
                    state,
                    i64::from(frame),
                    self.width,
                    self.height,
                    values,
                );
            }
        }
    }

    /// Whether some layer draws other values in every frame whatever its motion.
    fn has_live_layer(&self) -> bool {
        self.layers
            .iter()
            .any(|layer| matches!(layer.pattern, Pattern::Noise { live: true, .. }))
    }

    /// The frames as 8-bit sRGB grey, R = G = B, as the set defines them.
    ///
    /// # Errors
    ///
    /// [`PatternError`] when the test can't be rendered.
    pub fn frames(&self) -> Result<PatternFrames<'_>, PatternError> {
        self.frames_as(ColourEncoding::Srgb, 8)
    }

    /// The frames with the test's code values read as code values of `colour_encoding` at
    /// `bit_depth`, R = G = B. A test of the set at 8-bit sRGB uses [`Self::frames`]; this serves
    /// tests that put the same patterns into other content.
    ///
    /// # Errors
    ///
    /// [`PatternError`] when the frame rate has a zero, the test has no frame or a width below 2,
    /// a layer has a length of zero or an oscillation shorter than two frames, or a code value
    /// does not fit `bit_depth`.
    pub fn frames_as(
        &self,
        colour_encoding: ColourEncoding,
        bit_depth: u8,
    ) -> Result<PatternFrames<'_>, PatternError> {
        self.validate(bit_depth)?;
        let cache_limit = if self.has_live_layer() {
            0
        } else {
            // Eight 1080p RGB8 pictures fit in 64 MiB. Keep fewer larger pictures,
            // and allow one previous picture even when it alone exceeds the budget.
            let pixels = u64::from(self.width) * u64::from(self.height);
            let bytes = pixels.saturating_mul(if bit_depth == 8 { 3 } else { 6 });
            ((64 << 20) / usize::try_from(bytes).unwrap_or(usize::MAX)).clamp(1, 8)
        };
        Ok(PatternFrames {
            test: self,
            colour_encoding,
            bit_depth,
            next: 0,
            cache_limit,
            cache: Vec::new(),
            values: Vec::new(),
        })
    }

    fn validate(&self, bit_depth: u8) -> Result<(), PatternError> {
        let fail = |reason: &str| Err(PatternError::new(&self.id, reason));
        if !(8..=16).contains(&bit_depth) {
            return fail("the bit depth is not between 8 and 16");
        }
        if self.fps.contains(&0) {
            return fail("the frame rate has a zero in it");
        }
        if self.frames == 0 || self.width < 2 || self.height == 0 {
            return fail("the video has no frame, or a frame narrower than 2 pixels");
        }
        let largest = (1_u32 << bit_depth) - 1;
        let mut codes = vec![self.background];
        for layer in &self.layers {
            let (light, dark) = light_and_dark(&layer.pattern);
            codes.extend([light, dark]);
            match layer.pattern {
                Pattern::Stripes { period, .. } | Pattern::Concentric { period, .. }
                    if period <= 0 =>
                {
                    return fail("a period is not above 0");
                }
                Pattern::Spiral { period, .. } if period <= 0 => {
                    return fail("a period is not above 0");
                }
                Pattern::Bars { ref widths, .. } if widths.iter().sum::<i64>() <= 0 => {
                    return fail("the bars have no length");
                }
                Pattern::Dots {
                    pitch_u, pitch_v, ..
                } if pitch_u <= 0 || pitch_v <= 0 => return fail("a pitch is not above 0"),
                Pattern::Checker { size, .. } if size <= 0 => return fail("a size is not above 0"),
                Pattern::Grid { pitch, .. } if pitch <= 0 => return fail("a pitch is not above 0"),
                Pattern::Bricks {
                    bh,
                    bl,
                    lo,
                    hi,
                    mortar_grey,
                    ..
                } => {
                    if bh <= 0 || bl <= 0 || lo > hi {
                        return fail("a brick has no size, or its greys are reversed");
                    }
                    codes.extend([lo, hi, mortar_grey]);
                }
                Pattern::Text { pitch, cell, .. } if pitch <= 0 || cell <= 0 => {
                    return fail("a pitch or a cell is not above 0");
                }
                Pattern::Noise { cell, lo, hi, .. } => {
                    if cell <= 0 || lo > hi {
                        return fail("a cell is not above 0, or the greys are reversed");
                    }
                    codes.extend([lo, hi]);
                }
                Pattern::Flat { grey, .. } => codes.push(grey),
                Pattern::Ramp { lo, hi, .. } => codes.extend([lo, hi]),
                _ => {}
            }
            match layer.motion {
                Some(Motion::Drift { den, .. }) if den <= 0 => {
                    return fail("a drift takes no frames");
                }
                // The format divides by half the period.
                Some(Motion::Oscillate { period, .. }) if period < 2 => {
                    return fail("an oscillation is shorter than two frames");
                }
                Some(Motion::Reverse { every }) if every <= 0 => {
                    return fail("a reversal has no interval");
                }
                Some(Motion::Flash { on, off }) if on < 0 || off < 0 || on + off <= 0 => {
                    return fail("a flash has no cycle");
                }
                _ => {}
            }
        }
        if codes.iter().any(|&code| u32::from(code) > largest) {
            return fail("a code value does not fit the bit depth");
        }
        Ok(())
    }
}

/// Why a pattern test can't be rendered.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PatternError {
    message: String,
}

impl PatternError {
    pub(super) fn new(id: &str, reason: &str) -> Self {
        Self {
            message: format!("{id}: {reason}"),
        }
    }
}

impl core::fmt::Display for PatternError {
    fn fmt(&self, formatter: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        formatter.write_str(&self.message)
    }
}

impl std::error::Error for PatternError {}

/// The frames of a [`PatternTest`], rendered when the iterator reaches them.
///
/// A frame whose layer states match an earlier rendered frame reuses those samples,
/// so stationary, reversing, flashing and short-period oscillating patterns render
/// each distinct state once.
#[derive(Debug)]
pub struct PatternFrames<'a> {
    test: &'a PatternTest,
    colour_encoding: ColourEncoding,
    bit_depth: u8,
    next: u32,
    cache_limit: usize,
    cache: Vec<(Vec<LayerState>, SharedSamples)>,
    values: Vec<u16>,
}

impl PatternFrames<'_> {
    /// Advances the iterator and returns the next frame with shared sample storage, avoiding
    /// copying repeated pictures.
    pub fn next_shared(&mut self) -> Option<SharedFrame> {
        if self.next >= self.test.frames {
            return None;
        }
        let index = self.next;
        self.next += 1;
        let samples = self.render_samples(index);
        Some(SharedFrame {
            width: self.test.width,
            height: self.test.height,
            bit_depth: self.bit_depth,
            colour_encoding: self.colour_encoding,
            timestamp: i64::from(index),
            time_base: self.test.frame_rate().reciprocal(),
            samples,
        })
    }

    fn render_samples(&mut self, index: u32) -> SharedSamples {
        let states = self.test.states(index);
        if let Some((_, cached)) = self.cache.iter().find(|(before, _)| *before == states) {
            return cached.clone();
        }
        self.test.draw_states_into(&states, index, &mut self.values);
        let samples = if self.bit_depth == 8 {
            let mut out = vec![0_u8; self.values.len() * 3];
            let (pixels, _) = out.as_chunks_mut::<3>();
            for (&value, pixel) in self.values.iter().zip(pixels) {
                let byte = u8::try_from(value).expect("validated against the bit depth");
                *pixel = [byte; 3];
            }
            SharedSamples::from_eight(out)
        } else {
            let mut out = vec![0_u16; self.values.len() * 3];
            let (pixels, _) = out.as_chunks_mut::<3>();
            for (&value, pixel) in self.values.iter().zip(pixels) {
                *pixel = [value; 3];
            }
            SharedSamples::from_sixteen(out)
        };
        if self.cache_limit > 0 {
            if self.cache.len() == self.cache_limit {
                self.cache.remove(0);
            }
            self.cache.push((states, samples.clone()));
        }
        samples
    }
}

impl Iterator for PatternFrames<'_> {
    type Item = Frame;

    fn next(&mut self) -> Option<Frame> {
        self.next_shared().map(SharedFrame::into_frame)
    }

    fn size_hint(&self) -> (usize, Option<usize>) {
        let remaining = usize::try_from(self.test.frames - self.next).expect("a u32 fits in usize");
        (remaining, Some(remaining))
    }
}

impl ExactSizeIterator for PatternFrames<'_> {}

impl FusedIterator for PatternFrames<'_> {}

#[cfg(test)]
mod tests {
    use super::hash;

    /// Values of the definition format's hash, worked out from its formula with Python's
    /// unbounded integers, outside this code base.
    #[test]
    fn the_hash_follows_the_formula() {
        assert_eq!(hash(0, 0, 0), 0);
        assert_eq!(hash(1, 0, 0), 1_639_959_187);
        assert_eq!(hash(5, 7, 3), 3_083_260_789);
        assert_eq!(hash(1919, 1079, 16), 4_052_856_611);
    }
}
