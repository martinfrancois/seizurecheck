//! A video whose colours change partway is analysed once in each of its colour descriptions, with the
//! pictures of the others converted to it. A picture in its own colours is exact and a converted one can
//! look better or worse than it is, so each run answers for the parts it holds in their own colours and
//! for what reaches across a change. Why:
//! `docs/adr/0614-a-video-whose-colour-tags-change-is-measured-once-in-each-description.md`.

use seizurecheck_core::analysis::{Analysis, CountKind, CountStretch, Failure, Limit, Verdict};
use seizurecheck_core::colour::{ColourDescription, Transfer};
use seizurecheck_core::frame::Timestamp;
use seizurecheck_core::pattern::PatternFailure;
use seizurecheck_core::rule_set::{COUNTING_WINDOW, FlashKind};
use seizurecheck_core::time_range::Seconds;
use seizurecheck_decode::ColourPart;
use seizurecheck_report::Interpretation;

use crate::decoder;
use crate::mapping::Clock;
use crate::marks::ticks_at_least;

const RECORD: &str =
    "docs/adr/0614-a-video-whose-colour-tags-change-is-measured-once-in-each-description.md";

/// What a reading of a file found that every other reading of it has to find too.
#[derive(Clone, Debug)]
pub struct Found {
    pub frames: u64,
    /// The colours the frames were given in, in which all of them are stored where the video has no parts.
    colour: ColourDescription,
    parts: Option<Parts>,
}

impl Found {
    pub fn in_reading(analysis: &Analysis, parts: Option<&Parts>) -> Self {
        Self {
            frames: analysis.frames,
            colour: analysis.format.colour,
            parts: parts.cloned(),
        }
    }

    /// The same for a reading that gives the frames the transfer function `display`.
    pub fn on_display(&self, display: Transfer) -> Self {
        let shown = |colour| ColourDescription {
            transfer: display,
            ..colour
        };
        let parts = self.parts.as_ref().map(|parts| {
            let shown_parts = parts.0.iter().map(|part| ColourPart {
                colour: shown(part.colour),
                ..*part
            });
            Parts(shown_parts.collect())
        });
        Self {
            colour: shown(self.colour),
            parts,
            ..*self
        }
    }

    /// Whether two readings found the same changes of the colours.
    pub fn has_the_changes_of(&self, other: &Self) -> bool {
        match (&self.parts, &other.parts) {
            (Some(one), Some(other)) => one.0 == other.0,
            (Some(parts), None) => parts.are_all_in(other.colour),
            (None, Some(parts)) => parts.are_all_in(self.colour),
            (None, None) => self.colour == other.colour,
        }
    }
}

/// The parts of a video that are each stored in one colour description, in order of time.
#[derive(Clone, Debug)]
pub struct Parts(Vec<ColourPart>);

impl Parts {
    /// Of `parts`, those with a frame the analysis read, from its first to its last one. `None` where all
    /// those frames are stored in `measured`, the colours the analysis got them in.
    pub fn of(
        parts: &[ColourPart],
        (first, last): (Timestamp, Timestamp),
        measured: ColourDescription,
    ) -> Option<Self> {
        let read: Vec<ColourPart> = parts
            .iter()
            .enumerate()
            .filter(|&(at, part)| {
                let ends_before = parts
                    .get(at + 1)
                    .is_some_and(|next| next.first.pts <= first.pts);
                part.first.pts <= last.pts && !ends_before
            })
            .map(|(_, part)| *part)
            .collect();
        read.iter()
            .any(|part| part.colour != measured)
            .then_some(Self(read))
    }

    /// The colour descriptions besides `measured`, each once, in the order they come.
    pub fn others(&self, measured: ColourDescription) -> Vec<ColourDescription> {
        let mut others = Vec::new();
        for part in &self.0 {
            if part.colour != measured && !others.contains(&part.colour) {
                others.push(part.colour);
            }
        }
        others
    }

