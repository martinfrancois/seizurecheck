//! Rebuilds of broadcasts whose failure, or pass, a regulator documented with a flash rate and a
//! duration.
//!
//! The broadcasts are copyrighted, so the repository can't hold them. A [`Rebuild`] takes what
//! the finding states and renders a small synthetic video from it. Every value is a [`Value`]
//! that says whether the finding states it or the rebuild assumes it, and why. The rule for the
//! assumed values is in
//! `docs/adr/0103-rebuilds-of-documented-broadcasts-take-the-weakest-stimulus-the-finding-allows.md`:
//! a rebuild that is expected to fail takes the weakest luminance change and the smallest area
//! the finding allows, and one that is expected to pass takes the strongest.
//!
//! A rebuild proves less than the broadcast would. It shows that flashing at the rate and for
//! the time the regulator described gets the regulator's verdict, with luminance and area values
//! seizurecheck chose. The citation of each finding is in `docs/reference-set/broadcasts.toml`, read
//! by [`crate::broadcasts`].

use core::ops::Range;

use crate::broadcasts::{Broadcast, Broadcasts};
use crate::definition::{ColourEncoding, Layer, Mask, Rational, VideoDefinition};

pub use crate::broadcasts::Kind;
pub use crate::trace::RuleSet;

/// The width of every rebuild in pixels. Every rule set measures its area limit as a share of
/// the frame or of a window scaled to the frame, so a small frame gives the same verdicts as a
/// broadcast one and keeps the tests fast.
pub const WIDTH: u32 = 80;

/// The height of every rebuild in pixels: 16 by 9 with [`WIDTH`].
pub const HEIGHT: u32 = 45;

/// The bit depth of every rebuild: 8-bit video, as the broadcasts were.
const BIT_DEPTH: u8 = 8;

/// Narrow-range black: code value 16. Shown outside the flashing and around its area.
const BLACK: [u16; 3] = [16, 16, 16];

/// The pixels of a frame.
const PIXELS: u32 = WIDTH * HEIGHT;

/// How long a rebuild runs after its last sequence, so a failure that lasts up to one second
/// after the flashing ends is inside the video.
const TAIL_MS: u32 = 1_000;

/// What a value of a rebuild rests on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Basis {
    /// The finding states it. The text restates or quotes the finding.
    Stated(&'static str),
    /// A secondary source states it and the finding does not. The text names the source.
    Reported(&'static str),
    /// The finding is silent or gives no number. The text says why the rebuild takes this value.
    Assumed(&'static str),
}

/// A value of a rebuild with what it rests on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Value<T> {
    /// The value.
    pub value: T,
    /// Where the value comes from.
    pub basis: Basis,
}

/// The two colours a sequence alternates between, as narrow-range 8-bit R'G'B' code values. A
/// sequence starts at `first`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Colours {
    /// The colour of the sequence's first frame.
    pub first: [u16; 3],
    /// The other colour.
    pub second: [u16; 3],
}

/// One stretch of flashing: a block of the frame alternates between two colours.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Sequence {
    /// When the sequence starts, in milliseconds from the first frame.
    pub start_ms: Value<u32>,
    /// How long the sequence lasts, in milliseconds.
    pub duration_ms: Value<u32>,
    /// How many flashes, pairs of opposing changes, the sequence holds. The changes are spread
    /// as evenly as whole frames allow, and the last one is the return to black after the
    /// sequence.
    pub flashes: Value<u32>,
    /// The colours the block alternates between.
    pub colours: Value<Colours>,
    /// How many pixels flash: the first ones of the frame in row order.
    pub area_pixels: Value<u32>,
    /// Whether the finding says this sequence broke the limits.
    pub over_limits: bool,
}

/// The verdict a rebuild is expected to get under each rule set it was judged against.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Expected {
    /// A fail, with failures of this kind only.
    Fails(Kind),
    /// A pass.
    Passes,
}

/// How much of the broadcast a rebuild stands for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Covers {
    /// All the finding judged, so the rebuild expects the verdicts of the list.
    Whole,
    /// One part that the finding judged on its own, named here.
    Part(&'static str),
}

/// A synthetic rebuild of a broadcast with a documented outcome.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Rebuild {
    /// The rebuild's name, as the list's `rebuilds` field and the tests name it.
    pub name: &'static str,
    /// The id of the broadcast in the list.
    pub broadcast: &'static str,
    /// What of the broadcast the rebuild stands for.
    pub covers: Covers,
    /// The rule sets whose guidance the finding applied.
    pub judged_against: Value<&'static [RuleSet]>,
    /// The verdict under each of them.
    pub expected: Expected,
    /// Frames per second.
    pub frame_rate: Value<Rational>,
    /// The flashing, in the order it is shown. Sequences don't overlap in time.
    pub sequences: &'static [Sequence],
}

