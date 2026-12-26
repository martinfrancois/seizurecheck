//! How a file asks a player to turn or mirror its picture, and its frames turned and mirrored
//! that way. The analysis gets the picture as shown, because the windows of the flash rules and
//! the band of the pattern rules depend on the shape the viewer sees, see
//! `docs/adr/0365-the-picture-is-turned-and-mirrored-as-the-file-asks.md`.

use std::sync::Arc;

use seizurecheck_core::frame::{ChromaSubsampling, Frame, FrameFormat, Pixels, StripeLines};

use crate::pixel_shape::Stretched;

/// How a player turns or mirrors the stored picture before it shows it, by multiples of 90
/// degrees, which moves pixels without changing them.
///
/// The pixel in column `x` and row `y` of the picture as shown is the stored pixel in column
/// `y` and row `x` when [`Self::transposed`], else in column `x` and row `y`, with that column
/// counted from the right when [`Self::columns_reversed`] and that row counted from the bottom
/// when [`Self::rows_reversed`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Orientation {
    /// Whether the rows of the picture as shown are the columns of the stored one: a turn by
    /// 90 or 270 degrees.
    pub transposed: bool,
    /// Whether the stored columns are counted from the right.
    pub columns_reversed: bool,
    /// Whether the stored rows are counted from the bottom.
    pub rows_reversed: bool,
}

/// What the display matrix of a video stream asks a player to do with the picture, when it asks
/// for more than showing it as stored.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DisplayMatrix {
    /// Turn it by a multiple of 90 degrees, mirror it, or both.
    Orientation(Orientation),
    /// Turn it by this many whole degrees counter-clockwise, from 1 to 359 and no multiple of
    /// 90. Only a resampling can show such a picture, so the frames stay as stored.
    Angle(i32),
    /// Stretch or slant it, or turn it by a fraction of a degree off a multiple of 90 degrees:
    /// the matrix turns by a multiple of 90 degrees once rounded, but does not move each pixel
    /// onto one other pixel. Only a resampling can show such a picture, so the frames stay as
    /// stored.
    Distortion,
}

impl DisplayMatrix {
    /// What a display matrix asks for, read as the `ffmpeg` program of FFmpeg 8.1 reads it when
    /// it turns a picture for its output (`fftools/ffmpeg_filter.c`, where it inserts the
    /// `transpose`, `hflip` and `vflip` filters): `counter_clockwise` is
    /// `av_display_rotation_get` of `matrix` rounded to whole degrees, and the signs of the
    /// entries 0, 3 and 4 of `matrix` tell a turn from a turn with a mirror. `None` for a
    /// matrix that shows the picture as stored.
    ///
    /// The program turns by the rounded angle whatever else the matrix does. A matrix whose
    /// rounded angle is a multiple of 90 degrees but that also stretches, slants or turns by a
    /// fraction of a degree is a [`Self::Distortion`] here, as players that apply the whole
    /// matrix show another picture.
    pub(crate) fn of(counter_clockwise: i32, matrix: &[i32; 9]) -> Option<Self> {
        let orientation = |transposed, columns_reversed, rows_reversed| {
            if !moves_whole_pixels(matrix) {
                return Some(Self::Distortion);
            }
            (transposed || columns_reversed || rows_reversed).then_some(Self::Orientation(
                Orientation {
                    transposed,
                    columns_reversed,
                    rows_reversed,
                },
            ))
        };
        // The program names the angle clockwise, from 0 to 359.
        match (-counter_clockwise).rem_euclid(360) {
            0 => orientation(false, false, matrix[4] < 0),
            // `transpose=cclock_flip` or `transpose=clock`.
            90 => orientation(true, false, matrix[3] <= 0),
            180 => orientation(false, matrix[0] < 0, matrix[4] < 0),
            // `transpose=clock_flip` or `transpose=cclock`.
            270 => orientation(true, true, matrix[3] < 0),
            clockwise => Some(Self::Angle(360 - clockwise)),
        }
    }
}