    fn are_all_in(&self, colour: ColourDescription) -> bool {
        self.0.iter().all(|part| part.colour == colour)
    }

    /// The parts stored in `colour`, each from its first frame up to the first frame of the next part.
    fn stored_in(&self, colour: ColourDescription) -> Vec<Own> {
        let ends = self.0.iter().skip(1).map(|part| Some(part.first.pts));
        self.0
            .iter()
            .zip(ends.chain([None]))
            .filter(|(part, _)| part.colour == colour)
            .map(|(part, end)| Own {
                start: part.first.pts,
                end: end.unwrap_or(i64::MAX),
            })
            .collect()
    }

    /// Leaves in `analysis`, whose frames were all given in one colour description, only what it answers
    /// for: the failures, warnings and counts in the parts stored in that description, and the failures
    /// that reach into one.
    pub fn keep_own(&self, analysis: &mut Analysis) {
        let own = self.stored_in(analysis.format.colour);
        let reaches = |from: i64, to: i64| own.iter().any(|part| part.holds_one_of(from, to));
        let spans = |from: Timestamp, to: Timestamp| reaches(from.pts, to.pts);
        for result in &mut analysis.results {
            result
                .failures
                .retain(|failure| reaches(reaches_back_to(failure), failure.end.timestamp.pts));
            result
                .warnings
                .retain(|warning| spans(warning.start.timestamp, warning.end.timestamp));
            if let Some(pattern) = &mut result.pattern {
                pattern
                    .failures
                    .retain(|failure| spans(failure.onset.timestamp, failure.end.timestamp));
                pattern
                    .warnings
                    .retain(|warning| spans(warning.start.timestamp, warning.end.timestamp));
            }
            result.transition_counts = std::mem::take(&mut result.transition_counts)
                .into_iter()
                .flat_map(|stretch| kept_counts(stretch, &own, &result.failures))
                .collect();
            let patterns = || result.pattern.iter().flat_map(|pattern| &pattern.failures);
            let verdict = |fails| if fails { Verdict::Fail } else { Verdict::Pass };
            result.verdict = verdict(!result.failures.is_empty() || patterns().next().is_some());
            result.verdict_under_lenient_readings = verdict(
                result
                    .failures
                    .iter()
                    .any(|failure| !failure.lenient.removed_together)
                    || patterns().any(|failure: &PatternFailure| !failure.lenient.removed_together),
            );
            result.moving_flashes_elsewhere &= !result.failures.is_empty();
        }
    }

    /// What the report says of a video whose colours change.
    pub fn interpretation(&self, clock: Clock) -> Option<Interpretation> {
        let (first, last) = (self.0.first()?, self.0.last()?);
        let descriptions: Vec<String> = std::iter::once(first.colour)
            .chain(self.others(first.colour))
            .map(|colour| colour.to_string())
            .collect();
        let descriptions = descriptions.join("; ");
        let title = match self.0.get(1) {
            Some(second) => {
                // The times are those of the first and the last change.
                let place = decoder::place(clock, second.first, last.first);
                format!(
                    "The colours of the video change{place}. The analysis ran once in each of its colour \
                     descriptions, with the pictures of the others converted to it: {descriptions}. A run \
                     answers for the parts stored in its own colours and for what reaches across a change, so \
                     a failure at a change can be listed for more than one of them."
                )
            }
            // A time range in one part, whose colours are not those of the first picture.
            None => format!(
                "The colours of the video change, and the frames analysed are not stored in those of its first \
                 picture. They were measured in their own: {descriptions}."
            ),
        };
        Some(decoder::interpretation(
            "colours-that-change-measured-in-each-description",
            "each part of a video whose colours change measured in its own colours",
            title,
            RECORD,
        ))
    }
}

/// The time from `start` up to `end`, in ticks.
#[derive(Clone, Copy, Debug)]
struct Own {
    start: i64,
    end: i64,
}

