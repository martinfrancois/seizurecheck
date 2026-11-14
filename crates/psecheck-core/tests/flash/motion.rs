//! Motion is no flash, and a flash on moving content counts for what it
//! covers. The motion test drops the transitions of balanced motion, see
//! `docs/adr/0140-balanced-motion-is-not-counted.md`, and the join gives a
//! pixel the transition of the flashing patch it moved with, see
//! `docs/adr/0141-a-flashing-patch-takes-the-pixels-that-moved-with-it.md`.
//!
//! The scenes are 480 by 270 pixels at 30 frames per second, a quarter of
//! 1920 by 1080 on each side. At this size the motion box has a side of 32
//! pixels.

use psecheck_core::analysis::{Analysis, Limit, Verdict};
use psecheck_core::colour::{ColourDescription, Matrix, Primaries, Range, Transfer};
use psecheck_core::frame::{BitDepth, FieldOrder, Frame, FrameFormat, Pixels, TimeBase, Timestamp};
use psecheck_core::rule_set::{NHK_JBA_2020, RULE_SETS, RuleSet, RuleSetId, TRACE_2024};
use psecheck_core::viewing_condition::ViewingCondition;

use crate::support::{self, BROADCAST, BroadcastVerdicts, Fail, GREY, Pass, RED, grey, noise};

const WIDTH: u32 = 480;
const HEIGHT: u32 = 270;

/// 0.2 cd/m2.
const DARK: [u16; 3] = [16, 16, 16];
/// 167 cd/m2.
const BRIGHT: [u16; 3] = [235, 235, 235];

/// The verdicts of the six rule sets, in the order of `RULE_SETS`: ITU-R
/// BT.1702-3, Ofcom, WCAG 2.3.1, ISO 9241-391, the Trace Center 2024
/// proposal and the NHK/JBA guideline.
type SixVerdicts = [Verdict; 6];

const SIX_PASS: SixVerdicts = [Pass; 6];
const SIX_FAIL: SixVerdicts = [Fail; 6];

/// A scene: the colour of the pixel at a column and a row of a frame.
struct Scene<F> {
    width: u32,
    height: u32,
    frames: u64,
    colour: F,
}

impl<F: Fn(u64, u32, u32) -> [u16; 3]> Scene<F> {
    /// A scene of 480 by 270 pixels.
    fn of(frames: u64, colour: F) -> Self {
        Self {
            width: WIDTH,
            height: HEIGHT,
            frames,
            colour,
        }
    }

    fn analyse(&self, rule_sets: &[RuleSet]) -> Analysis {
        let format = FrameFormat {
            width: self.width,
            height: self.height,
            bit_depth: BitDepth::new(8).expect("8 bits"),
            colour: ColourDescription {
                primaries: Primaries::Bt709,
                transfer: Transfer::Srgb,
                matrix: Matrix::Identity,
                range: Range::Full,
            },
            field_order: FieldOrder::Progressive,
        };
        let time_base = TimeBase::new(1, 30).expect("a time base");
        let frames = (0..self.frames).map(|frame| {
            let samples = (0..self.height)
                .flat_map(|row| (0..self.width).map(move |column| (column, row)))
                .flat_map(|(column, row)| (self.colour)(frame, column, row))
                .collect();
            let timestamp = Timestamp {
                pts: i64::try_from(frame).expect("a small frame number"),
                time_base,
            };
            Frame::new(format, timestamp, Pixels::PackedRgb(samples)).expect("a valid frame")
        });
        support::analyse_frames(ViewingCondition::Default, frames, rule_sets)
    }

    /// The verdicts of `rule_sets`, analysed together and each on its own.
    /// Both must give the same result, or the stages they share are wrong.
    fn verdicts_of<const N: usize>(&self, rule_sets: &[RuleSet; N]) -> [Verdict; N] {
        let together = self.analyse(rule_sets);
        for (rule_set, shared) in rule_sets.iter().zip(&together.results) {
            let alone = self.analyse(&[*rule_set]);
            assert_eq!(
                &alone.results[0], shared,
                "{} gives another result on its own than together with the other rule sets",
                rule_set.standard
            );
        }
        core::array::from_fn(|index| together.results[index].verdict)
    }

    fn verdicts(&self) -> SixVerdicts {
        self.verdicts_of(&RULE_SETS)
    }

    fn broadcast_verdicts(&self) -> BroadcastVerdicts {
        self.verdicts_of(&BROADCAST)
    }
}