/// What a display matrix that asks for `matrix` does to the picture, in words, such as
/// "turned by 90 degrees clockwise"; `None` shows the picture as stored.
fn in_words(matrix: Option<DisplayMatrix>) -> String {
    match matrix {
        None => "shown as stored".to_owned(),
        Some(DisplayMatrix::Orientation(orientation)) => orientation.in_words().to_owned(),
        Some(DisplayMatrix::Angle(degrees)) => {
            format!("turned by {degrees} degrees counter-clockwise")
        }
        Some(DisplayMatrix::Distortion) => {
            "stretched, slanted or turned by a fraction of a degree off a quarter turn".to_owned()
        }
    }
}

/// The turn the pictures of a video ask for, held against each picture: every frame of a video
/// is turned alike. FFmpeg gives a decoded picture a display matrix for the container's display
/// matrix, which it copies into every picture, and one for a turn the picture states itself: a
/// display orientation message of H.264 or HEVC, or the orientation of an EXIF block of a PNG,
/// JPEG or WebP picture (`ff_decode_frame_props` in `libavcodec/decode.c`,
/// `ff_h2645_sei_to_frame` in `libavcodec/h2645_sei.c`). The H.264 decoder gives a picture the
/// message's matrix only when the picture carries the message, which an encoder writes before
/// each key picture, and the pictures after it keep the turn until the next one. Why:
/// `docs/adr/0432-a-turn-that-the-pictures-of-a-stream-state-is-applied.md`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Turns {
    /// What the pictures read so far ask for.
    asked: Asked,
    /// Whether the container's display matrix states the turn, which then holds for every
    /// picture.
    by_the_container: bool,
}

/// What the pictures of a video ask for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Asked {
    /// No picture is read yet, and the container states no display matrix.
    NotYet,
    /// The turn the pictures ask for, `None` for the picture as stored.
    Turn(Option<DisplayMatrix>),
}

impl Turns {
    /// The turns of a video whose container's display matrix asks for `container`, `None` where
    /// it states no matrix or one that shows the picture as stored.
    pub(crate) fn new(container: Option<DisplayMatrix>) -> Self {
        Self {
            asked: container.map_or(Asked::NotYet, |container| Asked::Turn(Some(container))),
            by_the_container: container.is_some(),
        }
    }

    /// What the video asks for once its first picture is read: the container's display matrix,
    /// or else the matrix of its first picture.
    pub(crate) fn asked(self) -> Option<DisplayMatrix> {
        match self.asked {
            Asked::NotYet => None,
            Asked::Turn(turn) => turn,
        }
    }

    /// Holds a picture whose display matrices ask for `matrices`, in the order FFmpeg gave them,
    /// against the pictures before it. `key` says whether it is a key picture, which starts a
    /// new sequence. The error says why seizurecheck cannot tell how the picture is shown.
    pub(crate) fn picture(
        &mut self,
        matrices: &[Option<DisplayMatrix>],
        key: bool,
    ) -> Result<(), String> {
        let here = matrices.first().copied();
        let two_ways = |first, other| {
            format!(
                "the file asks in two ways how to show the picture: {}, and {}. The container's \
                 display matrix and the stream's pictures disagree, and players differ on which \
                 they follow",
                in_words(first),
                in_words(other)
            )
        };
        if let Some(first) = here
            && let Some(&other) = matrices.iter().find(|&&matrix| matrix != first)
        {
            return Err(two_ways(first, other));
        }
        match (self.asked, here) {
            (Asked::NotYet, here) => {
                self.asked = Asked::Turn(here.flatten());
                Ok(())
            }
            (Asked::Turn(before), Some(now)) if now != before => Err(if self.by_the_container {
                two_ways(before, now)
            } else {
                format!(
                    "a picture asks for the picture to be {} after pictures that asked for it to \
                     be {}, and seizurecheck turns every frame of a video alike",
                    in_words(now),
                    in_words(before)
                )
            }),
            (Asked::Turn(before @ Some(_)), None) if key && !self.by_the_container => Err(format!(
                "a key picture states no turn after pictures that asked for the picture to be {}. \
                 A key picture ends the turn that the pictures before it stated, but the ffmpeg \
                 program keeps it, so seizurecheck cannot tell which picture is shown",
                in_words(before)
            )),
            _ => Ok(()),
        }
    }
}