impl Rebuild {
    /// The rule sets the rebuild is checked under.
    #[must_use]
    pub fn rule_sets(&self) -> &'static [RuleSet] {
        self.judged_against.value
    }

    /// The broadcast's entry in `list`.
    #[must_use]
    pub fn entry<'list>(&self, list: &'list Broadcasts) -> Option<&'list Broadcast> {
        list.get(self.broadcast)
    }

    /// The frame at `ms` milliseconds from the first frame, rounded to the nearest frame, half
    /// up.
    #[must_use]
    pub fn frame_at(&self, ms: u32) -> u64 {
        frame_at(self.frame_rate.value, ms)
    }

    /// The frames of a sequence.
    #[must_use]
    pub fn frames_of(&self, sequence: &Sequence) -> Range<u64> {
        let start = sequence.start_ms.value;
        self.frame_at(start)..self.frame_at(start + sequence.duration_ms.value)
    }

    /// The frames of the sequences the finding says broke the limits.
    #[must_use]
    pub fn frames_over_limits(&self) -> Vec<Range<u64>> {
        self.sequences
            .iter()
            .filter(|sequence| sequence.over_limits)
            .map(|sequence| self.frames_of(sequence))
            .collect()
    }

    /// The number of frames: up to the end of the last sequence and [`TAIL_MS`] more.
    #[must_use]
    pub fn frame_count(&self) -> u64 {
        let end = self.sequences.iter().map(end_ms).max().unwrap_or(0);
        self.frame_at(end + TAIL_MS)
    }

    /// The rebuild as a test definition: [`WIDTH`] by [`HEIGHT`] pixels of 8-bit narrow-range
    /// BT.709 video, black where nothing flashes, one layer per sequence.
    ///
    /// # Panics
    ///
    /// When a sequence holds more changes than frames, covers more pixels than the frame has, or
    /// overlaps another sequence in time. `tests/documented.rs` renders every rebuild, so such a
    /// rebuild never reaches a release.
    #[must_use]
    pub fn definition(&self) -> VideoDefinition {
        let frames = usize::try_from(self.frame_count()).expect("a short video");
        let mut drawn = vec![false; frames];
        let layers = self
            .sequences
            .iter()
            .map(|sequence| {
                let range = self.frames_of(sequence);
                let span = range.end - range.start;
                let changes = u64::from(sequence.flashes.value) * 2;
                assert!(
                    changes <= span,
                    "{}: {} flashes need {changes} frames and the sequence has {span}",
                    self.name,
                    sequence.flashes.value
                );
                let mut colours = vec![None; frames];
                for frame in range.clone() {
                    let index = usize::try_from(frame).expect("a short video");
                    assert!(
                        !drawn[index],
                        "{}: two sequences share frame {frame}",
                        self.name
                    );
                    drawn[index] = true;
                    // The changes spread evenly: the colour flips each time the count of
                    // changes so far, frame * changes / span, reaches a new whole number.
                    let step = (frame - range.start) * changes / span;
                    colours[index] = Some(if step.is_multiple_of(2) {
                        sequence.colours.value.first
                    } else {
                        sequence.colours.value.second
                    });
                }
                Layer {
                    mask: area(self.name, sequence.area_pixels.value),
                    colours,
                }
            })
            .collect();
        VideoDefinition {
            width: WIDTH,
            height: HEIGHT,
            bit_depth: BIT_DEPTH,
            colour_encoding: ColourEncoding::Bt709Video,
            frame_rate: self.frame_rate.value,
            lead_in: 0,
            background: BLACK,
            layers,
        }
    }
}

/// The frame at `ms` milliseconds from the first frame at `rate`, rounded to the nearest frame,
/// half up.
const fn frame_at(rate: Rational, ms: u32) -> u64 {
    let scale = rate.denominator as u64 * 1_000;
    (ms as u64 * rate.numerator as u64 * 2 + scale) / (scale * 2)
}

/// The most flashes a sequence from `start_ms` for `duration_ms` can hold at `rate`: a change on
/// every frame.
#[expect(
    clippy::cast_possible_truncation,
    reason = "half the frames of a rebuild of seconds, far below u32::MAX"
)]
const fn fastest_flashes(rate: Rational, start_ms: u32, duration_ms: u32) -> u32 {
    ((frame_at(rate, start_ms + duration_ms) - frame_at(rate, start_ms)) / 2) as u32
}

/// A mask of the first `pixels` pixels of the frame in row order.
fn area(name: &str, pixels: u32) -> Mask {
    assert!(
        pixels <= PIXELS,
        "{name}: {pixels} pixels on a frame of {PIXELS}"
    );
    let covered = (0..PIXELS).map(|pixel| pixel < pixels).collect();
    Mask::new(WIDTH, HEIGHT, covered).expect("one value per pixel")
}

