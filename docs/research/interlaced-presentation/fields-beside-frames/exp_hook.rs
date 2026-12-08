//! Comparison of issue 578, point 2: every analysis of the test binary
//! runs in lockstep with the same frames woven into interlaced frames, measured as woven frames
//! and as fields. Variant A marks each progressive frame top field first (both fields from one
//! picture). Variant B weaves frames 2k (top rows) and 2k+1 (bottom rows) into one frame at half
//! the rate, as tinterlace=interleave_top does. Lines go to the file in SEIZURECHECK_EXP_OUT.

use std::io::Write as _;
use std::sync::Mutex;

use seizurecheck_core::analysis::{Analysis, Analyzer, Verdict};
use seizurecheck_core::frame::{FieldOrder, Frame, Pixels, Timestamp};
use seizurecheck_core::presentation::{
    ChromaFieldLayout, IntervalOrigin, PictureInterval, PictureMetadata, SourcePicture,
    SpatialBobRepeat,
};
use seizurecheck_core::rule_set::RuleSet;
use seizurecheck_core::viewing_condition::ViewingCondition;

static OUT: Mutex<()> = Mutex::new(());

struct Lane {
    analyzer: Analyzer,
    bob: Option<SpatialBobRepeat>,
    broken: Option<String>,
}

impl Lane {
    fn new(
        rule_sets: &[RuleSet],
        viewing: ViewingCondition,
        frame: &Frame,
        bob: bool,
    ) -> Option<Self> {
        let mut format = *frame.format();
        // The woven lane takes frames marked top field first, the field lanes progressive fields.
        format.field_order = if bob {
            FieldOrder::Progressive
        } else {
            FieldOrder::TopFieldFirst
        };
        let analyzer = Analyzer::new(rule_sets, viewing, format)
            .and_then(|analyzer| analyzer.with_threads(std::num::NonZeroUsize::new(1).unwrap()))
            .ok()?;
        Some(Self {
            analyzer,
            bob: bob.then(SpatialBobRepeat::default),
            broken: None,
        })
    }

    fn push(&mut self, frame: &Frame, ticks: i64) {
        if self.broken.is_some() {
            return;
        }
        let result = match &mut self.bob {
            None => self.analyzer.push(frame).map_err(|error| error.to_string()),
            Some(bob) => {
                let metadata = PictureMetadata {
                    field_order: FieldOrder::TopFieldFirst,
                    repeated_fields: 0,
                    interval: Some(PictureInterval {
                        ticks,
                        origin: IntervalOrigin::CallerDeclared,
                    }),
                    exact_timestamp: true,
                    known_row_parity: true,
                    chroma_field_layout: ChromaFieldLayout::Unknown,
                };
                match bob.prepare(&SourcePicture {
                    frame: frame.clone(),
                    metadata,
                }) {
                    Ok(samples) => samples.iter().try_for_each(|sample| {
                        self.analyzer
                            .push(sample.frame())
                            .map_err(|error| error.to_string())
                    }),
                    Err(error) => Err(error.to_string()),
                }
            }
        };
        if let Err(error) = result {
            self.broken = Some(error);
        }
    }

    fn finish(self) -> Result<Analysis, String> {
        match self.broken {
            Some(error) => Err(error),
            None => self.analyzer.finish().map_err(|error| error.to_string()),
        }
    }
}

fn weave(top: &Frame, bottom: &Frame) -> Option<Frame> {
    let (Pixels::PackedRgb(t), Pixels::PackedRgb(b)) = (top.pixels(), bottom.pixels()) else {
        return None;
    };
    let row = top.format().width as usize * 3;
    let mut woven = Vec::with_capacity(t.len());
    for y in 0..top.format().height as usize {
        let source = if y % 2 == 0 { t } else { b };
        woven.extend_from_slice(&source[y * row..(y + 1) * row]);
    }
    let mut format = *top.format();
    format.field_order = FieldOrder::TopFieldFirst;
    Frame::new(format, top.timestamp(), Pixels::PackedRgb(woven)).ok()
}

fn describe(analysis: &Result<Analysis, String>) -> Vec<(String, String)> {
    match analysis {
        Err(error) => vec![("error".to_owned(), error.clone())],
        Ok(analysis) => describe_analysis(analysis),
    }
}

fn describe_analysis(analysis: &Analysis) -> Vec<(String, String)> {
    analysis
            .results
            .iter()
            .map(|result| {
                let mut kinds: Vec<String> = result
                    .failures
                    .iter()
                    .map(|failure| format!("{:?}", failure.kind))
                    .collect();
                if result
                    .pattern
                    .as_ref()
                    .is_some_and(|pattern| !pattern.failures.is_empty())
                {
                    kinds.push("Pattern".to_owned());
                }
                kinds.sort();
                kinds.dedup();
                (
                    result.rule_set.id.as_str().to_owned(),
                    format!(
                        "{}[{}]",
                        if result.verdict == Verdict::Fail { "fail" } else { "pass" },
                        kinds.join(",")
                    ),
                )
            })
            .collect()
}