impl Orientation {
    /// The orientation of a picture shown as stored.
    pub(crate) const AS_STORED: Self = Self {
        transposed: false,
        columns_reversed: false,
        rows_reversed: false,
    };

    /// What a player does to the stored picture, in the words of the `transpose`, `hflip` and
    /// `vflip` filters of FFmpeg that do it, such as "turned by 90 degrees clockwise".
    #[must_use]
    pub fn in_words(self) -> &'static str {
        match (self.transposed, self.columns_reversed, self.rows_reversed) {
            (false, false, false) => "shown as stored",
            (false, true, false) => "mirrored left to right",
            (false, false, true) => "mirrored top to bottom",
            (false, true, true) => "turned by 180 degrees",
            (true, false, false) => {
                "turned by 90 degrees counter-clockwise and mirrored top to bottom"
            }
            (true, false, true) => "turned by 90 degrees clockwise",
            (true, true, false) => "turned by 90 degrees counter-clockwise",
            (true, true, true) => "turned by 90 degrees clockwise and mirrored top to bottom",
        }
    }

    /// `frame` as a player shows it. Subsampled chroma is repeated to every pixel first, as the
    /// analysis repeats it (`docs/adr/0056-repeat-subsampled-chroma-samples.md`), so every
    /// pixel keeps the colour the analysis would read for it as stored, whatever the size and
    /// the subsampling. The field order stays the stored frame's, as FFmpeg's `transpose`,
    /// `hflip` and `vflip` filters keep it: the field presentation reads it before the turn, on
    /// the stored rows, and nothing reads it after.
    #[cfg(test)]
    pub(crate) fn show(self, frame: &Frame) -> Frame {
        let format = frame.format();
        self.show_square(frame, (format.width, format.height))
    }

    /// `frame` as a player shows it once its pixels are square, a picture of `square` = (width,
    /// height) before the turn, by repeating whole columns or rows
    /// (`docs/adr/0436-the-picture-is-stretched-to-square-pixels-by-repeating-whole-columns-or-rows.md`),
    /// and the turn and mirror then move those pixels without changing them.
    pub(crate) fn show_square(self, frame: &Frame, square: (u32, u32)) -> Frame {
        let format = *frame.format();
        let width = usize::try_from(format.width).expect("a frame's width fits in usize");
        let height = usize::try_from(format.height).expect("a frame's height fits in usize");
        let shown_format = self.shown_format(format, square);
        let shown = (
            usize::try_from(shown_format.width).expect("a shown width fits in usize"),
            usize::try_from(shown_format.height).expect("a shown height fits in usize"),
        );
        let square = (
            usize::try_from(square.0).expect("a square width fits in usize"),
            usize::try_from(square.1).expect("a square height fits in usize"),
        );
        let before = frame.stripe_lines();
        let columns = Stretched::new(square.0, width, before.map(|lines| lines.columns()));
        let rows = Stretched::new(square.1, height, before.map(|lines| lines.rows()));
        let stripe_lines = self.stripe_lines(&columns, &rows);
        let (columns, rows) = (columns.lines, rows.lines);
        // The column and row of the stored pixel shown at `x` and `y`.
        let stored = |x: usize, y: usize| {
            let (column, row) = if self.transposed { (y, x) } else { (x, y) };
            let column = if self.columns_reversed {
                square.0 - 1 - column
            } else {
                column
            };
            let row = if self.rows_reversed {
                square.1 - 1 - row
            } else {
                row
            };
            (columns[column], rows[row])
        };
        let pixels = match frame.pixels() {
            Pixels::PackedRgb(samples) => Pixels::PackedRgb(shown_plane(shown, 3, |x, y| {
                let (column, row) = stored(x, y);
                &samples[3 * (row * width + column)..][..3]
            })),
            Pixels::PlanarYCbCr {
                subsampling,
                y: luma,
                cb,
                cr,
            } => {
                let (horizontal, vertical) =
                    (subsampling.horizontal_shift(), subsampling.vertical_shift());
                let chroma_width = width.div_ceil(1 << horizontal);
                let chroma = |plane: &[u16]| {
                    shown_plane(shown, 1, |x, y| {
                        let (column, row) = stored(x, y);
                        let at = (row >> vertical) * chroma_width + (column >> horizontal);
                        &plane[at..=at]
                    })
                };
                Pixels::PlanarYCbCr {
                    subsampling: ChromaSubsampling::Cs444,
                    y: shown_plane(shown, 1, |x, y| {
                        let (column, row) = stored(x, y);
                        let at = row * width + column;
                        &luma[at..=at]
                    }),
                    cb: chroma(cb),
                    cr: chroma(cr),
                }
            }
            Pixels::PlanarYCbCr8 {
                subsampling,
                y: luma,
                cb,
                cr,
            } => {
                let (horizontal, vertical) =
                    (subsampling.horizontal_shift(), subsampling.vertical_shift());
                let chroma_width = width.div_ceil(1 << horizontal);
                let chroma = |plane: &[u8]| {
                    shown_plane(shown, 1, |x, y| {
                        let (column, row) = stored(x, y);
                        let at = (row >> vertical) * chroma_width + (column >> horizontal);
                        &plane[at..=at]
                    })
                };
                Pixels::PlanarYCbCr8 {
                    subsampling: ChromaSubsampling::Cs444,
                    y: shown_plane(shown, 1, |x, y| {
                        let (column, row) = stored(x, y);
                        let at = row * width + column;
                        &luma[at..=at]
                    }),
                    cb: chroma(cb),
                    cr: chroma(cr),
                }
            }
        };
        let shown = Frame::new(shown_format, frame.timestamp(), pixels)
            .expect("the samples of a valid frame, moved, make a valid frame");
        match stripe_lines {
            Some(lines) => shown
                .with_stripe_lines(Arc::new(lines))
                .expect("lines of the picture as shown fit it"),
            None => shown,
        }
    }

    /// The columns and rows of the picture as shown in which the pattern check reads it, when its
    /// pixels made square have `columns` and `rows` before the turn. `None` where it reads the picture
    /// as it is.
    fn stripe_lines(self, columns: &Stretched, rows: &Stretched) -> Option<StripeLines> {
        if columns.for_stripes.is_none() && rows.for_stripes.is_none() {
            return None;
        }
        let turned = |lines: &Stretched, is_reversed: bool| {
            let last = lines.lines.len() - 1;
            let turn = |line: usize| if is_reversed { last - line } else { line };
            (0..lines.lines.len())
                .map(|line| {
                    let line = turn(line);
                    let read = lines.for_stripes.as_ref().map_or(line, |read| read[line]);
                    turn(read)
                })
                .collect()
        };
        let columns = turned(columns, self.columns_reversed);
        let rows = turned(rows, self.rows_reversed);
        Some(if self.transposed {
            StripeLines::new(rows, columns)
        } else {
            StripeLines::new(columns, rows)
        })
    }

    /// The format of a frame of `format` as a player shows it, whose pixels made square give a
    /// picture of `square` = (width, height) before the turn.
    pub(crate) fn shown_format(
        self,
        format: FrameFormat,
        (width, height): (u32, u32),
    ) -> FrameFormat {
        if self.transposed {
            FrameFormat {
                width: height,
                height: width,
                ..format
            }
        } else {
            FrameFormat {
                width,
                height,
                ..format
            }
        }
    }
}