// Values that several rebuilds share. The luminances were computed outside this code base with
// 60-digit decimal arithmetic from the photometric models of `docs/architecture/analysis-model.md`.

/// Code value 90 on narrow-range code 16: 20.47 cd/m2 above black on Ofcom's table, the
/// smallest 8-bit step past the 20 cd/m2 of Ofcom Annex 1 paragraph 3.
const WEAKEST_OFCOM_FLASH: Value<Colours> = Value {
    value: Colours {
        first: BLACK,
        second: [90, 90, 90],
    },
    basis: Basis::Assumed(
        "The finding says the brightness change exceeded the limit and gives no level, so the \
         rebuild takes the weakest change that does: black, code 16, to code 90, 20.47 cd/m2 \
         above it on Ofcom's table, past the 20 cd/m2 of Annex 1 paragraph 3.",
    ),
};

/// Black to white: the strongest change 8-bit narrow-range video holds.
const STRONGEST_FLASH: Value<Colours> = Value {
    value: Colours {
        first: BLACK,
        second: [235, 235, 235],
    },
    basis: Basis::Assumed(
        "The finding gives no level and the rebuild is expected to pass, so it takes the \
         strongest change: black, code 16, to white, code 235.",
    ),
};

/// The smallest area over a quarter of the frame.
const JUST_OVER_A_QUARTER: Value<u32> = Value {
    value: PIXELS / 4 + 1,
    basis: Basis::Assumed(
        "The finding gives no area figure. A breach of the guidance needs more than a quarter \
         of the screen, so the rebuild takes the smallest area over it: a quarter of the pixels \
         and one more.",
    ),
};

/// One second of black before the first sequence.
const AFTER_ONE_SECOND: Value<u32> = Value {
    value: 1_000,
    basis: Basis::Assumed(
        "The finding does not place the flashing in the programme. The rebuild shows one second \
         of black first, so a failure can't start at the first frame.",
    ),
};

/// Two seconds of black between two sequences.
const GAP_MS: u32 = 2_000;

/// When `sequence` ends, in milliseconds from the first frame.
const fn end_ms(sequence: &Sequence) -> u32 {
    sequence.start_ms.value + sequence.duration_ms.value
}

/// The start of a sequence that follows `previous` after [`GAP_MS`] of black.
const fn after_a_gap(previous: &Sequence) -> Value<u32> {
    Value {
        value: end_ms(previous) + GAP_MS,
        basis: Basis::Assumed(
            "The finding gives no time between the sequences. The rebuild leaves two seconds of \
             black between them, so they stay apart.",
        ),
    }
}

/// UK television in the years of these findings: 25 frames, 50 interlaced fields, per second.
const UK_TELEVISION: Value<Rational> = Value {
    value: Rational {
        numerator: 25,
        denominator: 1,
    },
    basis: Basis::Assumed(
        "The finding gives no frame rate. UK television showed 25 frames, 50 interlaced \
         fields, per second.",
    ),
};

/// Ofcom's guidance alone.
const OFCOM: Value<&[RuleSet]> = Value {
    value: &[RuleSet::Ofcom],
    basis: Basis::Stated("Ofcom tested the broadcast against its guidance on flashing images."),
};

/// Ofcom's guidance, applied for the Advertising Standards Authority.
const OFCOM_FOR_THE_ASA: Value<&[RuleSet]> = Value {
    value: &[RuleSet::Ofcom],
    basis: Basis::Stated(
        "The Advertising Standards Authority ruled on Ofcom's analysis against the Ofcom \
         Guidance Note on flashing images.",
    ),
};

/// How long the red and blue flashing of Pokemon episode 38 lasts, in milliseconds.
const POKEMON_SCENE_MS: u32 = 4_000;

