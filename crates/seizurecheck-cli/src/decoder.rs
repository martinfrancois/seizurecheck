//! What the decoder decided for a file that the file did not state, as interpretations every
//! verdict lists. Each names the decision record of the decoder that settles it. Why they are
//! interpretations: `docs/adr/0111-what-the-decoder-decided-is-an-interpretation-of-every-verdict.md`.

use seizurecheck_core::frame::{FieldOrder, Timestamp};
use seizurecheck_decode::{
    AvcIntraSet, DisplayMatrix, LeadingPictures, Notes, Options, OtherShapes, PlayCount, VideoInfo,
    pixel_shape,
};
use seizurecheck_report::{Interpretation, LenientReading, NotCovered, NotCoveredId, Time};

use crate::mapping::Clock;

/// The interpretations for a file the decoder read with `options`, given what it says about the
/// file and what it noted while it read every frame. `clock` gives the times from the first
/// frame. The stream and the backdrop are taken to be the defaults the decision records describe.
pub fn interpretations(
    info: &VideoInfo,
    notes: &Notes,
    options: &Options,
    clock: Clock,
) -> Vec<Interpretation> {
    let mut found: Vec<Interpretation> = untagged_colour(info).into_iter().collect();
    found.extend(avc_intra_range(info));
    if notes.estimated_timestamps > 0 {
        found.push(interpretation(
            "frames-without-a-stored-time",
            "frames without a stored time placed where the frame before ended",
            format!(
                "{} without a stored time {} placed where the frame before ended.",
                frames(notes.estimated_timestamps),
                were(notes.estimated_timestamps)
            ),
            "docs/adr/0077-frame-times-are-exact-also-when-the-container-rounds-them.md",
        ));
    }
    found.extend(placed_by_decoding_time(notes, clock));
    if notes.rounded_frame_delays > 0 {
        found.push(interpretation(
            "frame-delays-rounded",
            "animated PNG frame delays rounded to 1/100,000 s",
            format!(
                "{} of the animated PNG {} rounded to 1/100,000 s, because no time base of 32 \
                 bits holds every delay of the file exactly.",
                count(notes.rounded_frame_delays, "frame delay", "frame delays"),
                were(notes.rounded_frame_delays)
            ),
            "docs/adr/0170-animated-png-delays-reach-the-analysis-at-their-stored-fraction.md",
        ));
    }
    if notes.lengthened_frame_delays > 0 {
        found.push(interpretation(
            "short-frame-delays-shown-for-100-ms",
            "short frame delays analysed as the 100 ms browsers show",
            format!(
                "{} of the animated image {} 0 or so short that Chromium, Firefox and Safari \
                 show the frame for 100 ms, and {} analysed so.",
                count(notes.lengthened_frame_delays, "frame delay", "frame delays"),
                were(notes.lengthened_frame_delays),
                were(notes.lengthened_frame_delays)
            ),
            "docs/adr/0224-a-looping-image-shows-a-short-frame-delay-for-100-ms-as-browsers-do.md",
        ));
    }
    found.extend(zero_stuffing(notes));
    found.extend(left_out_at_the_start(notes));
    found.extend(b_pictures_left_out(notes));
    found.extend(last_picture_left_out(notes));
    found.extend(left_out_before_the_first_random_access_picture(notes));
    found.extend(leading_pictures_left_out(info, notes));
    found.extend(dropped_pictures(info, notes));
    found.extend(match options.other_shapes {
        OtherShapes::Refused => enlarged_frames(info, notes, clock),
        OtherShapes::Fitted => Some(fitted_shapes(info)),
        OtherShapes::Stretched => Some(stretched_shapes(info)),
    });
    if notes.transparent_frames > 0 {
        found.push(interpretation(
            "transparent-pixels-on-a-white-backdrop",
            "transparent pixels on a white backdrop",
            format!(
                "{} transparent pixels, which were put on a white backdrop.",
                frames_have(notes.transparent_frames)
            ),
            "docs/adr/0076-transparent-pictures-are-put-on-a-white-backdrop.md",
        ));
    }
    found.extend(analysed_as_a_loop(info, options));
    if notes.frames_with_other_field_order > 0 {
        found.push(interpretation(
            "frames-in-another-field-order",
            "frames of another field order analysed like the first frame",
            format!(
                "{} another field order than the first frame and {} analysed like it.",
                frames_have(notes.frames_with_other_field_order),
                were(notes.frames_with_other_field_order)
            ),
            "docs/adr/0073-decoding-is-an-iterator-of-frames-behind-one-type.md",
        ));
    }
    if notes.packets_without_data > 0 {
        found.push(interpretation(
            "packets-without-data-repeat-a-frame",
            "empty Theora packets read as a repeat of the frame before",
            format!(
                "{} of the Theora stream held no data and {} read as a repeat of the frame \
                 before.",
                count(notes.packets_without_data, "packet", "packets"),
                were(notes.packets_without_data)
            ),
            "docs/adr/0080-an-error-in-ffmpegs-log-ends-the-decoding.md",
        ));
    }
    found.extend(one_of_several_streams(info));
    found.extend(picture_turned(info));
    found.extend(pixels_made_square(info, notes));
    found
}

/// The record of the loop interpretation when it names a play count. It links ADR 0078.
const PLAY_COUNT_RECORD: &str = "docs/adr/0205-the-play-count-an-animated-image-states-is-reported-and-the-analysis-still-loops.md";

/// The loop an animated image was analysed as, with how often the file states that it plays.
fn analysed_as_a_loop(info: &VideoInfo, options: &Options) -> Option<Interpretation> {
    info.animated_image.then(|| {
        let (image, record) = match info.play_count {
            None => (
                "an animated image, which a viewer sees as a loop".to_owned(),
                "docs/adr/0078-animated-images-are-analysed-as-loops.md",
            ),
            Some(PlayCount::Forever) => (
                "an animated image that states it plays for ever".to_owned(),
                PLAY_COUNT_RECORD,
            ),
            Some(PlayCount::Times(plays)) => (
                format!(
                    "an animated image that states it plays {}, and a reload plays it again",
                    match plays.get() {
                        1 => "once".to_owned(),
                        plays => format!("{plays} times"),
                    }
                ),
                PLAY_COUNT_RECORD,
            ),
        };
        interpretation(
            "animated-image-repeated-as-a-loop",
            "the animated image analysed as a loop",
            format!(
                "The file is {image}, so its frames were analysed as a loop that runs {} s past \
                 the end of the first pass.",
                options.loop_tail.as_secs()
            ),
            record,
        )
    })
}