/// Whether a display matrix moves every pixel onto one other pixel: of the entries 0, 1, 3 and 4,
/// in 16.16 fixed point, one in each row and in each column is 1 or -1 and the others are 0, and
/// the entries 2, 5 and 8, in 2.30 fixed point, are 0, 0 and 1, as ISO/IEC 14496-12 requires of
/// them. The `ffmpeg` program writes exactly these for a turn by a multiple of 90 degrees and for
/// a mirror, and so do phones. The entries 6 and 7 only move the picture on the screen.
fn moves_whole_pixels(matrix: &[i32; 9]) -> bool {
    const ONE: i32 = 1 << 16;
    let unit = |entry: i32| entry == ONE || entry == -ONE;
    let plane = matrix[2] == 0 && matrix[5] == 0 && matrix[8] == 1 << 30;
    let [a, b, _, c, d, ..] = *matrix;
    plane && ((unit(a) && b == 0 && c == 0 && unit(d)) || (a == 0 && unit(b) && unit(c) && d == 0))
}

/// The samples of a plane of `(width, height)` pixels, `components` samples each, where
/// `sample` gives the samples of the pixel in a column and a row.
fn shown_plane<'a, T: Copy + 'a>(
    (width, height): (usize, usize),
    components: usize,
    sample: impl Fn(usize, usize) -> &'a [T],
) -> Vec<T> {
    let mut plane = Vec::with_capacity(width * height * components);
    for y in 0..height {
        for x in 0..width {
            plane.extend_from_slice(sample(x, y));
        }
    }
    plane
}