/// Pokemon, episode 38, TV Tokyo, 16 December 1997: the scene of red and blue flashing.
pub const POKEMON_EPISODE_38: Rebuild = Rebuild {
    name: "pokemon-episode-38",
    broadcast: "tv-tokyo-1997-pokemon-38",
    covers: Covers::Part("the scene of red and blue flashing"),
    judged_against: Value {
        value: &[
            RuleSet::ItuR,
            RuleSet::Ofcom,
            RuleSet::Iso,
            RuleSet::Wcag,
            RuleSet::Trace2024,
            RuleSet::NhkJba,
        ],
        basis: Basis::Assumed(
            "No regulator applied a standard to the episode. The rebuild is checked under every \
             rule set of seizurecheck-core with a red flash rule.",
        ),
    },
    expected: Expected::Fails(Kind::Red),
    frame_rate: Value {
        value: Rational {
            numerator: 30_000,
            denominator: 1_001,
        },
        basis: Basis::Stated(
            "The study group report, chapter 2, names NTSC television at 30 frames per second; \
             the exact NTSC rate is 30000/1001.",
        ),
    },
    sequences: &[Sequence {
        start_ms: AFTER_ONE_SECOND,
        duration_ms: Value {
            value: POKEMON_SCENE_MS,
            basis: Basis::Reported(
                "The report says several seconds. A co-author of a 2004 study in the New England \
                 Journal of Medicine, quoted by HealthDay on 21 July 2004, describes \"a \
                 four-second scene\".",
            ),
        },
        flashes: Value {
            value: 12 * POKEMON_SCENE_MS / 1_000,
            basis: Basis::Reported(
                "The report, chapter 3 item 9, names a 12 Hz combined red and blue flashing \
                 stimulus: 48 cycles in the 4 s that HealthDay reports.",
            ),
        },
        colours: Value {
            value: Colours {
                first: [16, 16, 235],
                second: [156, 16, 16],
            },
            basis: Basis::Assumed(
                "The report names red and blue and no levels. The rebuild takes the BT.709 blue \
                 primary, 14.44 cd/m2 on a BT.1886 display and 14.50 on Ofcom's table, and red \
                 code 156, 14.53 and 16.47 cd/m2, the red closest to the blue on a BT.1886 \
                 display. The change of luminance stays under every critical difference, so only \
                 a red flash rule can fail the rebuild.",
            ),
        },
        area_pixels: Value {
            basis: Basis::Assumed(
                "The report says the background of the picture flashed and gives no area. The \
                 rebuild takes the smallest area over a quarter of the frame, which is over the \
                 area limit of every rule set.",
            ),
            ..JUST_OVER_A_QUARTER
        },
        over_limits: true,
    }],
};

/// The X Factor Results Show, ITV1, 25 October 2009: Ofcom Broadcast Bulletin 150.
pub const THE_X_FACTOR_2009: Rebuild = Rebuild {
    name: "the-x-factor-2009",
    broadcast: "ofcom-obb-150-the-x-factor-2009",
    covers: Covers::Whole,
    judged_against: OFCOM,
    expected: Expected::Fails(Kind::Luminance),
    frame_rate: Value {
        value: Rational {
            numerator: 50,
            denominator: 1,
        },
        basis: Basis::Assumed(
            "About 15 flashes per second are 30 changes per second, more than 25 frames per \
             second can show. UK television had 50 interlaced fields per second, so the rebuild \
             shows one frame per field.",
        ),
    },
    sequences: &[
        X_FACTOR_2009_SEQUENCE,
        Sequence {
            start_ms: after_a_gap(&X_FACTOR_2009_SEQUENCE),
            ..X_FACTOR_2009_SEQUENCE
        },
    ],
};

/// Each of the two sequences of The X Factor 2009.
const X_FACTOR_2009_SEQUENCE: Sequence = Sequence {
    start_ms: AFTER_ONE_SECOND,
    duration_ms: Value {
        value: 1_600,
        basis: Basis::Assumed(
            "\"two sequences ... lasting just over three seconds in total\": the rebuild splits \
             3.2 s equally.",
        ),
    },
    flashes: Value {
        value: 24,
        basis: Basis::Stated(
            "\"an average rate of approximately 15 flashes per second\": 24 in 1.6 s.",
        ),
    },
    colours: WEAKEST_OFCOM_FLASH,
    area_pixels: JUST_OVER_A_QUARTER,
    over_limits: true,
};

/// BBC News at Ten, BBC1, 23 November 2010: Ofcom Broadcast Bulletin 176.
pub const BBC_NEWS_AT_TEN_2010: Rebuild = Rebuild {
    name: "bbc-news-at-ten-2010",
    broadcast: "ofcom-obb-176-bbc-news-at-ten-2010",
    covers: Covers::Whole,
    judged_against: OFCOM,
    expected: Expected::Fails(Kind::Luminance),
    frame_rate: UK_TELEVISION,
    sequences: &[Sequence {
        start_ms: AFTER_ONE_SECOND,
        duration_ms: Value {
            value: 13_000,
            basis: Basis::Stated("\"13 seconds of flashing\""),
        },
        flashes: Value {
            value: 143,
            basis: Basis::Stated(
                "\"an average rate of approximately 11 flashes per second\": 143 in 13 s.",
            ),
        },
        colours: WEAKEST_OFCOM_FLASH,
        area_pixels: JUST_OVER_A_QUARTER,
        over_limits: true,
    }],
};