/// The stream analysed, when the file has more than one video stream.
fn one_of_several_streams(info: &VideoInfo) -> Option<Interpretation> {
    (info.video_streams > 1).then(|| Interpretation {
        // Another stream is another video, not another reading of this one.
        lenient_reading: LenientReading::None,
        stricter_side: false,
        ..interpretation(
            "one-of-several-video-streams",
            "the video stream that FFmpeg-based players show",
            several_streams(info),
            "docs/adr/0082-the-video-stream-is-the-one-ffmpeg-picks.md",
        )
    })
}

/// Where frames from `first` to `last` are, for the end of a clause. A time before the first frame
/// or too large to write leaves the place out, never the note.
pub fn place(clock: Clock, first: Timestamp, last: Timestamp) -> String {
    let time = |timestamp| {
        let seconds = clock.seconds(timestamp).ok()?;
        Some(Time::new(seconds.numerator(), seconds.denominator()).in_words())
    };
    match (time(first), time(last)) {
        (Some(first), Some(last)) if first == last => format!(", at {first}"),
        (Some(first), Some(last)) => format!(", between {first} and {last}"),
        _ => String::new(),
    }
}

/// The frames whose stored time did not rise and that the decoding times placed, with where they
/// are.
fn placed_by_decoding_time(notes: &Notes, clock: Clock) -> Option<Interpretation> {
    let placed = notes.placed_frames?;
    let place = place(clock, placed.first, placed.last);
    Some(interpretation(
        "frame-times-from-the-decoding-times",
        "frame times that did not rise placed by the decoding times",
        format!(
            "{} a stored time that was not after the time of the frame before, and the decoder \
             placed {} one frame after the frame before by the decoding times the file \
             gives{place}.",
            count(placed.count, "frame had", "frames had"),
            if placed.count == 1 { "it" } else { "them" },
        ),
        "docs/adr/0168-the-frame-after-a-placed-repeated-time-may-take-its-decoding-time-too.md",
    ))
}

/// The colour tags the file left out, which the decoder filled in by its rule.
fn untagged_colour(info: &VideoInfo) -> Option<Interpretation> {
    let tags = &info.tagged;
    // An interpretation of its own says that seizurecheck does not follow the range stated there.
    let range_stated = info.avc_intra_set == Some(AvcIntraSet::OfTheStream);
    let untagged: Vec<&str> = [
        (tags.primaries.is_none(), "primaries"),
        (tags.transfer.is_none(), "transfer function"),
        (tags.matrix.is_none(), "matrix"),
        (tags.range.is_none() && !range_stated, "range"),
    ]
    .into_iter()
    .filter_map(|(missing, name)| missing.then_some(name))
    .collect();
    let (files, record) = if info.animated_image {
        (
            "animated images without colour tags, which reads them as sRGB",
            "docs/adr/0562-an-animated-image-without-colour-tags-is-read-as-srgb.md",
        )
    } else {
        (
            "files without colour tags",
            "docs/adr/0075-colour-tags-are-taken-as-stated-or-refused-by-name.md",
        )
    };
    (!untagged.is_empty()).then(|| {
        interpretation(
            "colour-without-a-tag",
            "colour tags the file leaves out taken from seizurecheck's rule for untagged files",
            format!(
                "The file does not state its colour {}, so seizurecheck took them from its rule for \
                 {files}.",
                list(&untagged)
            ),
            record,
        )
    })
}

/// The full range of an AVC-Intra stream, which seizurecheck does not take for that of the picture:
/// FFmpeg supplies it with the parameter sets the stream leaves out, or the stream's own set
/// states it.
fn avc_intra_range(info: &VideoInfo) -> Option<Interpretation> {
    info.avc_intra_set.map(|set| match set {
        AvcIntraSet::SuppliedByFfmpeg => interpretation(
            "avc-intra-without-parameter-sets",
            "AVC-Intra without parameter sets measured at the narrow range",
            "The AVC-Intra stream carries no parameter sets. FFmpeg decodes it with a set that \
             states the full range, which players that use FFmpeg show. seizurecheck measured the \
             narrow range, which AVC-Intra pictures have as a rule."
                .to_owned(),
            "docs/adr/0505-avc-intra-without-parameter-sets-is-read-as-a-stream-without-colour-tags.md",
        ),
        AvcIntraSet::OfTheStream => interpretation(
            "avc-intra-full-range-not-followed",
            "AVC-Intra that states the full range measured at the narrow range",
            "The parameter set of the AVC-Intra stream states the full range, as such sets do \
             although the picture has the narrow range as a rule. Players that follow it show the \
             full range. seizurecheck measured the narrow range."
                .to_owned(),
            "docs/adr/0506-the-full-range-an-avc-intra-stream-states-is-not-followed.md",
        ),
    })
}

/// The turn or mirror image the file asks for, which the analysis applied.
fn picture_turned(info: &VideoInfo) -> Option<Interpretation> {
    let Some(DisplayMatrix::Orientation(orientation)) = info.display_matrix else {
        return None;
    };
    Some(interpretation(
        "picture-turned-as-the-file-asks",
        "the picture turned and mirrored as the file asks",
        format!(
            "The file asks for its picture to be {}, and the analysis used the picture as a \
             player shows it, so the windows, the stripes and the places in this report are \
             those of the picture as shown.",
            orientation.in_words()
        ),
        "docs/adr/0365-the-picture-is-turned-and-mirrored-as-the-file-asks.md",
    ))
}

