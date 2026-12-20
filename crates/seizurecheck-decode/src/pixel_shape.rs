//! The picture with the pixel shape the file states made square, as a player stretches it. The
//! analysis gets the picture as shown, because the windows of the flash rules and the band of
//! the pattern rules depend on the shape the viewer sees. Whole columns or rows are repeated, so
//! that no sample changes, see
//! `docs/adr/0436-the-picture-is-stretched-to-square-pixels-by-repeating-whole-columns-or-rows.md`.

use crate::Rational;

/// The most a pixel shape may stretch the picture, in either direction. A file that states a
/// shape further from square gets no verdict, so that a wrong shape in a header cannot make the
/// analysis hold a picture many times the size of the stored one.
pub const MOST_STRETCH: u32 = 4;

/// The width and the height in square pixels of a stored picture of `width` x `height` pixels
/// whose pixels have `shape`, the width of a pixel over its height. Wider pixels make the picture
/// wider and narrower ones make it taller, rounded half up, so that every stored pixel is shown
/// at least once. A shape further from square than [`MOST_STRETCH`], or none, leaves the size as
/// stored.
#[must_use]
pub fn square_size(shape: Option<Rational>, width: u32, height: u32) -> (u32, u32) {
    let Some(shape) = shape.filter(|&shape| within_reach(shape)) else {
        return (width, height);
    };
    let (wide, high) = (u64::from(shape.numerator), u64::from(shape.denominator));
    // `length * longer / shorter` rounded half up; at most `MOST_STRETCH` times a `u32` and
    // half a pixel, so the result fits.
    let stretched = |length: u32, longer: u64, shorter: u64| {
        u32::try_from((2 * u64::from(length) * longer + shorter) / (2 * shorter))
            .unwrap_or(u32::MAX)
    };
    if wide > high {
        (stretched(width, wide, high), height)
    } else {
        (width, stretched(height, high, wide))
    }
}

/// Whether `shape` stretches the picture by at most [`MOST_STRETCH`] times.
#[must_use]
pub fn within_reach(shape: Rational) -> bool {
    let (wide, high) = (u64::from(shape.numerator), u64::from(shape.denominator));
    let most = u64::from(MOST_STRETCH);
    wide <= most * high && high <= most * wide
}

/// The stored column or row shown at `shown` of `shown_length`, of a stored length of
/// `stored_length`: the one under the centre of the shown pixel. Where the lengths are equal it
/// is `shown`.
pub(crate) fn stored_at(shown: usize, shown_length: usize, stored_length: usize) -> usize {
    if shown_length == stored_length {
        return shown;
    }
    let wide = |length: usize| u64::try_from(length).expect("a frame's side fits in 64 bits");
    // Sides of frames are far below 2^31, so the product fits in 64 bits.
    let at = ((2 * wide(shown) + 1) * wide(stored_length)) / (2 * wide(shown_length));
    usize::try_from(at).expect("a column or row of a stored frame fits in usize")
}

#[cfg(test)]
mod tests {
    use super::{square_size, stored_at};
    use crate::Rational;

    fn shape(numerator: u32, denominator: u32) -> Rational {
        Rational {
            numerator,
            denominator,
        }
    }

    #[test]
    fn wider_pixels_widen_the_picture_and_narrower_ones_heighten_it() {
        // HDV and XDCAM HD, DVCPRO HD, an SD picture of 4:3 and an anamorphic SD picture.
        assert_eq!(square_size(Some(shape(4, 3)), 1440, 1080), (1920, 1080));
        assert_eq!(square_size(Some(shape(3, 2)), 1280, 1080), (1920, 1080));
        assert_eq!(square_size(Some(shape(10, 11)), 720, 480), (720, 528));
        assert_eq!(square_size(Some(shape(64, 45)), 720, 576), (1024, 576));
        // 16 x 4 / 3 = 21.33 rounds to 21; 8 x 11 / 10 = 8.8 rounds to 9.
        assert_eq!(square_size(Some(shape(4, 3)), 16, 8), (21, 8));
        assert_eq!(square_size(Some(shape(10, 11)), 16, 8), (16, 9));
    }

    #[test]
    fn square_unknown_and_far_shapes_leave_the_size_as_stored() {
        assert_eq!(square_size(None, 720, 480), (720, 480));
        assert_eq!(square_size(Some(shape(2835, 2835)), 720, 480), (720, 480));
        assert_eq!(square_size(Some(shape(4, 1)), 100, 100), (400, 100));
        assert_eq!(square_size(Some(shape(1, 4)), 100, 100), (100, 400));
        assert_eq!(square_size(Some(shape(5, 1)), 100, 100), (100, 100));
        assert_eq!(square_size(Some(shape(1, 5)), 100, 100), (100, 100));
    }

    #[test]
    fn every_stored_column_is_shown_and_none_is_left_out() {
        // 6 stored columns shown as 8: the second and the fifth are repeated.
        let columns: Vec<usize> = (0..8).map(|x| stored_at(x, 8, 6)).collect();
        assert_eq!(columns, [0, 1, 1, 2, 3, 4, 4, 5]);
        // HDV: the middle one of every three stored columns of 1440 is repeated, so stripes 3
        // pixels a pair are shown 4 pixels a pair.
        let columns: Vec<usize> = (0..8).map(|x| stored_at(x, 1920, 1440)).collect();
        assert_eq!(columns, [0, 1, 1, 2, 3, 4, 4, 5]);
        for (shown, stored) in [(1920, 1440), (528, 480), (21, 16), (9, 8)] {
            let mut seen: Vec<usize> = (0..shown).map(|x| stored_at(x, shown, stored)).collect();
            seen.dedup();
            assert_eq!(
                seen,
                (0..stored).collect::<Vec<_>>(),
                "{stored} shown as {shown}"
            );
        }
    }
}