impl Own {
    /// Whether one of the ticks `from` to `to` is in this time.
    fn holds_one_of(self, from: i64, to: i64) -> bool {
        self.start <= to && from < self.end
    }
}

/// The time from which on frames can count towards `failure`, in ticks.
fn reaches_back_to(failure: &Failure) -> i64 {
    let start = failure.start.timestamp;
    let window = start
        .pts
        .saturating_sub(ticks_at_least(Seconds::of_interval(COUNTING_WINDOW), start));
    // A transition at the first frame of the window started before it. That frame can be the first one
    // after a change of the colours.
    let window = window.saturating_sub(1);
    match failure.limit {
        Limit::RelaxedDuration { since, .. } => window.min(since.timestamp.pts.saturating_sub(1)),
        _ => window,
    }
}

/// The parts of `stretch` in the time of `own`, or all of it where one of `failures` needs it.
fn kept_counts(stretch: CountStretch, own: &[Own], failures: &[Failure]) -> Vec<CountStretch> {
    // The count of a frame whose time on screen is not known has no length.
    let (first, end) = (stretch.start.pts, stretch.end.pts);
    let last = if first < end { end - 1 } else { first };
    let of_a_failure = failures.iter().any(|failure| {
        let kind = match (failure.limit, failure.kind) {
            (Limit::SceneChanges, _) => CountKind::SceneChange,
            (_, FlashKind::Luminance) => CountKind::Luminance,
            (_, FlashKind::Red) => CountKind::Red,
        };
        kind == stretch.kind
            && failure.start.timestamp.pts <= last
            && first <= failure.end.timestamp.pts
    });
    if of_a_failure {
        return vec![stretch];
    }
    own.iter()
        .filter(|part| part.holds_one_of(first, last))
        .map(|part| {
            let mut kept = stretch.clone();
            kept.start.pts = first.max(part.start);
            kept.end.pts = end.min(part.end);
            kept
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use seizurecheck_core::analysis::{
        Analysis, Analyzer, FrameTime, Limit, RuleSetResult, Verdict, WarningKind,
    };
    use seizurecheck_core::colour::{ColourDescription, Matrix, Primaries, Range, Transfer};
    use seizurecheck_core::frame::{
        BitDepth, ChromaSubsampling, FieldOrder, Frame, FrameFormat, Pixels, TimeBase, Timestamp,
    };
    use seizurecheck_core::pattern::PatternWarningKind;
    use seizurecheck_core::rule_set::{ITU_R_BT1702_3, NHK_JBA_2020, RuleSet};
    use seizurecheck_core::viewing_condition::ViewingCondition;
    use seizurecheck_decode::ColourPart;

    use super::{Found, Own, Parts, kept_counts};
    use crate::mapping::{Clock, tests::clock};

    const HD: ColourDescription = ColourDescription {
        primaries: Primaries::Bt709,
        transfer: Transfer::SdrVideo,
        matrix: Matrix::Bt709,
        range: Range::Narrow,
    };
    const SD: ColourDescription = ColourDescription {
        primaries: Primaries::Bt601Line525,
        matrix: Matrix::Bt601,
        ..HD
    };

    /// Tenths of a second.
    fn at(pts: i64) -> Timestamp {
        Timestamp {
            pts,
            time_base: TimeBase::new(1, 10).expect("a time base"),
        }
    }

    fn parts(parts: &[(ColourDescription, i64)]) -> Vec<ColourPart> {
        parts
            .iter()
            .map(|&(colour, first)| ColourPart {
                colour,
                first: at(first),
            })
            .collect()
    }

    /// The analysis of a grey video in the colours of HD whose frames last a unit of `time_base`. `luma`
    /// says how light a column is in a frame.
    fn analysis_of(
        rule_set: &RuleSet,
        (width, height): (u32, u32),
        (frames, time_base): (i64, TimeBase),
        luma: impl Fn(i64, usize) -> u8,
    ) -> Analysis {
        let format = FrameFormat {
            width,
            height,
            bit_depth: BitDepth::new(8).expect("8 bits"),
            colour: HD,
            field_order: FieldOrder::Progressive,
        };
        let [columns, rows] = [width, height].map(|side| usize::try_from(side).expect("it fits"));
        let mut analyzer = Analyzer::new(
            std::slice::from_ref(rule_set),
            ViewingCondition::Default,
            format,
        )
        .expect("the analysis starts");
        for pts in 0..frames {
            let row: Vec<u8> = (0..columns).map(|column| luma(pts, column)).collect();
            let pixels = Pixels::PlanarYCbCr8 {
                subsampling: ChromaSubsampling::Cs420,
                y: row.repeat(rows),
                cb: vec![128; columns / 2 * (rows / 2)],
                cr: vec![128; columns / 2 * (rows / 2)],
            };
            let at = Timestamp { pts, time_base };
            let frame = Frame::new(format, at, pixels).expect("a valid frame");
            analyzer.push(&frame).expect("the frame is analysed");
        }
        let end = Timestamp {
            pts: frames,
            time_base,
        };
        analyzer.finish_at(end).expect("the analysis ends")
    }

    /// Eight seconds in the colours of HD, with black and white in turn from the third to the fifth.
    fn flashes_in_the_middle() -> Analysis {
        let tenths = at(0).time_base;
        analysis_of(&ITU_R_BT1702_3, (32, 32), (80, tenths), |number, _| {
            let flashes = (30..50).contains(&number);
            if flashes && number % 2 == 1 { 235 } else { 16 }
        })
    }

    #[test]
    fn only_parts_the_analysis_read_count() {
        let all = parts(&[(HD, 0), (SD, 10), (HD, 20)]);
        let of = |first, last, measured| {
            Parts::of(&all, (at(first), at(last)), measured).map(|parts| parts.0)
        };
        assert_eq!(of(0, 9, HD), None);
        assert_eq!(of(0, 10, HD), Some(all[..2].to_vec()));
        assert_eq!(of(9, 30, HD), Some(all.clone()));
        assert_eq!(of(10, 30, HD), Some(all[1..].to_vec()));
        assert_eq!(of(20, 30, HD), None);
        // A range in one part that is not stored in the colours the frames were given in.
        assert_eq!(of(10, 19, HD), Some(all[1..2].to_vec()));
        assert_eq!(of(10, 19, SD), None);
    }

    #[test]
    fn each_other_description_is_named_once() {
        let uhd = ColourDescription {
            primaries: Primaries::Bt2020,
            matrix: Matrix::Bt2020NonConstant,
            ..HD
        };
        let changes = Parts(parts(&[(HD, 0), (SD, 10), (uhd, 20), (SD, 30), (HD, 40)]));
        assert_eq!(changes.others(HD), [SD, uhd]);
        assert_eq!(changes.others(SD), [HD, uhd]);
    }

    #[test]
    fn two_readings_have_to_find_the_same_changes() {
        let of = |stored: &[(ColourDescription, i64)]| Some(Parts(parts(stored)));
        let changes = of(&[(HD, 0), (SD, 10)]);
        let (later, in_sd) = (of(&[(HD, 0), (SD, 11)]), of(&[(SD, 10)]));
        for ((one, in_one), (other, in_other), alike) in [
            ((&changes, HD), (&changes, SD), true),
            ((&changes, HD), (&later, SD), false),
            ((&changes, HD), (&None, SD), false),
            ((&None, SD), (&changes, HD), false),
            // A time range in one part. The reading in its colours has no parts.
            ((&in_sd, HD), (&None, SD), true),
            ((&in_sd, HD), (&None, HD), false),
            // A video that keeps its colours, read twice for its shapes.
            ((&None, HD), (&None, HD), true),
        ] {
            let found = |parts: &Option<Parts>, colour| Found {
                frames: 80,
                colour,
                parts: parts.clone(),
            };
            let (one, other) = (found(one, in_one), found(other, in_other));
            assert_eq!(one.has_the_changes_of(&other), alike, "{one:?}, {other:?}");
            // The two on another display.
            let gamma = Transfer::Gamma22;
            let shown = one.on_display(gamma);
            assert_eq!(shown.has_the_changes_of(&other.on_display(gamma)), alike);
            assert!(!shown.has_the_changes_of(&other), "{shown:?}, {other:?}");
        }
    }

    #[test]
    fn the_report_names_the_descriptions_and_the_changes() {
        let title = |stored: &[(ColourDescription, i64)]| {
            Parts(parts(stored))
                .interpretation(Clock {
                    first: at(0),
                    ..clock()
                })
                .expect("the colours change")
                .title
        };
        let both = title(&[(HD, 0), (SD, 10), (HD, 20)]);
        for words in [", between 0:01.00 and 0:02.00", &format!("{HD}; {SD}. ")] {
            assert!(both.contains(words), "{words}: {both}");
        }
        let one = title(&[(SD, 10)]);
        assert!(one.ends_with(&format!("in their own: {SD}.")), "{one}");
    }

    /// What NHK/JBA finds at 25 frames per second in gentle flashing of 1.92 s, which it allows with a
    /// warning, and in upright stripes that stay for a second and then come back for a fifth of one.
    #[test]
    fn warnings_and_patterns_count_only_where_they_reach_a_part_in_its_own_colours() {
        let time_base = TimeBase::new(1, 25).expect("a time base");
        let whole = analysis_of(
            &NHK_JBA_2020,
            (640, 360),
            (180, time_base),
            |number, column| {
                let changes = (number.clamp(9, 60) - 9) / 3;
                match number {
                    100..125 | 150..155 if column % 10 < 5 => 235,
                    100..125 | 150..155 => 16,
                    _ if column < 320 && changes % 2 == 1 => 146,
                    _ => 110,
                }
            },
        );
        let result = &whole.results[0];
        let pattern = result.pattern.as_ref().expect("a pattern rule");
        let gentle = result
            .warnings
            .iter()
            .find(|warning| warning.kind == WarningKind::RelaxedTier)
            .expect("the gentle flashing");
        let [stripes] = &pattern.failures[..] else {
            panic!("one pattern failure, not {:?}", pattern.failures);
        };
        assert!(stripes.onset.frame < stripes.start.frame, "{stripes:?}");
        let short = pattern
            .warnings
            .iter()
            .find(|warning| warning.kind == PatternWarningKind::ShortPattern)
            .expect("the stripes that come back");
        let pattern_of = |kept: &RuleSetResult| kept.pattern.clone().expect("a pattern rule");
        // Which of the three are kept, in the order of `found`.
        let kept_of = |kept: &RuleSetResult| {
            [
                kept.warnings.contains(gentle),
                pattern_of(kept).failures.contains(stripes),
                pattern_of(kept).warnings.contains(short),
            ]
        };
        let found = [
            (gentle.start, gentle.end),
            (stripes.onset, stripes.end),
            (short.start, short.end),
        ];
        for (which, (from, to)) in found.into_iter().enumerate() {
            let (from, to) = (from.timestamp.pts, to.timestamp.pts);
            for (stored, counts) in [
                ([(HD, 0), (SD, from)], false),
                ([(HD, 0), (SD, from + 1)], true),
                ([(SD, 0), (HD, to)], true),
                ([(SD, 0), (HD, to + 1)], false),
            ] {
                let mut kept = whole.clone();
                Parts(parts(&stored)).keep_own(&mut kept);
                let kept = &kept.results[0];
                let are_kept = kept_of(kept);
                assert_eq!(are_kept[which], counts, "{from} to {to} in {stored:?}");
                let fails = kept.verdict == Verdict::Fail;
                assert_eq!(fails, are_kept[1], "{from} to {to} in {stored:?}");
            }
        }
    }

    /// The limit on how long gentle flashing goes on counts from its first change, which can be more than
    /// a second before the failure.
    #[test]
    fn a_failure_of_a_duration_reaches_back_to_the_start_of_the_flashing() {
        let mut whole = flashes_in_the_middle();
        let failure = &mut whole.results[0].failures[0];
        assert!(failure.start.timestamp.pts > 20, "{failure:?}");
        failure.limit = Limit::RelaxedDuration {
            since: FrameTime {
                frame: 5,
                timestamp: at(5),
            },
            until: failure.end,
        };
        for (change, counts) in [(4, false), (5, true)] {
            let mut kept = whole.clone();
            Parts(parts(&[(HD, 0), (SD, change)])).keep_own(&mut kept);
            assert_eq!(!kept.results[0].failures.is_empty(), counts, "{change}");
        }
    }

    #[test]
    fn the_count_of_a_frame_without_a_length_is_kept_in_its_own_part() {
        let result = &flashes_in_the_middle().results[0];
        let own = [Own { start: 60, end: 70 }];
        let count_at = |pts| {
            let mut stretch = result.transition_counts[0].clone();
            (stretch.start, stretch.end) = (at(pts), at(pts));
            stretch
        };
        for (pts, is_kept) in [(59, false), (60, true), (69, true), (70, false)] {
            let kept = kept_counts(count_at(pts), &own, &[]);
            assert_eq!(!kept.is_empty(), is_kept, "{pts}");
            assert!(kept.iter().all(|kept| *kept == count_at(pts)), "{kept:?}");
        }
        // Outside of it, a failure needs the counts of its frames.
        let end = result.failures[0].end.timestamp.pts;
        for (pts, is_kept) in [(end, true), (end + 1, false)] {
            let kept = kept_counts(count_at(pts), &own, &result.failures);
            assert_eq!(!kept.is_empty(), is_kept, "{pts}");
        }
    }

    /// A failure counts when a frame from a second before its first frame up to its last one is stored in
    /// the colours the run measured.
    #[test]
    fn a_failure_counts_only_where_it_reaches_a_part_in_its_own_colours() {
        let whole = flashes_in_the_middle();
        let [failure] = whole.results[0].failures[..] else {
            panic!("one failure, not {:?}", whole.results[0].failures);
        };
        let (start, end) = (failure.start.timestamp.pts, failure.end.timestamp.pts);
        for (stored, counts) in [
            (vec![(HD, 0), (SD, start - 11)], false),
            (vec![(HD, 0), (SD, start - 10)], true),
            (vec![(SD, 0), (HD, end)], true),
            (vec![(SD, 0), (HD, end + 1)], false),
            (vec![(SD, 0), (HD, start), (SD, start + 1)], true),
            (vec![(SD, 0)], false),
            (vec![(HD, 0)], true),
        ] {
            let mut kept = whole.clone();
            Parts(parts(&stored)).keep_own(&mut kept);
            let result = &kept.results[0];
            assert_eq!(!result.failures.is_empty(), counts, "{stored:?}");
            let verdict = if counts { Verdict::Fail } else { Verdict::Pass };
            assert_eq!(result.verdict, verdict, "{stored:?}");
            assert_eq!(result.verdict_under_lenient_readings, verdict, "{stored:?}");
            if counts {
                assert_eq!(result.failures, whole.results[0].failures, "{stored:?}");
            } else {
                // The counts are those of the parts in the run's own colours.
                let own = |time: i64| {
                    let part = stored.iter().rev().find(|&&(_, first)| first <= time);
                    part.is_some_and(|&(colour, _)| colour == HD)
                };
                assert!(
                    result
                        .transition_counts
                        .iter()
                        .all(|count| (count.start.pts..count.end.pts).all(own)),
                    "{stored:?}"
                );
            }
        }
    }
}