/// A pixel shape the file states that is not square, which the analysis applied by repeating
/// whole columns or rows. A shape so near square that the stretched size rounds to the stored one
/// repeats none and gets no interpretation.
fn pixels_made_square(info: &VideoInfo, notes: &Notes) -> Option<Interpretation> {
    let stored = (info.format.width, info.format.height);
    let shape = info
        .sample_aspect_ratio
        .filter(|&shape| pixel_shape::square_size(Some(shape), stored.0, stored.1) != stored)
        .or(notes.pixels_made_square)?;
    let repeated = if shape.numerator > shape.denominator {
        "columns"
    } else {
        "rows"
    };
    Some(interpretation(
        "picture-stretched-to-square-pixels",
        "the picture stretched to square pixels as the file asks",
        format!(
            "The file states a pixel shape of {}:{}, width to height, and the analysis repeated \
             whole {repeated} to make the pixels square, as a player stretches the picture, so \
             the windows, the stripes and the places in this report are those of the picture as \
             shown.",
            shape.numerator, shape.denominator
        ),
        "docs/adr/0436-the-picture-is-stretched-to-square-pixels-by-repeating-whole-columns-or-rows.md",
    ))
}

/// Why a file gets no verdict for the shape of its pixels, or `None` for a file whose pixels
/// seizurecheck makes square or that are square: a shape that only the header of a picture
/// format states, which players disagree on, or one that stretches the picture more than
/// [`pixel_shape::MOST_STRETCH`] times. Why:
/// `docs/adr/0436-the-picture-is-stretched-to-square-pixels-by-repeating-whole-columns-or-rows.md`.
pub fn pixel_shape_refusal(info: &VideoInfo) -> Option<String> {
    if info.pixel_shape_in_a_picture_header {
        return Some(
            "the picture's header states that its pixels are not square. Web browsers ignore \
             this and show square pixels, while the ffmpeg program stretches the picture, so \
             seizurecheck cannot tell how it is shown"
                .to_owned(),
        );
    }
    let shape = info
        .sample_aspect_ratio
        .filter(|&shape| !pixel_shape::within_reach(shape))?;
    Some(format!(
        "the file states a pixel shape of {}:{}, width to height, which stretches the picture \
         more than {most} times. seizurecheck makes pixels square by repeating whole columns or \
         rows only for a shape that stretches the picture at most {most} times, so it cannot \
         analyse the picture as shown",
        shape.numerator,
        shape.denominator,
        most = pixel_shape::MOST_STRETCH
    ))
}

/// Whether the file may hold two interlaced fields in a frame: the first frame, which every frame
/// is analysed like, another frame that `notes` counts for its other field order, or the stream's
/// parameters say so. The report then names flashes between the fields as not checked, see
/// `docs/adr/0159-the-report-names-moving-flashes-and-interlaced-fields-as-not-checked.md`.
pub fn has_interlaced_frames(info: &VideoInfo, notes: &Notes) -> bool {
    let interlaced = |order: FieldOrder| order != FieldOrder::Progressive;
    interlaced(info.format.field_order)
        || notes.frames_with_other_field_order > 0
        || info.stated_field_order.is_some_and(interlaced)
}

/// Why a file whose container asks a player to crop the picture gets no verdict, or `None` for a
/// file without such a crop. Players differ on whether they apply it, so seizurecheck cannot tell
/// which picture a viewer sees. Why:
/// `docs/adr/0204-a-file-whose-container-states-a-crop-gets-no-verdict.md`.
pub fn container_crop_refusal(info: &VideoInfo) -> Option<String> {
    info.container_crop.map(|crop| {
        format!(
            "the container asks a player to crop the picture, by {} rows at the top, {} at the \
             bottom, {} columns at the left and {} at the right. Players differ on whether they \
             crop it, so seizurecheck cannot tell which picture is shown",
            crop.top, crop.bottom, crop.left, crop.right
        )
    })
}

/// Why a file whose display matrix asks for more than a turn by a multiple of 90 degrees and a
/// mirror gets no verdict, or `None` for any other file. Only a resampling shows such a picture,
/// so the analysis cannot get it as shown. Why:
/// `docs/adr/0365-the-picture-is-turned-and-mirrored-as-the-file-asks.md`.
pub fn turn_refusal(info: &VideoInfo) -> Option<String> {
    let asks = match info.display_matrix {
        Some(DisplayMatrix::Angle(degrees)) => {
            format!("to turn the picture by {degrees} degrees counter-clockwise")
        }
        Some(DisplayMatrix::Distortion) => "to stretch or slant the picture, or to turn it by a \
                                            fraction of a degree off a quarter turn"
            .to_owned(),
        Some(DisplayMatrix::Orientation(_)) | None => return None,
    };
    Some(format!(
        "the file asks a player {asks}. seizurecheck turns a picture only by a multiple of 90 \
         degrees, which moves its pixels without changing them, so it cannot analyse the picture \
         as shown"
    ))
}

/// What the summary says about a file with more than one video stream, or `None`.
pub fn several_streams_notice(info: &VideoInfo) -> Option<String> {
    (info.video_streams > 1).then(|| several_streams(info))
}

fn several_streams(info: &VideoInfo) -> String {
    format!(
        "The file has {} video streams, and seizurecheck analysed stream {}, the one FFmpeg-based \
         players show. The verdicts say nothing about the others.",
        info.video_streams, info.stream
    )
}

/// What the decoder did not give to the analysis and no field of the report's video says, for the
/// list of what a pass does not cover.
pub fn not_analysed(info: &VideoInfo, notes: &Notes) -> Vec<NotCovered> {
    let last_picture = notes.last_picture_cut_short.then(|| {
        NotCovered::new(
            NotCoveredId::LastPictureLeftOut,
            "the last picture of the video, which the file holds only in part. A player may show \
             that part",
        )
    });
    let other_streams = several_streams_notice(info)
        .map(|words| NotCovered::new(NotCoveredId::OtherVideoStreams, words));
    last_picture.into_iter().chain(other_streams).collect()
}

/// The zero bytes the decoder read as stuffing, with how many pictures had them and where the
/// first is.
fn zero_stuffing(notes: &Notes) -> Option<Interpretation> {
    let stuffing = notes.zero_stuffing?;
    let which = if stuffing.pictures == 1 {
        "in"
    } else {
        "the first in"
    };
    let place = stuffing
        .first_byte
        .map_or_default(|byte| format!(", {which} the packet that starts at byte {byte}"));
    Some(interpretation(
        "zero-bytes-read-as-stuffing",
        "zero bytes after the last slice of an MPEG picture read as stuffing",
        format!(
            "The zero bytes after the last slice of {} of the MPEG video were read as \
             stuffing{place}, because the pictures around them are numbered without a gap.",
            count(stuffing.pictures, "picture", "pictures"),
        ),
        "docs/adr/0183-zero-stuffing-is-judged-by-the-order-the-pictures-are-shown-in.md",
    ))
}