#[cfg(test)]
mod tests {
    use super::{DisplayMatrix, Orientation, Turns};
    use seizurecheck_core::colour::{ColourDescription, Matrix, Primaries, Range, Transfer};
    use seizurecheck_core::frame::{
        BitDepth, ChromaSubsampling, FieldOrder, Frame, FrameFormat, Pixels, TimeBase, Timestamp,
    };

    /// 1 in 16.16 fixed point.
    const ONE: i32 = 1 << 16;

    /// A display matrix of FFmpeg with entries 0, 1, 3 and 4 given, in 16.16 fixed point.
    fn matrix([a, b, c, d]: [i32; 4]) -> [i32; 9] {
        [a, b, 0, c, d, 0, 0, 0, 1 << 30]
    }

    /// A matrix that turns by a quarter turn either way and moves the picture on the screen by
    /// whole pixels or by a fraction of one, across or down. Phones write the turn with the
    /// picture's width or height as such an offset.
    #[test]
    fn an_offset_on_the_screen_leaves_the_turn() {
        let clockwise = Some(DisplayMatrix::Orientation(Orientation {
            transposed: true,
            columns_reversed: false,
            rows_reversed: true,
        }));
        let counter_clockwise = Some(DisplayMatrix::Orientation(Orientation {
            transposed: true,
            columns_reversed: true,
            rows_reversed: false,
        }));
        for (angle, entries, expected) in [
            (
                -90,
                [0, ONE, 0, -ONE, 0, 0, 1080 * ONE, 0, 1 << 30],
                clockwise,
            ),
            (-90, [0, ONE, 0, -ONE, 0, 0, ONE / 2, 0, 1 << 30], clockwise),
            (
                90,
                [0, -ONE, 0, ONE, 0, 0, 0, 1920 * ONE, 1 << 30],
                counter_clockwise,
            ),
            (
                90,
                [0, -ONE, 0, ONE, 0, 0, 0, ONE / 2, 1 << 30],
                counter_clockwise,
            ),
        ] {
            assert_eq!(DisplayMatrix::of(angle, &entries), expected, "{entries:?}");
        }
    }

    /// The matrices the `ffmpeg` program 8.1.3 writes for `-display_rotation` and
    /// `-display_hflip`, as `ffprobe` printed them, with the angle `av_display_rotation_get`
    /// gives for each.
    #[test]
    fn each_matrix_the_ffmpeg_program_writes_is_read_as_the_program_shows_it() {
        let orientation = |transposed, columns_reversed, rows_reversed| {
            Some(DisplayMatrix::Orientation(Orientation {
                transposed,
                columns_reversed,
                rows_reversed,
            }))
        };
        for (what, angle, entries, expected) in [
            ("as stored", 0, [ONE, 0, 0, ONE], None),
            (
                "-display_hflip",
                -180,
                [-ONE, 0, 0, ONE],
                orientation(false, true, false),
            ),
            (
                "-display_rotation 90",
                90,
                [0, -ONE, ONE, 0],
                orientation(true, true, false),
            ),
            (
                "rotation 90 and hflip",
                90,
                [0, -ONE, -ONE, 0],
                orientation(true, true, true),
            ),
            (
                "-display_rotation 180",
                -180,
                [-ONE, 0, 0, -ONE],
                orientation(false, true, true),
            ),
            (
                "rotation 180 and hflip",
                0,
                [ONE, 0, 0, -ONE],
                orientation(false, false, true),
            ),
            (
                "-display_rotation 270",
                -90,
                [0, ONE, -ONE, 0],
                orientation(true, false, true),
            ),
            (
                "rotation 270 and hflip",
                -90,
                [0, ONE, ONE, 0],
                orientation(true, false, false),
            ),
            (
                "-display_rotation 45",
                45,
                [46_340, -46_340, 46_340, 46_340],
                Some(DisplayMatrix::Angle(45)),
            ),
            (
                "-display_rotation -45",
                -45,
                [46_340, 46_340, -46_340, 46_340],
                Some(DisplayMatrix::Angle(315)),
            ),
        ] {
            assert_eq!(
                DisplayMatrix::of(angle, &matrix(entries)),
                expected,
                "{what}"
            );
        }
    }