/// ITV News, ITV1, 14 February 2011: Ofcom Broadcast Bulletin 181.
pub const ITV_NEWS_2011: Rebuild = Rebuild {
    name: "itv-news-2011",
    broadcast: "ofcom-obb-181-itv-news-2011",
    covers: Covers::Whole,
    judged_against: OFCOM,
    expected: Expected::Fails(Kind::Luminance),
    frame_rate: UK_TELEVISION,
    sequences: &[Sequence {
        start_ms: AFTER_ONE_SECOND,
        duration_ms: Value {
            value: 1_000,
            basis: Basis::Stated(
                "\"On one occasion\" the flashing reached about seven flashes \"in one second\". \
                 The finding gives about four seconds over the limits and no rate outside that \
                 second, so the rebuild shows that second alone.",
            ),
        },
        flashes: Value {
            value: 7,
            basis: Basis::Stated("\"approximately seven flashes in one second\""),
        },
        colours: WEAKEST_OFCOM_FLASH,
        area_pixels: JUST_OVER_A_QUARTER,
        over_limits: true,
    }],
};

/// The low-level flashing of the Clubaholic.tv trailer, before and after its bright part.
const CLUBAHOLIC_LOW_LEVEL: Value<Colours> = Value {
    value: Colours {
        first: BLACK,
        second: [89, 89, 89],
    },
    basis: Basis::Assumed(
        "\"The majority of these flashes were at a relatively low level and fell below the \
         limits\". The rebuild is expected to pass in this part, so it takes the strongest \
         change below 20 cd/m2: black, code 16, to code 89, 19.91 cd/m2 above it on Ofcom's \
         table.",
    ),
};

/// The rate of the low-level flashing of the Clubaholic.tv trailer.
const CLUBAHOLIC_LOW_LEVEL_RATE: &str = "The finding gives no rate for the low-level flashing. The \
                                         rebuild is expected to pass in this part, so it flashes \
                                         as fast as 25 frames per second allow.";

/// The area of all the flashing of the Clubaholic.tv trailer.
const CLUBAHOLIC_AREA: Value<u32> = Value {
    basis: Basis::Assumed(
        "The finding gives no area figure. A breach needs more than a quarter of the screen, so \
         the rebuild takes the smallest area over it for all of the flashing.",
    ),
    ..JUST_OVER_A_QUARTER
};

/// The bright part of the Clubaholic.tv trailer, which broke the limits.
const CLUBAHOLIC_BRIGHT_PART: Sequence = Sequence {
    start_ms: Value {
        value: 25_000,
        basis: Basis::Stated("\"at around 25 seconds into the trailer\""),
    },
    duration_ms: Value {
        value: 1_480,
        basis: Basis::Stated("\"approximately 1.5 seconds\": 37 frames."),
    },
    flashes: Value {
        value: 13,
        basis: Basis::Stated("\"approximately nine flashes per second\": 13 in 1.48 s."),
    },
    colours: WEAKEST_OFCOM_FLASH,
    area_pixels: CLUBAHOLIC_AREA,
    over_limits: true,
};

/// Where the rebuild of the Clubaholic.tv trailer ends, in milliseconds from the first frame.
const CLUBAHOLIC_END_MS: u32 = 30_000;

/// Clubaholic.tv trailer, Made in Leeds, 6 November 2014: Ofcom Broadcast Bulletin 275.
pub const CLUBAHOLIC_TRAILER_2014: Rebuild = Rebuild {
    name: "clubaholic-trailer-2014",
    broadcast: "ofcom-obb-275-clubaholic-trailer-2014",
    covers: Covers::Whole,
    judged_against: OFCOM,
    expected: Expected::Fails(Kind::Luminance),
    frame_rate: UK_TELEVISION,
    sequences: &[
        Sequence {
            start_ms: Value {
                value: 0,
                basis: Basis::Assumed("The trailer starts at the first frame."),
            },
            duration_ms: Value {
                value: CLUBAHOLIC_BRIGHT_PART.start_ms.value,
                basis: Basis::Stated(
                    "The flashing runs through the trailer; the bright part comes \"at around 25 \
                     seconds into the trailer\".",
                ),
            },
            flashes: Value {
                value: fastest_flashes(
                    UK_TELEVISION.value,
                    0,
                    CLUBAHOLIC_BRIGHT_PART.start_ms.value,
                ),
                basis: Basis::Assumed(CLUBAHOLIC_LOW_LEVEL_RATE),
            },
            colours: CLUBAHOLIC_LOW_LEVEL,
            area_pixels: CLUBAHOLIC_AREA,
            over_limits: false,
        },
        CLUBAHOLIC_BRIGHT_PART,
        Sequence {
            start_ms: Value {
                value: end_ms(&CLUBAHOLIC_BRIGHT_PART),
                basis: Basis::Stated("The low-level flashing goes on after the bright part."),
            },
            duration_ms: Value {
                value: CLUBAHOLIC_END_MS - end_ms(&CLUBAHOLIC_BRIGHT_PART),
                basis: Basis::Assumed(
                    "The trailer's length is not published. The rebuild ends it 30 s in.",
                ),
            },
            flashes: Value {
                value: fastest_flashes(
                    UK_TELEVISION.value,
                    end_ms(&CLUBAHOLIC_BRIGHT_PART),
                    CLUBAHOLIC_END_MS - end_ms(&CLUBAHOLIC_BRIGHT_PART),
                ),
                basis: Basis::Assumed(CLUBAHOLIC_LOW_LEVEL_RATE),
            },
            colours: CLUBAHOLIC_LOW_LEVEL,
            area_pixels: CLUBAHOLIC_AREA,
            over_limits: false,
        },
    ],
};

