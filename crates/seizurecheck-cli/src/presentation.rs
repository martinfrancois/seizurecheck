//! Reporting of the single decoder presentation adapter.

use seizurecheck_core::analysis::FrameTime;
use seizurecheck_core::frame::FieldOrder;
use seizurecheck_core::presentation::{IntervalOrigin, SourceField};
use seizurecheck_decode::{Notes, PresentationState};
use seizurecheck_report::{
    FieldOrderOrigin, PresentationFailure, PresentationField, PresentationIntervalOrigin,
    PresentationModel, PresentationOrder, PresentationReport, SourceSample,
};

use crate::mapping::{self, Clock};

/// The named assumption shown in every explicit-presentation output.
pub const ASSUMPTION: &str = "spatial-bob-repeat repeats rows from the same field at exact half-picture intervals. This measures a declared reconstruction; it does not identify an unknown player's display or distinguish static fine detail from field flashes.";

pub fn report(
    state: PresentationState,
    entries: &[mapping::Entry],
    clock: Clock,
    notes: &Notes,
) -> Result<PresentationReport, String> {
    let locate = |frame: FrameTime| -> Result<SourceSample, String> {
        let origin = state.source_at(frame.frame).ok_or_else(|| {
            "cannot map presentation sample: expected an emitted source identity".to_owned()
        })?;
        Ok(SourceSample {
            sample: origin.sample,
            picture: origin.picture,
            field: match origin.field {
                SourceField::Top => PresentationField::Top,
                SourceField::Bottom => PresentationField::Bottom,
                SourceField::WholePicture => PresentationField::WholePicture,
            },
            time: clock
                .time(frame.timestamp)
                .map_err(|error| error.to_string())?,
        })
    };
    let mut failures = Vec::new();
    for entry in entries {
        if entry.result.failures.len() != entry.stills.len() {
            return Err(
                "cannot map presentation failures: expected one still identity per failure"
                    .to_owned(),
            );
        }
        for (index, (failure, still)) in entry.result.failures.iter().zip(&entry.stills).enumerate()
        {
            failures.push(PresentationFailure {
                rule_set: entry.result.id.clone(),
                failure: index as u64,
                first: locate(still.frame)?,
                last: locate(still.end)?,
                focus: failure.focus.map(|_| locate(still.frame)).transpose()?,
                still: locate(still.frame)?,
            });
        }
    }
    Ok(PresentationReport {
        model: PresentationModel::SpatialBobRepeat,
        assumption: ASSUMPTION.to_owned(),
        source_video: mapping::video(&state.source_format, None, notes, clock)
            .map_err(|error| error.to_string())?,
        source_field_order: match state.field_order {
            FieldOrder::TopFieldFirst => PresentationOrder::TopFieldFirst,
            FieldOrder::BottomFieldFirst => PresentationOrder::BottomFieldFirst,
            FieldOrder::Progressive => PresentationOrder::Progressive,
        },
        field_order_origin: FieldOrderOrigin::DecoderOutput,
        analysis_field_order: PresentationOrder::Progressive,
        source_pictures: state.source_pictures,
        samples: state.samples,
        interval_origin: match state.interval_origin {
            IntervalOrigin::AviStreamHeader => PresentationIntervalOrigin::AviStreamHeader,
            IntervalOrigin::Mpeg2Sequence => PresentationIntervalOrigin::Mpeg2Sequence,
            IntervalOrigin::CallerDeclared => PresentationIntervalOrigin::CallerDeclared,
        },
        failures,
    })
}