/// The record that decides what seizurecheck leaves out of an MPEG recording cut out of a longer
/// stream, which each interpretation of what was left out points to.
const CUT_RECORDINGS_RECORD: &str =
    "docs/adr/0198-an-mpeg-recording-cut-out-of-a-longer-stream-is-analysed-between-its-cuts.md";

/// The packets left out at the start of an MPEG video that starts inside a sequence.
fn left_out_at_the_start(notes: &Notes) -> Option<Interpretation> {
    let packets = notes.packets_before_the_first_sequence_header;
    let (the_first, them) = if packets == 1 {
        ("the first packet".to_owned(), "it")
    } else {
        (format!("the first {packets} packets"), "them")
    };
    (packets > 0).then(|| {
        interpretation(
            "start-of-a-cut-recording-left-out",
            "the start of the MPEG video left out up to its first sequence header",
            format!(
                "The MPEG video starts inside a sequence, as a recording cut out of a longer \
                 stream does. seizurecheck left out {the_first} of the video, up to its first \
                 sequence header, and did not analyse {them}: the file does not hold what \
                 decoding {them} takes. A player may show pictures from {them}. The times of \
                 this report count from the first frame analysed."
            ),
            CUT_RECORDINGS_RECORD,
        )
    })
}

/// The B pictures at the start of an MPEG video that FFmpeg left out.
fn b_pictures_left_out(notes: &Notes) -> Option<Interpretation> {
    let pictures = notes.b_pictures_without_a_forward_reference;
    let (are, predict, them) = if pictures == 1 {
        ("is", "predicts", "it")
    } else {
        ("are", "predict", "them")
    };
    (pictures > 0).then(|| {
        interpretation(
            "b-pictures-before-the-first-i-picture-left-out",
            "the B pictures shown before the first I picture of the MPEG video left out",
            format!(
                "{} of the MPEG video {are} shown before the first I picture that was decoded \
                 and {predict} from a picture before it, which the file does not hold or \
                 seizurecheck left out. FFmpeg does not decode {them}, so seizurecheck did not analyse \
                 {them}. A player may show {them}.",
                count(pictures, "B picture", "B pictures"),
            ),
            CUT_RECORDINGS_RECORD,
        )
    })
}

/// The last picture of an MPEG video that was left out because it is cut short.
fn last_picture_left_out(notes: &Notes) -> Option<Interpretation> {
    notes.last_picture_cut_short.then(|| {
        interpretation(
            "cut-last-picture-left-out",
            "the last picture of the MPEG video left out because it is cut short",
            "The last picture the MPEG video stores stops before its last row, as in a \
             recording that stops inside a picture. seizurecheck left it out and did not analyse \
             it. A player may show the part of it the file holds. If it is a B picture, a \
             player shows it before the last frame analysed."
                .to_owned(),
            CUT_RECORDINGS_RECORD,
        )
    })
}

/// The record that decides where seizurecheck starts an H.264 or HEVC recording that starts
/// inside a longer stream, which each interpretation of what was left out there points to.
const START_INSIDE_A_STREAM_RECORD: &str = "docs/adr/0443-an-h264-or-hevc-recording-that-starts-inside-a-stream-is-analysed-from-its-first-random-access-picture.md";

/// The record that decides what counts of the pictures of a VVC stream that FFmpeg does not return.
const LEFT_OUT_OF_A_VVC_STREAM_RECORD: &str =
    "docs/adr/0625-the-pictures-of-a-vvc-stream-that-ffmpeg-does-not-return-are-counted.md";

/// The packets left out at the start of an H.264 or HEVC video that starts inside a longer
/// stream.
fn left_out_before_the_first_random_access_picture(notes: &Notes) -> Option<Interpretation> {
    let packets = notes.packets_before_the_first_random_access_picture;
    let (the_first, them) = if packets == 1 {
        ("the first packet".to_owned(), "it")
    } else {
        (format!("the first {packets} packets"), "them")
    };
    (packets > 0).then(|| {
        interpretation(
            "start-before-the-first-random-access-picture-left-out",
            "the start of the video left out up to its first random access picture",
            format!(
                "The video starts inside a longer stream, as a recording of a broadcast does. \
                 seizurecheck left out {the_first} of the video, up to its first picture that \
                 decoding can start at, and did not analyse {them}: the file does not hold what \
                 decoding {them} takes. A player may show pictures from {them}. The times of \
                 this report count from the first frame analysed."
            ),
            START_INSIDE_A_STREAM_RECORD,
        )
    })
}

/// The pictures at the start of an H.264, HEVC or VVC video that FFmpeg left out because they predict
/// from pictures before it.
fn leading_pictures_left_out(info: &VideoInfo, notes: &Notes) -> Option<Interpretation> {
    let left_out = notes.leading_pictures_left_out?;
    let applied_reading = match left_out {
        LeadingPictures::Uncounted => {
            "the pictures FFmpeg may have left out near the start of the video not analysed"
        }
        LeadingPictures::Counted(_) => {
            "the pictures shown before the first random access picture of the video left out"
        }
        LeadingPictures::BeforeTheRecoveryPoint(_) => {
            "the pictures before the first recovery point of the video left out"
        }
    };
    let title = match left_out {
        LeadingPictures::Counted(0) | LeadingPictures::BeforeTheRecoveryPoint(0) => return None,
        LeadingPictures::Counted(1) => "1 picture of the video is shown before the first \
             picture that decoding started at and predicts from a picture before it, which the \
             file does not hold or seizurecheck left out. FFmpeg does not return it, so \
             seizurecheck did not analyse it. A player may show it."
            .to_owned(),
        LeadingPictures::Counted(number) => format!(
            "{} of the video are shown before the first picture that decoding started at and \
             predict from a picture before it, which the file does not hold or seizurecheck left \
             out. FFmpeg does not return them, so seizurecheck did not analyse them. A player may \
             show them.",
            count(number, "picture", "pictures")
        ),
        LeadingPictures::BeforeTheRecoveryPoint(number) => {
            let (come, predict, them) = if number == 1 {
                ("comes", "predicts", "it")
            } else {
                ("come", "predict", "them")
            };
            format!(
                "{} at the start of the video {come} before the point from which every picture can \
                 be decoded whole, and {predict} from pictures the file does not hold. FFmpeg does \
                 not return {them}, so seizurecheck did not analyse {them}. A player may show \
                 {them}.",
                count(number, "picture", "pictures")
            )
        }
        LeadingPictures::Uncounted => "seizurecheck cannot tell how many pictures near the start \
             of the video FFmpeg left out, if any. FFmpeg does not return pictures that are shown \
             before the first picture that decoding started at and predict from a picture before \
             it, which the file does not hold or seizurecheck left out. seizurecheck did not \
             analyse such pictures. A player may show them."
            .to_owned(),
    };
    Some(interpretation(
        "leading-pictures-left-out",
        applied_reading,
        title,
        if info.codec == "vvc" {
            LEFT_OUT_OF_A_VVC_STREAM_RECORD
        } else {
            START_INSIDE_A_STREAM_RECORD
        },
    ))
}

