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

/// The stored line, a column or a row, that each of `shown` lines of a picture shows, of `stored`
/// ones. Every stored line is shown in its order, each as many times as the others or once more.
///
/// The lines shown once more are chosen so that an area keeps its share of the picture also when it
/// lies in single lines, as every second one. Of the lines at the same place in groups of 2, of 3 and
/// so on up to 8, about the same share is shown once more as of all lines. The pattern check reads the
/// lines of [`evenly_spaced_lines`]. Why:
/// `docs/adr/0612-repeated-rows-and-columns-keep-the-share-of-single-lines.md`.
///
/// # Panics
///
/// If `shown` is less than `stored`, or `stored` is 0.
pub(crate) fn stored_lines(shown: usize, stored: usize) -> Vec<usize> {
    /// How much each size of the groups counts in the choice, from 1, where all lines are one group.
    /// All lines together count most, so that a line stays within about a line of its place.
    const WEIGHTS: [i64; 8] = [16, 1, 1, 1, 1, 1, 1, 1];

    assert!(shown >= stored, "{stored} lines do not fit in {shown}");
    let each = shown / stored;
    let mut left = shown % stored;
    let signed = |lines: usize| i64::try_from(lines).expect("a side of a frame fits in 63 bits");
    let (part, whole) = (signed(left), signed(stored));
    // How far each group is behind its share of the lines shown once more, in parts of a line of
    // which `whole` make one.
    let mut behind = [[0_i64; WEIGHTS.len()]; WEIGHTS.len()];
    let mut lines = Vec::with_capacity(shown);
    for line in 0..stored {
        let mut more_than_half_a_line = 0;
        for (index, weight) in WEIGHTS.iter().enumerate() {
            let group = &mut behind[index][line % (index + 1)];
            *group += part;
            more_than_half_a_line += weight * (2 * *group - whole);
        }
        let once_more = left > 0 && (more_than_half_a_line > 0 || left == stored - line);
        if once_more {
            left -= 1;
            for (index, groups) in behind.iter_mut().enumerate() {
                groups[line % (index + 1)] -= whole;
            }
        }
        lines.extend(std::iter::repeat_n(line, each + usize::from(once_more)));
    }
    lines
}

/// The stored line that each of `shown` lines shows when each shows the one under its centre. Fine
/// stripes stay as regular as whole lines allow, also those that slant, so the pattern check reads the
/// picture in these lines.
fn evenly_spaced_lines(shown: usize, stored: usize) -> impl Iterator<Item = usize> {
    (0..shown).map(move |line| (2 * line + 1) * stored / (2 * shown))
}

/// The columns or the rows of a picture stretched from `stored` ones.
pub(crate) struct Stretched {
    /// The stored line each line shows, see [`stored_lines`].
    pub(crate) lines: Vec<usize>,
    /// For each line of the picture the pattern check reads, the line that shows it. `None` where that
    /// picture has the same lines.
    pub(crate) for_stripes: Option<Vec<usize>>,
}

impl Stretched {
    /// `shown` lines from `stored` ones. Where these were stretched before, `before` has the line
    /// among them for each line of the picture the pattern check reads.
    pub(crate) fn new(shown: usize, stored: usize, before: Option<&[usize]>) -> Self {
        let lines = stored_lines(shown, stored);
        let wanted = |line| before.map_or(line, |before| before[line]);
        let is_same = evenly_spaced_lines(shown, stored)
            .zip(&lines)
            .all(|(line, &is_shown)| wanted(line) == is_shown);
        let for_stripes = (!is_same).then(|| {
            evenly_spaced_lines(shown, stored)
                .map(|line| lines.partition_point(|&is_shown| is_shown < wanted(line)))
                .collect()
        });
        Self { lines, for_stripes }
    }
}

#[cfg(test)]
mod tests {
    use super::{Stretched, evenly_spaced_lines, square_size, stored_lines};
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

    /// The sizes of common pictures and those they are shown at: anamorphic video, and a video whose
    /// picture grows.
    const SIZES: [(usize, usize); 17] = [
        (1440, 1920),
        (1280, 1920),
        (960, 1280),
        (720, 1024),
        (720, 768),
        (480, 528),
        (720, 853),
        (360, 480),
        (360, 720),
        (360, 1080),
        (480, 720),
        (480, 1080),
        (540, 720),
        (576, 1080),
        (720, 1080),
        (1080, 1440),
        (480, 540),
    ];

