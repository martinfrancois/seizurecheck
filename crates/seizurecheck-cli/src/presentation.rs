//! Reporting of the field measurement of an interlaced file.

use seizurecheck_core::analysis::FrameTime;
use seizurecheck_core::colour::{ColourDescription, Transfer};
use seizurecheck_core::frame::{FieldOrder, FrameFormat};
use seizurecheck_core::presentation::{IntervalOrigin, SourceField};
use seizurecheck_decode::{FieldOrderSource, Notes, PresentationState};
use seizurecheck_report::{
    FieldOrderOrigin, FieldsStopped, PresentationFailure, PresentationField,
    PresentationIntervalOrigin, PresentationModel, PresentationOrder, PresentationReport,
    SourceSample,
};

use crate::mapping::{self, Clock};

/// The named assumption shown in every output of a file whose fields were measured.
pub const ASSUMPTION: &str = "spatial-bob-repeat repeats rows from the same field at exact half-picture intervals. This measures a declared reconstruction; it does not identify an unknown player's display or distinguish static fine detail from field flashes.";

/// The field measurement as the report states it: the model, its counts, where it stopped if it
/// did, and the source picture and field of each failure of `entries`, the fields' own. A
/// rule set's failures found in the fields follow those of `frames`, its entries measured on the
/// frames as decoded. The source picture is described with `stated`, the transfer function the
/// file states, which the fields lose when they are measured on another display.
#[expect(
    clippy::too_many_arguments,
    reason = "each argument is one part of the field measurement or of the stream it came from"
)]
pub fn report(
    state: PresentationState,
    stopped: Option<FieldsStopped>,
    entries: &[mapping::Entry],
    frames: &[mapping::Entry],
    clock: Clock,
    notes: &Notes,
    stated: Transfer,
    stream: mapping::Stream<'_>,
) -> Result<PresentationReport, String> {
    let locate = |frame: FrameTime| -> Result<SourceSample, String> {
        let origin = state.source_at(frame.frame).ok_or_else(|| {
            format!(
                "the field check cannot find the source picture and field for sample {}",
                frame.frame
            )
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
    for (position, entry) in entries.iter().enumerate() {
        let before = frames
            .get(position)
            .filter(|frames| frames.result.id == entry.result.id)
            .map(|frames| frames.result.failures.len())
            .ok_or_else(|| {
                format!(
                    "the frame check has no matching result for {} at position {}",
                    entry.result.id,
                    position + 1
                )
            })?;
        if entry.result.failures.len() != entry.stills.len() {
            return Err(format!(
                "the field check for {} needs one still frame per failure. \
                 The still frame count was {} instead of {}",
                entry.result.id,
                entry.stills.len(),
                entry.result.failures.len()
            ));
        }
        for (index, (failure, still)) in entry.result.failures.iter().zip(&entry.stills).enumerate()
        {
            failures.push(PresentationFailure {
                rule_set: entry.result.id.clone(),
                failure: (before + index) as u64,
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
        source_video: mapping::video(
            &FrameFormat {
                colour: ColourDescription {
                    transfer: stated,
                    ..state.source_format.colour
                },
                ..state.source_format
            },
            None,
            notes,
            clock,
            mapping::Stream {
                frames: state.source_pictures,
                ..stream
            },
        )
        .map_err(|error| error.to_string())?,
        source_field_order: match state.field_order {
            FieldOrder::TopFieldFirst => PresentationOrder::TopFieldFirst,
            FieldOrder::BottomFieldFirst => PresentationOrder::BottomFieldFirst,
            FieldOrder::Progressive => PresentationOrder::Progressive,
        },
        field_order_origin: match state.field_order_source {
            FieldOrderSource::Decoder => FieldOrderOrigin::DecoderOutput,
            FieldOrderSource::PictureHeader => FieldOrderOrigin::PictureHeader,
            FieldOrderSource::CodedOrder => FieldOrderOrigin::CodedOrder,
        },
        analysis_field_order: PresentationOrder::Progressive,
        source_pictures: state.source_pictures,
        samples: state.samples,
        stopped,
        interval_origin: match state.interval_origin {
            IntervalOrigin::AviStreamHeader => PresentationIntervalOrigin::AviStreamHeader,
            IntervalOrigin::Mpeg2Sequence => PresentationIntervalOrigin::Mpeg2Sequence,
            IntervalOrigin::H264Vui => PresentationIntervalOrigin::H264Vui,
            IntervalOrigin::MxfEditRate => PresentationIntervalOrigin::MxfEditRate,
            IntervalOrigin::Mp4SampleTable => PresentationIntervalOrigin::Mp4SampleTable,
            IntervalOrigin::CallerDeclared => PresentationIntervalOrigin::CallerDeclared,
        },
        failures,
    })
}

#[cfg(test)]
mod tests {
    use super::{FieldOrder, FieldOrderSource, IntervalOrigin, Notes, PresentationState, report};

    /// The fields of a file that states a display gamma of 2.8 are given the transfer function of
    /// SDR video to measure them on a television. The source picture the report describes is
    /// still the file's, with the transfer function it states.
    #[test]
    fn the_source_picture_keeps_the_transfer_function_the_file_states() {
        use seizurecheck_core::colour::{ColourDescription, Transfer};
        use seizurecheck_core::frame::FrameFormat;

        let (format, clock, fields) = crate::mapping::tests::flash_entries();
        let on_a_television = FrameFormat {
            field_order: FieldOrder::TopFieldFirst,
            colour: ColourDescription {
                transfer: Transfer::SdrVideo,
                ..format.colour
            },
            ..format
        };
        let state = PresentationState {
            source_format: on_a_television,
            analysis_format: on_a_television,
            field_order: FieldOrder::TopFieldFirst,
            field_order_source: FieldOrderSource::Decoder,
            interval_origin: IntervalOrigin::CallerDeclared,
            // Enough fields for every still of the entries.
            samples: 2_048,
            source_pictures: 1_024,
        };

        let presentation = report(
            state,
            None,
            &fields,
            &fields,
            clock,
            &Notes::default(),
            Transfer::Gamma28,
            crate::mapping::Stream {
                codec: "mpeg2video",
                container: "mxf",
                index: 0,
                frames: 1_024,
                start_timecode: None,
            },
        )
        .expect("a complete field measurement");

        assert_eq!(presentation.source_video.colour.transfer, "bt470bg");
    }

    #[test]
    fn missing_field_details_name_what_the_report_needs() {
        let (format, clock, mut fields) = crate::mapping::tests::flash_entries();
        let state = PresentationState {
            source_format: seizurecheck_core::frame::FrameFormat {
                field_order: FieldOrder::TopFieldFirst,
                ..format
            },
            analysis_format: format,
            field_order: FieldOrder::TopFieldFirst,
            field_order_source: FieldOrderSource::Decoder,
            interval_origin: IntervalOrigin::CallerDeclared,
            samples: 6,
            source_pictures: 3,
        };
        let frames = fields.clone();
        let problem = |entries: &[crate::mapping::Entry], frames: &[crate::mapping::Entry]| {
            report(
                state,
                None,
                entries,
                frames,
                clock,
                &Notes::default(),
                format.colour.transfer,
                crate::mapping::Stream {
                    codec: "mpeg2video",
                    container: "mxf",
                    index: 0,
                    frames: 3,
                    start_timecode: None,
                },
            )
            .expect_err("the field results are incomplete")
        };
        assert_eq!(
            problem(&fields, &[]),
            "the frame check has no matching result for wcag-2-2-sc-2-3-1 at position 1"
        );
        fields[0].stills[0].frame.frame = 7;
        assert_eq!(
            problem(&fields, &frames),
            "the field check cannot find the source picture and field for sample 7"
        );
        let failures = fields[0].result.failures.len();
        fields[0].stills.clear();
        assert_eq!(
            problem(&fields, &frames),
            format!(
                "the field check for wcag-2-2-sc-2-3-1 needs one still frame per failure. \
                 The still frame count was 0 instead of {failures}"
            )
        );
    }
}