    /// A matrix that turns by a multiple of 90 degrees once its angle is rounded, but also
    /// stretches, slants or turns by a fraction of a degree, with the angle
    /// `av_display_rotation_get` gives for it.
    #[test]
    fn a_matrix_that_does_more_than_move_whole_pixels_is_a_distortion() {
        for (what, angle, entries) in [
            (
                "-display_rotation 89.6, as ffprobe printed it",
                90,
                [457, -65_534, 65_534, 457],
            ),
            ("twice the size", 0, [2 * ONE, 0, 0, 2 * ONE]),
            ("half the width", 0, [ONE / 2, 0, 0, ONE]),
            ("slanted", 0, [ONE, 0, ONE / 2, ONE]),
            (
                "a quarter turn at twice the size",
                90,
                [0, -2 * ONE, 2 * ONE, 0],
            ),
            ("the lowest number", -180, [i32::MIN, 0, 0, ONE]),
        ] {
            assert_eq!(
                DisplayMatrix::of(angle, &matrix(entries)),
                Some(DisplayMatrix::Distortion),
                "{what}"
            );
        }
        for (what, entry, value) in [
            ("a perspective across", 2, 1),
            ("a perspective down", 5, 1),
            ("twice the size by w", 8, 1 << 29),
        ] {
            let mut entries = matrix([ONE, 0, 0, ONE]);
            entries[entry] = value;
            assert_eq!(
                DisplayMatrix::of(0, &entries),
                Some(DisplayMatrix::Distortion),
                "{what}"
            );
        }
    }

    /// A frame of 3 by 2 pixels in full-range BT.709 with `pixels`.
    fn frame(pixels: Pixels) -> Frame {
        let colour = match pixels {
            Pixels::PackedRgb(_) => Matrix::Identity,
            Pixels::PlanarYCbCr { .. } | Pixels::PlanarYCbCr8 { .. } => Matrix::Bt709,
        };
        Frame::new(
            FrameFormat {
                width: 3,
                height: 2,
                bit_depth: BitDepth::new(8).expect("8 bits"),
                colour: ColourDescription {
                    primaries: Primaries::Bt709,
                    transfer: Transfer::SdrVideo,
                    matrix: colour,
                    range: Range::Full,
                },
                field_order: FieldOrder::Progressive,
            },
            Timestamp {
                pts: 7,
                time_base: TimeBase::new(1, 25).expect("a time base"),
            },
            pixels,
        )
        .expect("a valid frame")
    }

    /// Luma 1 2 3 over 4 5 6, with one chroma sample per 2 by 2 pixels, the last column on its
    /// own: Cb 10 and 11, Cr 20 and 21.
    fn yuv420() -> Frame {
        frame(Pixels::PlanarYCbCr {
            subsampling: ChromaSubsampling::Cs420,
            y: vec![1, 2, 3, 4, 5, 6],
            cb: vec![10, 11],
            cr: vec![20, 21],
        })
    }

    #[test]
    fn a_turn_by_90_degrees_counter_clockwise_shows_the_last_column_on_top() {
        let shown = Orientation {
            transposed: true,
            columns_reversed: true,
            rows_reversed: false,
        }
        .show(&yuv420());

        assert_eq!((shown.format().width, shown.format().height), (2, 3));
        assert_eq!(shown.timestamp(), yuv420().timestamp());
        assert_eq!(
            shown.pixels(),
            &Pixels::PlanarYCbCr {
                subsampling: ChromaSubsampling::Cs444,
                y: vec![3, 6, 2, 5, 1, 4],
                cb: vec![11, 11, 10, 10, 10, 10],
                cr: vec![21, 21, 20, 20, 20, 20],
            }
        );
    }