/// A texture of squares of `side` pixels, each dark or bright by one bit of
/// noise.
fn blocks(side: u32) -> impl Fn(u64, u32) -> bool {
    move |x, row| noise(u64::from(row / side), x / u64::from(side))
}

/// Vertical stripes with `period` pixels from one bright stripe to the next.
fn stripes(period: u64) -> impl Fn(u64, u32) -> bool {
    move |x, _| x % period < period / 2
}

fn dark_or_bright(bright: bool) -> [u16; 3] {
    if bright { BRIGHT } else { DARK }
}

/// The verdicts on 45 frames of a camera that moves `speed` pixels a frame
/// to the right across `texture`.
fn pan(texture: impl Fn(u64, u32) -> bool, speed: u64) -> SixVerdicts {
    Scene::of(45, |frame, column, row| {
        dark_or_bright(texture(u64::from(column) + frame * speed, row))
    })
    .verdicts()
}

#[test]
fn a_pan_across_fine_texture_passes() {
    // Squares an eighth of the motion box wide. Where the picture shifts,
    // what a row of a box gains in brightness at one edge it loses at
    // another, so rising and falling transitions are in balance in every
    // box, and they cover half of it or less. The balance limit decides.
    // Without the motion test the pan at 2 pixels a frame fails every rule
    // set but the Trace proposal.
    for speed in [1, 2, 4, 8] {
        assert_eq!(pan(blocks(4), speed), SIX_PASS, "{speed} pixels a frame");
    }
}

#[test]
fn a_fast_pan_across_texture_half_as_wide_as_the_box_still_fails() {
    // Squares of 16 pixels, half the motion box. A box holds four of them,
    // so one direction often outweighs the other in it, and those
    // transitions stay. At 2 pixels a frame few pixels see more than six
    // runs in a second. At 8 pixels a frame every square edge passes a pixel
    // within two frames, and more than a quarter of the frame fails. This is
    // the limit of the test: the box side decides, and motion of things as
    // large as the box counts as before.
    assert_eq!(pan(blocks(16), 2), SIX_PASS);
    assert_eq!(pan(blocks(16), 8), [Fail, Fail, Fail, Fail, Pass, Fail]);
}

#[test]
fn stripes_that_drift_count_from_three_eighths_of_a_period_a_frame() {
    // Stripes of 16 pixels a period: a box holds two periods at every
    // position. A step of `s` pixels changes `2 * s` pixels of a period,
    // half of them up. At 5 pixels a frame that is 5/8 of the box, in
    // balance: motion. At 6 it is 3/4 of the box, the dense share, and the
    // transitions stay. At 8 the stripes swap in place. Steps of 10 and 11
    // pixels are steps of 6 and 5 the other way. The dense share decides.
    for step in [2, 4, 5, 11] {
        assert_eq!(pan(stripes(16), step), SIX_PASS, "{step} pixels a frame");
    }
    for step in [6, 8, 10] {
        assert_eq!(pan(stripes(16), step), SIX_FAIL, "{step} pixels a frame");
    }
}

#[test]
fn a_text_crawl_passes() {
    // Lines of text 16 pixels apart that move up by 2 pixels a frame. A line
    // is three rows of strokes, 2 pixels high and 2 to 5 wide. Each stroke
    // rises at its upper edge and falls at its lower one inside the same
    // box. The balance limit decides: without the motion test a pixel sees a
    // stroke pass every other frame, and every rule set but the Trace
    // proposal fails.
    let stroke = |column: u32, y: u64| {
        let row_of_strokes = y / 4;
        let word = u64::from(column / 6);
        let width = 2 + u32::from(noise(row_of_strokes + 1_000, word)) * 3;
        (40..440).contains(&column)
            && y % 16 < 12
            && y % 4 < 2
            && column % 6 < width
            && noise(row_of_strokes, word)
    };
    let crawl = Scene::of(45, |frame, column, row| {
        dark_or_bright(stroke(column, u64::from(row) + frame * 2))
    });
    assert_eq!(crawl.verdicts(), SIX_PASS);
}

#[test]
fn a_disc_that_crosses_the_frame_passes() {
    // A bright disc with a radius of 30 pixels crosses in 30 frames, again
    // and again. Its front edge only rises and its back edge only falls, so
    // the motion test keeps both. A pixel sees one rise and one fall per
    // crossing: the count of runs decides, as it did before.
    let disc = Scene::of(75, |frame, column, row| {
        let centre = i64::try_from(frame * 18 % 540).expect("a small number") - 30;
        let (dx, dy) = (i64::from(column) - centre, i64::from(row) - 135);
        dark_or_bright(dx * dx + dy * dy <= 900)
    });
    assert_eq!(disc.verdicts(), SIX_PASS);
}