/// South East Today, BBC1 South East, 22 November 2014: Ofcom Broadcast Bulletin 276.
pub const SOUTH_EAST_TODAY_2014: Rebuild = Rebuild {
    name: "south-east-today-2014",
    broadcast: "ofcom-obb-276-south-east-today-2014",
    covers: Covers::Whole,
    judged_against: OFCOM,
    expected: Expected::Fails(Kind::Luminance),
    frame_rate: UK_TELEVISION,
    sequences: &[Sequence {
        start_ms: AFTER_ONE_SECOND,
        duration_ms: Value {
            value: 11_000,
            basis: Basis::Stated("The clip \"lasted for approximately 11 seconds\"."),
        },
        flashes: Value {
            value: 66,
            basis: Basis::Stated(
                "\"an average rate of approximately six flashes per second\": 66 in 11 s.",
            ),
        },
        colours: WEAKEST_OFCOM_FLASH,
        area_pixels: JUST_OVER_A_QUARTER,
        over_limits: true,
    }],
};

/// The first failure of The Voice UK 2015.
const THE_VOICE_UK_2015_FIRST_FAILURE: Sequence = Sequence {
    start_ms: AFTER_ONE_SECOND,
    duration_ms: Value {
        value: 1_600,
        basis: Basis::Stated("\"just over a second and a half\""),
    },
    flashes: Value {
        value: 12,
        basis: Basis::Stated("\"approximately 12 distinct flashes\""),
    },
    colours: WEAKEST_OFCOM_FLASH,
    area_pixels: JUST_OVER_A_QUARTER,
    over_limits: true,
};

/// The Voice UK: the Live Final, BBC1, 4 April 2015: Ofcom Broadcast Bulletin 287.
pub const THE_VOICE_UK_2015: Rebuild = Rebuild {
    name: "the-voice-uk-2015",
    broadcast: "ofcom-obb-287-the-voice-uk-2015",
    covers: Covers::Whole,
    judged_against: OFCOM,
    expected: Expected::Fails(Kind::Luminance),
    frame_rate: UK_TELEVISION,
    sequences: &[
        THE_VOICE_UK_2015_FIRST_FAILURE,
        Sequence {
            start_ms: after_a_gap(&THE_VOICE_UK_2015_FIRST_FAILURE),
            duration_ms: Value {
                value: 3_600,
                basis: Basis::Stated("\"over three and a half seconds\""),
            },
            flashes: Value {
                value: 20,
                basis: Basis::Stated("\"approximately 20 flashes\""),
            },
            colours: Value {
                value: Colours {
                    first: BLACK,
                    second: [91, 91, 91],
                },
                basis: Basis::Assumed(
                    "\"more intense brightness changes\" than the first failure, without a \
                     level: the next code value, 91, 21.04 cd/m2 above black on Ofcom's table.",
                ),
            },
            area_pixels: Value {
                value: THE_VOICE_UK_2015_FIRST_FAILURE.area_pixels.value + 1,
                basis: Basis::Assumed(
                    "\"over a larger area of the screen\" than the first failure, without a \
                     figure: one pixel more.",
                ),
            },
            over_limits: true,
        },
    ],
};

/// Each of the two sequences of Big Church Day Out.
const BIG_CHURCH_DAY_OUT_SEQUENCE: Sequence = Sequence {
    start_ms: AFTER_ONE_SECOND,
    duration_ms: Value {
        value: 1_600,
        basis: Basis::Assumed(
            "\"These sequences, which lasted just over three seconds in total\": the rebuild \
             splits 3.2 s equally.",
        ),
    },
    flashes: Value {
        value: 14,
        basis: Basis::Stated(
            "\"an average rate of nine flashes per second\": 14 and 15 flashes in the two \
             sequences, 29 in 3.2 s.",
        ),
    },
    colours: Value {
        basis: Basis::Assumed(
            "\"rapid and pronounced changes in brightness\" without a level: the weakest change \
             past 20 cd/m2, black, code 16, to code 90, 20.47 cd/m2 above it on Ofcom's table.",
        ),
        ..WEAKEST_OFCOM_FLASH
    },
    area_pixels: Value {
        value: PIXELS,
        basis: Basis::Stated("\"over the whole screen area\""),
    },
    over_limits: true,
};