/// The pictures FFmpeg dropped where a coded video sequence starts inside an HEVC or VVC video.
fn dropped_pictures(info: &VideoInfo, notes: &Notes) -> Option<Interpretation> {
    notes.dropped_pictures.map(|dropped| {
        let one = dropped.count == 1;
        let (marked, record) = if info.codec == "vvc" {
            (
                " A VVC stream can also mark a picture as not to be shown, and seizurecheck does not \
                 read that mark, so the number can include such pictures.",
                LEFT_OUT_OF_A_VVC_STREAM_RECORD,
            )
        } else {
            (
                "",
                "docs/adr/0484-pictures-ffmpeg-drops-where-an-hevc-sequence-starts-are-counted.md",
            )
        };
        interpretation(
            "pictures-dropped-at-a-sequence-start",
            "the pictures FFmpeg drops where a sequence starts inside the video left out",
            format!(
                "FFmpeg dropped {} of the video at {}, as a file has where it joins two \
                 recordings: pictures that predict from pictures before that place, or that still \
                 waited to be shown when it came.{marked} seizurecheck did not analyse {}. A \
                 player may show {}.",
                count(dropped.count, "picture", "pictures"),
                if dropped.places == 1 {
                    "the start of a sequence inside it".to_owned()
                } else {
                    format!("the starts of {} sequences inside it", dropped.places)
                },
                if one { "it" } else { "them" },
                if one { "it" } else { "them" },
            ),
            record,
        )
    })
}

/// The frames whose picture was enlarged to the largest one the analysis read.
fn enlarged_frames(info: &VideoInfo, notes: &Notes, clock: Clock) -> Option<Interpretation> {
    let enlarged = notes.enlarged_frames?;
    let place = place(clock, enlarged.first, enlarged.last);
    Some(interpretation(
        "pictures-of-another-size-enlarged",
        "pictures of another size enlarged to the largest picture the analysis read",
        format!(
            "The picture size of the video changes. {} {} enlarged to the size of the largest \
             picture the analysis read, {} by {} square pixels, by repeating whole columns and \
             rows{place}. A player can show them smaller.",
            frames(enlarged.count),
            were(enlarged.count),
            info.format.width,
            info.format.height,
        ),
        "docs/adr/0563-pictures-of-another-size-are-enlarged-to-the-largest-picture-of-the-video.md",
    ))
}

/// The record of the frames for a video whose shape changes.
const SHAPES_RECORD: &str =
    "docs/adr/0613-a-video-whose-shape-changes-is-measured-in-frames-of-the-shape-of-the-screen.md";

/// Pictures of several shapes for a rule set that looks at a window on the screen.
fn fitted_shapes(info: &VideoInfo) -> Interpretation {
    let (width, height) = info.shown_size();
    interpretation(
        "pictures-of-several-shapes-fitted-into-the-screen",
        "pictures of several shapes fitted into the screen",
        format!(
            "The shape of the picture changes. By repeating whole columns and rows, each picture was \
             made as large as a frame of {width} by {height} square pixels holds. The rest of the \
             frame is black, as when a player fills the screen. The windows, sizes and places in this \
             report are those in that frame."
        ),
        SHAPES_RECORD,
    )
}

/// Pictures of several shapes for a rule set that limits a share of the picture, or on a web page that
/// draws each at one size.
fn stretched_shapes(info: &VideoInfo) -> Interpretation {
    let (width, height) = info.shown_size();
    interpretation(
        "pictures-of-several-shapes-stretched",
        "pictures of several shapes stretched to one frame",
        format!(
            "The shape of the picture changes. By repeating whole columns and rows, each picture was \
             stretched to fill a frame of {width} by {height} square pixels, so that everything covers \
             the same share of the frame as of its picture. The sizes, stripes and places in this report \
             are those in that frame."
        ),
        SHAPES_RECORD,
    )
}

/// An interpretation of the decoder, with the reading it applies in the few words that the
/// sentences of a report name it by. It decides which pictures the analysis reads, so its
/// lenient reading needs the file decoded again, which seizurecheck does not do, see
/// `docs/adr/0165-a-failure-says-which-interpretations-it-rests-on.md`.
pub fn interpretation(
    id: &str,
    applied_reading: &str,
    title: String,
    record: &str,
) -> Interpretation {
    Interpretation {
        id: id.to_owned(),
        title,
        applied_reading: applied_reading.to_owned(),
        record: record.to_owned(),
        lenient_reading: LenientReading::NotEvaluated,
        stricter_side: false,
    }
}

fn list(items: &[&str]) -> String {
    match items {
        [] => String::new(),
        [only] => (*only).to_owned(),
        [rest @ .., last] => format!("{} and {last}", rest.join(", ")),
    }
}

fn count(number: u64, one: &str, many: &str) -> String {
    if number == 1 {
        format!("1 {one}")
    } else {
        format!("{number} {many}")
    }
}

fn frames(number: u64) -> String {
    count(number, "frame", "frames")
}

fn frames_have(number: u64) -> String {
    if number == 1 {
        "1 frame has".to_owned()
    } else {
        format!("{number} frames have")
    }
}