#[test]
fn camera_shake_over_fine_texture_passes() {
    // The picture jumps 4 pixels to the side and back at every frame, over
    // squares of 4 pixels: half of the pixels change at each frame, in
    // balance. Without the motion test every rule set fails it.
    let texture = blocks(4);
    let shake = Scene::of(45, |frame, column, row| {
        dark_or_bright(texture(u64::from(column) + frame % 2 * 4, row))
    });
    assert_eq!(shake.verdicts(), SIX_PASS);
}

#[test]
fn a_flash_of_the_whole_frame_over_a_pan_fails() {
    // The pan that passes above, with squares of 0.2 and 61 cd/m2, and every
    // two frames the whole picture gets brighter or darker again, to 14 and
    // 128 cd/m2. The bright squares all rise or all fall together, so no
    // box is in balance. A reading that passes the pan must not pass this.
    let texture = blocks(4);
    let flashing = Scene::of(45, |frame, column, row| {
        let lift = if frame / 2 % 2 == 1 { 60 } else { 0 };
        let code = if texture(u64::from(column) + frame * 2, row) {
            150
        } else {
            16
        };
        grey(code + lift)
    });
    assert_eq!(flashing.verdicts(), SIX_FAIL);
}

#[test]
fn a_flashing_area_that_moves_fails() {
    // A rectangle of 320 by 220 pixels, 54% of the frame, flashes every two
    // frames while it moves 4 pixels a frame.
    let moving = Scene::of(36, |frame, column, row| {
        let left = u64::from(column).wrapping_sub(8 + frame * 4);
        let inside = left < 320 && (25..245).contains(&row);
        dark_or_bright(inside && frame / 2 % 2 == 1)
    });
    assert_eq!(moving.verdicts(), SIX_FAIL);
}

#[test]
fn stripes_that_flicker_while_they_drift_fail() {
    // Stripes that drift 2 pixels a frame, which passes on its own, and go
    // dark every two frames. Then they swap dark and bright every two frames
    // instead. In both, every stripe changes one way at a time.
    let stripe = stripes(16);
    let switched_off = Scene::of(45, |frame, column, row| {
        dark_or_bright(frame / 2 % 2 == 0 && stripe(u64::from(column) + frame * 2, row))
    });
    assert_eq!(switched_off.verdicts(), SIX_FAIL);
    let reversed = Scene::of(45, |frame, column, row| {
        dark_or_bright((frame / 2 % 2 == 0) == stripe(u64::from(column) + frame * 2, row))
    });
    assert_eq!(reversed.verdicts(), SIX_FAIL);
}

#[test]
fn patterns_that_reverse_in_place_fail() {
    // Checkerboards with squares of half the motion box and of twice the
    // box, and stripes: every pixel changes at each reversal, so every box
    // is dense and keeps both directions. The dense share decides.
    for side in [16, 64] {
        let board = Scene::of(45, |frame, column, row| {
            dark_or_bright(((column / side + row / side) % 2 == 0) == (frame / 2 % 2 == 0))
        });
        assert_eq!(
            board.broadcast_verdicts(),
            [Fail; 3],
            "squares of {side} pixels"
        );
    }
    let stripe = stripes(16);
    let reversed = Scene::of(45, |frame, column, row| {
        dark_or_bright(stripe(u64::from(column), row) == (frame / 2 % 2 == 0))
    });
    assert_eq!(reversed.broadcast_verdicts(), [Fail; 3]);
}

/// The broadcast verdicts on columns that repeat every 32 pixels, the side
/// of the motion box, so that every box holds the same counts. Every two
/// frames the first `one_way` columns of a period change from dark to bright
/// or back, the next `other_way` columns change the opposite way, and the
/// rest stays dark.
fn columns_changing(one_way: u32, other_way: u32) -> BroadcastVerdicts {
    Scene::of(45, |frame, column, _| {
        let lit = frame / 2 % 2 == 1;
        let place = column % 32;
        dark_or_bright(if place < one_way {
            lit
        } else {
            place < one_way + other_way && !lit
        })
    })
    .broadcast_verdicts()
}

#[test]
fn a_box_is_balanced_up_to_five_transitions_one_way_for_three_the_other() {
    // 10 columns against 6 is 5 to 3: in balance, and every transition is
    // dropped, although 10 of 32 columns are 31% of the frame. 11 against 6
    // is past the limit: the 11 columns stay, 34% of the frame, and the 6
    // columns that move against them are dropped.
    assert_eq!(columns_changing(10, 6), [Pass; 3]);
    assert_eq!(columns_changing(11, 6), [Fail; 3]);
}