/// Analyses `frames` as the test asked (the returned result) and writes the experiment lines.
pub fn analyse_with_experiment(
    viewing: ViewingCondition,
    frames: impl Iterator<Item = Frame>,
    rule_sets: &[RuleSet],
    mut original: Analyzer,
) -> Analysis {
    let Some(path) = std::env::var_os("SEIZURECHECK_EXP_OUT") else {
        for frame in frames {
            original.push(&frame).expect("frames in order");
        }
        return original.finish().expect("at least one frame");
    };
    let mut frames = frames.peekable();
    let first = frames.peek().cloned().expect("at least one frame");
    let eligible = first.format().height % 2 == 0
        && first.format().height >= 4
        && matches!(first.pixels(), Pixels::PackedRgb(_));
    let mut a_fields = eligible
        .then(|| Lane::new(rule_sets, viewing, &first, true))
        .flatten();
    let mut b_frames = eligible
        .then(|| Lane::new(rule_sets, viewing, &first, false))
        .flatten();
    let mut b_fields = eligible
        .then(|| Lane::new(rule_sets, viewing, &first, true))
        .flatten();
    let mut previous: Option<Timestamp> = None;
    let mut delta: Option<i64> = None;
    let mut constant = true;
    let mut pending: Option<Frame> = None;
    let mut count = 0u64;
    let mut held: Option<Frame> = None;
    let mut process = |current: Frame, step: i64, a: &mut Option<Lane>, bf: &mut Option<Lane>, bd: &mut Option<Lane>, constant: &mut bool| {
        if let Some(lane) = a.as_mut() {
            lane.push(&current, step);
        }
        match pending.take() {
            None => pending = Some(current),
            Some(top) => match weave(&top, &current) {
                Some(woven) => {
                    if let Some(lane) = bf.as_mut() {
                        lane.push(&woven, 2 * step);
                    }
                    if let Some(lane) = bd.as_mut() {
                        lane.push(&woven, 2 * step);
                    }
                }
                None => *constant = false,
            },
        }
    };
    for frame in frames {
        original.push(&frame).expect("frames in order");
        count += 1;
        let time = frame.timestamp();
        if let Some(before) = previous {
            let step = time.pts - before.pts;
            if time.time_base != before.time_base || delta.is_some_and(|d| d != step) {
                constant = false;
            }
            delta.get_or_insert(step);
        }
        previous = Some(time);
        if !constant || !eligible {
            continue;
        }
        if let (Some(last), Some(step)) = (held.take(), delta) {
            process(last, step, &mut a_fields, &mut b_frames, &mut b_fields, &mut constant);
        }
        held = Some(frame);
    }
    if constant && eligible {
        if let (Some(last), Some(step)) = (held.take(), delta) {
            process(last, step, &mut a_fields, &mut b_frames, &mut b_fields, &mut constant);
        }
    }
    let result = original.finish().expect("at least one frame");
    let name = std::thread::current().name().unwrap_or("worker").to_owned();
    let size = format!("{}x{}", first.format().width, first.format().height);
    let mut lines = String::new();
    let originals = describe_analysis(&result);
    if !eligible || !constant || delta.is_none() {
        lines.push_str(&format!(
            "{name}\t{size}\t{count}\tskipped\t{}\n",
            if eligible { "variable frame times" } else { "not eligible" }
        ));
    } else {
        let a = describe(&a_fields.map_or(Err("no lane".to_owned()), Lane::finish));
        let bf = describe(&b_frames.map_or(Err("no lane".to_owned()), Lane::finish));
        let bd = describe(&b_fields.map_or(Err("no lane".to_owned()), Lane::finish));
        for (index, (id, frames_verdict)) in originals.iter().enumerate() {
            let pick = |list: &Vec<(String, String)>| {
                list.get(index)
                    .filter(|(other, _)| other == id)
                    .map_or_else(|| list.first().map_or(String::new(), |e| e.1.clone()), |e| e.1.clone())
            };
            lines.push_str(&format!(
                "{name}\t{size}\t{count}\t{id}\tA\t{frames_verdict}\t{}\tB\t{}\t{}\n",
                pick(&a),
                pick(&bf),
                pick(&bd)
            ));
        }
    }
    let _guard = OUT.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    let mut file = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)
        .expect("experiment output");
    file.write_all(lines.as_bytes()).expect("experiment output");
    result
}