fn were(number: u64) -> &'static str {
    if number == 1 { "was" } else { "were" }
}

#[cfg(test)]
mod tests {
    use std::num::NonZeroU32;
    use std::path::Path;
    use std::time::Duration;

    use seizurecheck_core::frame::{FieldOrder, TimeBase, Timestamp};
    use seizurecheck_decode::{
        DroppedPictures, EnlargedFrames, LeadingPictures, Notes, Options, PlacedFrames, PlayCount,
        Rational, VideoFile, VideoInfo, ZeroStuffing,
    };
    use seizurecheck_report::Interpretation;

    use super::{has_interlaced_frames, interpretations};
    use crate::mapping::Clock;

    /// Ticks of 1/90,000 s from the first frame, as the MP4 files made from HLS segments have.
    fn at(pts: i64) -> Timestamp {
        Timestamp {
            pts,
            time_base: TimeBase::new(1, 90_000).unwrap(),
        }
    }

    /// The interpretations for a fixture whose only facts are that it is not tagged and loops.
    fn found(notes: &Notes, options: &Options) -> Vec<Interpretation> {
        let path = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../seizurecheck-decode/tests/fixtures/media/apng-rgb-8.apng");
        let video = VideoFile::open(path).expect("the fixture opens");
        interpretations(
            video.info(),
            notes,
            options,
            Clock {
                first: at(0),
                grid: None,
                pass: None,
            },
        )
    }

    /// The sentence about frames that got their decoding time.
    fn placed(notes: &Notes) -> String {
        found(notes, &Options::default())
            .into_iter()
            .find(|interpretation| interpretation.id == "frame-times-from-the-decoding-times")
            .expect("the placed frames are an interpretation")
            .title
    }

    fn ids(notes: &Notes) -> Vec<String> {
        found(notes, &Options::default())
            .into_iter()
            .map(|interpretation| interpretation.id)
            .collect()
    }

    /// Notes with every count the decoder keeps above zero.
    fn every_note() -> Notes {
        Notes {
            estimated_timestamps: 1,
            transparent_frames: 2,
            frames_with_other_field_order: 3,
            repeated_passes: 4,
            first_pass_end: Some(at(7)),
            packets_without_data: 5,
            placed_frames: Some(PlacedFrames {
                count: 6,
                first: at(21_600),
                last: at(2_304_000),
            }),
            rounded_frame_delays: 6,
            lengthened_frame_delays: 12,
            empty_frame_slots: None,
            dropped_pictures: Some(DroppedPictures {
                count: 15,
                places: 2,
                first: at(3_600),
                last: at(7_200),
            }),
            enlarged_frames: Some(EnlargedFrames {
                count: 16,
                first: at(3_600),
                last: at(7_200),
            }),
            pixels_made_square: None,
            crop_changes: false,
            field_order_unstated: false,
            frame_rate_held: None,
            zero_stuffing: Some(ZeroStuffing {
                pictures: 7,
                first_byte: Some(8),
            }),
            packets_before_the_first_sequence_header: 10,
            b_pictures_without_a_forward_reference: 11,
            last_picture_cut_short: true,
            packets_before_the_first_random_access_picture: 13,
            leading_pictures_left_out: Some(LeadingPictures::Counted(14)),
            start_left_out_length: Some(at(1_800)),
            unstated_length: None,
        }
    }

    #[test]
    fn each_note_of_the_decoder_is_an_interpretation() {
        // The repeated passes of a loop give no interpretation of their own: the loop of an
        // animated image covers them.
        assert_eq!(
            ids(&every_note()),
            [
                "colour-without-a-tag",
                "frames-without-a-stored-time",
                "frame-times-from-the-decoding-times",
                "frame-delays-rounded",
                "short-frame-delays-shown-for-100-ms",
                "zero-bytes-read-as-stuffing",
                "start-of-a-cut-recording-left-out",
                "b-pictures-before-the-first-i-picture-left-out",
                "cut-last-picture-left-out",
                "start-before-the-first-random-access-picture-left-out",
                "leading-pictures-left-out",
                "pictures-dropped-at-a-sequence-start",
                "pictures-of-another-size-enlarged",
                "transparent-pixels-on-a-white-backdrop",
                "animated-image-repeated-as-a-loop",
                "frames-in-another-field-order",
                "packets-without-data-repeat-a-frame",
            ]
        );
        assert_eq!(
            ids(&Notes::default()),
            ["colour-without-a-tag", "animated-image-repeated-as-a-loop"]
        );
    }

    #[test]
    fn each_interpretation_of_the_decoder_names_a_record_in_force() {
        // A report links every interpretation to its record. A superseded record no longer says
        // what the decoder does, so a reader who follows the link reads a rule that has gone.
        let repository = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        for interpretation in found(&every_note(), &Options::default()) {
            let record = &interpretation.record;
            let text = std::fs::read_to_string(repository.join(record))
                .unwrap_or_else(|error| panic!("{}: {record}: {error}", interpretation.id));
            assert_eq!(
                text.lines().nth(1),
                Some("status: accepted"),
                "{} links {record}",
                interpretation.id
            );
        }
    }

    fn info_of(fixture: &str) -> seizurecheck_decode::VideoInfo {
        let path = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../seizurecheck-decode/tests/fixtures/media")
            .join(fixture);
        VideoFile::open(path)
            .expect("the fixture opens")
            .info()
            .clone()
    }

    #[test]
    fn a_pixel_shape_is_named_only_when_whole_columns_or_rows_were_repeated() {
        // The fixture is 16 by 8 pixels. 34:33 stretches it to 16.48 pixels wide and 33:34 to
        // 8.24 pixels high, both of which round to the stored size, so no column or row repeats.
        let stretched = |numerator, denominator| {
            let info = VideoInfo {
                sample_aspect_ratio: Some(Rational {
                    numerator,
                    denominator,
                }),
                ..info_of("apng-rgb-8.apng")
            };
            interpretations(
                &info,
                &Notes::default(),
                &Options::default(),
                Clock {
                    first: at(0),
                    grid: None,
                    pass: None,
                },
            )
            .iter()
            .any(|interpretation| interpretation.id == "picture-stretched-to-square-pixels")
        };
        assert!(stretched(4, 3));
        assert!(stretched(3, 4));
        assert!(!stretched(34, 33));
        assert!(!stretched(33, 34));
    }