    #[test]
    fn a_turn_by_90_degrees_clockwise_shows_the_last_row_on_the_left() {
        let shown = Orientation {
            transposed: true,
            columns_reversed: false,
            rows_reversed: true,
        }
        .show(&yuv420());

        assert_eq!((shown.format().width, shown.format().height), (2, 3));
        assert_eq!(
            shown.pixels(),
            &Pixels::PlanarYCbCr {
                subsampling: ChromaSubsampling::Cs444,
                y: vec![4, 1, 5, 2, 6, 3],
                cb: vec![10, 10, 10, 10, 11, 11],
                cr: vec![20, 20, 20, 20, 21, 21],
            }
        );
    }

    /// The pattern check reads the stretched picture with evenly spaced lines, turned as the picture
    /// is.
    #[test]
    fn the_picture_for_the_pattern_check_is_turned_with_the_picture() {
        // The stored column and row under the centre of each one of 12 by 9.
        const COLUMNS: [u16; 12] = [0, 1, 1, 2, 3, 3, 4, 5, 5, 6, 7, 7];
        const ROWS: [u16; 9] = [0, 1, 1, 2, 3, 3, 4, 5, 5];
        let mut stored = *yuv420().format();
        (stored.width, stored.height) = (8, 6);
        let luma: Vec<u16> = (0..6)
            .flat_map(|row| (0..8).map(move |column| 10 * row + column))
            .collect();
        let pixels = Pixels::PlanarYCbCr {
            subsampling: ChromaSubsampling::Cs444,
            y: luma,
            cb: vec![128; 48],
            cr: vec![128; 48],
        };
        let stored = Frame::new(stored, yuv420().timestamp(), pixels).expect("a valid frame");

        for number in 0..8 {
            let orientation = Orientation {
                transposed: number & 1 != 0,
                columns_reversed: number & 2 != 0,
                rows_reversed: number & 4 != 0,
            };
            let shown = orientation.show_square(&stored, (12, 9));
            let width = usize::try_from(shown.format().width).expect("a small width");
            let Pixels::PlanarYCbCr { y: luma, .. } = shown.pixels() else {
                panic!("the pixels keep their kind");
            };
            let lines = shown.stripe_lines().expect("the picture is stretched");
            let read: Vec<u16> = lines
                .rows()
                .iter()
                .flat_map(|row| {
                    lines
                        .columns()
                        .iter()
                        .map(move |column| row * width + column)
                })
                .map(|at| luma[at])
                .collect();

            let (mut columns, mut rows) = (COLUMNS.to_vec(), ROWS.to_vec());
            if orientation.columns_reversed {
                columns.reverse();
            }
            if orientation.rows_reversed {
                rows.reverse();
            }
            let expected: Vec<u16> = if orientation.transposed {
                columns
                    .iter()
                    .flat_map(|column| rows.iter().map(move |row| 10 * row + column))
                    .collect()
            } else {
                rows.iter()
                    .flat_map(|row| columns.iter().map(move |column| 10 * row + column))
                    .collect()
            };
            assert_eq!(read, expected, "{orientation:?}");
        }
        assert_eq!(Orientation::AS_STORED.show(&stored).stripe_lines(), None);
    }

    #[test]
    fn a_mirror_keeps_the_size_and_reverses_the_rows_or_the_columns() {
        let rgb = frame(Pixels::PackedRgb((1..=18).collect()));
        let mirrored = |columns_reversed, rows_reversed| {
            Orientation {
                transposed: false,
                columns_reversed,
                rows_reversed,
            }
            .show(&rgb)
        };

        let left_to_right = mirrored(true, false);
        assert_eq!(
            (left_to_right.format().width, left_to_right.format().height),
            (3, 2)
        );
        assert_eq!(
            left_to_right.pixels(),
            &Pixels::PackedRgb(vec![
                7, 8, 9, 4, 5, 6, 1, 2, 3, 16, 17, 18, 13, 14, 15, 10, 11, 12
            ])
        );
        assert_eq!(
            mirrored(false, true).pixels(),
            &Pixels::PackedRgb(vec![
                10, 11, 12, 13, 14, 15, 16, 17, 18, 1, 2, 3, 4, 5, 6, 7, 8, 9
            ])
        );
        assert_eq!(
            mirrored(true, true).pixels(),
            &Pixels::PackedRgb(vec![
                16, 17, 18, 13, 14, 15, 10, 11, 12, 7, 8, 9, 4, 5, 6, 1, 2, 3
            ])
        );
    }