#[test]
fn a_box_is_dense_from_three_quarters_of_its_pixels() {
    // 11 columns against 11 change 22 of the 32 columns of a box, in
    // balance: dropped. 12 against 12 change three quarters of the box: both
    // directions stay.
    assert_eq!(columns_changing(11, 11), [Pass; 3]);
    assert_eq!(columns_changing(12, 12), [Fail; 3]);
}

/// How the weak columns of `soft_flash` change while the strong ones flash.
#[derive(Clone, Copy)]
enum Weak {
    /// They get a little brighter when the strong columns get bright.
    WithTheFlash,
    /// They get a little darker when the strong columns get bright.
    AgainstTheFlash,
    Still,
}

/// The broadcast verdicts on a flash with weak parts. The first 176 columns
/// of the frame, 36.7% of it, repeat every 32 pixels, the side of the motion
/// box. The first `strong` columns of a period flash between dark and bright
/// every two frames. The others change between 26 and 31 cd/m2, less than
/// any critical difference.
fn soft_flash(strong: u32, weak: Weak) -> BroadcastVerdicts {
    Scene::of(45, |frame, column, _| {
        let lit = frame / 2 % 2 == 1;
        if column >= 176 {
            DARK
        } else if column % 32 < strong {
            dark_or_bright(lit)
        } else {
            let brighter = match weak {
                Weak::WithTheFlash => lit,
                Weak::AgainstTheFlash => !lit,
                Weak::Still => false,
            };
            grey(if brighter { 110 } else { 100 })
        }
    })
    .broadcast_verdicts()
}

#[test]
fn a_patch_takes_the_pixels_that_moved_with_it_from_half_of_a_box() {
    // 16 of 32 columns are half of every box: a flashing patch. The weak
    // columns join, and the flash covers 36.7% of the frame. With 15 of 32
    // no box is a patch, and the strong columns are 18.8% of the frame.
    assert_eq!(soft_flash(16, Weak::WithTheFlash), [Fail; 3]);
    assert_eq!(soft_flash(15, Weak::WithTheFlash), [Pass; 3]);
}

#[test]
fn a_patch_takes_no_pixel_that_stood_still_or_moved_the_other_way() {
    // The 16 strong columns alone are 20% of the frame.
    assert_eq!(soft_flash(16, Weak::Still), [Pass; 3]);
    assert_eq!(soft_flash(16, Weak::AgainstTheFlash), [Pass; 3]);
}

#[test]
fn a_frame_narrower_than_the_box_is_judged_in_a_clipped_box() {
    // 8 by 270 pixels: the motion box is clipped to 8 by 32. Two columns
    // against two are in balance. Three against one are not, and the three
    // are 37.5% of the frame.
    let columns = |one_way: u32, other_way: u32| {
        Scene {
            width: 8,
            height: HEIGHT,
            frames: 45,
            colour: |frame, column, _| {
                let lit = frame / 2 % 2 == 1;
                dark_or_bright(if column < one_way {
                    lit
                } else {
                    column < one_way + other_way && !lit
                })
            },
        }
        .broadcast_verdicts()
    };
    assert_eq!(columns(2, 2), [Pass; 3]);
    assert_eq!(columns(3, 1), [Fail; 3]);
}

#[test]
fn a_pan_across_red_texture_passes_and_a_red_flash_over_it_fails() {
    // Squares of saturated red and of a grey of the same luminance: no
    // luminance transition, and a red transition wherever an edge passes.
    // The motion test runs on red transitions as on luminance transitions.
    let texture = blocks(4);
    let red_pan = Scene::of(45, |frame, column, row| {
        if texture(u64::from(column) + frame * 2, row) {
            RED
        } else {
            GREY
        }
    });
    assert_eq!(red_pan.verdicts(), SIX_PASS);
    // The same pan, and every two frames the red squares turn grey.
    let red_flash = Scene::of(45, |frame, column, row| {
        if frame / 2 % 2 == 0 && texture(u64::from(column) + frame * 2, row) {
            RED
        } else {
            GREY
        }
    });
    assert_eq!(red_flash.verdicts(), SIX_FAIL);
}

/// The verdicts on 45 frames of new noise in every frame, in squares of
/// `side` pixels.
fn new_noise(side: u32) -> SixVerdicts {
    Scene::of(45, |frame, column, row| {
        let square = u64::from(row / side) * u64::from(WIDTH) + u64::from(column / side);
        dark_or_bright(noise(frame, square))
    })
    .verdicts()
}