    #[test]
    fn a_file_has_interlaced_frames_when_a_frame_or_the_stream_s_parameters_say_so() {
        let progressive = info_of("apng-rgb-8.apng");
        assert!(!has_interlaced_frames(&progressive, &Notes::default()));
        let mixed = Notes {
            frames_with_other_field_order: 1,
            ..Notes::default()
        };
        assert!(has_interlaced_frames(&progressive, &mixed));
        let stated = VideoInfo {
            stated_field_order: Some(FieldOrder::BottomFieldFirst),
            ..progressive
        };
        assert!(has_interlaced_frames(&stated, &Notes::default()));
        assert!(has_interlaced_frames(
            &info_of("mpeg2-interlaced-tff.ts"),
            &Notes::default()
        ));
    }

    #[test]
    fn the_loop_lasts_as_long_as_the_options_say() {
        let options = Options {
            loop_tail: Duration::from_secs(3),
            ..Options::default()
        };

        let looped = found(&Notes::default(), &options)
            .into_iter()
            .find(|interpretation| interpretation.id == "animated-image-repeated-as-a-loop")
            .expect("the loop is an interpretation");
        assert!(looped.title.contains("runs 3 s past"), "{}", looped.title);
    }

    #[test]
    fn the_loop_names_how_often_the_file_states_that_it_plays() {
        let looped = |play_count| {
            let info = VideoInfo {
                play_count,
                ..info_of("apng-rgb-8.apng")
            };
            interpretations(
                &info,
                &Notes::default(),
                &Options::default(),
                Clock {
                    first: at(0),
                    grid: None,
                    pass: None,
                },
            )
            .into_iter()
            .find(|interpretation| interpretation.id == "animated-image-repeated-as-a-loop")
            .expect("the loop is an interpretation")
            .title
        };
        let times = |plays| Some(PlayCount::Times(NonZeroU32::new(plays).expect("plays")));
        let tail = "so its frames were analysed as a loop that runs 5 s past the end of the first \
                    pass.";
        for (stated, start) in [
            (
                None,
                "The file is an animated image, which a viewer sees as a loop, ",
            ),
            (
                Some(PlayCount::Forever),
                "The file is an animated image that states it plays for ever, ",
            ),
            (
                times(1),
                "The file is an animated image that states it plays once, and a reload plays it \
                 again, ",
            ),
            (
                times(3),
                "The file is an animated image that states it plays 3 times, and a reload plays \
                 it again, ",
            ),
        ] {
            assert_eq!(looped(stated), format!("{start}{tail}"), "{stated:?}");
        }
    }

    #[test]
    fn the_placed_frames_are_counted_and_located() {
        let one = Notes {
            placed_frames: Some(PlacedFrames {
                count: 1,
                first: at(21_600),
                last: at(21_600),
            }),
            ..Notes::default()
        };
        assert_eq!(
            placed(&one),
            "1 frame had a stored time that was not after the time of the frame before, and the \
             decoder placed it one frame after the frame before by the decoding times the file \
             gives, at 0:00.24."
        );
        // 25.64 s and one tick: a time is rounded down, as the HTML report rounds it.
        let several = Notes {
            placed_frames: Some(PlacedFrames {
                count: 6,
                first: at(21_600),
                last: at(2_307_601),
            }),
            ..Notes::default()
        };
        assert_eq!(
            placed(&several),
            "6 frames had a stored time that was not after the time of the frame before, and the \
             decoder placed them one frame after the frame before by the decoding times the file \
             gives, between 0:00.24 and 0:25.64."
        );
    }

    #[test]
    fn what_was_left_out_at_the_ends_of_a_cut_recording_is_said() {
        let title = |notes: Notes, id: &str| {
            found(&notes, &Options::default())
                .into_iter()
                .find(|interpretation| interpretation.id == id)
                .expect("what was left out is an interpretation")
                .title
        };
        let start = |packets| Notes {
            packets_before_the_first_sequence_header: packets,
            ..Notes::default()
        };
        assert_eq!(
            title(start(1), "start-of-a-cut-recording-left-out"),
            "The MPEG video starts inside a sequence, as a recording cut out of a longer stream \
             does. seizurecheck left out the first packet of the video, up to its first sequence \
             header, and did not analyse it: the file does not hold what decoding it takes. A \
             player may show pictures from it. The times of this report count from the first \
             frame analysed."
        );
        assert_eq!(
            title(start(12), "start-of-a-cut-recording-left-out"),
            "The MPEG video starts inside a sequence, as a recording cut out of a longer stream \
             does. seizurecheck left out the first 12 packets of the video, up to its first \
             sequence header, and did not analyse them: the file does not hold what decoding \
             them takes. A player may show pictures from them. The times of this report count \
             from the first frame analysed."
        );
        let b_pictures = |pictures| Notes {
            b_pictures_without_a_forward_reference: pictures,
            ..Notes::default()
        };
        assert_eq!(
            title(
                b_pictures(1),
                "b-pictures-before-the-first-i-picture-left-out"
            ),
            "1 B picture of the MPEG video is shown before the first I picture that was decoded \
             and predicts from a picture before it, which the file does not hold or seizurecheck \
             left out. FFmpeg does not decode it, so seizurecheck did not analyse it. A player may \
             show it."
        );
        assert_eq!(
            title(
                b_pictures(2),
                "b-pictures-before-the-first-i-picture-left-out"
            ),
            "2 B pictures of the MPEG video are shown before the first I picture that was \
             decoded and predict from a picture before it, which the file does not hold or \
             seizurecheck left out. FFmpeg does not decode them, so seizurecheck did not analyse them. \
             A player may show them."
        );
        let end = Notes {
            last_picture_cut_short: true,
            ..Notes::default()
        };
        assert_eq!(
            title(end, "cut-last-picture-left-out"),
            "The last picture the MPEG video stores stops before its last row, as in a \
             recording that stops inside a picture. seizurecheck left it out and did not analyse \
             it. A player may show the part of it the file holds. If it is a B picture, a \
             player shows it before the last frame analysed."
        );
    }