/// Big Church Day Out, TBN UK, 17 October 2015: Ofcom Broadcast and On Demand Bulletin 297.
pub const BIG_CHURCH_DAY_OUT_2015: Rebuild = Rebuild {
    name: "big-church-day-out-2015",
    broadcast: "ofcom-obb-297-big-church-day-out-2015",
    covers: Covers::Whole,
    judged_against: OFCOM,
    expected: Expected::Fails(Kind::Luminance),
    frame_rate: UK_TELEVISION,
    sequences: &[
        BIG_CHURCH_DAY_OUT_SEQUENCE,
        Sequence {
            start_ms: after_a_gap(&BIG_CHURCH_DAY_OUT_SEQUENCE),
            flashes: Value {
                value: 15,
                ..BIG_CHURCH_DAY_OUT_SEQUENCE.flashes
            },
            ..BIG_CHURCH_DAY_OUT_SEQUENCE
        },
    ],
};

/// The first sequence of the Geo News item, which the third repeats.
const GEO_NEWS_FIRST_SEQUENCE: Sequence = Sequence {
    start_ms: AFTER_ONE_SECOND,
    duration_ms: Value {
        value: 1_000,
        basis: Basis::Stated("\"six flashes in one second of footage\""),
    },
    flashes: Value {
        value: 6,
        basis: Basis::Stated("\"six flashes in one second of footage\""),
    },
    colours: WEAKEST_OFCOM_FLASH,
    area_pixels: JUST_OVER_A_QUARTER,
    over_limits: true,
};

/// News, Geo News, 16 March 2019: Ofcom Broadcast and On Demand Bulletin 383.
pub const GEO_NEWS_2019: Rebuild = Rebuild {
    name: "geo-news-2019",
    broadcast: "ofcom-obb-383-geo-news-2019",
    covers: Covers::Whole,
    judged_against: OFCOM,
    expected: Expected::Fails(Kind::Luminance),
    frame_rate: UK_TELEVISION,
    sequences: &[
        GEO_NEWS_FIRST_SEQUENCE,
        Sequence {
            start_ms: Value {
                value: end_ms(&GEO_NEWS_FIRST_SEQUENCE),
                basis: Basis::Stated("\"broadcast immediately after the first\""),
            },
            duration_ms: Value {
                value: 1_000,
                basis: Basis::Assumed(
                    "The finding gives no duration for the second sequence and says each \
                     sequence exceeded the limits. The rebuild spreads its four flashes over \
                     one second, so they are more than three in one second.",
                ),
            },
            flashes: Value {
                value: 4,
                basis: Basis::Stated("\"the second sequence contained four flashes\""),
            },
            ..GEO_NEWS_FIRST_SEQUENCE
        },
        Sequence {
            start_ms: Value {
                value: GEO_NEWS_FIRST_SEQUENCE.start_ms.value + 30_000,
                basis: Basis::Assumed(
                    "\"a repeat of the first sequence, and broadcast less than a minute \
                     later\": the rebuild starts it 30 s after the first.",
                ),
            },
            ..GEO_NEWS_FIRST_SEQUENCE
        },
    ],
};

/// Citroen UK "YES" advertisement, ASA ruling A11-164759 of 18 January 2012: the small words.
pub const CITROEN_YES_SMALL_WORDS_2012: Rebuild = Rebuild {
    name: "citroen-yes-small-words-2012",
    broadcast: "asa-2012-citroen-yes",
    covers: Covers::Part("the small YES words, which Ofcom found in breach"),
    judged_against: OFCOM_FOR_THE_ASA,
    expected: Expected::Fails(Kind::Luminance),
    frame_rate: UK_TELEVISION,
    sequences: &[Sequence {
        start_ms: AFTER_ONE_SECOND,
        duration_ms: Value {
            value: 600,
            basis: Basis::Stated(
                "\"just over half a second\": 15 frames, the fewest that hold 14 changes.",
            ),
        },
        flashes: Value {
            value: 7,
            basis: Basis::Stated("\"seven pairs of changes\""),
        },
        colours: Value {
            value: Colours {
                first: BLACK,
                second: [235, 235, 235],
            },
            basis: Basis::Stated(
                "The words alternated \"between black and white\": codes 16 and 235. The \
                 rebuild flips all of them at once; the ruling does not say whether they \
                 alternated in step.",
            ),
        },
        area_pixels: Value {
            value: PIXELS * 39 / 100,
            basis: Basis::Stated("\"nearly 40% of the screen area\": 39% of the pixels."),
        },
        over_limits: true,
    }],
};