    #[test]
    fn chroma_of_one_sample_per_two_pixels_of_a_row_is_repeated_before_the_turn() {
        let yuv422 = frame(Pixels::PlanarYCbCr {
            subsampling: ChromaSubsampling::Cs422,
            y: vec![1, 2, 3, 4, 5, 6],
            cb: vec![10, 11, 12, 13],
            cr: vec![20, 21, 22, 23],
        });

        let shown = Orientation {
            transposed: true,
            columns_reversed: false,
            rows_reversed: false,
        }
        .show(&yuv422);

        assert_eq!(
            shown.pixels(),
            &Pixels::PlanarYCbCr {
                subsampling: ChromaSubsampling::Cs444,
                y: vec![1, 4, 2, 5, 3, 6],
                cb: vec![10, 12, 10, 12, 11, 13],
                cr: vec![20, 22, 20, 22, 21, 23],
            }
        );
    }

    /// A quarter turn counter-clockwise.
    const QUARTER: Option<DisplayMatrix> = Some(DisplayMatrix::Orientation(Orientation {
        transposed: true,
        columns_reversed: true,
        rows_reversed: false,
    }));

    /// The H.264 decoder gives the turn of a display orientation message to the key picture
    /// that carries it, and the pictures after it keep it, but a key picture without one ends
    /// it. A picture that states another turn is refused wherever it is.
    #[test]
    fn a_turn_the_pictures_state_lasts_until_a_key_picture_without_one() {
        let mut turns = Turns::new(None);
        assert_eq!(turns.picture(&[QUARTER], true), Ok(()));
        assert_eq!(turns.picture(&[], false), Ok(()));
        assert_eq!(turns.picture(&[QUARTER], false), Ok(()));
        assert_eq!(turns.asked(), QUARTER);
        assert_eq!(
            turns.picture(&[], true),
            Err(
                "a key picture states no turn after pictures that asked for the picture to be \
                 turned by 90 degrees counter-clockwise. A key picture ends the turn that the \
                 pictures before it stated, but the ffmpeg program keeps it, so seizurecheck \
                 cannot tell which picture is shown"
                    .to_owned()
            )
        );
        let mut turns = Turns::new(None);
        assert_eq!(turns.picture(&[], true), Ok(()));
        assert_eq!(turns.picture(&[None], true), Ok(()));
        assert_eq!(
            turns.picture(&[Some(DisplayMatrix::Angle(45))], false),
            Err(
                "a picture asks for the picture to be turned by 45 degrees counter-clockwise \
                 after pictures that asked for it to be shown as stored, and seizurecheck turns \
                 every frame of a video alike"
                    .to_owned()
            )
        );
    }

    /// A turn the container's display matrix states holds for every picture, also where
    /// FFmpeg gives a picture no copy of the matrix, and a picture that states another one is
    /// refused.
    #[test]
    fn a_turn_the_container_states_holds_for_every_picture() {
        let mut turns = Turns::new(QUARTER);
        assert_eq!(turns.asked(), QUARTER);
        assert_eq!(turns.picture(&[], true), Ok(()));
        assert_eq!(turns.picture(&[QUARTER, QUARTER], true), Ok(()));
        assert_eq!(turns.asked(), QUARTER);
        let distortion = "the file asks in two ways how to show the picture: turned by 90 \
                          degrees counter-clockwise, and stretched, slanted or turned by a \
                          fraction of a degree off a quarter turn. The container's display \
                          matrix and the stream's pictures disagree, and players differ on \
                          which they follow";
        assert_eq!(
            turns.picture(&[Some(DisplayMatrix::Distortion)], false),
            Err(distortion.to_owned())
        );
        assert_eq!(
            Turns::new(QUARTER).picture(&[QUARTER, Some(DisplayMatrix::Distortion)], true),
            Err(distortion.to_owned())
        );
    }
}