    #[test]
    fn every_stored_line_is_shown_near_its_place() {
        assert_eq!(stored_lines(3, 3), [0, 1, 2]);
        assert_eq!(stored_lines(6, 3), [0, 0, 1, 1, 2, 2]);
        assert_eq!(stored_lines(8, 6), [0, 1, 1, 2, 3, 4, 4, 5]);
        // The second, third, sixth and seventh of every eight: two even ones and two odd ones.
        assert_eq!(stored_lines(12, 8), [0, 1, 1, 2, 2, 3, 4, 5, 5, 6, 6, 7]);
        for (stored, shown) in SIZES {
            let lines = stored_lines(shown, stored);
            assert_eq!(lines.len(), shown, "{stored} shown as {shown}");
            let mut seen = lines.clone();
            seen.dedup();
            assert_eq!(
                seen,
                (0..stored).collect::<Vec<_>>(),
                "{stored} shown as {shown}"
            );
            for line in 0..stored {
                let start = lines.partition_point(|&at| at < line);
                let distance = (start * stored).abs_diff(line * shown);
                assert!(
                    distance < stored,
                    "line {line} of {stored} is shown at {start} of {shown}"
                );
            }
        }
    }

    #[test]
    fn the_pattern_check_reads_evenly_spaced_lines() {
        // The stored lines 0 1 1 2 3 3 4 5 5 6 7 7, each where it is shown first.
        let once = Stretched::new(12, 8, None);
        assert_eq!(once.lines, [0, 1, 1, 2, 2, 3, 4, 5, 5, 6, 6, 7]);
        assert_eq!(
            once.for_stripes.as_deref(),
            Some(&[0, 1, 1, 3, 5, 5, 6, 7, 7, 9, 11, 11][..])
        );
        // Every line twice, and a picture that is not stretched, have the same lines for both.
        assert_eq!(Stretched::new(16, 8, None).for_stripes, None);
        assert_eq!(Stretched::new(8, 8, None).for_stripes, None);
    }

    /// A picture enlarged to the largest one of its video is stretched once more when its pixels are
    /// made square.
    #[test]
    fn a_picture_stretched_twice_keeps_the_even_lines_of_both() {
        for (stored, enlarged, shown) in [(480, 720, 1080), (720, 1080, 1440), (8, 12, 24)] {
            let first = Stretched::new(enlarged, stored, None);
            let second = Stretched::new(shown, enlarged, first.for_stripes.as_deref());
            let read: Vec<usize> = second
                .for_stripes
                .expect("the lines differ")
                .iter()
                .map(|&line| first.lines[second.lines[line]])
                .collect();
            let once: Vec<usize> = evenly_spaced_lines(enlarged, stored).collect();
            let twice: Vec<usize> = evenly_spaced_lines(shown, enlarged)
                .map(|line| once[line])
                .collect();
            assert_eq!(
                read, twice,
                "{stored} shown as {enlarged} and then as {shown}"
            );
        }
    }

    /// With each second line of 720 shown twice in 1080, the lines between them would have a third of
    /// the picture and not half.
    #[test]
    fn single_lines_at_any_distance_up_to_8_keep_their_share_of_the_picture() {
        for (stored, shown) in SIZES {
            let lines = stored_lines(shown, stored);
            // One line of every eight is shown twice in 540 lines of 480, so every eighth line has to
            // be the exception more often.
            let most_percent = if (stored, shown) == (480, 540) { 9 } else { 4 };
            for distance in 2..=8 {
                for first in 0..distance {
                    let of_stored = (0..stored).filter(|line| line % distance == first).count();
                    let of_shown = lines
                        .iter()
                        .filter(|&line| line % distance == first)
                        .count();
                    let difference = (of_shown * stored).abs_diff(of_stored * shown);
                    assert!(
                        100 * difference <= most_percent * of_stored * shown,
                        "of {shown} lines {of_shown} show one of the {of_stored} lines of {stored} \
                         that are every {distance}th from {first}"
                    );
                }
            }
        }
    }
}