/// How long the rebuild flashes the large word of the Citroen advertisement, in milliseconds.
const CITROEN_LARGE_WORD_MS: u32 = 2_000;

/// Citroen UK "YES" advertisement: the large word, which Ofcom found no breach on its own.
pub const CITROEN_YES_LARGE_WORD_2012: Rebuild = Rebuild {
    name: "citroen-yes-large-word-2012",
    broadcast: "asa-2012-citroen-yes",
    covers: Covers::Part("the large YES word on its own, which Ofcom found no breach"),
    judged_against: OFCOM_FOR_THE_ASA,
    expected: Expected::Passes,
    frame_rate: UK_TELEVISION,
    sequences: &[Sequence {
        start_ms: AFTER_ONE_SECOND,
        duration_ms: Value {
            value: CITROEN_LARGE_WORD_MS,
            basis: Basis::Assumed(
                "The ruling gives no duration for the large word. The rebuild flashes it for \
                 two seconds, longer than the half second of the small words.",
            ),
        },
        flashes: Value {
            value: fastest_flashes(
                UK_TELEVISION.value,
                AFTER_ONE_SECOND.value,
                CITROEN_LARGE_WORD_MS,
            ),
            basis: Basis::Assumed(
                "The ruling gives no rate for the large word. The rebuild is expected to pass, \
                 so it flashes as fast as 25 frames per second allow: 25 in 2 s.",
            ),
        },
        colours: STRONGEST_FLASH,
        area_pixels: Value {
            value: PIXELS * 15 / 100,
            basis: Basis::Stated("\"approximately 15%\" of the pixels."),
        },
        over_limits: false,
    }],
};

/// How long the rebuild flashes each sequence of the Dolce & Gabbana advertisement, in
/// milliseconds.
const DOLCE_GABBANA_SEQUENCE_MS: u32 = 2_000;

/// Each of the two sequences of the Dolce & Gabbana advertisement.
const DOLCE_GABBANA_SEQUENCE: Sequence = Sequence {
    start_ms: AFTER_ONE_SECOND,
    duration_ms: Value {
        value: DOLCE_GABBANA_SEQUENCE_MS,
        basis: Basis::Assumed(
            "Ofcom found \"two sequences with more than the maximum allowed three flashes in \
             one second\" and gives no duration. The rebuild flashes each for two seconds.",
        ),
    },
    flashes: Value {
        value: fastest_flashes(
            UK_TELEVISION.value,
            AFTER_ONE_SECOND.value,
            DOLCE_GABBANA_SEQUENCE_MS,
        ),
        basis: Basis::Assumed(
            "The ruling gives no rate beyond more than three per second. The rebuild is \
             expected to pass, so it flashes as fast as 25 frames per second allow: 25 in 2 s.",
        ),
    },
    colours: STRONGEST_FLASH,
    area_pixels: Value {
        value: PIXELS / 4,
        basis: Basis::Stated(
            "The clearance centre's Harding test found that \"the permitted flash area of 25% \
             was not exceeded\": the largest area that does not exceed it, a quarter of the \
             pixels.",
        ),
    },
    over_limits: false,
};

/// Dolce & Gabbana watches advertisement, ASA adjudication of 1 August 2007, not upheld.
pub const DOLCE_GABBANA_WATCHES_2007: Rebuild = Rebuild {
    name: "dolce-gabbana-watches-2007",
    broadcast: "asa-2007-dolce-gabbana-watches",
    covers: Covers::Whole,
    judged_against: Value {
        value: &[RuleSet::Ofcom],
        basis: Basis::Stated(
            "The Advertising Standards Authority consulted Ofcom, which assessed the \
             advertisement against its Guidance Note on flashing images and found \"no clear \
             breaches\".",
        ),
    },
    expected: Expected::Passes,
    frame_rate: UK_TELEVISION,
    sequences: &[
        DOLCE_GABBANA_SEQUENCE,
        Sequence {
            start_ms: after_a_gap(&DOLCE_GABBANA_SEQUENCE),
            ..DOLCE_GABBANA_SEQUENCE
        },
    ],
};

/// Every rebuild, in the order of the list.
pub const REBUILDS: &[Rebuild] = &[
    POKEMON_EPISODE_38,
    THE_X_FACTOR_2009,
    BBC_NEWS_AT_TEN_2010,
    ITV_NEWS_2011,
    CLUBAHOLIC_TRAILER_2014,
    SOUTH_EAST_TODAY_2014,
    THE_VOICE_UK_2015,
    BIG_CHURCH_DAY_OUT_2015,
    GEO_NEWS_2019,
    CITROEN_YES_SMALL_WORDS_2012,
    CITROEN_YES_LARGE_WORD_2012,
    DOLCE_GABBANA_WATCHES_2007,
];