    #[test]
    fn what_was_left_out_at_the_start_of_a_stream_that_starts_inside_another_is_said() {
        let title = |notes: Notes, id: &str| {
            found(&notes, &Options::default())
                .into_iter()
                .find(|interpretation| interpretation.id == id)
                .map(|interpretation| interpretation.title)
        };
        let start = |packets| Notes {
            packets_before_the_first_random_access_picture: packets,
            ..Notes::default()
        };
        let start_id = "start-before-the-first-random-access-picture-left-out";
        assert_eq!(title(start(0), start_id), None);
        assert_eq!(
            title(start(1), start_id).as_deref(),
            Some(
                "The video starts inside a longer stream, as a recording of a broadcast does. \
                 seizurecheck left out the first packet of the video, up to its first picture \
                 that decoding can start at, and did not analyse it: the file does not hold what \
                 decoding it takes. A player may show pictures from it. The times of this report \
                 count from the first frame analysed."
            )
        );
        assert_eq!(
            title(start(8), start_id).as_deref(),
            Some(
                "The video starts inside a longer stream, as a recording of a broadcast does. \
                 seizurecheck left out the first 8 packets of the video, up to its first picture \
                 that decoding can start at, and did not analyse them: the file does not hold \
                 what decoding them takes. A player may show pictures from them. The times of \
                 this report count from the first frame analysed."
            )
        );
        let leading = |pictures| Notes {
            leading_pictures_left_out: Some(pictures),
            ..Notes::default()
        };
        let leading_id = "leading-pictures-left-out";
        assert_eq!(
            title(leading(LeadingPictures::Counted(0)), leading_id),
            None
        );
        assert_eq!(
            title(leading(LeadingPictures::Counted(1)), leading_id).as_deref(),
            Some(
                "1 picture of the video is shown before the first picture that decoding started \
                 at and predicts from a picture before it, which the file does not hold or \
                 seizurecheck left out. FFmpeg does not return it, so seizurecheck did not \
                 analyse it. A player may show it."
            )
        );
        assert_eq!(
            title(leading(LeadingPictures::Counted(3)), leading_id).as_deref(),
            Some(
                "3 pictures of the video are shown before the first picture that decoding \
                 started at and predict from a picture before it, which the file does not hold \
                 or seizurecheck left out. FFmpeg does not return them, so seizurecheck did not \
                 analyse them. A player may show them."
            )
        );
        assert_eq!(
            title(leading(LeadingPictures::Uncounted), leading_id).as_deref(),
            Some(
                "seizurecheck cannot tell how many pictures near the start of the video FFmpeg \
                 left out, if any. FFmpeg does not return pictures that are shown before the first \
                 picture that decoding started at and predict from a picture before it, which the \
                 file does not hold or seizurecheck left out. seizurecheck did not analyse such \
                 pictures. A player may show them."
            )
        );
        let recovery = |pictures| leading(LeadingPictures::BeforeTheRecoveryPoint(pictures));
        assert_eq!(title(recovery(0), leading_id), None);
        assert_eq!(
            title(recovery(1), leading_id).as_deref(),
            Some(
                "1 picture at the start of the video comes before the point from which every picture \
                 can be decoded whole, and predicts from pictures the file does not hold. FFmpeg \
                 does not return it, so seizurecheck did not analyse it. A player may show it."
            )
        );
        assert_eq!(
            title(recovery(51), leading_id).as_deref(),
            Some(
                "51 pictures at the start of the video come before the point from which every \
                 picture can be decoded whole, and predict from pictures the file does not hold. \
                 FFmpeg does not return them, so seizurecheck did not analyse them. A player may \
                 show them."
            )
        );
    }

    #[test]
    fn a_dropped_picture_of_a_vvc_video_can_be_one_that_is_not_to_be_shown() {
        let path = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../seizurecheck-decode/tests/fixtures/media/apng-rgb-8.apng");
        let video = VideoFile::open(path).expect("the fixture opens");
        // The title of the dropped pictures, and the records it and the start left out link.
        let of = |codec: &str| {
            let mut info = video.info().clone();
            codec.clone_into(&mut info.codec);
            let dropped = super::dropped_pictures(&info, &every_note()).expect("dropped pictures");
            let start = super::leading_pictures_left_out(&info, &every_note()).expect("a start");
            (dropped.title, [dropped.record, start.record])
        };
        let words = "A VVC stream can also mark a picture as not to be shown, and seizurecheck does \
                     not read that mark, so the number can include such pictures.";
        let (title, records) = of("vvc");
        assert!(title.contains(words), "{title}");
        for record in records {
            assert!(record.starts_with("docs/adr/0625-"), "{record}");
            let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
            assert!(root.join(&record).is_file(), "{record}");
        }
        let (title, records) = of("hevc");
        assert!(!title.contains("mark"), "{title}");
        for (record, number) in records.iter().zip(["0484", "0443"]) {
            assert!(
                record.starts_with(&format!("docs/adr/{number}-")),
                "{record}"
            );
        }
    }

    #[test]
    fn the_zero_stuffing_is_counted_and_located() {
        let title = |stuffing| {
            let notes = Notes {
                zero_stuffing: Some(stuffing),
                ..Notes::default()
            };
            found(&notes, &Options::default())
                .into_iter()
                .find(|interpretation| interpretation.id == "zero-bytes-read-as-stuffing")
                .expect("the zero stuffing is an interpretation")
                .title
        };
        assert_eq!(
            title(ZeroStuffing {
                pictures: 1,
                first_byte: Some(452),
            }),
            "The zero bytes after the last slice of 1 picture of the MPEG video were read as \
             stuffing, in the packet that starts at byte 452, because the pictures around them \
             are numbered without a gap."
        );
        assert_eq!(
            title(ZeroStuffing {
                pictures: 3,
                first_byte: Some(452),
            }),
            "The zero bytes after the last slice of 3 pictures of the MPEG video were read as \
             stuffing, the first in the packet that starts at byte 452, because the pictures \
             around them are numbered without a gap."
        );
        assert_eq!(
            title(ZeroStuffing {
                pictures: 3,
                first_byte: None,
            }),
            "The zero bytes after the last slice of 3 pictures of the MPEG video were read as \
             stuffing, because the pictures around them are numbered without a gap."
        );
    }
}