#[test]
fn new_noise_passes_in_fine_squares_and_fails_in_coarse_ones() {
    // Squares of a sixteenth of the motion box and less: a box holds 256 of
    // them or more, and rising and falling transitions are in balance in it.
    // Squares of an eighth of the box: a box holds 64, one direction often
    // outweighs the other by chance, and those transitions stay. Nothing
    // that looks at one pair of frames can tell such noise from a pan across
    // the same squares at a square a frame or more, see the consequences in
    // `docs/adr/0140-balanced-motion-is-not-counted.md`.
    for side in [1, 2] {
        assert_eq!(new_noise(side), SIX_PASS, "squares of {side} pixels");
    }
    for side in [4, 8, 32] {
        assert_eq!(new_noise(side), SIX_FAIL, "squares of {side} pixels");
    }
}

fn interpretation_ids(analysis: &Analysis, id: RuleSetId) -> Vec<&'static str> {
    analysis
        .result(id)
        .expect("a selected rule set")
        .interpretations
        .iter()
        .map(|interpretation| interpretation.id)
        .collect()
}

#[test]
fn a_verdict_that_dropped_balanced_motion_or_joined_a_patch_says_so() {
    const DROPPED: &str = "balanced-motion-is-not-counted";
    const JOINED: &str = "a-flashing-patch-takes-the-pixels-that-moved-with-it";
    let texture = blocks(4);
    let pan = Scene::of(12, |frame, column, row| {
        dark_or_bright(texture(u64::from(column) + frame * 2, row))
    })
    .analyse(&RULE_SETS);
    for rule_set in RULE_SETS {
        let ids = interpretation_ids(&pan, rule_set.id);
        assert!(ids.contains(&DROPPED), "{}", rule_set.standard);
        assert!(!ids.contains(&JOINED), "{}", rule_set.standard);
    }

    // The flash with weak parts of the test above. The Trace proposal has no
    // join.
    let soft = Scene::of(12, |frame, column, _| {
        let lit = frame / 2 % 2 == 1;
        if column % 32 < 16 {
            dark_or_bright(lit)
        } else {
            grey(if lit { 110 } else { 100 })
        }
    })
    .analyse(&RULE_SETS);
    for rule_set in RULE_SETS {
        let ids = interpretation_ids(&soft, rule_set.id);
        assert!(!ids.contains(&DROPPED), "{}", rule_set.standard);
        assert_eq!(
            ids.contains(&JOINED),
            rule_set.id != TRACE_2024.id,
            "{}",
            rule_set.standard
        );
    }

    // A flash of the whole frame relies on neither.
    let flash = Scene::of(12, |frame, _, _| dark_or_bright(frame / 2 % 2 == 1)).analyse(&RULE_SETS);
    for rule_set in RULE_SETS {
        let ids = interpretation_ids(&flash, rule_set.id);
        assert!(
            !ids.contains(&DROPPED) && !ids.contains(&JOINED),
            "{}",
            rule_set.standard
        );
    }
}

#[test]
fn a_scene_change_counts_the_transitions_of_balanced_motion() {
    // Four changes within a second. The left 288 columns, 60% of the frame,
    // change between dark and bright. In the columns right of them, one in
    // four changes with them and one in four against them: in balance, on
    // half of every box, so the motion test drops them. They are 20% of the
    // frame, and a scene change under the NHK/JBA guideline needs 80%, so
    // scene changes read the transitions as detected. With the last two of
    // those columns still, 79.6% of the frame changes and nothing is found.
    let scene_changes = |changing_until: u32| {
        let analysis = Scene::of(45, |frame, column, _| {
            let lit = matches!(frame, 2..4 | 6..8);
            dark_or_bright(if column < 288 {
                lit
            } else if column >= changing_until {
                false
            } else {
                match column % 4 {
                    0 => lit,
                    1 => !lit,
                    _ => false,
                }
            })
        })
        .analyse(&[NHK_JBA_2020]);
        let result = &analysis.results[0];
        let limits: Vec<Limit> = result
            .failures
            .iter()
            .map(|failure| failure.limit)
            .collect();
        (result.verdict, limits)
    };
    let (verdict, limits) = scene_changes(WIDTH);
    assert_eq!(verdict, Fail);
    assert!(limits.iter().all(|limit| *limit == Limit::SceneChanges));
    assert_eq!(scene_changes(WIDTH - 4), (Pass, Vec::new()));
}
