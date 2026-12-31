//! Every call into FFmpeg, and all the unsafe code of the crate.
//!
//! The rest of the crate sees plain Rust values: [`Source`] opens a file and hands out
//! [`Picture`]s, a picture gives its rows as byte slices, and what FFmpeg knows about the
//! container, the stream and each frame arrives in [`StreamFacts`] and [`FrameFacts`].
//!
//! Where `ffmpeg-next` has a safe function, this module uses it. The unsafe blocks read fields
//! and call functions that crate does not wrap.

#![expect(
    unsafe_code,
    reason = "FFmpeg is a C library. This module and its children are the only places in the \
              workspace that call it."
)]

#[cfg(test)]
pub(crate) mod h264_oracle;
mod log;
mod pes;
mod program;

use std::cell::{Cell, RefCell};
use std::collections::{BTreeMap, VecDeque};
use std::ffi::{CStr, CString, c_int};
use std::fs::File;
use std::io::{self, BufReader, Seek as _, SeekFrom};
use std::mem::offset_of;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Once};
use std::{ptr, slice};

use ffmpeg_next as ffmpeg;
use ffmpeg_sys_next as sys;

use ffmpeg::packet::{Mut as _, Ref as _};
use ffmpeg::util::frame::video::Video;
use ffmpeg::{Dictionary, Packet, codec, color, decoder, format, frame, media, picture};
use seizurecheck_core::colour::{PngGamma, Range};
use seizurecheck_core::frame::FieldOrder;
use seizurecheck_core::presentation::{ChromaFieldLayout, IntervalOrigin};

use crate::asf;
use crate::avid;
use crate::coded_fields::{CodedFields, coded_fields};
use crate::colour::{Tag, Tags};
use crate::dolby_vision;
use crate::edit_list::{EditedFrames, Edits, Shown, Time};
use crate::flv_metadata;
use crate::h264::{FirstSet, FrameNumbers, Misplaced};
use crate::info::{AvcIntraSet, Crop, LeadingPictures, Rational, ZeroStuffing};
use crate::mjpeg::{self, Form, RangeComments, Weave};
use crate::mpeg_start_codes::{self, NotFound, Sent};
use crate::mpeg_video::{MpegPresentation, Outside, tag_decoded_another_way};
use crate::mxf::picture_descriptor::{self, Described, Samples};
use crate::orientation::{DisplayMatrix, Turns};
use crate::picture_metadata::{FieldCondition, Unproved};
use crate::picture_profiles::PictureProfiles;
use crate::png::{AnimationHeader, ColourChunks, StatedGamma};
use crate::sequence_starts::{Dropped, SequenceStarts};
use crate::stated_length::{self, Opened, Reached, Statement};
use crate::stated_rates::Unstated;
use crate::stream_start::{self, Codec, Start, StartReferences, StreamStart};
use crate::stuffing::{HeldPackets, LeftOut};
use crate::video_file::{ANIMATED_WEBP, AVIF_SEQUENCE_BRAND};
use crate::{av1, avi_indexes, hevc, jp2_header, jpeg2000, mp4, mpeg4, mxf, vvc, webp};
use log::{Sink, TooLarge};

// FFmpeg's libraries take random numbers from this Windows library, and the bindings crate does
// not name it for a static build.
#[cfg(windows)]
#[link(name = "bcrypt")]
unsafe extern "C" {}

/// The containers this crate opens, by FFmpeg's demuxer names.
///
/// FFmpeg also has demuxers that read a list of other files and open those: playlists, a
/// concatenation script, numbered picture files. An untrusted file must not make seizurecheck open
/// files nobody named, so the list holds only containers that carry their video themselves.
/// Why: `docs/adr/0079-only-listed-containers-are-opened.md`.
pub(crate) const CONTAINERS: [&str; 24] = [
    "mov",
    "matroska",
    "webm",
    AVI,
    "mpegts",
    "mpeg",
    MPEG_ELEMENTARY_STREAM,
    "m4v",
    "h264",
    "hevc",
    "obu",
    "ivf",
    "nut",
    "flv",
    "asf",
    "mxf",
    "dv",
    "ogg",
    "gif",
    "apng",
    "webp_anim",
    "webp_pipe",
    "png_pipe",
    "jpeg_pipe",
];

/// FFmpeg's names for the readers of H.264, HEVC and AV1 elementary streams, which store no
/// frame times. FFmpeg's parser times each frame by the frame rate the stream's parameter sets
/// or sequence headers state (`compute_frame_duration` in `libavformat/demux.c`).
const TIMED_BY_THE_FRAME_RATE: [&str; 3] = ["h264", "hevc", "obu"];

/// FFmpeg's names for the readers of formats that state neither the length of the video nor its
/// number of frames: elementary streams, MPEG transport and program streams, and raw DV. A file
/// of these cut at a frame boundary reads as a complete, shorter video. Why:
/// `docs/adr/0217-a-cut-at-a-frame-boundary-of-a-stream-that-states-no-length-is-named.md`.
const LENGTH_UNSTATED: [&str; 8] = [
    "h264",
    "hevc",
    "obu",
    MPEG_ELEMENTARY_STREAM,
    MPEG4_ELEMENTARY_STREAM,
    "mpegts",
    "mpeg",
    RAW_DV,
];

/// FFmpeg's name for the reader of raw DV files.
const RAW_DV: &str = "dv";

/// FFmpeg's name for the reader of MPEG-4 Part 2 elementary streams, whose pictures state their
/// own times.
const MPEG4_ELEMENTARY_STREAM: &str = "m4v";

/// FFmpeg's name for the reader of MPEG-1 and MPEG-2 elementary streams, which store no frame
/// times.
const MPEG_ELEMENTARY_STREAM: &str = "mpegvideo";

/// FFmpeg's name for the reader of AVI files, which store the order of the frames and no
/// presentation times.
const AVI: &str = "avi";

/// FFmpeg's name for the reader of MXF files.
pub(crate) const MXF: &str = "mxf";
/// FFmpeg's name for the reader of Matroska and `WebM` files.
const MATROSKA: &str = "matroska,webm";
/// The largest number above or below the line of the rate FFmpeg's Matroska reader works out
/// from a track's frame duration (`mkv_parse_video` in `libavformat/matroskadec.c`).
const MATROSKA_RATE_TERMS: i64 = 30_000;
/// FFmpeg's name for the reader of an MPEG transport stream.
const MPEG_TS: &str = "mpegts";
const MPEG_PS: &str = "mpeg";

/// Decoder options that make every platform produce the same samples from the same file. Why:
/// `docs/adr/0083-decoders-run-bit-exact-with-frame-threads.md`, as narrowed by
/// `docs/adr/0200-the-decoder-runs-on-one-thread.md`.
const DECODER_OPTIONS: [(&str, &str); 2] = [("idct", "simple"), ("flags", "+bitexact")];

/// The option that says what a decoder checks, and fails on, while it decodes.
const ERROR_DETECTION_OPTION: &str = "err_detect";

/// The error detection of every decoder: what its format lets a decoder check. `explode` is
/// left out, but for MPEG-1 and MPEG-2 video ([`MPEG_VIDEO_ERROR_DETECTION`]): it turns only
/// some findings into errors, and the log messages cover those and the rest. Why:
/// `docs/adr/0080-an-error-in-ffmpegs-log-ends-the-decoding.md`.
const ERROR_DETECTION: &str = "+crccheck+bitstream+buffer";

/// What the MPEG-1 and MPEG-2 video decoder checks in another way than [`ERROR_DETECTION`]. It
/// is added to that string: `-bitstream` takes the check out again.
///
/// With `explode` the decoder fails a packet whose picture has a macroblock that no
/// slice decoded (`decode_chunks` in `libavcodec/mpeg12dec.c`). Without it the decoder fills
/// such macroblocks in, and it does so without an error in its log where the last macroblock
/// row of an MPEG-2 picture with an odd number of rows is missing, in a field picture, and
/// where a slice written twice hides a missing one from its count (`ff_er_frame_end` and
/// `ff_er_add_slice` in `libavcodec/error_resilience.c`). seizurecheck refuses these layouts before
/// FFmpeg reads them, so the switch is a second check behind its own. Why:
/// `docs/adr/0186-mpeg-video-gets-a-verdict-only-inside-a-set-seizurecheck-reads-itself.md`.
///
/// For a field picture the switch is the only check of the macroblocks inside a slice: the
/// linked FFmpeg build follows them from the first of each field picture to its last. Why:
/// `docs/adr/0307-a-frame-coded-as-two-field-pictures-is-read-when-one-packet-holds-both.md`.
///
/// `compliant` stands where the other decoders have `bitstream`. This decoder reads `bitstream`
/// in five places, and in four of them `compliant` does the same: an `f_code` of 0 in a picture
/// header and a size or an aspect ratio of 0 in a sequence header. The fifth fails a picture
/// with more than 8 bits after its last macroblock, which the zero stuffing of a stream at a
/// constant bit rate always has. FFmpeg still fails a picture whose next 23 bits are not zero,
/// and seizurecheck reads the bytes after them itself. Why:
/// `docs/adr/0183-zero-stuffing-is-judged-by-the-order-the-pictures-are-shown-in.md`.
const MPEG_VIDEO_ERROR_DETECTION: &str = "-bitstream+compliant+explode";

/// The option that makes the MPEG-1 and MPEG-2 video decoder attach to the frames it returns while
/// decoding the motion vectors of their macroblocks, and its value. seizurecheck reads them for the B
/// pictures FFmpeg decodes with a grey frame in place of the picture before their group
/// ([`LeadingB`]). Without it no such picture has vectors, and each is refused. Why:
/// `docs/adr/0299-the-closed-mark-of-an-mpeg-group-is-checked-through-ffmpegs-motion-vectors.md`.
const MOTION_VECTOR_EXPORT: (&str, &str) = ("export_side_data", "mvs");

/// Why a B picture that FFmpeg decoded with a grey frame in place of its forward reference is
/// refused.
const PREDICTS_FROM_BEFORE_A_CLOSED_GROUP: &str = "a B picture at the start of the stream \
    predicts from a picture before its group of pictures, which was not decoded, \
    although the group is marked closed";

/// Why a B picture that FFmpeg decoded with a grey frame in place of its forward reference, and
/// for which it gave no motion vectors, is not read.
const NO_VECTORS_FOR_A_CLOSED_GROUP: &str = "FFmpeg gave no motion vectors seizurecheck can read \
    for a B picture at the start of the stream in a group marked closed, so seizurecheck cannot show that the picture \
    does not predict from a picture before its group";

/// Why a B picture that FFmpeg decodes with a grey frame in place of its forward reference is not
/// read when the next frame FFmpeg returns is not that picture.
const GREY_B_NOT_RETURNED: &str = "FFmpeg did not return a B picture at the start of the stream \
    in a group marked closed as the next frame, so seizurecheck cannot check that the picture does \
    not predict from a picture before its group";

/// The option that makes the AV1 decoder hold a file to the format's rules where FFmpeg's error
/// detection does not reach. FFmpeg hands it on to dav1d, which then checks at the end of each
/// tile that the bits after the last symbol are a 1 followed by zeros
/// (`check_trailing_bits_after_symbol_coder` in dav1d's `src/decode.c`). Without the check a
/// damaged tile can decode to another picture without any sign. Why:
/// `docs/adr/0202-av1-is-decoded-in-strict-mode-and-other-codecs-can-hide-damage.md`.
const AV1_STRICT_OPTION: (&str, &str) = ("strict", "strict");

/// The option that makes FFmpeg's H.264 decoder hold back as many pictures as the level of the stream
/// allows, to put them in the order they are shown in, where the stream does not say how many it
/// needs. That is what the standard infers (ITU-T H.264 E.2.1, `max_num_reorder_frames`). Without it
/// FFmpeg guesses from the pictures it saw, and drops one where a later picture needs more. Why:
/// `docs/adr/0610-an-h264-stream-of-which-ffmpeg-drops-a-picture-gets-no-verdict.md`.
const H264_STRICT_OPTION: (&str, &str) = ("strict", "strict");

/// Why a stream of which FFmpeg dropped or misplaced a picture gets no verdict.
const MISPLACED_PICTURE: &str = "an H.264 stream whose pictures FFmpeg does not get into the order they \
    are shown in, so that it drops one of them or shows it later";

/// Bits of [`Layout::flags`], as FFmpeg defines them.
pub(crate) mod flag {
    use ffmpeg_sys_next as sys;

    const fn bit(flag: std::ffi::c_int) -> u64 {
        flag.unsigned_abs() as u64
    }

    /// The samples are stored high byte first.
    pub(crate) const BIG_ENDIAN: u64 = bit(sys::AV_PIX_FMT_FLAG_BE);
    /// The samples are indices into a palette.
    pub(crate) const PALETTE: u64 = bit(sys::AV_PIX_FMT_FLAG_PAL);
    /// The samples are not whole bytes.
    pub(crate) const BITSTREAM: u64 = bit(sys::AV_PIX_FMT_FLAG_BITSTREAM);
    /// The picture is in the memory of a graphics device.
    pub(crate) const HARDWARE: u64 = bit(sys::AV_PIX_FMT_FLAG_HWACCEL);
    /// The components are R', G' and B'.
    pub(crate) const RGB: u64 = bit(sys::AV_PIX_FMT_FLAG_RGB);
    /// The last component is opacity.
    pub(crate) const ALPHA: u64 = bit(sys::AV_PIX_FMT_FLAG_ALPHA);
    /// One colour per pixel in a Bayer mosaic.
    pub(crate) const BAYER: u64 = bit(sys::AV_PIX_FMT_FLAG_BAYER);
    /// The samples are floating-point numbers.
    pub(crate) const FLOAT: u64 = bit(sys::AV_PIX_FMT_FLAG_FLOAT);
    /// The components are CIE X, Y and Z.
    pub(crate) const XYZ: u64 = bit(sys::AV_PIX_FMT_FLAG_XYZ);
}

/// Where one component of a pixel format sits, as FFmpeg describes it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Component {
    /// Which plane holds the component.
    pub(crate) plane: usize,
    /// The bytes from one sample to the next in a row.
    pub(crate) step: usize,
    /// The bytes before the first sample of a row.
    pub(crate) offset: usize,
    /// The unused low bits below the sample in its word.
    pub(crate) shift: u32,
    /// The bits per sample.
    pub(crate) depth: u32,
}

/// FFmpeg's description of a pixel format.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Layout {
    /// FFmpeg's name for the format.
    pub(crate) name: String,
    /// The bits of [`flag`].
    pub(crate) flags: u64,
    /// How often the width and the height halve to give the chroma size.
    pub(crate) chroma_shift: (u32, u32),
    /// The components in FFmpeg's order: Y', Cb, Cr or R', G', B', then opacity.
    pub(crate) components: Vec<Component>,
}

/// What FFmpeg says about the container and the chosen video stream.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct StreamFacts {
    /// FFmpeg's name for the container format.
    pub(crate) container: String,
    /// FFmpeg's name for the codec.
    pub(crate) codec: String,
    /// The index of the chosen stream in the file.
    pub(crate) stream: usize,
    /// How many video streams the file has, attached pictures left out.
    pub(crate) video_streams: usize,
    /// The seconds per timestamp tick, when both parts are above zero.
    pub(crate) time_base: Option<Rational>,
    /// The stated frames per second, when the file states them.
    pub(crate) frame_rate: Option<Rational>,
    /// FFmpeg's `r_frame_rate`: the rate the container or the codec states for the stream, or
    /// one FFmpeg guesses from the first timestamps, on whose grid every frame time lies. For an
    /// H.264, HEVC or MPEG-4 Part 2 elementary stream whose headers state a rate, that rate.
    pub(crate) base_frame_rate: Option<Rational>,
    /// Whether FFmpeg's reader is `h264` or `hevc`: the stream stores no frame times, and
    /// FFmpeg times every frame by the frame rate the parameter sets state.
    pub(crate) timed_by_the_frame_rate: bool,
    /// Whether the length and frame count of the selected video stream are unverified.
    pub(crate) length_unstated: bool,
    /// The stated number of frames, 0 when the file states none.
    pub(crate) frames: i64,
    /// The stated duration of the file in microseconds.
    pub(crate) duration: Option<i64>,
    /// Whether the stream says its frames are interlaced, and which field is first, when it
    /// says.
    pub(crate) field_order: Option<FieldOrder>,
    /// The order in the container before FFmpeg probes the pictures.
    pub(crate) container_field_order: Option<FieldOrder>,
    /// What the stream's display matrix asks a player to do with the picture.
    pub(crate) display_matrix: Option<DisplayMatrix>,
    /// The crop the container asks a player to make.
    pub(crate) container_crop: Option<Crop>,
    /// The brand of an ISO base media file, for example `avis` for an AVIF image sequence.
    pub(crate) major_brand: Option<String>,
    /// The colour tags the container states for the stream, before FFmpeg reads into it.
    pub(crate) container_colours: Option<Tags>,
    /// The ICC profile that an animated WebP, the track of an MP4, MOV or AVIF file, or the header of the stream
    /// states beside the pictures. `Source` reads that of a PNG with its other colour chunks.
    pub(crate) icc_profile: Option<Vec<u8>>,
    /// The colour tags in the stream headers that are a sample entry of a MOV file. FFmpeg does not read them.
    pub(crate) header_colours: Vec<Tags>,
    /// The start timecode the container states for the stream, as FFmpeg's readers write it,
    /// such as `10:00:00:00`.
    pub(crate) timecode: Option<String>,
    /// What the descriptors of an MXF file say about its pictures.
    pub(crate) described: Option<Described>,
    /// What the JP2 header of a JPEG 2000 track outside MXF names, such as the one in the sample
    /// description of a MOV or MP4 file.
    pub(crate) jp2_header: Option<jp2_header::Stated>,
    /// Whether the container names the coding of the stream as AVC-Intra: the sample entry of a
    /// MOV or MP4 file, or the label in an MXF file.
    pub(crate) names_avc_intra: bool,
}

/// What FFmpeg says about one decoded frame.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "each flag is one statement about the frame, and the reader of each asks for that one alone"
)]
pub(crate) struct FrameFacts {
    /// The picture the decoder stored, and where the frame was cut out of it.
    pub(crate) cut_out_of: CodedPicture,
    /// The width in pixels.
    pub(crate) width: u32,
    /// The height in pixels.
    pub(crate) height: u32,
    /// The presentation timestamp in ticks of the stream's time base.
    pub(crate) pts: Option<i64>,
    /// The timestamp FFmpeg works out from the decoding order when the frame has none.
    pub(crate) best_effort: Option<i64>,
    /// The duration in ticks, 0 when unknown.
    pub(crate) duration: i64,
    /// The four colour tags.
    pub(crate) tags: Tags,
    /// The gamma a PNG states where its frames carry FFmpeg's transfer tag for that gamma or
    /// none, as `Source::stated_png_gamma` reads it.
    pub(crate) png_gamma: Option<PngGamma>,
    /// Whether the frame holds two fields.
    pub(crate) interlaced: bool,
    /// Whether the top field of an interlaced frame is first in time.
    pub(crate) top_field_first: bool,
    /// Whether the frame is interlaced and neither the picture nor the container says which field is first.
    pub(crate) field_order_unstated: bool,
    /// Extra field periods reported by `AVFrame.repeat_pict`.
    pub(crate) repeated_fields: i32,
    /// The shape of a pixel as the file states it.
    pub(crate) pixel_shape: PixelShape,
    /// Whether the colour components are already multiplied by the opacity.
    pub(crate) premultiplied: bool,
    /// What FFmpeg dropped before the frame where a coded video sequence starts.
    pub(crate) dropped: Dropped,
}

/// A picture as a decoder stores it, and the top left corner of the frame that the stream cuts out of it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct CodedPicture {
    size: (u32, u32),
    corner: (usize, usize),
}

/// The primaries the bindings have an enumerator for. FFmpeg knows a few more, which the
/// bindings lack and which therefore stay numbers.
const PRIMARIES: [color::Primaries; 14] = [
    color::Primaries::Reserved0,
    color::Primaries::BT709,
    color::Primaries::Unspecified,
    color::Primaries::Reserved,
    color::Primaries::BT470M,
    color::Primaries::BT470BG,
    color::Primaries::SMPTE170M,
    color::Primaries::SMPTE240M,
    color::Primaries::Film,
    color::Primaries::BT2020,
    color::Primaries::SMPTE428,
    color::Primaries::SMPTE431,
    color::Primaries::SMPTE432,
    color::Primaries::EBU3213,
];

/// The transfer functions the bindings have an enumerator for.
const TRANSFERS: [color::TransferCharacteristic; 19] = [
    color::TransferCharacteristic::Reserved0,
    color::TransferCharacteristic::BT709,
    color::TransferCharacteristic::Unspecified,
    color::TransferCharacteristic::Reserved,
    color::TransferCharacteristic::GAMMA22,
    color::TransferCharacteristic::GAMMA28,
    color::TransferCharacteristic::SMPTE170M,
    color::TransferCharacteristic::SMPTE240M,
    color::TransferCharacteristic::Linear,
    color::TransferCharacteristic::Log,
    color::TransferCharacteristic::LogSqrt,
    color::TransferCharacteristic::IEC61966_2_4,
    color::TransferCharacteristic::BT1361_ECG,
    color::TransferCharacteristic::IEC61966_2_1,
    color::TransferCharacteristic::BT2020_10,
    color::TransferCharacteristic::BT2020_12,
    color::TransferCharacteristic::SMPTE2084,
    color::TransferCharacteristic::SMPTE428,
    color::TransferCharacteristic::ARIB_STD_B67,
];

/// The matrices the bindings have an enumerator for.
const SPACES: [color::Space; 18] = [
    color::Space::RGB,
    color::Space::BT709,
    color::Space::Unspecified,
    color::Space::Reserved,
    color::Space::FCC,
    color::Space::BT470BG,
    color::Space::SMPTE170M,
    color::Space::SMPTE240M,
    color::Space::YCGCO,
    color::Space::BT2020NCL,
    color::Space::BT2020CL,
    color::Space::SMPTE2085,
    color::Space::ChromaDerivedNCL,
    color::Space::ChromaDerivedCL,
    color::Space::ICTCP,
    color::Space::IPT_C2,
    color::Space::YCGCO_RE,
    color::Space::YCGCO_RO,
];

/// The ranges the bindings have an enumerator for.
const RANGES: [color::Range; 3] = [
    color::Range::Unspecified,
    color::Range::MPEG,
    color::Range::JPEG,
];

/// The decoder configuration a stream carries, for example the parameter sets of H.264.
fn extradata(parameters: &codec::Parameters) -> Vec<u8> {
    // SAFETY: the parameters are valid while `parameters` lives. `extradata` is null or points
    // to `extradata_size` readable bytes, which are copied before the next call into FFmpeg.
    unsafe {
        let raw = parameters.as_ptr();
        let Ok(size) = usize::try_from((*raw).extradata_size) else {
            return Vec::new();
        };
        if (*raw).extradata.is_null() {
            return Vec::new();
        }
        slice::from_raw_parts((*raw).extradata, size).to_vec()
    }
}

/// The codec tag the container gives a stream, which a decoder gets with the stream's other
/// parameters. 0 when the container gives none.
fn codec_tag(parameters: &codec::Parameters) -> u32 {
    // SAFETY: the parameters are valid while `parameters` lives.
    unsafe { (*parameters.as_ptr()).codec_tag }
}

/// The sample entries of AVC-Intra in a MOV file, which FFmpeg makes a configuration for where they
/// hold none (`TAG_IS_AVCI` in `libavformat/isom.h`). That list has `aivx` too, which is XAVC.
const AVC_INTRA_ENTRIES: [&[u8; 4]; 13] = [
    b"ai5p", b"ai5q", b"ai52", b"ai53", b"ai55", b"ai56", b"ai1p", b"ai1q", b"ai12", b"ai13",
    b"ai15", b"ai16", b"AVin",
];

/// Whether a codec tag is the sample entry of AVC-Intra.
fn is_avc_intra_entry(tag: u32) -> bool {
    AVC_INTRA_ENTRIES.contains(&&tag.to_le_bytes())
}

/// The decoder configuration a packet brings along to replace the one of its stream. FLV and
/// MP4 files do that when the parameter sets of an H.264 stream change.
fn new_extradata(packet: &Packet) -> Option<&[u8]> {
    let mut size = 0_usize;
    // SAFETY: the packet is valid while `packet` lives. FFmpeg returns null or a pointer to
    // `size` readable bytes that the packet owns, so they live as long as its borrow.
    unsafe {
        let data = sys::av_packet_get_side_data(
            packet.as_ptr(),
            sys::AVPacketSideDataType::AV_PKT_DATA_NEW_EXTRADATA,
            &raw mut size,
        );
        (!data.is_null()).then(|| slice::from_raw_parts(data, size))
    }
}

/// The number Matroska gives the block addition whose meaning the codec sets. For VP8 and VP9
/// it holds the opacity of the frame as a second coded picture.
const CODEC_BLOCK_ADDITION: u64 = 1;

/// What a video has whose frames carry their opacity as a second coded picture.
const CODED_ALPHA_PICTURE: &str = "a WebM or Matroska video with transparency, stored as a second \
     coded picture beside a frame (BlockAddID 1), which the decoder leaves out, so a verdict \
     would be about pictures without that transparency";

/// Why a track whose H.264 or HEVC stream starts inside a longer stream gets no verdict when its
/// edit list shows media from before the time of the first random access picture: FFmpeg
/// decodes no packet left out before that picture and no picture after it that is shown before
/// it, so the frames the list shows there are not decoded. Why:
/// `docs/adr/0443-an-h264-or-hevc-recording-that-starts-inside-a-stream-is-analysed-from-its-first-random-access-picture.md`.
const EDITED_START_INSIDE: &str = "an edit list that shows the video track from before the first \
     picture that decoding can start at, in a stream that starts inside a longer stream, so \
     FFmpeg does not decode every frame the list shows";

/// Why a stream that starts inside a longer stream gets no verdict from a picture on that names a
/// parameter set the decoder may hold in another form than the stream means there: a packet left
/// out carried another form, only a configuration FFmpeg may have made from packets further on
/// carried it, or the decoder took it with another form of the set it names. FFmpeg would decode
/// the picture with the form it holds and log no error. Why:
/// `docs/adr/0443-an-h264-or-hevc-recording-that-starts-inside-a-stream-is-analysed-from-its-first-random-access-picture.md`.
const DOUBTFUL_SET: &str = "a picture, in a stream that starts inside a longer stream, that names \
     a parameter set the decoder may hold in another form than the stream means at that picture, \
     so FFmpeg may decode the picture otherwise";

/// The debug flags of FFmpeg's decoders that make its H.264 decoder log each slice and each
/// memory management operation, read by [`StartReferences`].
const REFERENCE_DEBUG: c_int = sys::FF_DEBUG_PICT_INFO | sys::FF_DEBUG_MMCO;

/// Whether a packet of a VP8 or VP9 stream in a Matroska file brings the block addition of the
/// codec along. FFmpeg's VP8 and VP9 decoders ignore it and hand out the frame opaque, so
/// without this check a flash through the transparency gets a verdict on the opaque pictures.
/// FFmpeg stores the addition's number in the first eight bytes
/// (`matroska_parse_block_additional` in `libavformat/matroskadec.c`). Why:
/// `docs/adr/0331-a-video-whose-transparency-is-a-second-coded-picture-is-not-read.md`.
fn carries_a_coded_alpha_picture(codec: codec::Id, packet: &Packet) -> bool {
    matches!(codec, codec::Id::VP8 | codec::Id::VP9)
        && packet.side_data().any(|side| {
            side.kind() == codec::packet::side_data::Type::MatroskaBlockAdditional
                && side.data().starts_with(&CODEC_BLOCK_ADDITION.to_be_bytes())
        })
}

/// What `DNxHD` and `DNxHR` video with whole chroma has.
const DNX_WITH_WHOLE_CHROMA: &str = "DNxHD or DNxHR video with 4:4:4 chroma, whose Y'CbCr the \
     decoder can take for R'G'B' and the reverse, so a verdict could be about other colours. \
     Export the video from the program that made it in another format, such as ProRes 4444";

/// Whether a packet holds a `DNxHD` or `DNxHR` picture with whole chroma. `FFmpeg` 9.0.3 reads the
/// sampling from the same bit (`dnxhd_decode_header` in `libavcodec/dnxhddec.c`). Why:
/// `docs/adr/0485-dnxhd-and-dnxhr-with-whole-chroma-are-refused.md`.
fn holds_dnx_with_whole_chroma(codec: codec::Id, packet: &Packet) -> bool {
    const COLOUR_FORMAT: usize = 0x2C;
    codec == codec::Id::DNXHD
        && packet
            .data()
            .and_then(|data| data.get(COLOUR_FORMAT))
            .is_some_and(|format| format & 0x40 != 0)
}

/// What to do with JPEG 2000 video whose samples seizurecheck cannot tell.
const ANOTHER_FORMAT: &str = "Export the video in another format, such as ProRes in MOV";

/// What JPEG 2000 video with two code streams in a packet has.
const TWO_JPEG_2000_PICTURES: &str = "JPEG 2000 video with two pictures in one packet, as an \
     interlaced MXF or MOV file can hold the two fields of a frame. FFmpeg decodes the first alone, \
     so a verdict would leave the other out. Export the video as a progressive file, or as \
     interlaced video in another codec, such as ProRes";

/// What JPEG 2000 video in MXF has that holds each field as a picture of its own.
const JPEG_2000_FIELDS: &str = "JPEG 2000 video in an MXF file that holds each field as a picture \
     of its own. FFmpeg takes each for a frame and can show them at half their rate, so a verdict \
     could be about slower flashes. Export the video as a progressive file, or as interlaced video \
     in another codec, such as ProRes";

/// Why a PNG whose `gAMA` chunks before its picture data are not read gets no frames.
fn one_gamma(stated: StatedGamma) -> Result<(), String> {
    stated.map(drop).map_err(|unread| unread.to_string())
}

/// The enumerator a stored colour tag stands for, looked up by its number. An enumerator a
/// list above lacks makes its tag a number, which is refused, so a gap fails closed.
fn tag<T: Copy>(stored: c_int, enumerators: &[T], number: impl Fn(T) -> c_int) -> Tag<T> {
    enumerators
        .iter()
        .copied()
        .find(|&enumerator| number(enumerator) == stored)
        .map_or(Tag::Number(stored), Tag::Named)
}

/// The four colour tags as FFmpeg stores them, each read as the integer it is.
fn tags_of(primaries: c_int, transfer: c_int, space: c_int, range: c_int) -> Tags {
    Tags {
        primaries: tag(primaries, &PRIMARIES, |primaries| {
            sys::AVColorPrimaries::from(primaries) as c_int
        }),
        transfer: tag(transfer, &TRANSFERS, |transfer| {
            sys::AVColorTransferCharacteristic::from(transfer) as c_int
        }),
        space: tag(space, &SPACES, |space| {
            sys::AVColorSpace::from(space) as c_int
        }),
        range: tag(range, &RANGES, |range| {
            sys::AVColorRange::from(range) as c_int
        }),
    }
}

/// The colour tags a stream's parameters hold. Read before `avformat_find_stream_info`, they are
/// the ones the container states: that call can replace them with tags a decoder finds in the
/// stream.
fn parameter_tags(stream: &format::stream::Stream) -> Tags {
    // SAFETY: the parameters are valid while `stream` lives. The four colour tags are C enums
    // that the bindings declare as Rust enums, and a reader such as Matroska's copies the stored
    // number without a check, so each is read as the `c_int` it has the size of, as in
    // `Source::picture`.
    let (primaries, transfer, space, range) = unsafe {
        let raw = stream.parameters().as_ptr();
        (
            (&raw const (*raw).color_primaries).cast::<c_int>().read(),
            (&raw const (*raw).color_trc).cast::<c_int>().read(),
            (&raw const (*raw).color_space).cast::<c_int>().read(),
            (&raw const (*raw).color_range).cast::<c_int>().read(),
        )
    };
    tags_of(primaries, transfer, space, range)
}

/// What stopped FFmpeg.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Fault {
    /// What FFmpeg reported, or what seizurecheck read.
    pub(crate) message: String,
    /// The byte offset of the last packet read, when the container knows it.
    pub(crate) byte: Option<u64>,
    pub(crate) cause: FaultCause,
}

/// What a fault says about the file.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum FaultCause {
    /// It is damaged or cut short.
    Damaged,
    /// It is written in a layout seizurecheck does not read.
    NotRead,
    /// Nothing: the system failed to read the file or had no memory left.
    Interrupted,
    /// Nothing: a picture has more pixels than the caller allows.
    TooLarge(TooLarge),
    /// The same for a picture that FFmpeg only reads ahead in and that is not the video, such as cover art.
    TooLargeBeside(TooLarge),
}

/// What the caller of [`Source`] allows its decoder.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Allowed {
    /// How many threads it may decode on.
    pub(crate) threads: usize,
    /// How many pixels a coded picture may have, or `None` for all that FFmpeg takes.
    pub(crate) pixels: Option<u64>,
}

#[cfg(test)]
impl Allowed {
    const ONE_THREAD: Self = Self {
        threads: 1,
        pixels: None,
    };
}

/// The name of FFmpeg's option for the most pixels of a picture. FFmpeg compares it with the size a
/// header states before it allocates the picture.
const MAX_PIXELS: &str = "max_pixels";

/// How many times [`Options::most_pixels`](crate::Options::most_pixels) a picture may have that FFmpeg only
/// reads ahead in, such as cover art. It needs the memory of the decoder and none for the analysis.
pub const BESIDE_THE_VIDEO: u64 = 4;

/// The codecs whose size can change partway and whose FFmpeg decoder names the size in every error that the
/// option [`MAX_PIXELS`] causes. With another decoder such an error can look like damage. Why:
/// `docs/adr/0737-a-picture-too-large-for-the-memory-is-refused-before-ffmpeg-decodes-it.md`.
const SAYS_TOO_LARGE: [codec::Id; 7] = [
    codec::Id::H264,
    codec::Id::HEVC,
    codec::Id::VVC,
    codec::Id::VP8,
    codec::Id::VP9,
    codec::Id::AV1,
    codec::Id::MPEG2VIDEO,
];

/// Whether the operating system failed a call for a reason of its own, such as too little memory,
/// rather than FFmpeg for what it read. `EIO` is not among them: FFmpeg's readers also return it
/// for a file that is cut short.
fn failed_by_the_system(error: ffmpeg::Error) -> bool {
    use ffmpeg::error::{EACCES, EMFILE, ENFILE, ENOENT, ENOMEM};
    matches!(
        error,
        ffmpeg::Error::Other {
            errno: ENOMEM | EMFILE | ENFILE | ENOENT | EACCES
        }
    )
}

/// Whether `error` describes what is in the file: seizurecheck's own readers give these kinds when
/// the bytes make no sense, end too early or point outside the file.
fn is_about_the_content(error: &io::Error) -> bool {
    matches!(
        error.kind(),
        io::ErrorKind::InvalidData | io::ErrorKind::UnexpectedEof | io::ErrorKind::InvalidInput
    )
}

/// Why a file did not open.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum OpenFault {
    /// The file cannot be read as one of the listed containers.
    Unreadable(String),
    /// The system failed to read the file or had no memory left, which says nothing about it.
    Interrupted(String),
    /// The failed operation and FFmpeg's own diagnostic.
    Step { operation: String, message: String },
    /// The file has no video stream to decode. The text says what it has.
    NoVideo(String),
    /// The build has no decoder for the codec with this name.
    NoDecoder(String),
    /// The file opened, and it is damaged or written in a layout seizurecheck does not read.
    Stopped(Fault),
}

/// The stage at which FFmpeg stopped opening a video.
enum Opening {
    Streams,
    Settings(codec::Id),
    Decoder(codec::Id),
}

impl From<io::Error> for OpenFault {
    fn from(error: io::Error) -> Self {
        if is_about_the_content(&error) {
            Self::Unreadable(error.to_string())
        } else {
            Self::Interrupted(format!("reading the file failed: {error}"))
        }
    }
}

impl Opening {
    /// The step failed with `error`, in the words of the log when it has some.
    fn stopped_by(self, sink: &Sink, error: ffmpeg::Error) -> OpenFault {
        if let Some(size) = sink.too_large() {
            return OpenFault::Stopped(Fault {
                message: what_failed(sink, error),
                byte: None,
                cause: FaultCause::TooLarge(size),
            });
        }
        let message = what_failed(sink, error);
        if failed_by_the_system(error) {
            OpenFault::Interrupted(message)
        } else {
            self.failed(&message)
        }
    }

    fn failed(self, message: &str) -> OpenFault {
        let operation = match self {
            Self::Streams => "read the stream details".to_owned(),
            Self::Settings(id) => format!("read the codec settings for {}", id.name()),
            Self::Decoder(id) => format!("start the decoder for {}", id.name()),
        };
        OpenFault::Step {
            operation,
            message: message.to_owned(),
        }
    }
}

fn initialise() {
    static INITIALISED: Once = Once::new();
    INITIALISED.call_once(|| {
        // `init` registers nothing in a build without devices and filters and cannot fail.
        let _ = ffmpeg::init();
        log::install();
    });
}

/// Source declarations corroborated by the selected chunk and decoded picture.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct SourcePresentationProof {
    /// Seconds per picture, without rate or duration fallbacks.
    pub(crate) period: Rational,
    /// The expected picture time in the source stream's time base.
    pub(crate) timestamp: i64,
    /// The declaration that establishes the period.
    pub(crate) origin: IntervalOrigin,
    /// Whether output row zero is the uncropped source row zero.
    pub(crate) known_row_parity: bool,
    /// Source-parsed order, when available independently of decoder output flags.
    pub(crate) source_field_order: Option<FieldOrder>,
    /// Source-parsed assignment of vertically subsampled chroma rows.
    pub(crate) chroma_field_layout: ChromaFieldLayout,
}

/// The formats whose field timing seizurecheck reads, in words.
const FIELD_FORMATS: &str = "it reads the field timing of FFV1 video in AVI, of MPEG-2 and H.264 \
    video in an MPEG transport stream, of MPEG-2 video in an MPEG program stream, of MPEG-2, H.264, \
    ProRes, DNxHD and Canopus HQ, HQA and HQX video in MXF, MP4 and MOV files, of Canopus HQ, HQA \
    and HQX video in AVI, and of Motion JPEG and uncompressed Avid video in AVI, MP4 and MOV files";

/// The codecs whose pictures in an AVI file the field model measures.
pub(crate) const AVI_FIELD_CODECS: [codec::Id; 6] = [
    codec::Id::FFV1,
    codec::Id::MJPEG,
    codec::Id::AVRN,
    codec::Id::AVUI,
    codec::Id::HQ_HQA,
    codec::Id::HQX,
];

/// The codecs whose pictures in an MXF, MP4 or MOV file the field model measures. Their decoders
/// keep row 0 of the stored picture and read each picture's field order from the stream. For Motion
/// JPEG [`Weave`] gives the order, for Avid's `AVUI` [`avid::field_stored_first`] and for Canopus HQ, HQA and
/// HQX [`coded_fields`].
pub(crate) const FIELD_CODECS: [codec::Id; 9] = [
    codec::Id::MPEG2VIDEO,
    codec::Id::H264,
    codec::Id::PRORES,
    codec::Id::DNXHD,
    codec::Id::MJPEG,
    codec::Id::MJPEGB,
    codec::Id::AVUI,
    codec::Id::HQ_HQA,
    codec::Id::HQX,
];

/// The clock an MXF or MP4/MOV file states for the pictures of its video, which the field model
/// times each picture by. Why: `docs/adr/0368-the-field-model-reads-the-clock-of-mxf-mp4-and-mov-files.md`.
#[derive(Clone, Debug, PartialEq, Eq)]
enum ContainerClock {
    /// One picture per edit unit of the MXF track. FFmpeg's time base for the stream is the
    /// inverse of the track's edit rate, so each picture lasts one tick, and FFmpeg times a
    /// frame-wrapped picture by its edit unit, from the index table where the file has one.
    Mxf,
    /// Every sample of the MP4 or MOV video track lasts `delta` ticks of its media, as the
    /// track's sample table states, and FFmpeg's time base is one tick of that media.
    SampleTable { delta: i64 },
    /// What keeps the model from timing the pictures of this file.
    Unread(Unproved),
}

/// The clock of the video of an MXF or MP4/MOV file with `codec`, whose sample table states
/// `durations` in MP4 and MOV, or `None` for another container.
fn container_clock(
    durations: Option<mp4::SampleDurations>,
    facts: &StreamFacts,
    codec: codec::Id,
) -> Option<ContainerClock> {
    let mov = facts.container.split(',').next() == Some("mov");
    if !mov && facts.container != MXF {
        return None;
    }
    let timing = |found: String| {
        Some(ContainerClock::Unread(Unproved::new(
            FieldCondition::ExactTiming,
            found,
        )))
    };
    if !FIELD_CODECS.contains(&codec) {
        return Some(ContainerClock::Unread(Unproved::new(
            FieldCondition::ReadFormat,
            FIELD_FORMATS,
        )));
    }
    let Some(base) = facts.time_base else {
        return timing("the stream has no time base".to_owned());
    };
    if !mov {
        // FFmpeg works out an average only where it reads more than one packet to open the file, so ProRes and
        // Canopus have none. Why:
        // `docs/adr/0628-the-descriptor-of-an-mxf-track-states-its-frame-rate-where-ffmpeg-gives-none.md`.
        let stated = || facts.described.and_then(|described| described.rate);
        return Some(mxf_clock(facts.frame_rate.or_else(stated), base));
    }
    match durations {
        // The file is refused when it opens.
        Some(mp4::SampleDurations::Damaged(damage)) => timing(damage),
        Some(mp4::SampleDurations::Equal {
            delta, timescale, ..
        }) if base.numerator == 1 && base.denominator == timescale => {
            Some(ContainerClock::SampleTable {
                delta: i64::from(delta),
            })
        }
        Some(mp4::SampleDurations::Equal { .. }) => {
            timing("FFmpeg's time base for the video is not the time scale of its media".to_owned())
        }
        Some(mp4::SampleDurations::Several { one, other }) => timing(format!(
            "the sample table of the video track gives some pictures {one} ticks and others \
             {other}, and the model needs one duration for all of them"
        )),
        Some(mp4::SampleDurations::Unstated) => timing(
            "the sample table of the video track states no duration, as in a fragmented file, \
             whose fragments seizurecheck does not read for the field model"
                .to_owned(),
        ),
        // The file is refused when it opens.
        None => timing("FFmpeg gives the video track no number".to_owned()),
    }
}

/// Whether two fractions have the same value.
fn same_ratio(one: Rational, other: Rational) -> bool {
    u64::from(one.numerator) * u64::from(other.denominator)
        == u64::from(other.numerator) * u64::from(one.denominator)
}

/// The clock of an MXF track with this frame rate and FFmpeg's time base: one picture per edit
/// unit, or why not. FFmpeg's time base is the inverse of the edit rate, and it reads a
/// field-wrapped track as two pictures per edit unit.
fn mxf_clock(frame_rate: Option<Rational>, base: Rational) -> ContainerClock {
    let timing =
        |found: String| ContainerClock::Unread(Unproved::new(FieldCondition::ExactTiming, found));
    let Some(rate) = frame_rate else {
        return timing(
            "the header of the MXF file gives no single, final frame rate for its video".to_owned(),
        );
    };
    // One picture per edit unit: the rate times the time base is one.
    if same_ratio(
        rate,
        Rational {
            numerator: base.denominator,
            denominator: base.numerator,
        },
    ) {
        return ContainerClock::Mxf;
    }
    timing(format!(
        "the MXF track has {}/{} pictures a second and edit units of {}/{} s, not one picture \
         per edit unit",
        rate.numerator, rate.denominator, base.numerator, base.denominator
    ))
}

/// Keeps, for MPEG-2 video timed by its container, the frame period the headers of the packet
/// released last state, `stated`, or the first reason the headers fail the checks of the
/// transport stream path.
fn note_mpeg_headers(
    container_mpeg: &mut Option<Result<Option<Rational>, Unproved>>,
    stated: Option<MpegPresentation>,
) {
    let Some(Ok(declared)) = container_mpeg else {
        return;
    };
    let refused = match stated {
        None => Unproved::new(FieldCondition::ReadFormat, MPEG2_UNREAD),
        Some(stated) if declared.is_some_and(|period| period != stated.period) => Unproved::new(
            FieldCondition::ExactTiming,
            "the MPEG-2 sequence headers change the frame rate",
        ),
        Some(stated) => {
            *declared = Some(stated.period);
            return;
        }
    };
    *container_mpeg = Some(Err(refused));
}

/// Why the field model refuses an MPEG-2 picture whose headers fail the checks of
/// `mpeg_video::Block::presentation`.
const MPEG2_UNREAD: &str = "the MPEG-2 headers of a picture state no frame rate seizurecheck \
                            reads, a display size other than the coded size, a pan-scan offset or \
                            4:2:0 chroma not laid out by field";

const H264_UNREAD: &str = "the H.264 packet does not describe one frame with interlaced timing, \
                            a known first row and a rate in its sequence parameter set";

/// Keep the declaration with the packet so a B picture gets its own duration.
/// See `docs/adr/0425-h264-transport-streams-need-a-time-for-each-frame.md`.
#[derive(Clone, Copy)]
enum TransportPicture {
    Mpeg2(MpegPresentation),
    H264 {
        picture: crate::h264::Presentation,
        verified_time: bool,
    },
}

impl TransportPicture {
    fn codec(self) -> &'static str {
        match self {
            Self::Mpeg2(_) => "MPEG-2",
            Self::H264 { .. } => "H.264",
        }
    }

    fn raster(self) -> (u32, u32) {
        match self {
            Self::Mpeg2(picture) => picture.raster,
            Self::H264 { picture, .. } => picture.raster,
        }
    }

    fn proof(self, timestamp: i64) -> SourcePresentationProof {
        match self {
            Self::Mpeg2(picture) => SourcePresentationProof {
                period: picture.period,
                timestamp,
                origin: IntervalOrigin::Mpeg2Sequence,
                known_row_parity: true,
                source_field_order: Some(picture.field_order),
                chroma_field_layout: picture.chroma_field_layout,
            },
            // The decoder supplies the field order as it does for H.264 in MP4.
            Self::H264 { picture, .. } => SourcePresentationProof {
                period: picture.period,
                timestamp,
                origin: IntervalOrigin::H264Vui,
                known_row_parity: true,
                source_field_order: None,
                chroma_field_layout: ChromaFieldLayout::AlternateFieldRows420,
            },
        }
    }
}

const NO_PES_TIME: &str = "a packet of the video holds a picture and no PES time";

const REPEATED_TIME: &str = "a PES time repeats, or comes at or before a picture already shown";

const UNVERIFIED_PES_TIME: &str =
    "the field model cannot verify a picture's time in its video PES header";

/// Joins source declarations to decoded pictures by PES time or program display order.
#[derive(Default)]
struct MpegTimestamps {
    /// Whether the stream is H.264, whose faults wait for display order (ADR 0425).
    h264: bool,
    h264_headers: Option<pes::Headers>,
    program: Option<program::ProgramClock>,
    /// The first condition a picture did not show. No later picture is admitted after it.
    refused: Option<Unproved>,
    /// An H.264 picture keeps the reason its declaration was not read until it is shown.
    pending: Vec<(i64, Result<TransportPicture, &'static str>)>,
    /// A picture without a PES time can precede an earlier picture in decode order.
    untimed_h264: usize,
    /// The PES time of the first random access picture of an H.264 stream that starts inside a
    /// longer one. FFmpeg shows no picture after it in decoding order that has an earlier time.
    shown_from: Option<i64>,
    next_output: u64,
    previous: Option<i64>,
    latest: Option<(u64, FrameFacts, SourcePresentationProof)>,
}

impl MpegTimestamps {
    fn invalidate(&mut self, why: Unproved) {
        self.refused.get_or_insert(why);
        self.pending.clear();
        self.untimed_h264 = 0;
        self.latest = None;
    }

    fn check_h264_time(&mut self, packet: &mut Packet) -> bool {
        let Some(pts) = packet.pts() else {
            return false;
        };
        match self
            .h264_headers
            .as_mut()
            .and_then(|headers| headers.time(packet.position()))
        {
            Some(pes::Time::Stated(stored)) => stored == pts,
            Some(pes::Time::Missing) => {
                // Discard a time the parser recovered from picture timing messages.
                packet.set_pts(None);
                packet.set_dts(None);
                false
            }
            // Only the program stream reader gives a time to another picture.
            Some(pes::Time::OfAnotherPicture) | None => false,
        }
    }

    fn sent(&mut self, pts: Option<i64>, presentation: Result<TransportPicture, &'static str>) {
        // This is a bound on supported delayed output, not a guessed timing interval.
        // Exceeding it removes presentation proof and leaves raw decoding unchanged.
        const MAX_PENDING: usize = 16;
        let timing = |found| Unproved::new(FieldCondition::ExactTiming, found);
        if self.refused.is_some() {
            return;
        }
        // The program clock stops at the place in display order of a picture it gives no time,
        // so the pictures the decoder shows before it keep their fields (ADR 0426).
        if self.program.is_some() && (pts.is_none() || presentation.is_err()) {
            return;
        }
        if self.pending.len() + self.untimed_h264 == MAX_PENDING {
            self.invalidate(timing(
                "more than 16 pictures wait for their PES times to be shown",
            ));
            return;
        }
        let Some(pts) = pts else {
            if self.h264 {
                // The decoder can still return earlier B pictures with exact times.
                // Stop when the untimed picture reaches display order (ADR 0425).
                self.untimed_h264 += 1;
            } else {
                self.invalidate(timing(NO_PES_TIME));
            }
            return;
        };
        if self.h264 {
            if self.shown_from.is_some_and(|start| pts < start) {
                // A leading picture of the first random access picture, which FFmpeg does not
                // decode (ADR 0443).
                return;
            }
            // A repeated time or an unread declaration is checked when it is shown, too.
            self.pending.push((pts, presentation));
            return;
        }
        let presentation = match presentation {
            Ok(picture) => picture,
            Err(reason) => {
                self.invalidate(Unproved::new(FieldCondition::ReadFormat, reason));
                return;
            }
        };
        if self.pending.iter().any(|(known, _)| *known == pts)
            || self.previous.is_some_and(|previous| pts <= previous)
        {
            self.invalidate(timing(REPEATED_TIME));
        } else {
            self.pending.push((pts, Ok(presentation)));
        }
    }

    fn output(&mut self, facts: FrameFacts) {
        let index = self.next_output;
        self.next_output += 1;
        self.latest = None;
        if facts.pts.is_none() && self.untimed_h264 != 0 {
            self.invalidate(Unproved::new(FieldCondition::ExactTiming, NO_PES_TIME));
            return;
        }
        if let Some(why) = self
            .program
            .as_ref()
            .and_then(|clock| clock.refusal_at(index))
        {
            self.invalidate(why);
            return;
        }
        let recorded = match &self.program {
            Some(clock) => clock
                .time_of(index)
                .filter(|time| facts.pts.is_none_or(|pts| pts == *time)),
            None => facts.pts,
        };
        let Some((pts, position)) = recorded.and_then(|pts| {
            self.pending
                .iter()
                .position(|(known, _)| *known == pts)
                .map(|position| (pts, position))
        }) else {
            self.invalidate(Unproved::new(
                FieldCondition::ExactTiming,
                "the decoder gives a picture a time that no PES of the stream states",
            ));
            return;
        };
        let (_, presentation) = self.pending.remove(position);
        if self.pending.iter().any(|(known, _)| *known == pts) {
            self.invalidate(Unproved::new(FieldCondition::ExactTiming, REPEATED_TIME));
            return;
        }
        let presentation = match presentation {
            Ok(picture) => picture,
            Err(reason) => {
                self.invalidate(Unproved::new(FieldCondition::ReadFormat, reason));
                return;
            }
        };
        // A parser time can identify the picture without proving when to show it.
        if matches!(
            presentation,
            TransportPicture::H264 {
                verified_time: false,
                ..
            }
        ) {
            self.invalidate(Unproved::new(
                FieldCondition::ExactTiming,
                UNVERIFIED_PES_TIME,
            ));
            return;
        }
        if self.refused.is_some() {
            return;
        }
        let proof = presentation.proof(pts);
        if let Some(why) = self.disagreement(&facts, pts, presentation, &proof) {
            self.invalidate(why);
            return;
        }
        self.previous = Some(pts);
        self.latest = Some((index, facts, proof));
    }

    /// Why a decoded picture contradicts its packet's declaration or the picture before it.
    fn disagreement(
        &self,
        facts: &FrameFacts,
        pts: i64,
        presentation: TransportPicture,
        proof: &SourcePresentationProof,
    ) -> Option<Unproved> {
        let order = if !facts.interlaced {
            FieldOrder::Progressive
        } else if facts.top_field_first {
            FieldOrder::TopFieldFirst
        } else {
            FieldOrder::BottomFieldFirst
        };
        let (width, height) = presentation.raster();
        if (facts.width, facts.height) != (width, height) {
            Some(Unproved::new(
                FieldCondition::UncroppedPicture,
                format!(
                    "the decoder gives a picture of {} by {} pixels, and the {} sequence \
                     header states {width} by {height}",
                    facts.width,
                    facts.height,
                    presentation.codec()
                ),
            ))
        } else if facts.repeated_fields != 0 {
            Some(Unproved::new(
                FieldCondition::ExactTiming,
                "a picture repeats its first field",
            ))
        } else if proof
            .source_field_order
            .is_some_and(|stated| order != stated)
        {
            Some(Unproved::new(
                FieldCondition::FieldOrder,
                "the decoder marks a picture with another field order than its picture coding \
                 extension states",
            ))
        } else if self.previous.is_some_and(|previous| pts <= previous) {
            Some(Unproved::new(
                FieldCondition::ExactTiming,
                "the decoder gives a picture a time at or before the picture shown before it",
            ))
        } else {
            None
        }
    }
}

/// Whether the decoder has returned its first picture.
#[derive(Clone, Copy, PartialEq, Eq)]
enum FirstPicture {
    Awaited,
    Returned,
}

/// An open file with a decoder for one of its video streams.
pub(crate) struct Source {
    // The decoder is declared first so that it is dropped first: its context and the contexts of
    // its worker threads hold a pointer to `sink`.
    decoder: decoder::Video,
    input: format::context::Input,
    sink: Box<Sink>,
    /// Whether FFmpeg was opened with frame threading enabled.
    multi_threaded: bool,
    stream: usize,
    facts: StreamFacts,
    /// The pixel format of the last picture with its description.
    layout: Option<(format::Pixel, Arc<Layout>)>,
    /// How many stray log messages there were at the last check.
    strays: Cell<u64>,
    /// The start codes of the packets sent to the MPEG-1 and MPEG-2 video decoder, until FFmpeg
    /// has logged that it found the same. `None` for any other codec.
    start_codes: RefCell<Option<Sent>>,
    end_sent: bool,
    byte: Option<u64>,
    packets_without_data: u64,
    /// The decoding time of the packet sent last, for MPEG-1 video in an AVI file.
    decoding_times: DecodingTimes,
    /// The index of the stream of an AVI file, as FFmpeg read it before it read a packet, and
    /// how far the packets sent have followed it. `None` for a file without one.
    index: Option<Index>,
    /// How the packets of this codec are read beyond FFmpeg's own checks.
    packet_rule: PacketRule,
    /// Unlike the packet checks, this still applies after seeking for a replay.
    dolby_vision: DolbyVisionCheck,
    /// The turn the pictures ask for, held against each picture. Like the Dolby Vision check, it
    /// still applies after seeking for a replay.
    turns: Turns,
    /// Packets read and not yet sent, which in an MPEG-1 or MPEG-2 stream wait until the
    /// pictures after them show whether zero bytes at their end are stuffing.
    held: HeldPackets<Held>,
    /// Whether the decoder has returned a picture. The first one it returns carries the time code
    /// of the group of pictures header before it, so that an edit list that leaves the picture
    /// out leaves the time code out too.
    first_picture: FirstPicture,
    /// The pictures read with zero bytes after their last slice that seizurecheck took for stuffing.
    zero_stuffing: Option<ZeroStuffing>,
    /// Whether the decoder still exports motion vectors: from the start of an MPEG-1 or MPEG-2
    /// stream until FFmpeg returns its first frame that is not a B picture.
    exporting_motion_vectors: bool,
    /// The B picture sent last that FFmpeg decodes with a grey frame in place of the picture
    /// before its group, until FFmpeg returns it.
    awaited_grey_b: Option<GreyB>,
    /// What the container states about the length of the video, and how far the packets read
    /// reach towards it.
    stated: Statement,
    reached: Reached,
    /// How many frames of the video the data packets of an ASF file hold, `None` for another
    /// container or an ASF file whose packets seizurecheck cannot count.
    asf_frames: Option<asf::Frames>,
    /// How FFmpeg weaves the fields of a Motion JPEG stream, `None` for another codec.
    weave: Option<Weave>,
    /// The field stored first in each picture of uncompressed Avid video, `None` where the video is of another
    /// codec or holds whole pictures. An error where the decoder leaves rows out.
    avid_fields: Result<Option<FieldOrder>, &'static str>,
    /// The fields that the picture sent last says it holds, in a codec whose decoder does not pass that on.
    coded_fields: Option<CodedFields>,
    /// Raw AVI timing and raster declarations, kept separate from FFmpeg's fallbacks.
    avi_presentation: Option<stated_length::AviPresentation>,
    mpeg_timestamps: Option<MpegTimestamps>,
    /// The clock of an MXF or MP4/MOV file that the field model times its pictures by, read only
    /// when the file is opened for the field model.
    container_clock: Option<ContainerClock>,
    /// For MPEG-2 video timed by its container, the frame period the headers of every picture
    /// sent so far state, or the first reason the headers of one did not pass the checks of the
    /// transport stream path.
    container_mpeg: Option<Result<Option<Rational>, Unproved>>,
    /// Where the file contradicts the lengths and names its container gives, past what FFmpeg
    /// read without an error.
    tail: Tail,
    /// The edit list of an MP4 video track, which seizurecheck applies to the frames FFmpeg returns.
    edited: Option<EditedFrames<Picture>>,
    /// The times to give the packets, where FFmpeg does not move all of them by one amount.
    composition_times: Option<CompositionTimes>,
    /// Frames the edit list shows that wait to be handed out.
    shown: VecDeque<Picture>,
    /// A fault that waits until the frames the edit list held when it came are handed out.
    fault: Option<Fault>,
    /// Where decoding starts in an H.264 or HEVC stream, `None` for another codec.
    start: Option<StreamStart>,
    /// FFmpeg's messages about the references of an H.264 stream that starts at a recovery
    /// point, read while the decoder still logs them.
    references: RefCell<Option<StartReferences>>,
    /// The ICC profiles in the pictures.
    profiles: PictureProfiles,
}

/// Where a file contradicts the lengths and names its container gives, which FFmpeg reads past
/// without an error. seizurecheck says so when the reading ends, and, where the file ends inside the
/// chunk or item of a packet the container marks as corrupt, at that packet in place of the
/// mark. Why: `docs/adr/0319-lengths-and-names-that-contradict-the-file-are-refused.md`.
enum Tail {
    /// An AVI file, and what its chunks show, read when the file opens.
    Avi {
        path: PathBuf,
        found: Option<String>,
    },
    /// An MXF file, whose items are read from the furthest one FFmpeg read a packet from. `None`
    /// until FFmpeg gives the position of a packet: the walk does not start at the header.
    Mxf {
        path: PathBuf,
        furthest: Option<u64>,
    },
    /// Another container.
    Unchecked,
}

impl Tail {
    /// Takes in where FFmpeg read a packet of any stream.
    fn read(&mut self, position: isize) {
        if let (Self::Mxf { furthest, .. }, Ok(position)) = (self, u64::try_from(position)) {
            *furthest = Some(furthest.map_or(position, |furthest| furthest.max(position)));
        }
    }

    /// Where the file contradicts its container, in words, or `None`.
    fn contradiction(&self) -> io::Result<Option<String>> {
        match self {
            Self::Avi { found, .. } => Ok(found.clone()),
            Self::Mxf {
                path,
                furthest: Some(furthest),
            } => with_mxf(path, |file, length| {
                mxf::contradiction(file, length, *furthest)
            }),
            Self::Mxf { furthest: None, .. } | Self::Unchecked => Ok(None),
        }
    }

    /// That the file ends inside the chunk or item of the packet at `position`, which the
    /// container marks as corrupt, in words, or `None`. A failure to read the file leaves the
    /// mark as the reason.
    fn ends_inside_the_packet_at(&self, position: isize) -> Option<String> {
        let position = u64::try_from(position).ok()?;
        match self {
            Self::Avi { path, .. } => avi_indexes::ends_inside_the_chunk_of(path, position),
            Self::Mxf { path, .. } => with_mxf(path, |file, length| {
                mxf::ends_inside_the_item_at(file, length, position)
            }),
            Self::Unchecked => return None,
        }
        .ok()
        .flatten()
    }
}

/// What `read` finds in the MXF file at `path`, given the file and its length.
fn with_mxf<T>(
    path: &Path,
    read: impl FnOnce(&mut BufReader<File>, u64) -> io::Result<Option<T>>,
) -> io::Result<Option<T>> {
    let mut file = BufReader::new(File::open(path)?);
    let length = file.seek(SeekFrom::End(0))?;
    read(&mut file, length)
}

/// How the packets of one codec are read beyond FFmpeg's own checks.
enum PacketRule {
    /// A Theora packet without data repeats the frame before, and a header among the packets of
    /// the frames is not read.
    Theora,
    /// The frame numbers of an H.264 stream show a frame that is missing, its sequence
    /// parameter sets must describe the colours alike or state each number in which they differ, and
    /// every coded video sequence must carry the same alternative transfer characteristics message or
    /// none.
    H264(FrameNumbers),
    /// The sequence parameter sets of an HEVC stream must describe the colours alike or state each
    /// number in which they differ, and every coded video sequence must carry the same alternative
    /// transfer characteristics message or none.
    Hevc(hevc::ColourDescriptions),
    /// FFmpeg must return the pictures of a VVC stream in the order they are shown in.
    Vvc(vvc::PictureOrder),
    /// The sequence headers of an AV1 stream must describe the colours alike or state each number in
    /// which they differ.
    Av1(av1::ColourDescriptions),
    /// The visual object headers of an MPEG-4 Part 2 stream must describe the colours alike or state
    /// each number in which they differ.
    Mpeg4(mpeg4::ColourDescriptions),
    /// The pictures of a PNG stream must have the same colour chunks, and at most one `gAMA`
    /// chunk, of four bytes, before their data.
    Png(ColourChunks),
    /// A PNG stream read through FFmpeg's `png_pipe` reader. A second PNG after the first is
    /// refused with the byte where its signature starts (ADR 0412 in `docs/adr/`; dropping this
    /// variant would judge a file by a picture no viewer shows).
    PngPipe {
        chunks: ColourChunks,
        next_byte: u64,
    },
    /// An animated PNG must have at most one `gAMA` chunk, of four bytes, before the data of
    /// its first frame.
    Apng {
        header: AnimationHeader,
        header_tags: Option<Tags>,
    },
    /// The pictures of a Motion JPEG stream must all have the comment of the narrow range, or
    /// none.
    Mjpeg(RangeComments),
    /// No rule of its own.
    Plain,
    /// A JPEG 2000 packet with two code streams has a picture FFmpeg leaves out. Holds what the JP2
    /// header of the last packet names.
    Jpeg2000(Option<jp2_header::Stated>),
}

impl PacketRule {
    /// What FFmpeg drops where a coded video sequence starts, for a stream whose packets are followed to
    /// their frames.
    fn sequence_starts(&mut self) -> Option<&mut SequenceStarts> {
        match self {
            Self::Hevc(descriptions) => Some(descriptions.sequence_starts()),
            Self::Vvc(order) => Some(order.sequence_starts()),
            _ => None,
        }
    }

    /// Gives `packet`, the next one for the decoder, its number in the stream, where the picture FFmpeg
    /// makes from it has to be known again.
    fn number(&mut self, packet: &mut Packet) {
        if let Some(starts) = self.sequence_starts() {
            number(packet, starts.number());
        }
    }
}

enum PacketFault {
    Damaged(String),
    NotRead(String),
}

impl Source {
    /// Opens with source timestamp provenance required for explicit MPEG-TS presentation.
    #[cfg(test)]
    pub(crate) fn open_for_presentation(
        path: &Path,
        wanted: Option<usize>,
    ) -> Result<Self, OpenFault> {
        Self::open_mode(path, wanted, true, Allowed::ONE_THREAD)
    }

    /// Opens with source timestamp provenance and what the decoder may take.
    pub(crate) fn open_for_presentation_within(
        path: &Path,
        wanted: Option<usize>,
        allowed: Allowed,
    ) -> Result<Self, OpenFault> {
        Self::open_mode(path, wanted, true, allowed)
    }

    /// Opens `path` and a decoder for the video stream `wanted`, or for the one FFmpeg picks.
    #[cfg(test)]
    pub(crate) fn open(path: &Path, wanted: Option<usize>) -> Result<Self, OpenFault> {
        Self::open_mode(path, wanted, false, Allowed::ONE_THREAD)
    }

    /// Opens `path` and a decoder with what it may take.
    pub(crate) fn open_within(
        path: &Path,
        wanted: Option<usize>,
        allowed: Allowed,
    ) -> Result<Self, OpenFault> {
        Self::open_mode(path, wanted, false, allowed)
    }

    #[expect(
        clippy::too_many_lines,
        reason = "keeps stream selection, decoder setup and source-proof setup in opening order"
    )]
    fn open_mode(
        path: &Path,
        wanted: Option<usize>,
        presentation: bool,
        allowed: Allowed,
    ) -> Result<Self, OpenFault> {
        initialise();
        let metadata = std::fs::metadata(path).map_err(OpenFault::from)?;
        let length = metadata.len();
        // A regular file, unlike a pipe, seizurecheck can open again at a corrupt packet or when the
        // reading ends without waiting for a writer.
        let opens_again = metadata.is_file();
        if opens_again
            && let Some(most) = allowed.pixels
            && let Some(cause) = too_large_ahead(path, wanted, most)
        {
            return Err(too_large_to_open(cause));
        }
        let sink = Box::new(Sink::default());
        let strays = log::strays();
        let (
            mut input,
            decoder,
            multi_threaded,
            facts,
            configured_by_the_container,
            dolby_vision,
            indexed,
            stated,
            edits,
            durations,
            composition_times,
        ) = sink.within(|| {
            let (input, mut header) = open_input(path, &sink, presentation)?;
            let stream = pick_stream(&input, wanted)?;
            // A decoder that names no size, such as FFmpeg's for Dirac, passes `too_large_ahead`.
            let size = picture_size_of(&stream);
            if allowed.pixels.is_some_and(|most| pixels_of(size) > most) {
                return Err(too_large_to_open(FaultCause::TooLarge(size)));
            }
            let dolby_vision = check_dolby_vision(&input, &stream)?;
            let mut facts = stream_facts(&input, &stream, &header);
            facts.container_colours = header.colours.get(stream.index()).copied();
            if facts.container == MXF && opens_again {
                let matrix = facts.container_colours.map(|colours| colours.space);
                facts.described = with_mxf(path, picture_descriptor::described)
                    .map_err(OpenFault::from)?
                    .map(|described| with_matrix(described, matrix));
                facts.names_avc_intra |= facts.described.is_some_and(|said| said.avc_intra);
            }
            if let Some((start, size)) = packet_beyond(&stream, length) {
                return Err(OpenFault::Stopped(Fault {
                    message: format!(
                        "the index places a frame of {size} bytes at byte {start}, and the file \
                         ends at byte {length}"
                    ),
                    byte: Some(start),
                    cause: FaultCause::Damaged,
                }));
            }
            let indexed = header
                .indexed
                .get_mut(stream.index())
                .map_or_default(std::mem::take);
            let stated = stated(path, &input, &stream, !indexed.is_empty());
            facts.length_unstated |= stated.unstated();
            if facts.container != MXF && stream.parameters().id() == codec::Id::JPEG2000 {
                facts.jp2_header = jp2_header_of(path, length, &stream, &facts, &stated)?;
            }
            let edits = edits_of(path, length, &stream, &facts, &stated)?;
            let durations = sample_durations_of(path, length, &stream, &facts, &stated)?;
            let composition_times = CompositionTimes::of(path, length, &stream, &facts, &stated)?;
            let colours = colours_beside_pictures(path, length, &stream, &facts, &stated)?;
            facts.icc_profile = colours.profile;
            facts.header_colours = tags_in_headers(&colours.tags_in_headers);
            // Frame threads read ahead. Keep the last provable field before a missing
            // PES time independent of the worker count (ADR 0425).
            let threads = if presentation
                && facts.container == MPEG_TS
                && stream.parameters().id() == codec::Id::H264
            {
                1
            } else {
                allowed.threads
            };
            let codec = stream.parameters().id();
            let pixels = allowed.pixels.filter(|_| SAYS_TOO_LARGE.contains(&codec));
            let allowed = Allowed { threads, pixels };
            // SAFETY: the sink is in a box that `Source` keeps, and `Source` drops the decoder
            // before the sink, so the sink outlives the decoder and never moves.
            let (decoder, multi_threaded) =
                unsafe { open_decoder(&stream, &sink, allowed, says_ycbcr(&facts)) }?;
            let configured = header.configured.contains(&stream.index());
            Ok((
                input,
                decoder,
                multi_threaded,
                facts,
                configured,
                dolby_vision,
                indexed,
                stated,
                edits,
                durations,
                composition_times,
            ))
        })?;
        // Why: `docs/adr/0191-an-error-about-a-stream-seizurecheck-does-not-analyse-does-not-end-the-decoding.md`.
        discard_all_but(&mut input, facts.stream);
        let codec = decoder.id();
        let mpeg_video = is_mpeg_video(codec);
        let (configuration, tag) = input.stream(facts.stream).map_or_default(|stream| {
            let parameters = stream.parameters();
            (extradata(&parameters), codec_tag(&parameters))
        });
        let packet_rule = match codec {
            codec::Id::THEORA => PacketRule::Theora,
            codec::Id::H264 => PacketRule::H264(FrameNumbers::new(&configuration)),
            codec::Id::HEVC => PacketRule::Hevc(hevc::ColourDescriptions::new(&configuration)),
            codec::Id::VVC => PacketRule::Vvc(vvc::PictureOrder::new(&configuration)),
            codec::Id::AV1 => PacketRule::Av1(av1::ColourDescriptions::new(&configuration)),
            codec::Id::MPEG4 => PacketRule::Mpeg4(mpeg4::ColourDescriptions::new(&configuration)),
            codec::Id::PNG if facts.container == "png_pipe" => PacketRule::PngPipe {
                chunks: ColourChunks::default(),
                next_byte: 0,
            },
            codec::Id::PNG => PacketRule::Png(ColourChunks::default()),
            codec::Id::APNG => PacketRule::Apng {
                header: AnimationHeader::new(&configuration),
                header_tags: None,
            },
            codec::Id::MJPEG => PacketRule::Mjpeg(RangeComments::default()),
            codec::Id::JPEG2000 => PacketRule::Jpeg2000(None),
            _ => PacketRule::Plain,
        };
        let motion_jpeg = match codec {
            codec::Id::MJPEG | codec::Id::JPEGLS => Some(Form::Jpeg),
            codec::Id::MJPEGB => Some(Form::FormatB),
            codec::Id::MEDIA100 => Some(Form::Media100),
            _ => None,
        };
        let weave = motion_jpeg.map(|form| {
            let bottom_first = input
                .stream(facts.stream)
                .is_some_and(|stream| weaves_the_bottom_field_first(&stream.parameters()));
            Weave::new(form, bottom_first, &configuration)
        });
        let avid_fields = avid::field_stored_first(codec, decoder.height(), &configuration);
        let avi_presentation = (facts.container == AVI && AVI_FIELD_CODECS.contains(&codec))
            .then(|| stated_length::avi_presentation(path, facts.stream))
            .flatten();
        let timed = matches!(
            (facts.container.as_str(), codec, tag),
            (MPEG_TS, codec::Id::MPEG2VIDEO, 2)
                | (MPEG_TS, codec::Id::H264, 0x1b)
                | (MPEG_PS, codec::Id::MPEG2VIDEO, _)
        );
        let mpeg_timestamps = (presentation && timed).then(|| MpegTimestamps {
            h264: codec == codec::Id::H264,
            program: (facts.container == MPEG_PS).then(|| {
                let headers = opens_again
                    .then(|| pes::ProgramHeaders::open(path, &input, facts.stream))
                    .flatten();
                program::ProgramClock::new(headers)
            }),
            h264_headers: (codec == codec::Id::H264 && opens_again)
                .then(|| pes::Headers::open(path, &input, facts.stream))
                .flatten(),
            ..MpegTimestamps::default()
        });
        let container_clock = presentation
            .then(|| container_clock(durations, &facts, codec))
            .flatten();
        let container_mpeg =
            (container_clock.is_some() && codec == codec::Id::MPEG2VIDEO).then_some(Ok(None));
        let mut source = Self {
            dolby_vision,
            turns: Turns::new(facts.display_matrix),
            mpeg_timestamps,
            container_clock,
            container_mpeg,
            edited: edits.map(EditedFrames::new),
            composition_times,
            shown: VecDeque::new(),
            fault: None,
            start: match codec {
                codec::Id::H264 => Some(StreamStart::new(Codec::H264, &configuration)),
                codec::Id::HEVC => Some(StreamStart::new(Codec::Hevc, &configuration)),
                _ => None,
            },
            references: RefCell::new(None),
            profiles: PictureProfiles::default(),
            weave,
            avid_fields,
            coded_fields: None,
            avi_presentation,
            tail: if facts.container == MXF && opens_again {
                Tail::Mxf {
                    path: path.to_owned(),
                    furthest: None,
                }
            } else {
                Tail::Unchecked
            },
            asf_frames: asf_frames_of(path, &input, facts.stream, codec),
            decoder,
            input,
            sink,
            multi_threaded,
            stream: facts.stream,
            facts,
            layout: None,
            strays: Cell::new(strays),
            start_codes: RefCell::new(mpeg_video.then(|| Sent::opened_with(&configuration))),
            end_sent: false,
            byte: None,
            packets_without_data: 0,
            decoding_times: DecodingTimes::default(),
            index: None,
            packet_rule,
            zero_stuffing: None,
            exporting_motion_vectors: mpeg_video,
            awaited_grey_b: None,
            stated,
            reached: Reached::default(),
            first_picture: FirstPicture::Awaited,
            held: if mpeg_video && configured_by_the_container {
                HeldPackets::mpeg(&configuration)
            } else if mpeg_video {
                // FFmpeg took the configuration from the first packet with a sequence header,
                // which need not be the stream's first. A packet before it starts inside a
                // sequence and is left out. Why:
                // `docs/adr/0198-an-mpeg-recording-cut-out-of-a-longer-stream-is-analysed-between-its-cuts.md`.
                HeldPackets::mpeg_configured_by_a_packet(&configuration)
            } else {
                HeldPackets::passing()
            },
        };
        if mpeg_video && let Some(outside) = tag_decoded_another_way(tag) {
            return Err(OpenFault::Stopped(source.outside(outside)));
        }
        if codec == codec::Id::JPEG2000
            && source
                .facts
                .described
                .is_some_and(|described| described.fields_apart)
        {
            return Err(OpenFault::Stopped(
                source.not_read(JPEG_2000_FIELDS.to_owned()),
            ));
        }
        source.check_avi_index(path, indexed, opens_again)?;
        // FFmpeg's reader of elementary streams states 25 frames per second for every stream
        // (`ff_raw_video_read_header` in `libavformat/rawdec.c`), and the first sequence header
        // states the stream's own rate. Why:
        // `docs/adr/0203-an-mpeg-1-elementary-stream-shows-each-frame-one-frame-period-after-the-one-before.md`.
        if source.facts.container == MPEG_ELEMENTARY_STREAM
            && let Some(rate) = source.held.frame_rate()
        {
            source.facts.frame_rate = Some(rate);
        }
        source.check_the_opening().map_err(OpenFault::Stopped)?;
        Ok(source)
    }

    fn check_avi_index(
        &mut self,
        path: &Path,
        indexed: Vec<Listed>,
        opens_again: bool,
    ) -> Result<(), OpenFault> {
        if self.facts.container == AVI {
            // A reader that goes by an index of the file takes the chunks it lists for the
            // video, which can be other chunks than FFmpeg takes. Why:
            // `docs/adr/0221-an-avi-file-gets-a-verdict-only-where-its-indexes-agree-with-ffmpeg.md`.
            let chunks: Vec<i64> = indexed.iter().map(|listed| listed.chunk).collect();
            avi_indexes::read(path, self.stream)
                .map_err(OpenFault::from)?
                .check(&chunks)
                .map_err(|disagreement| {
                    OpenFault::Stopped(self.not_read(disagreement.to_string()))
                })?;
            self.index = Index::of(indexed);
            if opens_again {
                self.tail = Tail::Avi {
                    path: path.to_owned(),
                    found: avi_indexes::contradiction(path).map_err(OpenFault::from)?,
                };
            }
        }
        Ok(())
    }

    /// Fails when FFmpeg logged an error while it opened the file. seizurecheck then reads the first
    /// packet itself and gives its own reason when it has one, which says what it does not read
    /// and does not call the file damaged.
    ///
    /// FFmpeg decodes the first pictures of a stream to learn its size, and logs errors where
    /// an MPEG-1 or MPEG-2 stream starts inside a sequence, as a recording cut out of a longer
    /// stream does. Those errors do not fail: seizurecheck leaves out the packets before the first
    /// sequence header, and its own decoder reads every packet after them again, with every
    /// error FFmpeg has for it. Why:
    /// `docs/adr/0198-an-mpeg-recording-cut-out-of-a-longer-stream-is-analysed-between-its-cuts.md`.
    ///
    /// The same holds for an H.264 or HEVC stream that starts inside a longer one: seizurecheck
    /// leaves out the packets before its first random access picture. Only the errors such a
    /// start gives pass, which name a parameter set or a reference picture FFmpeg does not hold:
    /// the parser of the stream logs others for packets it reads ahead, and no decoder logs them
    /// again. Why:
    /// `docs/adr/0443-an-h264-or-hevc-recording-that-starts-inside-a-stream-is-analysed-from-its-first-random-access-picture.md`.
    fn check_the_opening(&mut self) -> Result<(), Fault> {
        let from_reading_ahead = self.sink.holds_only_reading_ahead();
        let unstarted = self.sink.holds_only_unstarted_reading_ahead();
        let Err(logged) = self.check() else {
            return Ok(());
        };
        let read = self.hold_next();
        if (from_reading_ahead && self.held.waits_for_a_sequence_header())
            || (unstarted && self.start.as_ref().is_some_and(StreamStart::inside))
        {
            return read.map(drop);
        }
        // The errors of reading ahead can come from the same thing that seizurecheck does not read.
        if from_reading_ahead
            && read
                .as_ref()
                .is_err_and(|fault| fault.cause == FaultCause::NotRead)
        {
            return read.map(drop);
        }
        // The file is refused either way, so an error of this read changes nothing.
        self.sink.take();
        let outside = self.held.first_outside();
        Err(outside.map_or(logged, |outside| self.outside(outside)))
    }

    /// What FFmpeg says about the container and the stream.
    pub(crate) fn facts(&self) -> &StreamFacts {
        &self.facts
    }

    /// The ICC profile in the pictures, once the first is read.
    pub(crate) fn picture_profile(&self) -> Option<&[u8]> {
        self.profiles.profile()
    }

    /// What the video asks a player to do with the picture once the first picture is read: the
    /// container's display matrix, or else the one FFmpeg gave the first picture.
    pub(crate) fn display_matrix(&self) -> Option<DisplayMatrix> {
        self.turns.asked()
    }

    /// The stored time of an MPEG-2 frame in ASF, in the stream's millisecond ticks.
    pub(crate) fn asf_time(&self, frame: u64) -> Option<i64> {
        self.asf_frames.as_ref()?.time(frame)
    }

    /// Only the field pass fills a shared packet's missing times. The decoder
    /// facts retain the original timestamps for callers inspecting the pictures.
    pub(crate) fn program_time(&self) -> Option<i64> {
        let times = self.mpeg_timestamps.as_ref()?;
        times.program.as_ref()?;
        Some(times.latest?.2.timestamp)
    }

    /// Why the MPEG clock stopped, even if the raw clock also lacks a time.
    pub(crate) fn transport_refusal(&self) -> Option<Unproved> {
        self.mpeg_timestamps.as_ref()?.refused.clone()
    }

    /// Independent timing and raster evidence for the last delivered source picture, or the
    /// condition of the field model the file does not show for it.
    pub(crate) fn presentation_proof(
        &self,
        facts: &FrameFacts,
        index: u64,
    ) -> Result<SourcePresentationProof, Unproved> {
        if let Some(timestamps) = &self.mpeg_timestamps {
            return match (&timestamps.refused, timestamps.latest) {
                (Some(why), _) => Err(why.clone()),
                (None, Some((output, recorded, proof)))
                    if output == index && recorded == *facts =>
                {
                    Ok(proof)
                }
                (None, _) => Err(Unproved::new(
                    FieldCondition::ExactTiming,
                    "the decoder gives a picture that no PES time of the stream was matched to",
                )),
            };
        }
        if let Some(clock) = &self.container_clock {
            return self.container_proof(clock, facts);
        }
        let Some(declaration) = self.avi_presentation else {
            if self.facts.container == AVI && AVI_FIELD_CODECS.contains(&self.decoder.id()) {
                return Err(Unproved::new(
                    FieldCondition::ExactTiming,
                    "the AVI headers of the video state no rate or picture size, or a sample \
                     size, a start or a display rectangle the field model does not read",
                ));
            }
            return Err(Unproved::new(FieldCondition::ReadFormat, FIELD_FORMATS));
        };
        let timing = |found| Unproved::new(FieldCondition::ExactTiming, found);
        let base = self
            .facts
            .time_base
            .ok_or_else(|| timing("the AVI stream has no time base"))?;
        let listed = self
            .index
            .as_ref()
            .ok_or_else(|| timing("the AVI file has no index of its chunks"))?;
        let index = usize::try_from(index).map_err(|_| timing("the picture count overflows"))?;
        // FFV1, Motion JPEG, AVRn, AVUI and Canopus HQ, HQA and HQX emit one picture per packet without
        // reordering (FFmpeg 9.0.3, libavcodec/ffv1dec.c, decode_frame, libavcodec/mjpegdec.c, libavcodec/avrndec.c,
        // libavcodec/avuidec.c, libavcodec/hq_hqa.c and libavcodec/hqx.c). Require that correspondence here as well.
        if index.checked_add(1) != Some(listed.next) || self.packets_without_data != 0 {
            return Err(timing(
                "a picture does not come from the next chunk the AVI index lists",
            ));
        }
        if facts.repeated_fields != 0 {
            return Err(timing("a picture repeats its first field"));
        }
        if (facts.width, facts.height) != declaration.raster {
            return Err(Unproved::new(
                FieldCondition::UncroppedPicture,
                format!(
                    "the decoder gives a picture of {} by {} pixels, and the AVI bitmap header \
                     states {} by {}",
                    facts.width, facts.height, declaration.raster.0, declaration.raster.1
                ),
            ));
        }
        if u64::from(base.numerator) * u64::from(declaration.period.denominator)
            != u64::from(base.denominator) * u64::from(declaration.period.numerator)
        {
            return Err(timing(
                "FFmpeg's time base for the stream is not the period the AVI stream header states",
            ));
        }
        let timestamp = i64::try_from(index)
            .ok()
            .and_then(|index| i64::from(declaration.start).checked_add(index))
            .ok_or_else(|| timing("the picture count overflows"))?;
        // send_next has already matched this index entry to the packet's file position and
        // DTS. AVI's raw start and chunk ordinal establish time independently of best effort.
        if listed.entries.get(index).map(|entry| entry.time) != Some(timestamp)
            || facts.pts.or(facts.best_effort) != Some(timestamp)
        {
            return Err(timing(
                "a picture's time is not the AVI start plus its place among the chunks",
            ));
        }
        self.unturned()?;
        self.fields_have_their_own_rows()?;
        Ok(SourcePresentationProof {
            period: declaration.period,
            timestamp,
            origin: IntervalOrigin::AviStreamHeader,
            known_row_parity: true,
            source_field_order: None,
            chroma_field_layout: self.chroma_field_layout(),
        })
    }

    /// The proof of a picture of an MXF or MP4/MOV file from the clock of its container: the
    /// time the container stores for the picture, which must last one picture period, and the
    /// field order of the picture.
    fn container_proof(
        &self,
        clock: &ContainerClock,
        facts: &FrameFacts,
    ) -> Result<SourcePresentationProof, Unproved> {
        let timing = |found| Unproved::new(FieldCondition::ExactTiming, found);
        let (delta, origin) = match clock {
            ContainerClock::Mxf => (1, IntervalOrigin::MxfEditRate),
            ContainerClock::SampleTable { delta } => (*delta, IntervalOrigin::Mp4SampleTable),
            ContainerClock::Unread(why) => return Err(why.clone()),
        };
        // seizurecheck's reading of an edit list shortens a picture the list shows in part.
        if facts.duration != delta {
            return Err(timing(
                "a picture lasts another time than the one period the container states, as where \
                 an edit list shows it in part",
            ));
        }
        let base = self
            .facts
            .time_base
            .ok_or_else(|| timing("the stream has no time base"))?;
        let timestamp = facts
            .pts
            .ok_or_else(|| timing("the container gives a picture no time"))?;
        if self.facts.container_crop.is_some() {
            return Err(Unproved::new(
                FieldCondition::UncroppedPicture,
                "the container asks a player to crop the picture",
            ));
        }
        self.unturned()?;
        self.fields_have_their_own_rows()?;
        let period = u32::try_from(delta)
            .ok()
            .and_then(|delta| delta.checked_mul(base.numerator))
            .map(|numerator| Rational {
                numerator,
                denominator: base.denominator,
            })
            .ok_or_else(|| timing("the picture period overflows"))?;
        // The headers of every MPEG-2 picture sent so far, this one among them, pass the checks
        // of the transport stream path and state the container's period.
        match &self.container_mpeg {
            Some(Err(why)) => return Err(why.clone()),
            Some(Ok(declared)) if !declared.is_some_and(|stated| same_ratio(stated, period)) => {
                return Err(timing(
                    "the MPEG-2 sequence header states another frame rate than the container",
                ));
            }
            _ => {}
        }
        Ok(SourcePresentationProof {
            period,
            timestamp,
            origin,
            known_row_parity: true,
            source_field_order: None,
            chroma_field_layout: self.chroma_field_layout(),
        })
    }

    /// H.262 6.1.1.8 and H.264 6.2 lay out the chroma rows of an interlaced 4:2:0 frame by field, and
    /// FFmpeg's decoders of both give an interlaced frame in that layout. The fields of Motion JPEG are
    /// pictures of their own, whose rows FFmpeg weaves in each plane. Other codecs get no 4:2:0 field
    /// chroma, which the model then refuses.
    fn chroma_field_layout(&self) -> ChromaFieldLayout {
        match self.decoder.id() {
            codec::Id::MPEG2VIDEO | codec::Id::H264 | codec::Id::MJPEG | codec::Id::MJPEGB => {
                ChromaFieldLayout::AlternateFieldRows420
            }
            _ => ChromaFieldLayout::Unknown,
        }
    }

    /// Fails where FFmpeg gives the rows of each field of Motion JPEG or uncompressed Avid video to the other
    /// one: where it turns the frame upside down, and where the container states that the field coded first has
    /// the other rows and is shown second. For Motion JPEG see [`weaves_the_bottom_field_first`].
    fn fields_have_their_own_rows(&self) -> Result<(), Unproved> {
        let swapped = |found| Err(Unproved::new(FieldCondition::UncroppedPicture, found));
        if self.weave.as_ref().is_some_and(Weave::upside_down) {
            return swapped(
                "a comment in the pictures names a program whose pictures the decoder turns upside down",
            );
        }
        let given = if self.weave.is_some() {
            Some(FieldOrder::TopFieldFirst)
        } else {
            self.avid_fields.ok().flatten()
        };
        let stated = self
            .input
            .stream(self.stream)
            .map(|stream| field_order_number(&stream.parameters()));
        let tells = |order: sys::AVFieldOrder| stated == Some(order as c_int);
        match given {
            Some(FieldOrder::TopFieldFirst) if tells(sys::AVFieldOrder::AV_FIELD_BT) => swapped(
                "the track gives the field coded first the bottom rows, and FFmpeg gives it the top ones",
            ),
            Some(FieldOrder::BottomFieldFirst) if tells(sys::AVFieldOrder::AV_FIELD_TB) => swapped(
                "the track gives the field coded first the top rows, and FFmpeg gives it the bottom ones",
            ),
            _ => Ok(()),
        }
    }

    /// Fails when the stream or its pictures ask a player to turn, mirror or crop the picture,
    /// which moves row 0. A picture states its turn before the model reads it, so the turn of
    /// the pictures is known here.
    fn unturned(&self) -> Result<(), Unproved> {
        let turned = self
            .input
            .stream(self.stream)
            .is_none_or(|stream| has_display_transform(&stream.parameters()));
        if turned {
            return Err(Unproved::new(
                FieldCondition::UncroppedPicture,
                "the stream asks a player to turn, mirror or crop the picture",
            ));
        }
        if self.turns.asked().is_some() {
            return Err(Unproved::new(
                FieldCondition::UncroppedPicture,
                "the pictures ask a player to turn or mirror them",
            ));
        }
        Ok(())
    }

    /// The byte offset of the last packet read.
    pub(crate) fn byte(&self) -> Option<u64> {
        self.byte
    }

    /// How many packets of the video held no data and were left out so far.
    pub(crate) fn packets_without_data(&self) -> u64 {
        self.packets_without_data
    }

    /// The pictures read so far with zero bytes after their last slice taken for stuffing.
    pub(crate) fn zero_stuffing(&self) -> Option<ZeroStuffing> {
        self.zero_stuffing
    }

    /// What was left out so far at the two ends of an MPEG recording cut out of a longer stream.
    pub(crate) fn left_out(&self) -> LeftOut {
        self.held.left_out()
    }

    /// Whether, in the packets read so far, the alternative transfer characteristics messages of
    /// the H.264 or HEVC stream state HLG over sequence parameter sets that state the BT.2020
    /// curve.
    pub(crate) fn hlg_over_bt2020(&self) -> bool {
        match &self.packet_rule {
            PacketRule::H264(numbers) => numbers.hlg_over_bt2020(),
            PacketRule::Hevc(descriptions) => descriptions.hlg_over_bt2020(),
            _ => false,
        }
    }

    /// Whether every header of this codec that states colours is held against the first, so that each frame
    /// has the tags of its own header while the packets are read in order.
    pub(crate) fn follows_the_colour_headers(&self) -> bool {
        matches!(
            self.decoder.id(),
            codec::Id::H264 | codec::Id::HEVC | codec::Id::AV1 | codec::Id::MPEG4
        )
    }

    /// The sequence parameter set FFmpeg decodes the first picture of an AVC-Intra stream with,
    /// where it states the full range, which is not taken for that of the picture. The stream is
    /// AVC-Intra where FFmpeg made the set up, the container names the format, or the set is one
    /// that FFmpeg makes up for it. Why:
    /// `docs/adr/0506-the-full-range-an-avc-intra-stream-states-is-not-followed.md`.
    pub(crate) fn avc_intra_set(&self) -> Option<AvcIntraSet> {
        let PacketRule::H264(numbers) = &self.packet_rule else {
            return None;
        };
        match numbers.first_set()? {
            FirstSet::MadeUp => Some(AvcIntraSet::SuppliedByFfmpeg),
            FirstSet::FullRange { of_avc_intra } if of_avc_intra || self.facts.names_avc_intra => {
                Some(AvcIntraSet::OfTheStream)
            }
            FirstSet::FullRange { .. } | FirstSet::Other => None,
        }
    }

    /// How long before the first frame, whose time is `first`, the packets of the video read so
    /// far start, in ticks of the stream. `None` when they do not start earlier or state no
    /// times, and with an edit list, which says itself where the video starts.
    pub(crate) fn time_before(&self, first: Option<i64>) -> Option<i64> {
        if self.edited.is_some() {
            return None;
        }
        first?
            .checked_sub(self.reached.earliest_pts()?)
            .filter(|&ticks| ticks > 0)
    }

    /// How many packets of an H.264 or HEVC stream that starts inside a longer one were left
    /// out before its first random access picture, 0 for another stream.
    pub(crate) fn left_out_before_the_first_random_access_picture(&self) -> u64 {
        self.start.as_ref().map_or(0, StreamStart::left_out)
    }

    /// How many pictures after the first random access picture of an H.264 or HEVC stream that
    /// starts inside a longer one FFmpeg leaves out because they refer to pictures before it.
    /// `None` when the stream starts at an IDR picture or nothing is left out. The same for a VVC stream
    /// that starts at a random access picture.
    pub(crate) fn leading_pictures_left_out(&self) -> Option<LeadingPictures> {
        if let PacketRule::Vvc(order) = &self.packet_rule {
            return order.left_out_at_the_start();
        }
        if !self.start.as_ref().is_some_and(StreamStart::inside) {
            return None;
        }
        match &self.packet_rule {
            PacketRule::H264(numbers) => numbers.leading_left_out(),
            PacketRule::Hevc(descriptions) => match descriptions.leading_left_out() {
                0 => None,
                count => Some(LeadingPictures::Counted(count)),
            },
            _ => None,
        }
    }

    /// What FFmpeg dropped so far where a coded video sequence starts inside an HEVC or VVC stream. Why:
    /// `docs/adr/0484-pictures-ffmpeg-drops-where-an-hevc-sequence-starts-are-counted.md`.
    pub(crate) fn dropped_at_a_sequence_start(&self) -> Dropped {
        match &self.packet_rule {
            PacketRule::Hevc(descriptions) => descriptions.dropped_at_a_sequence_start(),
            PacketRule::Vvc(order) => order.dropped_at_a_sequence_start(),
            _ => Dropped::default(),
        }
    }

    /// How many pictures are missing from a hole in display order near the end of the packets
    /// read so far, for H.264, HEVC and MPEG-1 and MPEG-2 video. `None` when there is none, the
    /// order cannot tell, or the codec is another. Why:
    /// `docs/adr/0217-a-cut-at-a-frame-boundary-of-a-stream-that-states-no-length-is-named.md`.
    pub(crate) fn missing_at_the_end(&self) -> Option<u64> {
        match &self.packet_rule {
            PacketRule::H264(numbers) => numbers.missing_at_the_end(),
            PacketRule::Hevc(descriptions) => descriptions.missing_at_the_end(),
            _ => self.held.missing_at_the_end(),
        }
    }

    /// The frame duration, in ticks of the stream, to give each frame in place of the time
    /// FFmpeg made up for it. FFmpeg learns that MPEG-1 video shows its I and P pictures one
    /// picture late only after it has worked out the times of the first packets
    /// (`compute_pkt_fields` in `libavformat/demux.c`), so those times hold one frame for two
    /// frame periods or more.
    ///
    /// For MPEG-1 video in an elementary stream or an AVI file: one period of the rate of the
    /// stream's first sequence header, known once seizurecheck has read that header. In an
    /// elementary stream cut out of a longer recording that header can come after FFmpeg opened
    /// the stream at its rate of 25. `None` for other streams, and for a period that is not a
    /// whole number of ticks. A period of every rate of the sequence header is a whole number of
    /// FFmpeg's ticks of 1/1,200,000 s in an elementary stream, but not of every AVI file's. Why:
    /// `docs/adr/0203-an-mpeg-1-elementary-stream-shows-each-frame-one-frame-period-after-the-one-before.md`
    /// and
    /// `docs/adr/0213-mpeg-1-video-in-an-avi-file-shows-each-frame-one-frame-period-after-the-one-before.md`.
    pub(crate) fn frame_duration_in_place_of_made_up_times(&self) -> Option<i64> {
        let untimed = [MPEG_ELEMENTARY_STREAM, AVI].contains(&self.facts.container.as_str());
        if !untimed || !self.held.is_mpeg1() {
            return None;
        }
        let rate = self.held.frame_rate()?;
        let base = self.facts.time_base?;
        // A period is rate.denominator / rate.numerator s, and a tick base.numerator /
        // base.denominator s.
        let span = u64::from(rate.denominator) * u64::from(base.denominator);
        let tick = u64::from(rate.numerator) * u64::from(base.numerator);
        if tick == 0 || !span.is_multiple_of(tick) {
            return None;
        }
        i64::try_from(span / tick).ok()
    }

    /// Whether the stream is MPEG-1 video in an AVI file, which stores only the decoding order,
    /// and whose decoding times have to step by one frame period for seizurecheck to place the
    /// frames.
    fn timed_by_the_decoding_order(&self) -> bool {
        self.facts.container == AVI && self.held.is_mpeg1()
    }

    /// The B picture to check in the next frame FFmpeg returns, for a packet about to be sent:
    /// one that FFmpeg decodes with a grey frame in place of the picture before its group.
    /// FFmpeg returns a B picture as soon as it has decoded it, so a packet sent before that
    /// frame came is not read. A picture before the start of an MP4 edit list is checked too:
    /// FFmpeg returns every frame of the track, and the edit list leaves it out later, in
    /// `next_picture`. Why:
    /// `docs/adr/0299-the-closed-mark-of-an-mpeg-group-is-checked-through-ffmpegs-motion-vectors.md`
    /// and `docs/adr/0308-seizurecheck-applies-the-edit-list-of-an-mp4-video-track-itself.md`.
    fn grey_b_to_await(
        &self,
        grey_forward_reference: bool,
        packet: &Packet,
    ) -> Result<Option<GreyB>, Fault> {
        if self.awaited_grey_b.is_some() {
            return Err(self.not_read(GREY_B_NOT_RETURNED.to_owned()));
        }
        if !grey_forward_reference {
            return Ok(None);
        }
        Ok(Some(GreyB { pts: packet.pts() }))
    }

    /// Checks the frame FFmpeg returned after the packet of a B picture that it decoded with a
    /// grey frame in place of the picture before its group.
    fn check_grey_b(&self, frame: &Video, grey_b: GreyB) -> Result<(), Fault> {
        if frame.kind() != picture::Type::B || frame.pts() != grey_b.pts {
            return Err(self.not_read(GREY_B_NOT_RETURNED.to_owned()));
        }
        // The vectors of a damaged frame show nothing.
        if marked_damaged(frame) {
            return Err(self.fault(MARKED_DAMAGED.to_owned()));
        }
        let vectors = frame.side_data(frame::side_data::Type::MotionVectors);
        // SAFETY: the side data holds `size` bytes at `data`, and FFmpeg writes `source` of each
        // vector it stores (`add_mb` in `libavcodec/mpegutils.c`).
        let leading_b = unsafe { LeadingB::of(vectors.as_ref().map(raw_bytes)) };
        match leading_b {
            LeadingB::FromItsGroup => Ok(()),
            LeadingB::FromBefore => Err(self.fault(PREDICTS_FROM_BEFORE_A_CLOSED_GROUP.to_owned())),
            LeadingB::WithoutVectors => {
                Err(self.not_read(NO_VECTORS_FOR_A_CLOSED_GROUP.to_owned()))
            }
        }
    }

    fn fault(&self, message: String) -> Fault {
        Fault {
            message,
            byte: self.byte,
            cause: FaultCause::Damaged,
        }
    }

    /// Reading stopped for a reason that says nothing about the file.
    fn interrupted(&self, message: String) -> Fault {
        Fault {
            message,
            byte: self.byte,
            cause: FaultCause::Interrupted,
        }
    }

    /// A picture of `size` has more pixels than the decoder may take.
    fn too_large(&self, size: TooLarge, message: String) -> Fault {
        Fault {
            message,
            byte: self.byte,
            cause: FaultCause::TooLarge(size),
        }
    }

    /// seizurecheck's own reading of the file failed with `error`.
    fn unread(&self, error: &io::Error) -> Fault {
        let message = format!("reading the file failed: {error}");
        if is_about_the_content(error) {
            self.fault(message)
        } else {
            self.interrupted(message)
        }
    }

    /// Something the video has that seizurecheck does not read.
    fn not_read(&self, message: String) -> Fault {
        Fault {
            message,
            byte: self.byte,
            cause: FaultCause::NotRead,
        }
    }

    /// Why an MPEG-1 or MPEG-2 video stream is outside the set seizurecheck gives a verdict for.
    fn outside(&self, outside: Outside) -> Fault {
        Fault {
            message: outside.to_string(),
            byte: self.byte,
            cause: if outside.damaged() {
                FaultCause::Damaged
            } else {
                FaultCause::NotRead
            },
        }
    }

    /// Fails when FFmpeg has logged an error for this file since the last check, or has not
    /// found the start codes seizurecheck read in every packet of MPEG video sent.
    fn check(&self) -> Result<(), Fault> {
        if let Some(references) = self.references.borrow_mut().as_mut() {
            let window = match &self.packet_rule {
                PacketRule::H264(numbers) => numbers.window(),
                _ => None,
            };
            self.sink.sift(|lines| references.sift(lines, window));
        }
        if let Some(size) = self.sink.too_large() {
            let message = self.sink.take().unwrap_or_default();
            return Err(self.too_large(size, message));
        }
        if let Some(message) = self.sink.take() {
            return Err(self.fault(message));
        }
        // After a seek the packets of H.264 are sent without a rule, and pictures shown before the
        // first of them may go.
        if self.sink.take_misplaced() && matches!(self.packet_rule, PacketRule::H264(_)) {
            return Err(self.not_read(MISPLACED_PICTURE.to_owned()));
        }
        if self.strays.replace(log::strays()) != self.strays.get() {
            return Err(self.fault(format!(
                "FFmpeg reported an error that names no file: {}",
                log::last_stray()
            )));
        }
        self.check_start_codes()
    }

    /// Fails when FFmpeg did not log, for each packet of MPEG video sent, the start codes
    /// seizurecheck read in it. FFmpeg's decoder reads a packet to its end before it returns a
    /// picture or asks for the next packet, so the check covers every packet sent.
    fn check_start_codes(&self) -> Result<(), Fault> {
        let mut start_codes = self.start_codes.borrow_mut();
        let Some(sent) = start_codes.as_mut() else {
            return Ok(());
        };
        self.sink
            .take_start_codes()
            .iter()
            .try_for_each(|logged| sent.found(logged))
            .and_then(|()| sent.all_found())
            .map_err(|NotFound(byte)| Fault {
                byte,
                ..self.outside(Outside::StartCodeReadAsData)
            })
    }

    /// A failed call, in the words of the log when it has some.
    fn failed(&self, error: ffmpeg::Error) -> Fault {
        let too_large = self.sink.too_large();
        let message = what_failed(&self.sink, error);
        if let Some(size) = too_large {
            return self.too_large(size, message);
        }
        // An unimplemented decoding operation does not make a legal stream damaged.
        // Keep the typed distinction even when FFmpeg supplies a more specific log.
        if error == ffmpeg::Error::PatchWelcome {
            self.not_read(message)
        } else if failed_by_the_system(error) {
            self.interrupted(message)
        } else {
            self.fault(message)
        }
    }

    /// Seeks the stream to a keyframe at or before `target_pts - backoff_ticks` (in media time)
    /// for verified replay or still capture. Returns `false` if this source uses stateful stream
    /// parsers or FFmpeg rejects the seek.
    pub(crate) fn seek_for_replay(&mut self, target_pts: i64, backoff_ticks: i64) -> bool {
        if self.index.is_some()
            || self.start_codes.borrow().is_some()
            || self.mpeg_timestamps.is_some()
            || self.avi_presentation.is_some()
            || self.container_mpeg.is_some()
            || self.asf_frames.is_some()
            || self.start.as_ref().is_some_and(StreamStart::inside)
        {
            return false;
        }
        let media_pts = match &self.edited {
            Some(edited) => {
                let Some(media_pts) = edited.media_time_for_presentation(target_pts) else {
                    return false;
                };
                media_pts
            }
            None => target_pts,
        };
        let seek_pts = media_pts.saturating_sub(backoff_ticks);
        let Ok(stream) = c_int::try_from(self.stream) else {
            return false;
        };
        let ret = self.sink.within(|| {
            // SAFETY: `self.input` is a valid open `AVFormatContext` with stream index `stream`.
            unsafe {
                sys::av_seek_frame(
                    self.input.as_mut_ptr(),
                    stream,
                    seek_pts,
                    sys::AVSEEK_FLAG_BACKWARD as c_int,
                )
            }
        });
        if ret < 0 || self.sink.take().is_some() {
            return false;
        }
        self.sink.within(|| {
            // SAFETY: `self.decoder` is a valid open `AVCodecContext`.
            unsafe {
                sys::avcodec_flush_buffers(self.decoder.as_mut_ptr());
            }
        });
        if self.sink.take().is_some() {
            return false;
        }
        if let Some(edited) = self.edited.as_mut() {
            edited.reset_after_seek();
        }
        self.shown.clear();
        self.fault = None;
        self.end_sent = false;
        // The rules for JPEG 2000 and Theora look at each packet alone.
        if !matches!(
            self.packet_rule,
            PacketRule::Jpeg2000(_) | PacketRule::Theora
        ) {
            self.packet_rule = PacketRule::Plain;
        }
        self.decoding_times = DecodingTimes::default();
        self.held = HeldPackets::passing();
        self.awaited_grey_b = None;
        self.stated = Statement::Unchecked;
        self.tail = Tail::Unchecked;
        true
    }

    /// Decodes the next picture in presentation order. `None` is the end of the file.
    pub(crate) fn next_picture(&mut self) -> Result<Option<Picture>, Fault> {
        loop {
            if let Some(picture) = self.shown.pop_front() {
                return Ok(Some(picture));
            }
            if let Some(fault) = self.fault.take() {
                return Err(fault);
            }
            let decoded = match self.decoded_picture() {
                Ok(decoded) => decoded,
                Err(fault) => {
                    // After a failed read FFmpeg's readers report a cut or damaged packet.
                    let fault =
                        failed_read(&self.input).map_or(fault, |message| self.interrupted(message));
                    // The frames decoded before the fault come first, so that the fault names the
                    // frame it comes at. The file gets no verdict, so how long the last of them
                    // is shown does not matter.
                    if let Some(edited) = self.edited.as_mut() {
                        let held = edited.before_a_fault();
                        self.shown.extend(held.into_iter().map(Picture::edited));
                    }
                    self.fault = Some(fault);
                    continue;
                }
            };
            let Some(edited) = self.edited.as_mut() else {
                return Ok(decoded);
            };
            let Some(picture) = decoded else {
                let last = edited.end().map_err(|message| self.not_read(message))?;
                self.shown.extend(last.into_iter().map(Picture::edited));
                return Ok(self.shown.pop_front());
            };
            let Some(pts) = picture.facts.pts else {
                return Err(self.not_read(
                    "a frame of the video track has no time, so seizurecheck cannot apply the \
                     track's edit list"
                        .to_owned(),
                ));
            };
            let time = Time {
                pts,
                best_effort: picture.facts.best_effort,
                duration: picture.facts.duration,
            };
            let shown = edited
                .frame(picture, time)
                .map_err(|message| self.not_read(message))?;
            self.shown.extend(shown.into_iter().map(Picture::edited));
        }
    }

    /// Fails where FFmpeg does not return the pictures of an HEVC or VVC stream in the order they are
    /// shown in, or where that is not known.
    fn check_order(&mut self, frame: &Video) -> Result<(), Fault> {
        let (order, stream) = match &mut self.packet_rule {
            PacketRule::Hevc(descriptions) => {
                (descriptions.returned(packet_of(frame)), "an HEVC stream")
            }
            PacketRule::Vvc(order) => (
                order.returned(packet_of(frame), self.sink.take_order_count()),
                "a VVC stream",
            ),
            _ => return Ok(()),
        };
        order.map_err(|misplaced| self.not_read(misplaced.reason(stream)))
    }

    /// The next frame FFmpeg returns, before an edit list is applied.
    fn decoded_picture(&mut self) -> Result<Option<Picture>, Fault> {
        loop {
            let mut frame = Video::empty();
            let received = self.sink.within(|| self.decoder.receive_frame(&mut frame));
            match received {
                Ok(()) => {
                    self.check()?;
                    let cut_out_of = cut_out(&mut frame).map_err(|error| self.failed(error))?;
                    if let Some(grey_b) = self.awaited_grey_b.take() {
                        self.check_grey_b(&frame, grey_b)?;
                    }
                    self.check_order(&frame)?;
                    let mut picture = self.picture(frame, cut_out_of)?;
                    if self.first_picture == FirstPicture::Awaited {
                        self.first_picture = FirstPicture::Returned;
                        picture.group_time_code = self.held.first_group_time_code();
                    }
                    return Ok(Some(picture));
                }
                Err(ffmpeg::Error::Eof) => {
                    self.check()?;
                    if self.awaited_grey_b.is_some() {
                        return Err(self.not_read(GREY_B_NOT_RETURNED.to_owned()));
                    }
                    if let Some(starts) = self.packet_rule.sequence_starts() {
                        starts.end();
                    }
                    if let Some((pts, picture)) = self.mpeg_timestamps.as_ref().and_then(|times| {
                        times
                            .pending
                            .iter()
                            .find_map(|(pts, picture)| Some((pts, picture.ok()?)))
                    }) {
                        return Err(self.not_read(format!(
                            "cannot present {} timestamp \"{pts}\": expected a corresponding decoded picture before end of stream", picture.codec()
                        )));
                    }
                    return Ok(None);
                }
                Err(ffmpeg::Error::Other { errno }) if errno == ffmpeg::util::error::EAGAIN => {
                    self.check()?;
                }
                Err(error) => return Err(self.failed(error)),
            }
            self.feed()?;
        }
    }

    /// Gives the decoder the stream's next packet, or tells it that the file has ended.
    #[expect(
        clippy::too_many_lines,
        reason = "keeps the checks of a packet and what they note for the field model in the \
                  order they apply before the packet is sent"
    )]
    fn feed(&mut self) -> Result<(), Fault> {
        loop {
            if let Some((mut held, sending)) = self.held.release() {
                self.byte = held.byte;
                let sending = sending.map_err(|outside| self.outside(outside))?;
                if let Some(length) = sending.length {
                    self.sink
                        .within(|| shorten(&mut held.packet, length))
                        .map_err(|error| self.failed(error))?;
                }
                if sending.read_as_stuffing {
                    let stuffing = self.zero_stuffing.get_or_insert(ZeroStuffing {
                        pictures: 0,
                        first_byte: held.byte,
                    });
                    stuffing.pictures += 1;
                }
                if let Some(start_codes) = self.start_codes.get_mut() {
                    start_codes.send(held.as_ref(), held.byte);
                }
                // Where the decoding times step otherwise, the file leaves a frame out, or a
                // player shows the frames at another rate than the sequence header states.
                if self.timed_by_the_decoding_order() {
                    let period = self.frame_duration_in_place_of_made_up_times();
                    if !self.decoding_times.follows(held.packet.dts(), period) {
                        return Err(self.not_read(
                            "MPEG-1 video in an AVI file whose decoding times do not step by one \
                             frame period of its sequence header, which seizurecheck cannot place"
                                .to_owned(),
                        ));
                    }
                }
                self.listed_in_the_index(&held.packet)?;
                if let Some(timestamps) = &mut self.mpeg_timestamps {
                    let declaration = match self.packet_rule {
                        PacketRule::H264(_) => {
                            let verified_time = timestamps.check_h264_time(&mut held.packet);
                            held.h264
                                .map(|picture| TransportPicture::H264 {
                                    picture,
                                    verified_time,
                                })
                                .ok_or(H264_UNREAD)
                        }
                        _ => self
                            .held
                            .released_presentation()
                            .map(TransportPicture::Mpeg2)
                            .ok_or(MPEG2_UNREAD),
                    };
                    let mut pts = held.packet.pts();
                    if let Some(clock) = &mut timestamps.program {
                        pts = match declaration {
                            Ok(TransportPicture::Mpeg2(header)) => {
                                clock.packet(header, &mut held.packet, self.facts.time_base)
                            }
                            Ok(TransportPicture::H264 { .. }) => None,
                            Err(reason) => {
                                clock.unread(self.held.released_order(), reason);
                                None
                            }
                        };
                    }
                    timestamps.sent(pts, declaration);
                }
                note_mpeg_headers(&mut self.container_mpeg, self.held.released_presentation());
                self.awaited_grey_b =
                    self.grey_b_to_await(sending.grey_forward_reference, &held.packet)?;
                if let Some(weave) = &mut self.weave {
                    weave.packet(held.packet.data().unwrap_or_default());
                }
                // Each packet of these codecs is one picture, and the decoder returns it before the next is sent.
                self.coded_fields =
                    coded_fields(self.decoder.id(), held.packet.data().unwrap_or_default());
                let sent = self.sink.within(|| self.decoder.send_packet(&held.packet));
                let checked = sent
                    .map_err(|error| self.failed(error))
                    .and_then(|()| self.check());
                self.end_reference_traces_once_settled();
                return checked;
            }
            if self.hold_next()? {
                continue;
            }
            if let Some(message) = failed_read(&self.input) {
                return Err(self.interrupted(message));
            }
            if !self.held.is_empty() {
                self.held.end();
                continue;
            }
            if self.end_sent {
                return Ok(());
            }
            if self.index.as_ref().is_some_and(|index| !index.all_read()) {
                return Err(self.not_read(
                    "an AVI file whose index lists more chunks of the video than FFmpeg reads, so \
                     a reader that goes by the index shows other pictures"
                        .to_owned(),
                ));
            }
            if let Some(short) = self.stated.falls_short(&self.reached) {
                return Err(self.fault(short));
            }
            let contradiction = self
                .tail
                .contradiction()
                .map_err(|error| self.unread(&error))?;
            if let Some(found) = contradiction {
                return Err(self.fault(found));
            }
            // After what the container says, which can tell that the file was cut there.
            if let PacketRule::H264(numbers) = &self.packet_rule
                && let Some(lone) = numbers.lone_field(true)
            {
                return Err(self.fault(lone.to_string()));
            }
            if let Some((held, read)) = self
                .asf_frames
                .as_ref()
                .and_then(|frames| frames.missing(self.reached.packets()))
            {
                // Why: `docs/adr/0230-an-asf-file-whose-packets-hold-more-frames-than-ffmpeg-reads-gets-no-verdict.md`.
                return Err(self.not_read(format!(
                    "an ASF file whose data packets hold {held} frames of the video, of which \
                     FFmpeg reads {read}, so a verdict would leave the others out"
                )));
            }
            if let Some(clock) = self
                .mpeg_timestamps
                .as_mut()
                .and_then(|timestamps| timestamps.program.as_mut())
            {
                clock.end();
            }
            self.end_sent = true;
            let sent = self.sink.within(|| self.decoder.send_eof());
            return sent
                .map_err(|error| self.failed(error))
                .and_then(|()| self.check());
        }
    }

    fn check_packet_rule(
        packet_rule: &mut PacketRule,
        packet: &Packet,
        multi_threaded: bool,
    ) -> Result<(), PacketFault> {
        let data = packet.data().unwrap_or_default();
        let colours = match packet_rule {
            PacketRule::H264(numbers) => {
                if let Some(configuration) = new_extradata(packet) {
                    numbers.configure(configuration);
                }
                let read = numbers.packet(data);
                // FFmpeg would leave the frame of the field out. The error names the field, also where
                // the picture after it shows a gap.
                if let Some(lone) = numbers.lone_field(false) {
                    return Err(PacketFault::Damaged(lone.to_string()));
                }
                // After a header that could not be read so far, the numbers cannot tell a loss.
                if let Some(unread @ Misplaced::Unread) = numbers.misplaced() {
                    return Err(PacketFault::NotRead(unread.to_string()));
                }
                // FFmpeg would decode on with a copy of an earlier frame.
                read.map_err(|gap| PacketFault::Damaged(gap.to_string()))?;
                if numbers.conflicting_crop() {
                    return Err(PacketFault::NotRead(
                        "the H.264 picture parameter set and the replacement sequence parameter set \
                         give different crops for this picture. Players can show different pixels. \
                         Export the video with one picture size and crop".to_owned(),
                    ));
                }
                if let Some(misplaced) = numbers.misplaced() {
                    return Err(PacketFault::NotRead(misplaced.to_string()));
                }
                if multi_threaded && numbers.saw_alternative_transfer() {
                    return Err(PacketFault::NotRead(
                        "H.264 alternative transfer characteristics messages require single-threaded decoding"
                            .to_owned(),
                    ));
                }
                if numbers.first_set() == Some(FirstSet::MadeUp)
                    && numbers.saw_alternative_transfer()
                {
                    return Err(PacketFault::NotRead(
                        "the AVC-Intra stream carries no parameter sets of its own, and an \
                         alternative transfer characteristics message in it names a transfer \
                         function. seizurecheck reads such a message only beside parameter sets \
                         of the stream. Export the video again with parameter sets in its stream"
                            .to_owned(),
                    ));
                }
                numbers
                    .colours()
                    .map_err(|mixed| mixed.to_string())
                    .and_then(|()| numbers.transfers().map_err(|mixed| mixed.to_string()))
            }
            PacketRule::Hevc(descriptions) => {
                if let Some(configuration) = new_extradata(packet) {
                    descriptions.configure(configuration);
                }
                descriptions
                    .packet(data)
                    .map_err(|mixed| mixed.to_string())
                    .and_then(|()| descriptions.transfers().map_err(|mixed| mixed.to_string()))
            }
            PacketRule::Av1(descriptions) => {
                descriptions.packet(data).map_err(|mixed| mixed.to_string())
            }
            PacketRule::Mpeg4(descriptions) => {
                descriptions.packet(data).map_err(|mixed| mixed.to_string())
            }
            PacketRule::Png(chunks) => chunks
                .packet(data)
                .map_err(|mixed| mixed.to_string())
                .and_then(|()| one_gamma(chunks.gamma())),
            PacketRule::PngPipe { chunks, next_byte } => {
                if chunks.saw_picture() && crate::png::starts_with_signature(data) {
                    return Err(PacketFault::NotRead(format!(
                        "a second PNG starts at byte {next_byte}"
                    )));
                }
                let size = u64::try_from(data.len()).unwrap_or(u64::MAX);
                *next_byte = next_byte.saturating_add(size);
                chunks
                    .packet(data)
                    .map_err(|mixed| mixed.to_string())
                    .and_then(|()| one_gamma(chunks.gamma()))
            }
            PacketRule::Apng { header, .. } => one_gamma(header.packet(data)),
            PacketRule::Mjpeg(comments) => comments.packet(data).map_err(|mixed| mixed.to_string()),
            PacketRule::Theora => theora_frame_packet(data),
            PacketRule::Jpeg2000(_) if jpeg2000::holds_two_pictures(data) => {
                Err(TWO_JPEG_2000_PICTURES.to_owned())
            }
            PacketRule::Vvc(order) => order.packet(data).map_err(str::to_owned),
            PacketRule::Jpeg2000(stated) => {
                *stated = jp2_header::in_packet(data);
                Ok(())
            }
            PacketRule::Plain => Ok(()),
        };
        colours.map_err(PacketFault::NotRead)
    }

    /// Compares the ICC profile of the picture in `packet` with those before, as far as the packet shows it.
    fn compare_profiles_in_packets(&mut self, packet: &Packet) -> Result<(), Fault> {
        let data = packet.data().unwrap_or_default();
        let compared = match self.decoder.id() {
            codec::Id::MJPEG | codec::Id::JPEGLS => {
                mjpeg::holds_icc_profile(data, self.decoder.height())
                    .and_then(|holds| self.profiles.packet(holds))
            }
            codec::Id::JPEG2000 => {
                jpeg2000::icc_profile(data).and_then(|profile| self.profiles.picture(profile))
            }
            _ => return Ok(()),
        };
        compared.map_err(|unsettled| self.not_read(unsettled.to_string()))
    }

    /// Compares the ICC profile that FFmpeg hands on with `frame` with those before. That is the one of the
    /// track where the picture holds none. The profiles of PNG pictures and of an animated WebP have
    /// rules of their own, and those of JPEG 2000 are read from the packets.
    fn compare_profiles(&mut self, frame: &Video) -> Result<(), Fault> {
        if matches!(
            self.decoder.id(),
            codec::Id::PNG | codec::Id::APNG | codec::Id::WEBP_ANIM | codec::Id::JPEG2000
        ) {
            return Ok(());
        }
        let profile = frame.side_data(frame::side_data::Type::IccProfile);
        self.profiles
            .picture(profile.as_ref().map(frame::SideData::data))
            .map_err(|unsettled| self.not_read(unsettled.to_string()))
    }

    /// Tells the count of dropped HEVC or VVC pictures whether the edit list shows the picture of
    /// `packet`, the next one it takes.
    fn compare_with_the_edit_list(&mut self, packet: &Packet) {
        if let Some(starts) = self.packet_rule.sequence_starts() {
            let in_edits = self
                .edited
                .as_ref()
                .zip(packet.pts())
                .map(|(edited, time)| edited.shows(time));
            starts.next_in_edits(in_edits.unwrap_or_default());
        }
    }

    /// Reads the next packet of the video stream and holds it. `false` is the end of the file.
    fn hold_next(&mut self) -> Result<bool, Fault> {
        loop {
            let mut packet = Packet::empty();
            match self.sink.within(|| packet.read(&mut self.input)) {
                Ok(()) => {
                    // Why:
                    // `docs/adr/0443-an-h264-or-hevc-recording-that-starts-inside-a-stream-is-analysed-from-its-first-random-access-picture.md`.
                    let leaving_out = self.start.as_ref().is_some_and(StreamStart::leaving_out);
                    let start = (packet.stream() == self.stream)
                        .then(|| {
                            let data = packet.data().unwrap_or_default();
                            let configuration = new_extradata(&packet);
                            self.start
                                .as_mut()
                                .map(|start| start.packet(data, configuration))
                        })
                        .flatten();
                    if (leaving_out || start == Some(stream_start::Packet::LeaveOut))
                        && self.sink.holds_only_unstarted_reading_ahead()
                    {
                        // FFmpeg's parser of the stream logs, on the context of its own decoder,
                        // that a packet left out names a parameter set it does not hold yet. It
                        // can log it while it reads the packet after.
                        self.sink.take();
                    }
                    self.check()?;
                    self.tail.read(packet.position());
                    if packet.stream() != self.stream {
                        // Packets FFmpeg read before the pick, packets of a demuxer that ignores
                        // the mark, and those of a stream the container adds after the pick, as
                        // a program stream does, which is marked here.
                        discard(&mut self.input, &[packet.stream()]);
                        continue;
                    }
                    self.byte = u64::try_from(packet.position()).ok();
                    self.take_out_the_shift(&mut packet)?;
                    self.reached.packet(packet.dts(), packet.pts());
                    if let Some(frames) = &mut self.asf_frames {
                        frames.packet(packet.data().unwrap_or_default());
                    }
                    if packet.is_corrupt() {
                        let found = self
                            .tail
                            .ends_inside_the_packet_at(packet.position())
                            .unwrap_or_else(|| {
                                "the container marks the packet as corrupt".to_owned()
                            });
                        return Err(self.fault(found));
                    }
                    if packet.size() == 0 {
                        // Theora stores a frame that repeats the one before as a packet
                        // without data. FFmpeg's decoder takes no such packet, so it is left
                        // out: the frame before stays on screen until the next one.
                        if matches!(self.packet_rule, PacketRule::Theora) {
                            self.packets_without_data += 1;
                            continue;
                        }
                        // In any other format nothing gives an empty packet a meaning, and
                        // FFmpeg would take it for the end of the stream.
                        return Err(
                            self.fault("the container gives a packet without data".to_owned())
                        );
                    }
                    if carries_a_coded_alpha_picture(self.decoder.id(), &packet) {
                        return Err(self.not_read(CODED_ALPHA_PICTURE.to_owned()));
                    }
                    match start {
                        Some(stream_start::Packet::LeaveOut) => {
                            // The index lists the chunks left out too.
                            self.listed_in_the_index(&packet)?;
                            continue;
                        }
                        Some(stream_start::Packet::Start(at)) => self.started(at, &packet)?,
                        Some(stream_start::Packet::Doubtful) => {
                            return Err(self.not_read(DOUBTFUL_SET.to_owned()));
                        }
                        Some(stream_start::Packet::Send) | None => {}
                    }
                    self.compare_with_the_edit_list(&packet);
                    if holds_dnx_with_whole_chroma(self.decoder.id(), &packet) {
                        return Err(self.not_read(DNX_WITH_WHOLE_CHROMA.to_owned()));
                    }
                    Self::check_packet_rule(&mut self.packet_rule, &packet, self.multi_threaded)
                        .map_err(|fault| match fault {
                            PacketFault::Damaged(message) => self.fault(message),
                            PacketFault::NotRead(message) => self.not_read(message),
                        })?;
                    self.compare_profiles_in_packets(&packet)?;
                    self.stated_rates()
                        .map_err(|unstated| self.not_read(unstated.to_string()))?;
                    self.packet_rule.number(&mut packet);
                    let h264 = match &self.packet_rule {
                        PacketRule::H264(numbers) if self.mpeg_timestamps.is_some() => {
                            numbers.presentation()
                        }
                        _ => None,
                    };
                    self.held.hold(Held {
                        h264,
                        packet,
                        byte: self.byte,
                    });
                    return Ok(true);
                }
                Err(ffmpeg::Error::Eof) => {
                    self.check()?;
                    if let Some(never) = self.start.as_ref().and_then(StreamStart::never_started) {
                        return Err(self.not_read(never));
                    }
                    return Ok(false);
                }
                Err(error) => return Err(self.failed(error)),
            }
        }
    }

    /// Takes out of the time of `packet` what FFmpeg moved it by more than others of the track. An
    /// empty packet has no place of its own in the file, and no picture. Fails for a picture that
    /// FFmpeg's decoder would leave out: with the corrected times nothing else would show that.
    fn take_out_the_shift(&mut self, packet: &mut Packet) -> Result<(), Fault> {
        let Some(CompositionTimes { file, times }) = &mut self.composition_times else {
            return Ok(());
        };
        if packet.size() == 0 {
            return Ok(());
        }
        // SAFETY: the packet is valid, and only its flags are read.
        if unsafe { (*packet.as_ptr()).flags } & sys::AV_PKT_FLAG_DISCARD != 0 {
            return Err(self.not_read(
                "FFmpeg leaves out a picture of the video track, because it reads the fragments of the \
                 file as if they overlap in time"
                    .to_owned(),
            ));
        }
        let corrected = match (self.byte, packet.pts()) {
            (Some(start), Some(pts)) => times
                .corrected(file, start, pts)
                .map_err(|error| self.unread(&error))?,
            _ => None,
        };
        if corrected.is_none() {
            return Err(self.not_read(
                "FFmpeg moves the times of the frames of the video track by amounts that differ, \
                 because its fragments or its sample table have negative composition offsets, and \
                 the boxes of the file do not tell by how much it moved this one"
                    .to_owned(),
            ));
        }
        packet.set_pts(corrected);
        Ok(())
    }

    /// Fails where the index of an AVI file does not list the chunk of `packet` next, at its
    /// decoding time. A reader that goes by the index then shows other pictures than FFmpeg, or
    /// the same ones at other times. Why:
    /// `docs/adr/0221-an-avi-file-gets-a-verdict-only-where-its-indexes-agree-with-ffmpeg.md`.
    fn listed_in_the_index(&mut self, packet: &Packet) -> Result<(), Fault> {
        let listed = match (&mut self.index, packet.dts()) {
            (None, _) => true,
            (Some(index), Some(time)) => index.lists_next(time, chunk_of(packet.position())),
            (Some(_), None) => false,
        };
        if listed {
            return Ok(());
        }
        Err(self.not_read(
            "an AVI file whose index, as FFmpeg reads it, does not list each chunk of the video \
             FFmpeg reads at the decoding time FFmpeg gives it, so a reader that goes by the \
             index shows other pictures or the same ones at other times"
                .to_owned(),
        ))
    }

    /// Takes the packet of the picture that decoding starts at. Where the stream starts inside a
    /// longer one, FFmpeg shows no picture with an earlier time, so an edit list must show
    /// nothing from before it, and the field pass expects none. Why:
    /// `docs/adr/0443-an-h264-or-hevc-recording-that-starts-inside-a-stream-is-analysed-from-its-first-random-access-picture.md`.
    fn started(&mut self, at: Start, packet: &Packet) -> Result<(), Fault> {
        if self.start.as_ref().is_some_and(StreamStart::inside) {
            let shows_earlier = self.edited.as_ref().map(|edited| {
                packet
                    .pts()
                    .is_none_or(|time| edited.shows_media_before(time))
            });
            if shows_earlier == Some(true) {
                return Err(self.not_read(EDITED_START_INSIDE.to_owned()));
            }
            if let Some(timestamps) = &mut self.mpeg_timestamps {
                timestamps.shown_from = packet.pts();
            }
        }
        if at == Start::RecoveryPoint && !self.multi_threaded {
            self.trace_references();
        }
        Ok(())
    }

    /// Asks FFmpeg's H.264 decoder to log the frame number of each slice and the memory
    /// management operations of each picture, which [`StartReferences`] reads. Only the decoder
    /// on the calling thread logs them in the order they apply, so a decoder with frame threads
    /// is never asked, and its errors at the start stay errors: the caller decodes again on one
    /// thread (`docs/adr/0395-frame-threaded-decoding-with-single-thread-fallback.md`).
    fn trace_references(&mut self) {
        // SAFETY: the context is valid while `self.decoder` lives, and runs on no other thread:
        // the decoder has no frame threads. FFmpeg's H.264 decoder reads `debug` as it decodes.
        unsafe { (*self.decoder.as_mut_ptr()).debug |= REFERENCE_DEBUG };
        *self.references.get_mut() = Some(StartReferences::new());
    }

    /// Stops the traces of [`Self::trace_references`] once no message is forgiven any more.
    fn end_reference_traces_once_settled(&mut self) {
        if self
            .references
            .get_mut()
            .as_ref()
            .is_some_and(|references| !references.is_open())
        {
            // SAFETY: as in `trace_references`.
            unsafe { (*self.decoder.as_mut_ptr()).debug &= !REFERENCE_DEBUG };
            *self.references.get_mut() = None;
        }
    }

    /// An error once a header of an elementary stream that FFmpeg times by the frame rate,
    /// in the packets read so far, states no frame rate. Why:
    /// `docs/adr/0216-every-header-of-an-elementary-stream-states-its-frame-rate.md`.
    fn stated_rates(&self) -> Result<(), Unstated> {
        if !self.facts.timed_by_the_frame_rate {
            return Ok(());
        }
        match &self.packet_rule {
            PacketRule::H264(numbers) => numbers.rates(),
            PacketRule::Hevc(descriptions) => descriptions.rates(),
            PacketRule::Av1(descriptions) => descriptions.rates(),
            _ => Ok(()),
        }
    }

    /// The gamma the PNG states, where the frame carries the transfer tag FFmpeg derives from
    /// it or none. FFmpeg names transfer code 4 or 5 for two narrow ranges of values of a `gAMA`
    /// chunk, refuses two more by name, and hands on every other value without a tag. A viewer
    /// that follows the chunk shows the stated power in each case, so the frames are measured
    /// with it. A tag beside a `cICP` chunk comes from that chunk, which the PNG specification
    /// puts before the gamma. See
    /// `docs/adr/0441-a-png-that-states-a-gamma-is-measured-with-that-exponent-and-on-the-srgb-curve.md`.
    fn stated_png_gamma(&self, transfer: Tag<color::TransferCharacteristic>) -> Option<PngGamma> {
        use color::TransferCharacteristic as Stated;
        let (stated, cicp) = match &self.packet_rule {
            PacketRule::Png(chunks) | PacketRule::PngPipe { chunks, .. } => {
                (chunks.gamma(), chunks.cicp())
            }
            PacketRule::Apng { header, .. } => (header.gamma(), header.cicp()),
            _ => return None,
        };
        let from_the_gamma = match transfer {
            Tag::Named(Stated::Unspecified) => true,
            Tag::Named(Stated::GAMMA22 | Stated::GAMMA28) => !cicp,
            _ => false,
        };
        stated.ok().flatten().filter(|_| from_the_gamma)
    }

    /// FFmpeg reads the header once, then forgets sRGB, cICP and iCCP before the
    /// next frame but keeps gAMA. The resolved colours describe the whole animation
    /// (ADR 0196). A stream of independent PNG pictures keeps its per-picture checks.
    fn png_tags(&mut self, frame: &Video, tags: Tags) -> Result<Tags, Fault> {
        let profile = match &self.packet_rule {
            PacketRule::Png(chunks) | PacketRule::PngPipe { chunks, .. } => &chunks.profile,
            PacketRule::Apng {
                header_tags: Some(saved),
                ..
            } => return Ok(*saved),
            PacketRule::Apng { header, .. } => &header.profile,
            _ => return Ok(tags),
        };
        let profile = profile
            .as_ref()
            .map_err(|reason| self.not_read(reason.clone()))?;
        let tags = if let Some(profile) = profile {
            let data = frame.side_data(frame::side_data::Type::IccProfile);
            profile
                .tags(tags, data.as_ref().map(frame::SideData::data))
                .map_err(|reason| self.not_read(reason))?
        } else {
            tags
        };
        if let PacketRule::Apng { header_tags, .. } = &mut self.packet_rule {
            *header_tags = Some(tags);
        }
        Ok(tags)
    }

    /// The shape a player stretches `frame` to, or the mark that only a picture header states it.
    fn pixel_shape(&mut self, frame: &Video) -> PixelShape {
        // The shape the container states, such as an MP4 `pasp` box, a Matroska display size or
        // a NUT stream header, or else the one of the frame, which the stream states.
        // SAFETY: the format context owns the stream at `self.stream` for this call, and `frame`
        // holds a frame the decoder just filled; FFmpeg only reads all three.
        let (shape, by_the_container) = unsafe {
            let input = self.input.as_mut_ptr();
            let stream = *(*input).streams.add(self.stream);
            let stated = (*stream).sample_aspect_ratio;
            (
                sys::av_guess_sample_aspect_ratio(input, stream, frame.as_ptr().cast_mut()),
                stated.num > 0 && stated.den > 0,
            )
        };
        let shape = Rational::new((shape.num, shape.den));
        if !by_the_container
            && is_picture_format(self.decoder.id())
            && shape.is_some_and(|shape| shape.numerator != shape.denominator)
        {
            PixelShape::InAPictureHeader
        } else {
            PixelShape::Stated(shape)
        }
    }

    /// The colour tags of a frame with the range that the descriptor of an MXF file gives R'G'B',
    /// which FFmpeg does not read. A JPEG 2000 frame is refused where the file does not say that it
    /// is the R'G'B' FFmpeg took it for, where it has a component beside its colours, and where its
    /// samples are not at the scale of its format.
    /// Why: `docs/adr/0482-the-mxf-track-says-what-the-samples-of-its-jpeg-2000-pictures-are.md`, and for
    /// a palette ADR 0561.
    fn described_tags(
        &self,
        format: format::Pixel,
        layout: &Layout,
        tags: Tags,
    ) -> Result<Tags, Fault> {
        let mxf = self.facts.container == MXF;
        let jpeg2000 = self.decoder.id() == codec::Id::JPEG2000;
        // SAFETY: the context is valid and open, and the field is a plain integer.
        let coded = unsafe { (*self.decoder.as_ptr()).bits_per_raw_sample };
        if jpeg2000 && layout.flags & flag::PALETTE != 0 {
            return Err(self.not_read(format!(
                "JPEG 2000 video with a palette, which FFmpeg can apply in another way than the file \
                 says, so seizurecheck cannot tell its colours. {ANOTHER_FORMAT}"
            )));
        }
        if jpeg2000 && !scaled_to(format, layout, u32::try_from(coded).unwrap_or(0)) {
            return Err(self.not_read(format!(
                "JPEG 2000 video of {coded} bits a sample, which FFmpeg puts into the format {} \
                 without scaling them, so a verdict would be about darker pictures. {ANOTHER_FORMAT}",
                layout.name
            )));
        }
        if jpeg2000 && mxf && layout.flags & flag::ALPHA != 0 {
            return Err(self.not_read(format!(
                "JPEG 2000 video in an MXF file with one more component than its colours. FFmpeg takes \
                 it for transparency, and seizurecheck does not read whether the file says so. \
                 {ANOTHER_FORMAT}"
            )));
        }
        let samples = self.facts.described.and_then(|described| described.samples);
        let rgb = is_rgb(layout);
        let contradicted = if mxf {
            rgb && !matches!(samples, Some(Samples::Rgb { in_order: true, .. }))
        } else {
            let in_packet = match self.packet_rule {
                PacketRule::Jpeg2000(stated) => stated,
                _ => None,
            };
            contradicted_outside_mxf(in_packet, self.facts.jp2_header, layout, tags.space)
        };
        if jpeg2000 && contradicted {
            let decoded = if rgb {
                "R'G'B'"
            } else if layout.components.len() < 3 {
                "grey"
            } else {
                "Y'CbCr"
            };
            return Err(self.not_read(format!(
                "JPEG 2000 video whose file does not describe the pictures as FFmpeg decodes them, \
                 as {decoded}, so seizurecheck cannot tell their colours. {ANOTHER_FORMAT}"
            )));
        }
        if !rgb {
            return Ok(tags);
        }
        match samples {
            Some(Samples::Rgb { range, .. })
                if tags.range == Tag::Named(color::Range::Unspecified) =>
            {
                Ok(Tags {
                    range: Tag::Named(match range {
                        Some(Range::Full) => color::Range::JPEG,
                        Some(Range::Narrow) => color::Range::MPEG,
                        None => color::Range::Unspecified,
                    }),
                    ..tags
                })
            }
            _ => Ok(tags),
        }
    }

    /// Checks a decoded frame and wraps it for reading.
    fn picture(&mut self, frame: Video, cut_out_of: CodedPicture) -> Result<Picture, Fault> {
        // SAFETY: `frame` holds a frame the decoder just filled, so the pointer is valid.
        // `decode_error_flags`, `duration` and `repeat_pict` are plain integers. `alpha_mode` and the four
        // colour tags are C enums that the bindings declare as Rust enums. Several decoders
        // and demuxers copy a colour tag from the file without a check, and a number that is
        // no enumerator must never be read as the Rust enum. A C enum with these values is
        // stored as an `int` or an `unsigned int` on every platform the bindings are built
        // for, so each field is read as the `c_int` it has the size of.
        let (duration, repeated_fields, alpha_mode, primaries, transfer, space, range) = unsafe {
            let raw = frame.as_ptr();
            (
                (*raw).duration,
                (*raw).repeat_pict,
                (&raw const (*raw).alpha_mode).cast::<c_int>().read(),
                (&raw const (*raw).color_primaries).cast::<c_int>().read(),
                (&raw const (*raw).color_trc).cast::<c_int>().read(),
                (&raw const (*raw).colorspace).cast::<c_int>().read(),
                (&raw const (*raw).color_range).cast::<c_int>().read(),
            )
        };
        let tags = tags_of(primaries, transfer, space, range);
        if marked_damaged(&frame) {
            return Err(self.fault(MARKED_DAMAGED.to_owned()));
        }
        if matches!(self.dolby_vision, DolbyVisionCheck::FrameHeaders)
            && let Some(side) = frame.side_data(frame::side_data::Type::DOVI_METADATA)
            && let Some(reason) = dolby_vision::frame_refusal(dolby_vision_header(&side))
        {
            return Err(self.not_read(reason.to_owned()));
        }
        // SAFETY: `frame` holds a frame the decoder just filled, and `flags` is a plain integer.
        let key = unsafe { (*frame.as_ptr()).flags & sys::AV_FRAME_FLAG_KEY != 0 };
        self.turns
            .picture(&display_matrices(&frame), key)
            .map_err(|reason| self.not_read(reason))?;
        let tags = self.png_tags(&frame, tags)?;
        self.compare_profiles(&frame)?;
        let png_gamma = self.stated_png_gamma(tags.transfer);
        if self.exporting_motion_vectors && frame.kind() != picture::Type::B {
            self.exporting_motion_vectors = false;
            // FFmpeg returns the first I or P picture after every B picture before the stream's
            // second I or P picture, so no B picture with a grey frame in place of its forward
            // reference follows. The export slowed the decoding of the MPEG footage of the
            // reference set by about 5 %. FFmpeg reads the flag again for each frame it returns
            // while decoding (`ff_print_debug_info2` in `libavcodec/mpegutils.c`).
            // SAFETY: the context is valid and open, and `export_side_data` is a plain integer
            // that no other thread reads.
            unsafe {
                (*self.decoder.as_mut_ptr()).export_side_data &=
                    !(sys::AV_CODEC_EXPORT_DATA_MVS as c_int);
            }
        }
        let pixel_format = frame.format();
        let layout = match &self.layout {
            Some((known, layout)) if *known == pixel_format => Arc::clone(layout),
            _ => {
                let layout = Arc::new(layout_of(pixel_format).ok_or_else(|| {
                    self.fault("the decoder gave a frame without a pixel format".to_owned())
                })?);
                self.layout = Some((pixel_format, Arc::clone(&layout)));
                layout
            }
        };
        let tags = self.described_tags(pixel_format, &layout, tags)?;
        let pixel_shape = self.pixel_shape(&frame);
        let woven = self
            .weave
            .as_ref()
            .map_or(self.avid_fields, |weave| {
                weave.field_order(frame.width(), frame.height())
            })
            .map_err(|reason| self.not_read(reason.to_owned()))?;
        // Where the picture gives no order, the one of the container is the only one.
        let stated = self
            .facts
            .field_order
            .filter(|order| *order != FieldOrder::Progressive);
        let order = woven.or_else(|| match self.coded_fields? {
            CodedFields::Ordered(order) => Some(order),
            CodedFields::Unordered => stated,
        });
        let facts = FrameFacts {
            cut_out_of,
            width: frame.width(),
            height: frame.height(),
            pts: frame.pts(),
            best_effort: frame.timestamp(),
            duration,
            tags,
            png_gamma,
            interlaced: frame.is_interlaced() || woven.is_some() || self.coded_fields.is_some(),
            top_field_first: order.map_or_else(
                || frame.is_top_first(),
                |order| order == FieldOrder::TopFieldFirst,
            ),
            field_order_unstated: self.coded_fields.is_some() && order.is_none(),
            repeated_fields,
            pixel_shape,
            premultiplied: alpha_mode == sys::AVAlphaMode::AVALPHA_MODE_PREMULTIPLIED as c_int,
            dropped: self.dropped_at_a_sequence_start(),
        };
        if let Some(timestamps) = &mut self.mpeg_timestamps {
            let transformed = self
                .input
                .stream(self.stream)
                .is_none_or(|stream| has_display_transform(&stream.parameters()));
            if transformed {
                timestamps.invalidate(Unproved::new(
                    FieldCondition::UncroppedPicture,
                    "the stream asks a player to turn, mirror or crop the picture",
                ));
            }
            timestamps.output(facts);
        }
        Picture::new(frame, facts, layout).map_err(|message| self.fault(message))
    }
}

/// Refuses a Theora header among the packets of the frames, as the second of two Theora streams
/// chained in an Ogg file brings it. On one thread FFmpeg reads a new identification header there
/// and keeps the colours of the header before where the new one states none
/// (`vp3_decode_frame` and `theora_decode_header` in `libavcodec/vp3.c`). Why:
/// `docs/adr/0200-the-decoder-runs-on-one-thread.md`.
fn theora_frame_packet(data: &[u8]) -> Result<(), String> {
    /// The first bit of a Theora packet, set in a header and clear in a frame.
    const HEADER: u8 = 0x80;
    match data.first() {
        Some(first) if first & HEADER != 0 => Err("the Theora stream has a header among the \
                                                   packets of its frames, and FFmpeg can give \
                                                   the frames after it the colour tags of the \
                                                   header before"
            .to_owned()),
        _ => Ok(()),
    }
}

/// The failed read of the file behind `input`, if there was one. FFmpeg keeps the error of the
/// operating system there, and not the end of the file, while its readers can go on to report the
/// end of the file or damage.
fn failed_read(input: &format::context::Input) -> Option<String> {
    // SAFETY: the format context is valid while `input` lives. `pb` is the reader FFmpeg opened
    // for the file, or null for a format that reads without one.
    let code = unsafe { (*input.as_ptr()).pb.as_ref() }?.error;
    (code < 0).then(|| format!("reading the file failed: {}", ffmpeg::Error::from(code)))
}

/// Applies the crop the stream states to a frame, and returns the picture it cuts the frame out of.
///
/// Without `AV_FRAME_CROP_UNALIGNED`, FFmpeg moves the left edge of the crop left until every plane starts on
/// 32 bytes, and keeps up to 63 columns of 8-bit 4:2:0 video that the stream crops off. Why:
/// `docs/adr/0212-the-crop-a-stream-states-is-applied-exactly.md`.
fn cut_out(frame: &mut Video) -> Result<CodedPicture, ffmpeg::Error> {
    let size = (frame.width(), frame.height());
    // SAFETY: `frame` holds a frame the decoder just filled, and the two fields are plain integers. The call
    // moves the plane pointers of the frame inside its buffers and sets its size.
    let (corner, code) = unsafe {
        let raw = frame.as_mut_ptr();
        let corner = ((*raw).crop_left, (*raw).crop_top);
        let unaligned = sys::AV_FRAME_CROP_UNALIGNED as c_int;
        (corner, sys::av_frame_apply_cropping(raw, unaligned))
    };
    if code < 0 {
        return Err(code.into());
    }
    Ok(CodedPicture { size, corner })
}

/// What the container says about its streams before FFmpeg reads ahead into the packets.
struct Header {
    /// The streams whose decoder configuration the container stores. For every other stream
    /// FFmpeg takes the configuration from the first packet that holds one.
    configured: Vec<usize>,
    /// One entry per stream in the header, in stream index order.
    field_orders: Vec<Option<FieldOrder>>,
    /// The entries of the index of each stream of an AVI file, by stream number. Reading ahead,
    /// FFmpeg's reader adds and moves entries for the chunks it reads past the last one listed.
    indexed: Vec<Vec<Listed>>,
    /// The colour tags the container states for each stream, by stream number.
    colours: Vec<Tags>,
}

/// The width and height of the pictures of `stream`, 0 where FFmpeg knows none.
fn picture_size_of(stream: &format::stream::Stream) -> (u32, u32) {
    // SAFETY: the parameters are valid while their stream lives, and both fields are plain integers.
    let (width, height) = unsafe {
        let raw = stream.parameters().as_ptr();
        ((*raw).width, (*raw).height)
    };
    let side = |side| u32::try_from(side).unwrap_or(0);
    (side(width), side(height))
}

/// Opens the container at `path` and reads what it says about its streams, and what it said
/// before FFmpeg read ahead into the packets.
fn open_input(
    path: &Path,
    sink: &Sink,
    presentation: bool,
) -> Result<(format::context::Input, Header), OpenFault> {
    let Some(path) = path.to_str() else {
        return Err(OpenFault::Interrupted(
            "the name of the file, or of a folder on the way to it, is not valid Unicode, which \
             the decoder needs. Rename it and check the file again"
                .to_owned(),
        ));
    };
    let mut input = open_container(path, sink)?;
    // SAFETY: the context is valid, and `input` owns it. Its fields are the caller's to set before
    // `avformat_find_stream_info`, which gets the context and nothing else that could end before it.
    unsafe {
        let context = input.as_mut_ptr();
        if presentation && matches!(input.format().name(), MPEG_TS | MPEG_PS) {
            // Set before find_stream_info: its buffered packets must use the same timestamp
            // policy as later reads. This disables demuxer estimates. The H.264 parser
            // still reconstructs missing times, so check those against the PES header.
            (*context).flags =
                ((*context).flags | sys::AVFMT_FLAG_NOFILLIN) & !sys::AVFMT_FLAG_GENPTS;
            (*context).correct_ts_overflow = 0;
            (*context).use_wallclock_as_timestamps = 0;
        }
        let configured = input
            .streams()
            .filter(|stream| !extradata(&stream.parameters()).is_empty())
            .map(|stream| stream.index())
            .collect();
        // Read before `avformat_find_stream_info`, which can replace the order the container
        // states with one found in the stream. Without it the report could not tell the
        // container's order from the stream's. Why: `docs/adr/0428-the-report-names-the-other-field-order-a-container-states-as-not-checked.md`.
        let field_orders = if presentation
            && matches!(input.format().name().split(',').next(), Some("mov" | MXF))
        {
            input
                .streams()
                .map(|stream| stated_field_order(&stream.parameters()))
                .collect()
        } else {
            Vec::new()
        };
        let indexed = if input.format().name() == AVI {
            let streams = input.streams().count();
            (0..streams)
                .map(|stream| index_entries(&mut input, stream))
                .collect()
        } else {
            Vec::new()
        };
        let colours = input
            .streams()
            .map(|stream| parameter_tags(&stream))
            .collect();
        let found = sys::avformat_find_stream_info(input.as_mut_ptr(), ptr::null_mut());
        if let Some(message) = failed_read(&input) {
            return Err(OpenFault::Interrupted(message));
        }
        if found < 0 {
            return Err(Opening::Streams.stopped_by(sink, ffmpeg::Error::from(found)));
        }
        // Why: `docs/adr/0234-a-complete-flv-file-whose-metadata-ffmpeg-cannot-read-gets-a-verdict.md`.
        if input.format().name() == flv_metadata::NAME {
            sink.forgive(flv_metadata::STRING_TOO_LONG, || {
                flv_metadata::whole_with_a_string_too_long(Path::new(path))
            });
        }
        Ok((
            input,
            Header {
                configured,
                field_orders,
                indexed,
                colours,
            },
        ))
    }
}

/// Opens the container at `path`, whose errors go to `sink`, before FFmpeg reads ahead in it.
fn open_container(path: &str, sink: &Sink) -> Result<format::context::Input, OpenFault> {
    let mut options = Dictionary::new();
    options.set("format_whitelist", &CONTAINERS.join(","));
    options.set("protocol_whitelist", "file");
    // FFmpeg's FLV reader keeps the `filesize` of the metadata only with this option. Without
    // it a cut FLV file passes with a note. Why:
    // `docs/adr/0222-a-container-that-states-its-length-refuses-a-file-that-falls-short-of-it.md`.
    options.set("flv_full_metadata", "1");
    // FFmpeg's APNG reader gives a delay of 0 one frame at 15 frames per second; a browser shows
    // it for 100 ms. Why:
    // `docs/adr/0224-a-looping-image-shows-a-short-frame-delay-for-100-ms-as-browsers-do.md`.
    options.set(
        "default_fps",
        &crate::apng::FRAMES_PER_SECOND_OF_A_ZERO_DELAY.to_string(),
    );
    // FFmpeg's WebP reader lengthens every delay of 10 ms or less to 100 ms on its own. With this
    // it lengthens only a delay of 0, and `shown_delays` lengthens and counts the others, as for
    // every animated image. FFmpeg's GIF reader has the option too and does not use it.
    options.set("min_delay", "0");
    // FFmpeg's MP4 reader leaves out a frame that an edit list enters partway. seizurecheck applies
    // the edit list of the video track itself (`edits_of`). Why:
    // `docs/adr/0308-seizurecheck-applies-the-edit-list-of-an-mp4-video-track-itself.md`.
    options.set("ignore_editlist", "1");
    // The `file:` prefix makes FFmpeg take the rest as a file name, whatever it looks like.
    // Without it, a name such as `concat:a|b` selects another input protocol.
    let url = CString::new(format!("file:{path}"))
        .map_err(|_| OpenFault::Unreadable("the path holds a zero byte".to_owned()))?;
    let unreadable = |code: c_int| {
        let error = ffmpeg::Error::from(code);
        let message = what_failed(sink, error);
        if failed_by_the_system(error) {
            OpenFault::Interrupted(message)
        } else {
            OpenFault::Unreadable(message)
        }
    };
    // FFmpeg chooses the reader from the first 2,048 bytes and reads an animated PNG whose chunks
    // before its first frame do not fit them as a still picture. Why:
    // `docs/adr/0313-an-animated-png-longer-than-ffmpeg-s-probe-before-its-first-frame-is-read-as-an-animation.md`.
    let reader = if crate::apng::is_animated(Path::new(path)) {
        // SAFETY: the name is a C string with static lifetime, and FFmpeg's readers are static.
        unsafe { sys::av_find_input_format(c"apng".as_ptr()) }
    } else {
        ptr::null()
    };
    // SAFETY: `url` is a C string that outlives the call. FFmpeg takes the options, frees the
    // ones it uses and hands back the rest, which `Dictionary::own` frees. On success the
    // context is valid, and `Input` owns it from `wrap` on and closes it when dropped, also
    // when reading the stream information fails.
    unsafe {
        let mut context = ptr::null_mut();
        let mut left = options.disown();
        let opened =
            sys::avformat_open_input(&raw mut context, url.as_ptr(), reader, &raw mut left);
        drop(Dictionary::own(left));
        if opened < 0 {
            return Err(unreadable(opened));
        }
        Ok(format::context::Input::wrap(context))
    }
}

/// How many bytes of packets FFmpeg reads ahead at most to learn about the streams, by default
/// (`probesize` in `libavformat/options_table.h`).
const READ_AHEAD_BYTES: usize = 5_000_000;

/// The first picture found with more pixels than allowed, `most` for the streams that can be the video
/// and [`BESIDE_THE_VIDEO`] times that for the others, among the first pictures of the streams of `path`.
///
/// FFmpeg decodes these pictures when it reads ahead, and what it learns there decides the stream, the frame
/// rate and the times. A limit there would change them, so this reads the file on its own, with decoders that
/// have the limit, and it can only end the run. Any other fault is left to the reading that follows. Why:
/// `docs/adr/0737-a-picture-too-large-for-the-memory-is-refused-before-ffmpeg-decodes-it.md`.
fn too_large_ahead(path: &Path, wanted: Option<usize>, most: u64) -> Option<FaultCause> {
    /// The first picture of a stream.
    enum First {
        Awaited(decoder::Video, fn(TooLarge) -> FaultCause),
        /// It came, or the stream has no decoder.
        Settled,
    }
    let sink = Sink::default();
    sink.within(|| {
        let mut input = open_container(path.to_str()?, &sink).ok()?;
        let mut firsts: BTreeMap<usize, First> = BTreeMap::new();
        let mut read = 0;
        loop {
            let videos = input.streams().filter(is_video);
            // Some containers name a stream, or its codec, only when its first packets come.
            for stream in videos {
                let unnamed = stream.parameters().id() == codec::Id::None;
                if unnamed || firsts.contains_key(&stream.index()) {
                    continue;
                }
                let (most, cause): (_, fn(TooLarge) -> FaultCause) =
                    if can_be_the_video(&input, &stream, wanted) {
                        (most, FaultCause::TooLarge)
                    } else {
                        let most = most.saturating_mul(BESIDE_THE_VIDEO);
                        (most, FaultCause::TooLargeBeside)
                    };
                let size = picture_size_of(&stream);
                if pixels_of(size) > most {
                    return Some(cause(size));
                }
                let allowed = Allowed {
                    threads: 1,
                    pixels: Some(most),
                };
                // SAFETY: `sink` is declared before the decoders and never moves, so it outlives them.
                let opened = unsafe { open_decoder(&stream, &sink, allowed, false) };
                if let Err(OpenFault::Stopped(Fault {
                    cause: FaultCause::TooLarge(size),
                    ..
                })) = opened
                {
                    return Some(cause(size));
                }
                let first = opened.map_or(First::Settled, |(decoder, _)| {
                    First::Awaited(decoder, cause)
                });
                firsts.insert(stream.index(), first);
            }
            let settled = |first: &First| matches!(first, First::Settled);
            if read >= READ_AHEAD_BYTES || !firsts.is_empty() && firsts.values().all(settled) {
                return None;
            }
            let mut packet = Packet::empty();
            packet.read(&mut input).ok()?;
            read += packet.size();
            let Some(first) = firsts.get_mut(&packet.stream()) else {
                continue;
            };
            let First::Awaited(decoder, cause) = first else {
                continue;
            };
            let sent = decoder.send_packet(&packet);
            let received = decoder.receive_frame(&mut Video::empty());
            if let Some(size) = sink.too_large() {
                return Some(cause(size));
            }
            // The decoder compared the size, so it need not hold pictures until it gives the first one.
            if sent.is_ok() && (received.is_ok() || decoder.width() > 0) {
                *first = First::Settled;
            }
        }
    })
}

/// Whether [`pick_stream`] can pick `stream`. FFmpeg ranks the streams by their disposition first
/// (`av_find_best_stream` in `libavformat/avformat.c`), and then by what it finds when it reads ahead.
fn can_be_the_video(
    input: &format::context::Input,
    stream: &format::stream::Stream,
    wanted: Option<usize>,
) -> bool {
    let rank = |stream: &format::stream::Stream| {
        let said = stream.disposition();
        let impaired = format::stream::Disposition::HEARING_IMPAIRED
            | format::stream::Disposition::VISUAL_IMPAIRED;
        u8::from(!said.intersects(impaired))
            + u8::from(said.contains(format::stream::Disposition::DEFAULT))
    };
    if let Some(wanted) = wanted {
        return stream.index() == wanted;
    }
    is_real_video(stream)
        && input
            .streams()
            .filter(is_real_video)
            .all(|other| rank(&other) <= rank(stream))
}

fn pixels_of((width, height): (u32, u32)) -> u64 {
    u64::from(width) * u64::from(height)
}

/// The refusal of a file for a picture with more pixels than allowed.
fn too_large_to_open(cause: FaultCause) -> OpenFault {
    OpenFault::Stopped(Fault {
        message: "a picture has more pixels than allowed".to_owned(),
        byte: None,
        cause,
    })
}

/// The entries of the index FFmpeg holds for a stream, in the order of their decoding times.
fn index_entries(input: &mut format::context::Input, stream: usize) -> Vec<Listed> {
    let Some(mut stream) = input.stream_mut(stream) else {
        return Vec::new();
    };
    // SAFETY: the stream is valid while its format context lives, which `stream` borrows, and
    // these two functions only read its index. Each entry is copied before the next call of
    // FFmpeg, and an entry past the end is a null pointer, which `as_ref` makes `None`.
    unsafe {
        let stream = stream.as_mut_ptr();
        (0..sys::avformat_index_get_entries_count(stream))
            .filter_map(|entry| sys::avformat_index_get_entry(stream, entry).as_ref())
            .map(|entry| Listed {
                time: entry.timestamp,
                chunk: entry.pos,
            })
            .collect()
    }
}

/// An entry of an AVI file's index: the decoding time it gives a chunk, and where the chunk
/// starts, in bytes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Listed {
    time: i64,
    chunk: i64,
}

/// The index of an AVI file's stream as FFmpeg read it from the file. While it reads the packets,
/// FFmpeg's reader adds an entry for each chunk past the last one listed, or moves the entry with
/// that decoding time to the chunk (`libavformat/avidec.c` lines 1388 to 1394 and
/// `libavformat/seek.c` lines 94 to 115 at FFmpeg 9.0.2), so only the entries it had before it
/// read a packet are the file's.
#[derive(Debug)]
struct Index {
    /// The entries, in the order of their decoding times.
    entries: Vec<Listed>,
    /// How many entries the packets sent have followed.
    next: usize,
}

impl Index {
    /// The index of a stream with these entries, `None` when it has none.
    fn of(entries: Vec<Listed>) -> Option<Self> {
        (!entries.is_empty()).then_some(Self { entries, next: 0 })
    }

    /// Whether the next entry gives the chunk that starts at byte `chunk` the decoding time
    /// `time`. When it does, the entry after it is the next one.
    fn lists_next(&mut self, time: i64, chunk: Option<i64>) -> bool {
        let listed =
            chunk.is_some_and(|chunk| self.entries.get(self.next) == Some(&Listed { time, chunk }));
        if listed {
            self.next += 1;
        }
        listed
    }

    /// Whether the packets sent have followed every entry.
    fn all_read(&self) -> bool {
        self.next == self.entries.len()
    }
}

/// Where the chunk of an AVI file starts whose data starts at `data`, in bytes: 8 bytes before,
/// at its tag and length.
fn chunk_of(data: isize) -> Option<i64> {
    i64::try_from(data)
        .ok()?
        .checked_sub(8)
        .filter(|&start| start >= 0)
}

/// Tells the demuxer to leave out the packets of these streams. Most of FFmpeg's demuxers then
/// skip them unread, and FFmpeg parses none of them.
fn discard(input: &mut format::context::Input, streams: &[usize]) {
    for &index in streams {
        if let Some(mut stream) = input.stream_mut(index) {
            // SAFETY: the stream is valid while its format context lives, which `stream`
            // borrows, and `discard` is a field the caller of FFmpeg sets.
            unsafe { (*stream.as_mut_ptr()).discard = sys::AVDiscard::AVDISCARD_ALL };
        }
    }
}

/// Leaves out the packets of every stream but `kept`, so that the demuxer reads only the
/// video the decoder decodes.
fn discard_all_but(input: &mut format::context::Input, kept: usize) {
    let others: Vec<usize> = (0..input.nb_streams())
        .filter_map(|index| usize::try_from(index).ok())
        .filter(|&index| index != kept)
        .collect();
    discard(input, &others);
}

/// What went wrong in a failed call: the messages FFmpeg logged for the file, or the text of
/// its error code when it logged none.
fn what_failed(sink: &Sink, error: ffmpeg::Error) -> String {
    sink.take().unwrap_or_else(|| error.to_string())
}

/// The video stream to decode: `wanted`, or the one the ffmpeg and ffplay programs pick. A
/// picture attached to the file, such as cover art, is never the video.
fn pick_stream(
    input: &format::context::Input,
    wanted: Option<usize>,
) -> Result<format::stream::Stream<'_>, OpenFault> {
    let Some(index) = wanted else {
        return default_stream(input);
    };
    input
        .stream(index)
        .filter(is_real_video)
        .ok_or_else(|| OpenFault::NoVideo(format!("stream {index} is not a video stream")))
}

fn default_stream(input: &format::context::Input) -> Result<format::stream::Stream<'_>, OpenFault> {
    let best = input.streams().best(media::Type::Video);
    let real: Vec<usize> = input
        .streams()
        .filter(is_real_video)
        .map(|stream| stream.index())
        .collect();
    unattached(best.map(|stream| stream.index()), &real)
        .and_then(|index| input.stream(index))
        .ok_or_else(|| {
            OpenFault::NoVideo(if input.streams().any(|stream| is_video(&stream)) {
                "its only picture is attached to the file, as cover art is".to_owned()
            } else {
                "the file has no video stream".to_owned()
            })
        })
}

/// FFmpeg's pick when it is one of the `real` video streams, else the first of those. FFmpeg
/// ranks attached pictures with the videos, so its pick can be cover art while the file has a
/// video.
fn unattached(best: Option<usize>, real: &[usize]) -> Option<usize> {
    best.filter(|index| real.contains(index))
        .or_else(|| real.first().copied())
}

fn stream_facts(
    input: &format::context::Input,
    stream: &format::stream::Stream,
    header: &Header,
) -> StreamFacts {
    let parameters = stream.parameters();
    let container = input.format().name().to_owned();
    let average = Rational::new((
        stream.avg_frame_rate().numerator(),
        stream.avg_frame_rate().denominator(),
    ));
    let base = Rational::new((stream.rate().numerator(), stream.rate().denominator()));
    let time_base = Rational::new((
        stream.time_base().numerator(),
        stream.time_base().denominator(),
    ));
    let timed_by_the_frame_rate = TIMED_BY_THE_FRAME_RATE.contains(&container.as_str());
    let length_unstated = LENGTH_UNSTATED.contains(&container.as_str());
    // FFmpeg's readers of elementary streams state 25 frames per second for every stream
    // (`ff_raw_video_read_header` in `libavformat/rawdec.c`, `av1_read_header` in
    // `libavformat/av1dec.c`). Why:
    // `docs/adr/0208-an-elementary-stream-has-the-frame-rate-its-headers-state.md`, as narrowed
    // by `docs/adr/0216-every-header-of-an-elementary-stream-states-its-frame-rate.md`.
    let (frame_rate, base_frame_rate) = if timed_by_the_frame_rate {
        let stated = codec_frame_rate(&parameters);
        (stated, stated)
    } else if container == MPEG4_ELEMENTARY_STREAM {
        let stated = mpeg4::fixed_frame_rate(&extradata(&parameters));
        (stated, stated.or(base))
    } else if container == RAW_DV {
        // FFmpeg's raw DV reader states one over its time base of 1/60,000 s as the average
        // rate (`dv_extract_video_info` in `libavformat/dv.c`), and the memory estimate would
        // count 60,000 frames per second. Why:
        // `docs/adr/0439-a-raw-dv-file-has-the-frame-rate-ffmpeg-finds-on-its-frames.md`.
        (base, base)
    } else if let Some(stated) = approximated_codec_rate(
        &container,
        average,
        codec_frame_rate(&parameters),
        time_base,
    ) {
        (Some(stated), Some(stated))
    } else {
        (average, base)
    };
    StreamFacts {
        container,
        codec: parameters.id().name().to_owned(),
        stream: stream.index(),
        video_streams: input.streams().filter(is_real_video).count(),
        time_base,
        frame_rate,
        base_frame_rate,
        timed_by_the_frame_rate,
        length_unstated,
        frames: stream.frames(),
        duration: Some(input.duration()).filter(|&duration| duration != sys::AV_NOPTS_VALUE),
        field_order: stated_field_order(&parameters),
        container_field_order: header.field_orders.get(stream.index()).copied().flatten(),
        display_matrix: display_matrix(&parameters),
        container_crop: container_crop(&parameters),
        major_brand: input.metadata().get("major_brand").map(str::to_owned),
        container_colours: None,
        icc_profile: None,
        header_colours: Vec::new(),
        timecode: stated_timecode(input, stream),
        described: None,
        jp2_header: None,
        names_avc_intra: is_avc_intra_entry(codec_tag(&parameters)),
    }
}

/// The rate the headers of the stream's codec state, when the rate FFmpeg states for the stream
/// is FFmpeg's approximation of it. `None` when the codec states no rate or the same one, and in
/// any container but these two:
///
/// - Matroska stores a frame duration in whole nanoseconds, which FFmpeg's writer cuts off
///   (`mkv_write_default_duration` in `libavformat/matroskaenc.c`) and other writers may round
///   up. FFmpeg's reader states one second over it as a fraction with no term above 30,000
///   (`mkv_parse_video` in `libavformat/matroskadec.c`), so 120,000/1,001 comes back as
///   29,011/242 and 60,000/1,001 as 19,001/317. The codec's rate counts when one of its two
///   durations reduces to the stated rate.
/// - MXF states an edit rate, which FFmpeg's reader makes the stream's time base, and leaves the
///   average of an H.264 track to `avformat_find_stream_info`. That moves its guess to a rate of
///   its list of common ones within 1% (`get_std_framerate` in `libavformat/demux.c`), which has
///   120 but not 120,000/1,001. The codec's rate counts
///   when it is the edit rate and the stated rate is neither the edit rate nor twice it, the rate
///   FFmpeg's reader states for a track of one field per edit unit.
///
/// Why: `docs/adr/0446-a-rate-ffmpeg-approximated-takes-the-rate-the-codec-states.md`.
fn approximated_codec_rate(
    container: &str,
    average: Option<Rational>,
    codec: Option<Rational>,
    time_base: Option<Rational>,
) -> Option<Rational> {
    let (average, codec) = (average?, codec?);
    if same_ratio(average, codec) {
        return None;
    }
    let approximated = match container {
        MATROSKA => reduces_in_matroska(codec, average),
        MXF => time_base.is_some_and(|base| {
            let edit_rate = Rational {
                numerator: base.denominator,
                denominator: base.numerator,
            };
            let fields = Rational {
                numerator: edit_rate.numerator.saturating_mul(2),
                denominator: edit_rate.denominator,
            };
            same_ratio(codec, edit_rate) && !same_ratio(average, fields)
        }),
        _ => false,
    };
    approximated.then_some(codec)
}

/// Whether FFmpeg's Matroska reader states `stated` for a track whose frames last one frame of
/// `rate`, stored in whole nanoseconds cut off or rounded up.
fn reduces_in_matroska(rate: Rational, stated: Rational) -> bool {
    let nanoseconds = 1_000_000_000_i64 * i64::from(rate.denominator);
    let cut_off = nanoseconds / i64::from(rate.numerator);
    let rounded_up = cut_off + i64::from(nanoseconds % i64::from(rate.numerator) != 0);
    [cut_off, rounded_up].into_iter().any(|duration| {
        let (mut numerator, mut denominator) = (0, 0);
        // SAFETY: `av_reduce` writes the two integers it is given and reads nothing else.
        unsafe {
            sys::av_reduce(
                &raw mut numerator,
                &raw mut denominator,
                1_000_000_000,
                duration,
                MATROSKA_RATE_TERMS,
            );
        }
        Rational::new((numerator, denominator)) == Some(stated)
    })
}

/// The start timecode the container states for `stream`: the `timecode` tag of the stream, else
/// of the file, else of a data stream such as the `tmcd` track of a MOV file. FFmpeg's MXF reader
/// tags the file with the timecode of the material package, and its MOV and MP4 reader tags the
/// video stream and the timecode track. Why:
/// `docs/adr/0437-a-time-in-the-report-gives-its-frame-and-the-file-s-timecode.md`.
fn stated_timecode(
    input: &format::context::Input,
    stream: &format::stream::Stream,
) -> Option<String> {
    timecode_tag(&stream.metadata())
        .or_else(|| timecode_tag(&input.metadata()))
        .or_else(|| {
            input
                .streams()
                .filter(|other| other.parameters().medium() == media::Type::Data)
                .find_map(|other| timecode_tag(&other.metadata()))
        })
}

/// The `timecode` tag of a stream, a file or a frame.
fn timecode_tag(metadata: &ffmpeg::DictionaryRef<'_>) -> Option<String> {
    metadata.get("timecode").map(str::to_owned)
}

/// The timecode `frames` frames after `text` at `rate`, both as FFmpeg writes them. `None` when a
/// timecode does not count at the rate, or `text` is no timecode that counts there.
pub(crate) fn timecode_after(text: &str, rate: Rational, frames: u32) -> Option<String> {
    // FFmpeg logs an error for a label or a rate it cannot take, and an error that names no file
    // ends every decoding, so it gets neither.
    let &[
        h1,
        h2,
        b':',
        m1,
        m2,
        b':',
        s1,
        s2,
        last @ (b':' | b';'),
        f1,
        f2,
    ] = text.as_bytes()
    else {
        return None;
    };
    let digits = [h1, h2, m1, m2, s1, s2, f1, f2]
        .iter()
        .all(u8::is_ascii_digit);
    let counts = match (rate.numerator, rate.denominator) {
        (30_000 | 60_000, 1001) => true,
        (24_000, 1001) | (1..=60, 1) => last == b':',
        _ => false,
    };
    if !digits || !counts {
        return None;
    }
    let rate = sys::AVRational {
        num: c_int::try_from(rate.numerator).ok()?,
        den: c_int::try_from(rate.denominator).ok()?,
    };
    let mut timecode = sys::AVTimecode {
        start: 0,
        flags: 0,
        rate,
        fps: 0,
    };
    let start = CString::new(text).ok()?;
    // SAFETY: `timecode` is a valid value to write, `start` is a C string that outlives the call,
    // and FFmpeg takes a null pointer for the object its messages name.
    let read = unsafe {
        sys::av_timecode_init_from_string(&raw mut timecode, rate, start.as_ptr(), ptr::null_mut())
    };
    if read < 0 {
        return None;
    }
    timecode.flags |= sys::AVTimecodeFlag::AV_TIMECODE_FLAG_24HOURSMAX as u32;
    let label = |frames| {
        let mut written = [0_u8; sys::AV_TIMECODE_STR_SIZE as usize];
        // SAFETY: `timecode` was set up by FFmpeg, and `written` has the length it asks for.
        unsafe {
            sys::av_timecode_make_string(&raw const timecode, written.as_mut_ptr().cast(), frames);
        }
        CStr::from_bytes_until_nul(&written)
            .ok()?
            .to_str()
            .ok()
            .map(str::to_owned)
    };
    // FFmpeg also counts from a label the timecode never shows, such as frame 25 at 25 a second.
    if label(0)? != text {
        return None;
    }
    label(c_int::try_from(frames).ok()?)
}

/// How many frames of the video stream, the `stream`th, the data packets of an ASF file hold,
/// counting picture starts for codecs whose parser joins header-only objects to pictures.
fn asf_frames_of(
    path: &Path,
    input: &format::context::Input,
    stream: usize,
    codec: codec::Id,
) -> Option<asf::Frames> {
    let picture_codec = match codec {
        codec::Id::H264 => Some(asf::PictureCodec::H264),
        codec::Id::HEVC => Some(asf::PictureCodec::Hevc),
        codec::Id::MPEG4 => Some(asf::PictureCodec::Mpeg4),
        codec::Id::MPEG2VIDEO => Some(asf::PictureCodec::Mpeg2),
        _ => None,
    };
    let id = input.stream(stream)?.id();
    asf::held_frames(path, input.format().name(), id, picture_codec)
}

/// The edits of the video track `stream` of an MP4 or MOV file that seizurecheck applies,
/// `None` for another container, a track without an edit list or an image item. A list seizurecheck
/// does not apply or cannot read stops the opening. Why:
/// `docs/adr/0308-seizurecheck-applies-the-edit-list-of-an-mp4-video-track-itself.md`.
fn edits_of(
    path: &Path,
    length: u64,
    stream: &format::stream::Stream,
    facts: &StreamFacts,
    stated: &Statement,
) -> Result<Option<Edits>, OpenFault> {
    if facts.container.split(',').next() != Some("mov") {
        return Ok(None);
    }
    let not_read = |message: String| {
        OpenFault::Stopped(Fault {
            message,
            byte: None,
            cause: FaultCause::NotRead,
        })
    };
    // FFmpeg numbers the stream of a track with the number its `tkhd` box states.
    let track = u32::try_from(stream.id())
        .map_err(|_| not_read("FFmpeg gives the video track no number".to_owned()))?;
    let file = std::fs::File::open(path).map_err(OpenFault::from)?;
    let mut file = BufReader::new(file);
    let stored = mp4::edit_list(&mut file, length, track, can_be_an_image(stream));
    let Some(stored) = read_mp4_boxes(stored, stated)? else {
        return Ok(None);
    };
    let avif = facts.major_brand.as_deref() == Some(AVIF_SEQUENCE_BRAND);
    let edits = Edits::of(&stored, facts.time_base, avif).map_err(not_read)?;
    if edits.is_some()
        && read_mp4_boxes(
            mp4::negative_composition_offset(&mut file, length, track),
            stated,
        )?
    {
        return Err(not_read(
            "the fragments of the video track give a sample a negative composition offset, so \
             FFmpeg moves the times of the frames by an amount seizurecheck does not know and \
             seizurecheck cannot apply the track's edit list"
                .to_owned(),
        ));
    }
    Ok(edits)
}

/// The composition times of the pictures of a fragmented MP4 file whose times FFmpeg does not move
/// by one amount, with the file that holds them. Why:
/// `docs/adr/0736-the-shift-ffmpeg-adds-to-a-part-of-the-frame-times-is-taken-out.md`.
struct CompositionTimes {
    file: BufReader<std::fs::File>,
    times: mp4::FragmentTimes,
}

impl CompositionTimes {
    /// `None` for another container, and where FFmpeg moves all times of the track by one amount.
    fn of(
        path: &Path,
        length: u64,
        stream: &format::stream::Stream,
        facts: &StreamFacts,
        stated: &Statement,
    ) -> Result<Option<Self>, OpenFault> {
        if facts.container.split(',').next() != Some("mov") {
            return Ok(None);
        }
        // `edits_of` refuses a track without a number first.
        let Ok(track) = u32::try_from(stream.id()) else {
            return Ok(None);
        };
        let mut file = BufReader::new(std::fs::File::open(path).map_err(OpenFault::from)?);
        let listed = |count| first_of_the_index(stream, count);
        let times = read_mp4_boxes(
            mp4::FragmentTimes::read(&mut file, length, track, listed),
            stated,
        )?;
        Ok(times.map(|times| Self { file, times }))
    }
}

/// Whether a stream of an MP4 or MOV file can be the picture of a still HEIF or AVIF image, which no
/// track holds. FFmpeg gives that one index entry and a time base of 1 s (`heif_add_stream` in
/// `libavformat/mov.c`). A track with one picture per second can look the same.
fn can_be_an_image(stream: &format::stream::Stream) -> bool {
    // SAFETY: the stream is valid while its format context lives, which `stream` borrows, and the
    // function only reads the number of entries.
    let entries = unsafe { sys::avformat_index_get_entries_count(stream.as_ptr()) };
    let base = stream.time_base();
    entries == 1 && base.numerator() == base.denominator()
}

/// What the sample table of the video track of an MP4 or MOV file states about the durations of
/// its pictures, `None` for another container. A table that contradicts itself, such as one that
/// times another number of samples than it holds, or one seizurecheck cannot read, refuses the
/// file: no tool writes one. Why:
/// `docs/adr/0317-a-damaged-file-or-one-no-tool-writes-is-refused-with-its-reason.md`.
fn sample_durations_of(
    path: &Path,
    length: u64,
    stream: &format::stream::Stream,
    facts: &StreamFacts,
    stated: &Statement,
) -> Result<Option<mp4::SampleDurations>, OpenFault> {
    if facts.container.split(',').next() != Some("mov") {
        return Ok(None);
    }
    // `edits_of` refuses a track without a number first.
    let Ok(track) = u32::try_from(stream.id()) else {
        return Ok(None);
    };
    let file = std::fs::File::open(path).map_err(OpenFault::from)?;
    let durations = read_mp4_boxes(
        mp4::sample_durations(&mut BufReader::new(file), length, track),
        stated,
    )?;
    if let mp4::SampleDurations::Damaged(damage) = durations {
        return Err(OpenFault::Stopped(Fault {
            message: format!("{damage}, which no tool writes"),
            byte: None,
            cause: FaultCause::Damaged,
        }));
    }
    Ok(Some(durations))
}

/// What the JP2 header of a JPEG 2000 track outside MXF names. FFmpeg hands over the one of the first
/// sample description of a MOV or MP4 track, so where there are more, no picture can go by it.
fn jp2_header_of(
    path: &Path,
    length: u64,
    stream: &format::stream::Stream,
    facts: &StreamFacts,
    stated: &Statement,
) -> Result<Option<jp2_header::Stated>, OpenFault> {
    let header = jp2_header::of_track(&extradata(&stream.parameters()));
    if facts.container.split(',').next() != Some("mov") {
        return Ok(header);
    }
    // `edits_of` refuses a track without a number.
    let Ok(track) = u32::try_from(stream.id()) else {
        return Ok(header);
    };
    let file = std::fs::File::open(path).map_err(OpenFault::from)?;
    let one = read_mp4_boxes(
        mp4::has_one_sample_description(&mut BufReader::new(file), length, track),
        stated,
    )?;
    Ok(if one {
        header
    } else {
        Some(jp2_header::Stated::Unusable)
    })
}

/// The ICC profile that a file states beside its pictures: in an animated WebP, in the track of an MP4, MOV or
/// AVIF file, in the header of a JPEG 2000 stream, or in a stream header that is a sample entry of a MOV file, as
/// the track of a Matroska file can hold it. Such an entry can also hold colour tags. Why:
/// `docs/adr/0611-an-animated-webp-or-avif-with-an-icc-profile-is-measured-with-its-colours.md`,
/// `docs/adr/0617-a-video-with-an-icc-profile-is-measured-with-its-colours.md` and, for JPEG 2000,
/// `docs/adr/0621-an-icc-profile-in-the-pictures-of-a-video-gives-its-colours.md`.
fn colours_beside_pictures(
    path: &Path,
    length: u64,
    stream: &format::stream::Stream,
    facts: &StreamFacts,
    stated: &Statement,
) -> Result<mp4::EntryColours, OpenFault> {
    if facts.container == ANIMATED_WEBP {
        let profile = webp::icc_profile(path)
            .map_err(OpenFault::from)?
            .map_err(|message| {
                OpenFault::Stopped(Fault {
                    message,
                    byte: None,
                    cause: FaultCause::NotRead,
                })
            })?;
        return Ok(mp4::EntryColours {
            profile,
            ..mp4::EntryColours::default()
        });
    }
    let parameters = stream.parameters();
    let id = parameters.id();
    let codec = mp4::HeaderCodec {
        names_the_codec: &|kind| codec_of_sample_entry(kind) == id,
        jpeg_2000: id == codec::Id::JPEG2000,
    };
    // FFmpeg copies the `jp2h` box of a MOV file to the header of a Matroska, AVI or NUT stream.
    let in_the_header = mp4::colours_in_header(&extradata(&parameters), codec);
    if facts.container.split(',').next() != Some("mov") {
        return read_mp4_boxes(in_the_header, stated);
    }
    // `edits_of` refuses a track without a number first.
    let Ok(track) = u32::try_from(stream.id()) else {
        return Ok(mp4::EntryColours::default());
    };
    let file = std::fs::File::open(path).map_err(OpenFault::from)?;
    // FFmpeg can take the header from a box that is not read here.
    let colours = mp4::colours_of_the_track(&mut BufReader::new(file), length, track, codec)
        .and_then(|of_the_track| of_the_track.with(in_the_header?));
    read_mp4_boxes(colours, stated)
}

/// The colour tags for the `numbers` of primaries and transfer functions. See [`StreamFacts::header_colours`].
fn tags_in_headers(numbers: &[[u16; 2]]) -> Vec<Tags> {
    const NOT_STATED: c_int = 2;

    numbers
        .iter()
        .map(|&[primaries, transfer]| tags_of(primaries.into(), transfer.into(), NOT_STATED, 0))
        .collect()
}

/// The codec that FFmpeg's table for the video tracks of MOV files gives the type `kind`, or [`codec::Id::None`].
fn codec_of_sample_entry(kind: [u8; 4]) -> codec::Id {
    // SAFETY: the table is a constant of FFmpeg that ends with an entry for no codec, and the list of tables
    // ends with a null pointer.
    unsafe {
        let tables = [sys::avformat_get_mov_video_tags(), ptr::null()];
        sys::av_codec_get_id(tables.as_ptr(), u32::from_le_bytes(kind)).into()
    }
}

/// What seizurecheck's reading of the MP4 boxes gave. Boxes it cannot read stop the opening, also in
/// a file that is cut: they can say when a picture is shown and in which colours, and a time range
/// can end before the cut is reported. Why:
/// `docs/adr/0735-a-cut-file-with-boxes-seizurecheck-cannot-read-does-not-open.md`.
fn read_mp4_boxes<T>(result: std::io::Result<T>, stated: &Statement) -> Result<T, OpenFault> {
    result.map_err(|error| {
        if error.kind() != std::io::ErrorKind::InvalidData {
            return error.into();
        }
        let found = error.to_string();
        let (message, cause) = match stated {
            // The box that shows the cut can be the one that cannot be read.
            Statement::Short(cut) if *cut == found => (found, FaultCause::Damaged),
            Statement::Short(cut) => (format!("{found}, and {cut}"), FaultCause::Damaged),
            _ => (found, FaultCause::NotRead),
        };
        OpenFault::Stopped(Fault {
            message,
            byte: None,
            cause,
        })
    })
}

/// What the container of the file at `path` states about the length of `stream`.
/// `index_found` is whether FFmpeg found the index of an AVI file.
fn stated(
    path: &Path,
    input: &format::context::Input,
    stream: &format::stream::Stream,
    index_found: bool,
) -> Statement {
    let metadata = input.metadata();
    let format = input.format();
    let opened = Opened {
        container: format.name(),
        stream: stream.index(),
        filesize: metadata.get("filesize"),
        index_found,
    };
    stated_length::statement(path, opened)
}

/// Gives a packet a number, which FFmpeg copies to the frame it decodes from it.
fn number(packet: &mut Packet, number: u64) {
    let number = usize::try_from(number).unwrap_or(usize::MAX);
    // SAFETY: the packet is valid, and `opaque` is the caller's field. FFmpeg copies the value and
    // never reads through it.
    unsafe { (*packet.as_mut_ptr()).opaque = std::ptr::without_provenance_mut(number) };
}

/// The number [`number`] gave the packet of a frame.
fn packet_of(frame: &Video) -> u64 {
    // SAFETY: `frame` holds a frame the decoder just filled, so the pointer is valid. The value is
    // only read as a number.
    unsafe { (*frame.as_ptr()).opaque.addr() as u64 }
}

/// Opens a decoder for a stream whose error messages go to `sink`.
///
/// # Safety
///
/// `sink` must stay at its address for as long as the decoder lives: the decoder's context and
/// the contexts of its worker threads hold a pointer to it.
unsafe fn open_decoder(
    stream: &format::stream::Stream,
    sink: &Sink,
    allowed: Allowed,
    says_ycbcr: bool,
) -> Result<(decoder::Video, bool), OpenFault> {
    let parameters = stream.parameters();
    let codec_id = parameters.id();
    let codec =
        decoder::find(codec_id).ok_or_else(|| OpenFault::NoDecoder(codec_id.name().to_owned()))?;
    let mut context = codec::context::Context::from_parameters(parameters)
        .map_err(|error| Opening::Settings(codec_id).stopped_by(sink, error))?
        .decoder();
    context.set_packet_time_base(stream.time_base());
    if codec_id == codec::Id::JPEG2000
        && says_ycbcr
        && let Some(format) = ycbcr_of(&context)
    {
        // SAFETY: the context is valid and not open yet, and `pix_fmt` is the caller's field.
        // FFmpeg's decoder keeps a format that has the components of the picture, and otherwise
        // looks for one itself (`get_siz` in `libavcodec/jpeg2000dec.c`).
        unsafe { (*context.as_mut_ptr()).pix_fmt = format.into() };
    }
    let multi_threaded = allowed.threads > 1
        && matches!(
            codec_id,
            codec::Id::H264 | codec::Id::HEVC | codec::Id::VP9 | codec::Id::AV1 | codec::Id::PRORES
        );
    // Default to one thread for deterministic error reporting and H.264 alternative transfer
    // handling (ADR 0200, ADR 0201). Callers checking a full undamaged file may opt into frame
    // threading for these codecs and fall back to one thread on any error (ADR 0395, ADR 0603).
    context.set_threading(if multi_threaded {
        codec::threading::Config {
            kind: codec::threading::Type::Frame,
            count: allowed.threads,
        }
    } else {
        codec::threading::Config {
            kind: codec::threading::Type::None,
            count: 1,
        }
    });
    // SAFETY: the context is valid and not open yet, and the field is a plain integer. FFmpeg then leaves the
    // crop a stream states on each frame, and `cut_out` applies it.
    unsafe { (*context.as_mut_ptr()).apply_cropping = 0 };
    let mut flags = codec::Flags::empty();
    // FFmpeg's VVC decoder keeps one frame in decoding per processor, up to 16, whatever the
    // thread count (`vvc_decode_init` in `libavcodec/vvc/dec.c`). Without low delay, which keeps
    // one, the frame a refusal names, and whether a time range gets a verdict, depend on the number
    // of processors. Why: `docs/adr/0200-the-decoder-runs-on-one-thread.md`.
    if codec_id == codec::Id::VVC {
        flags |= codec::Flags::LOW_DELAY;
    }
    context.set_flags(flags);
    // SAFETY: the context is valid and not open yet. `opaque` is the caller's field, which
    // FFmpeg only copies to the contexts of its worker threads. The caller keeps the sink where
    // it is for as long as the decoder lives.
    unsafe { (*context.as_mut_ptr()).opaque = sink.as_opaque() };
    if matches!(codec_id, codec::Id::HEVC | codec::Id::VVC) {
        // SAFETY: the context is valid and not open yet. The flag makes FFmpeg copy the number of
        // each packet to its frame.
        unsafe { (*context.as_mut_ptr()).flags |= sys::AV_CODEC_FLAG_COPY_OPAQUE.cast_signed() };
    }
    let mut options = Dictionary::new();
    for (name, value) in DECODER_OPTIONS {
        options.set(name, value);
    }
    if let Some(pixels) = allowed.pixels {
        let pixels = c_int::try_from(pixels).unwrap_or(c_int::MAX);
        options.set(MAX_PIXELS, &pixels.to_string());
    }
    let mut error_detection = ERROR_DETECTION.to_owned();
    if is_mpeg_video(codec_id) {
        error_detection.push_str(MPEG_VIDEO_ERROR_DETECTION);
        let (debug, start_codes) = mpeg_start_codes::DEBUG_OPTION;
        options.set(debug, start_codes);
        let (export, motion_vectors) = MOTION_VECTOR_EXPORT;
        options.set(export, motion_vectors);
    }
    if codec_id == codec::Id::AV1 {
        let (strict, level) = AV1_STRICT_OPTION;
        options.set(strict, level);
    }
    if codec_id == codec::Id::H264 {
        let (strict, level) = H264_STRICT_OPTION;
        options.set(strict, level);
    }
    options.set(ERROR_DETECTION_OPTION, &error_detection);
    context
        .open_as_with(codec, options)
        .and_then(decoder::Opened::video)
        .map(|opened| (opened, multi_threaded))
        .map_err(|error| Opening::Decoder(codec_id).stopped_by(sink, error))
}

/// Whether the file describes the pictures of its track as Y'CbCr.
fn says_ycbcr(facts: &StreamFacts) -> bool {
    facts.jp2_header == Some(jp2_header::Stated::YCbCr)
        || facts
            .described
            .is_some_and(|described| described.samples == Some(Samples::YCbCr))
}

/// The format of JPEG 2000 pictures that the file describes as Y'CbCr and FFmpeg, which looked at the
/// first one while it opened the file, took for R'G'B'. `None` where FFmpeg took them for something
/// else, such as the X'Y'Z' of a digital cinema package, or no format has their depth: FFmpeg writes
/// the samples of a deeper one without scaling them.
fn ycbcr_of(context: &decoder::Decoder) -> Option<format::Pixel> {
    // SAFETY: the context is valid. `pix_fmt` holds a format FFmpeg chose, and
    // `bits_per_raw_sample` is a plain integer.
    let (format, bits) = unsafe {
        let raw = context.as_ptr();
        (
            format::Pixel::from((*raw).pix_fmt),
            (*raw).bits_per_raw_sample,
        )
    };
    if !is_rgb(&layout_of(format)?) {
        return None;
    }
    match bits {
        8 => Some(format::Pixel::YUV444P),
        9 => Some(format::Pixel::YUV444P9),
        10 => Some(format::Pixel::YUV444P10),
        12 => Some(format::Pixel::YUV444P12),
        14 => Some(format::Pixel::YUV444P14),
        16 => Some(format::Pixel::YUV444P16),
        _ => None,
    }
}

/// Whether FFmpeg's JPEG 2000 decoder leaves samples of this many bits at the scale of a format. It
/// scales up to 8 bits, and to the 16 bits of four formats (`jpeg2000_decode_tile` in
/// `libavcodec/jpeg2000dec.c`).
fn scaled_to(format: format::Pixel, layout: &Layout, bits: u32) -> bool {
    matches!(
        format,
        format::Pixel::XYZ12LE
            | format::Pixel::XYZ12BE
            | format::Pixel::RGB48LE
            | format::Pixel::RGB48BE
            | format::Pixel::RGBA64LE
            | format::Pixel::RGBA64BE
            | format::Pixel::GRAY16LE
            | format::Pixel::GRAY16BE
    ) || layout
        .components
        .iter()
        .all(|component| component.depth == bits.max(8))
}

fn is_rgb(layout: &Layout) -> bool {
    layout.flags & flag::RGB != 0
}

/// Whether FFmpeg decoded a JPEG 2000 picture outside MXF as something its file does not say it is.
/// The JP2 header of its packet counts before the one of its track, and without either R'G'B' counts
/// as said where the file states the matrix of R'G'B'. Y'CbCr with whole chroma needs a header.
/// Pictures with subsampled chroma are Y'CbCr. Why:
/// `docs/adr/0561-jpeg-2000-with-whole-chroma-needs-a-file-that-says-what-it-is.md`.
fn contradicted_outside_mxf(
    in_packet: Option<jp2_header::Stated>,
    of_track: Option<jp2_header::Stated>,
    layout: &Layout,
    matrix: Tag<color::Space>,
) -> bool {
    use jp2_header::Stated;

    // X'Y'Z' is known by the profile in its code stream, and refused with its own reason.
    if layout.flags & flag::XYZ != 0 {
        return false;
    }
    let header = in_packet.or(of_track);
    let whole_chroma = layout.components.len() >= 3 && layout.chroma_shift == (0, 0);
    if header == Some(Stated::Unusable) {
        true
    } else if is_rgb(layout) {
        match matrix {
            Tag::Named(color::Space::RGB) => header.is_some_and(|stated| stated != Stated::Rgb),
            Tag::Named(color::Space::Unspecified) => header != Some(Stated::Rgb),
            _ => true,
        }
    } else {
        whole_chroma && header != Some(Stated::YCbCr)
    }
}

/// What the descriptor of an MXF file says with the matrix it states, which FFmpeg reads. FFmpeg
/// writes the descriptor of Y'CbCr for every video, so it stands for Y'CbCr only beside a matrix that
/// Y'CbCr has.
fn with_matrix(described: Described, matrix: Option<Tag<color::Space>>) -> Described {
    let samples = match (described.samples, matrix) {
        (Some(Samples::YCbCr), Some(Tag::Named(color::Space::RGB))) => Some(Samples::Rgb {
            range: None,
            in_order: true,
        }),
        (
            Some(Samples::YCbCr),
            None | Some(Tag::Number(_) | Tag::Named(color::Space::Unspecified)),
        ) => None,
        (samples, _) => samples,
    };
    Described {
        samples,
        ..described
    }
}

/// A B picture sent to FFmpeg that it decodes with a grey frame in place of the picture before
/// its group.
#[derive(Clone, Copy)]
struct GreyB {
    /// The presentation time of its packet, which FFmpeg gives the frame.
    pts: Option<i64>,
}

/// What the motion vectors FFmpeg exported for a B picture at the start of an MPEG-1 or MPEG-2
/// stream show. FFmpeg attaches one motion vector for each prediction of a macroblock, two for
/// field prediction, with `source` below 0 for a prediction from the picture shown before, and none
/// for an intra macroblock (`ff_print_debug_info2` and `add_mb` in `libavcodec/mpegutils.c`). It
/// takes each macroblock's directions from the table that a skipped macroblock copies the
/// macroblock before into, so a skipped macroblock has its vector too (`mpeg_decode_mb` in
/// `libavcodec/mpeg12dec.c`). Why:
/// `docs/adr/0299-the-closed-mark-of-an-mpeg-group-is-checked-through-ffmpegs-motion-vectors.md`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum LeadingB {
    /// Every vector predicts from the picture after, in the group.
    FromItsGroup,
    /// A vector predicts from the picture before, which was not decoded.
    FromBefore,
    /// FFmpeg attached no vectors seizurecheck can read. It attaches none for a picture of intra
    /// macroblocks only, and when it cannot allocate them, and the two look the same. Bytes that
    /// do not divide into whole vectors are not read either.
    WithoutVectors,
}

impl LeadingB {
    /// Reads the frame's `AV_FRAME_DATA_MOTION_VECTORS` side data, an array of `AVMotionVector`
    /// given as its first byte and its length, when the frame has it. Only the `source` field of
    /// each vector is read: FFmpeg writes the fields one by one, so the padding between them may
    /// be uninitialised, and the array is never read as a slice of bytes.
    ///
    /// # Safety
    ///
    /// Where given, the pointer must point at that many readable bytes in which the `source` field
    /// of every whole vector is initialised.
    unsafe fn of(vectors: Option<(*const u8, usize)>) -> Self {
        let size = size_of::<sys::AVMotionVector>();
        let Some((first, length)) =
            vectors.filter(|&(first, length)| !first.is_null() && length > 0 && length % size == 0)
        else {
            return Self::WithoutVectors;
        };
        // `source` is an `int32_t` in `libavutil/motion_vector.h`.
        let source_offset = offset_of!(sys::AVMotionVector, source);
        let from_before = (0..length / size).any(|index| {
            // SAFETY: the field lies inside the vector `index`, inside the bytes the caller
            // vouches for, and it is initialised; it may be unaligned.
            let source = unsafe {
                first
                    .add(index * size + source_offset)
                    .cast::<i32>()
                    .read_unaligned()
            };
            source < 0
        });
        if from_before {
            Self::FromBefore
        } else {
            Self::FromItsGroup
        }
    }
}

/// The first byte and the length of the data of a frame's side data.
fn raw_bytes(side: &frame::SideData) -> (*const u8, usize) {
    // SAFETY: the side data is valid while the frame it belongs to lives.
    let raw = unsafe { &*side.as_ptr() };
    (raw.data.cast_const(), raw.size)
}

/// Why a frame that the decoder marks as damaged is refused.
const MARKED_DAMAGED: &str = "the decoder marks the frame as damaged or as partly made up";

/// Whether the decoder marks the frame as damaged, or as partly made up by its error concealment.
fn marked_damaged(frame: &Video) -> bool {
    // SAFETY: the frame is valid, and `decode_error_flags` is a plain integer.
    let error_flags = unsafe { (*frame.as_ptr()).decode_error_flags };
    frame.is_corrupt() || error_flags != 0
}

/// The shape of a pixel as a file states it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum PixelShape {
    /// The width of a pixel over its height, as FFmpeg's player reads it: the shape the
    /// container states, or else the one of the frame. `None` where the file states none.
    Stated(Option<Rational>),
    /// Only the header of a picture format states pixels that are not square, see
    /// [`is_picture_format`].
    InAPictureHeader,
}

/// Whether `codec` is a picture format whose header can state the size of its pixels, which web
/// browsers ignore: the pHYs chunk of a PNG, which FFmpeg reads the other way round from the PNG
/// specification, the density of a JPEG, read the same way, and the aspect byte of a GIF. Why:
/// `docs/adr/0436-the-picture-is-stretched-to-square-pixels-by-repeating-whole-columns-or-rows.md`.
fn is_picture_format(codec: codec::Id) -> bool {
    matches!(
        codec,
        codec::Id::PNG | codec::Id::APNG | codec::Id::MJPEG | codec::Id::GIF
    )
}

/// Whether the codec is MPEG-1 or MPEG-2 video. FFmpeg decodes both with one decoder, which
/// follows the stream's sequence headers and not the codec the container names.
fn is_mpeg_video(codec: codec::Id) -> bool {
    matches!(codec, codec::Id::MPEG1VIDEO | codec::Id::MPEG2VIDEO)
}

/// The decoding times of the packets of MPEG-1 video in an AVI file. FFmpeg's reader moves the
/// decoding time on for every chunk, and also for an empty chunk, which leaves a frame out and
/// gives no packet (`libavformat/avidec.c` lines 1371 to 1378 and 1692 to 1697 at FFmpeg 9.0.2).
#[derive(Debug, Default)]
struct DecodingTimes {
    /// The decoding time of the packet sent last.
    last: Option<i64>,
}

impl DecodingTimes {
    /// Whether `time`, the decoding time of the next packet sent, is known and one `period` of
    /// ticks after the one before, or is the first. It is the one before for the next packet.
    fn follows(&mut self, time: Option<i64>, period: Option<i64>) -> bool {
        let (Some(time), Some(period)) = (time, period) else {
            return false;
        };
        let first = self.last.is_none();
        let follows = first || self.last.and_then(|last| last.checked_add(period)) == Some(time);
        self.last = Some(time);
        follows
    }
}

/// A packet read from the file and not yet sent to the decoder.
struct Held {
    packet: Packet,
    /// Snapshot the active parameter sets before reading any later packet.
    h264: Option<crate::h264::Presentation>,
    /// Where the packet starts in the file, when the container says.
    byte: Option<u64>,
}

impl AsRef<[u8]> for Held {
    fn as_ref(&self) -> &[u8] {
        self.packet.data().unwrap_or_default()
    }
}

/// Lets FFmpeg read only the first `length` bytes of a packet: `HeldPackets::release` gives that
/// length when the bytes after it carry no picture. They become zero bytes, as FFmpeg asks of
/// the padding after a packet's data, so that a slice read past its end reads the same as at the
/// end of any other packet.
fn shorten(packet: &mut Packet, length: usize) -> Result<(), ffmpeg::Error> {
    if length < packet.size() {
        let size = c_int::try_from(length).expect("a length below a packet's size fits its type");
        // SAFETY: the packet is valid. FFmpeg copies its data when another packet shares it, so
        // the bytes written below belong to this packet alone.
        let made_writable = unsafe { sys::av_packet_make_writable(packet.as_mut_ptr()) };
        if made_writable < 0 {
            return Err(ffmpeg::Error::from(made_writable));
        }
        if let Some(data) = packet.data_mut() {
            data[length..].fill(0);
        }
        // SAFETY: the packet holds `packet.size()` bytes of data followed by FFmpeg's padding of
        // zero bytes. Its data stays where it is, and a shorter size leaves only zero bytes
        // after it: the ones left out and the padding.
        unsafe { (*packet.as_mut_ptr()).size = size };
    }
    Ok(())
}

fn is_video(stream: &format::stream::Stream) -> bool {
    stream.parameters().medium() == media::Type::Video
}

fn is_attached_picture(stream: &format::stream::Stream) -> bool {
    stream
        .disposition()
        .contains(format::stream::Disposition::ATTACHED_PIC)
}

/// Whether a stream is a video and no picture attached to the file.
fn is_real_video(stream: &format::stream::Stream) -> bool {
    is_video(stream) && !is_attached_picture(stream)
}

/// The frame rate FFmpeg's decoder read from the headers of the stream while FFmpeg opened the
/// file: for H.264 and HEVC the one the timing information of the last parameter set it read
/// states, when one states a rate.
fn codec_frame_rate(parameters: &codec::Parameters) -> Option<Rational> {
    // SAFETY: the parameters are valid while `parameters` lives, and `framerate` is a plain
    // fraction.
    let rate = unsafe { (*parameters.as_ptr()).framerate };
    Rational::new((rate.num, rate.den))
}

/// The number of FFmpeg's `AVFieldOrder` in a stream's parameters.
fn field_order_number(parameters: &codec::Parameters) -> c_int {
    // SAFETY: the parameters are valid while `parameters` lives. `field_order` is a C enum that
    // the bindings declare as a Rust enum, so it is read as the integer it is stored as.
    unsafe {
        (&raw const (*parameters.as_ptr()).field_order)
            .cast::<c_int>()
            .read()
    }
}

/// Whether FFmpeg's Motion JPEG decoder takes the field coded first for the bottom one, as far as the
/// stream's parameters say: where the container states that order, and where it states none beside the codec
/// tag `MJPG` (`ff_mjpeg_decode_init` in `libavcodec/mjpegdec.c`).
fn weaves_the_bottom_field_first(parameters: &codec::Parameters) -> bool {
    let order = field_order_number(parameters);
    order == sys::AVFieldOrder::AV_FIELD_BB as c_int
        || (order == sys::AVFieldOrder::AV_FIELD_UNKNOWN as c_int
            && codec_tag(parameters) == u32::from_le_bytes(*b"MJPG"))
}

/// What a stream's parameters say about interlacing, when they say anything.
fn stated_field_order(parameters: &codec::Parameters) -> Option<FieldOrder> {
    let order = field_order_number(parameters);
    // In FFmpeg's names the first letter is the field coded first and the second the field
    // shown first. Only the second matters for what a viewer sees.
    if order == sys::AVFieldOrder::AV_FIELD_PROGRESSIVE as c_int {
        Some(FieldOrder::Progressive)
    } else if order == sys::AVFieldOrder::AV_FIELD_TT as c_int
        || order == sys::AVFieldOrder::AV_FIELD_BT as c_int
    {
        Some(FieldOrder::TopFieldFirst)
    } else if order == sys::AVFieldOrder::AV_FIELD_BB as c_int
        || order == sys::AVFieldOrder::AV_FIELD_TB as c_int
    {
        Some(FieldOrder::BottomFieldFirst)
    } else {
        None
    }
}

/// The bytes of one kind of side data the container states for the whole stream, when it states
/// that kind with `size` bytes.
fn stream_side_data(
    parameters: &codec::Parameters,
    kind: sys::AVPacketSideDataType,
    size: usize,
) -> Option<Vec<u8>> {
    // SAFETY: the parameters are valid while `parameters` lives, and `coded_side_data` holds
    // `nb_coded_side_data` entries. An entry points to `size` readable bytes, which are copied
    // before the next call into FFmpeg.
    unsafe {
        let raw = parameters.as_ptr();
        let entry =
            sys::av_packet_side_data_get((*raw).coded_side_data, (*raw).nb_coded_side_data, kind)
                .as_ref()?;
        if entry.data.is_null() || entry.size != size {
            return None;
        }
        Some(slice::from_raw_parts(entry.data, entry.size).to_vec())
    }
}

/// The Dolby Vision configuration the container states for a stream, of any size, when it
/// states one: the `dvcC`, `dvvC` or `dvwC` box of MP4, the block addition mapping of Matroska or
/// the descriptor of an MPEG transport stream, which FFmpeg's readers hand on as
/// `AV_PKT_DATA_DOVI_CONF`.
fn dolby_vision_configuration(parameters: &codec::Parameters) -> Option<Vec<u8>> {
    // SAFETY: the parameters are valid while `parameters` lives, and `coded_side_data` holds
    // `nb_coded_side_data` entries. An entry points to `size` readable bytes, which are copied
    // before the next call into FFmpeg.
    unsafe {
        let raw = parameters.as_ptr();
        let entry = sys::av_packet_side_data_get(
            (*raw).coded_side_data,
            (*raw).nb_coded_side_data,
            sys::AVPacketSideDataType::AV_PKT_DATA_DOVI_CONF,
        )
        .as_ref()?;
        if entry.data.is_null() {
            return Some(Vec::new());
        }
        Some(slice::from_raw_parts(entry.data, entry.size).to_vec())
    }
}

enum DolbyVisionCheck {
    Complete,
    FrameHeaders,
}

/// Check the configuration before the track pairing. Only HEVC without a configuration
/// needs a further check on each frame.
fn check_dolby_vision(
    input: &format::context::Input,
    stream: &format::stream::Stream<'_>,
) -> Result<DolbyVisionCheck, OpenFault> {
    let parameters = stream.parameters();
    let configuration = dolby_vision_configuration(&parameters);
    let refusal = configuration
        .as_deref()
        .and_then(dolby_vision::refusal)
        .or_else(|| {
            is_a_dolby_vision_enhancement_layer(input, stream.index())
                .then(|| dolby_vision::AN_ENHANCEMENT_LAYER.to_owned())
        });
    if let Some(message) = refusal {
        return Err(OpenFault::Stopped(Fault {
            message,
            byte: None,
            cause: FaultCause::NotRead,
        }));
    }
    if parameters.id() == codec::Id::HEVC && configuration.is_none() {
        Ok(DolbyVisionCheck::FrameHeaders)
    } else {
        Ok(DolbyVisionCheck::Complete)
    }
}

/// The prefix of FFmpeg's `AVDOVIRpuDataHeader` in `libavutil/dovi_meta.h`. The bindings
/// omit it. Use the C layout so the padding before `rpu_format` follows the target ABI.
#[repr(C)]
struct DolbyVisionHeader {
    rpu_type: u8,
    rpu_format: u16,
    vdr_rpu_profile: u8,
    vdr_rpu_level: u8,
    chroma_resampling_explicit_filter_flag: u8,
    coef_data_type: u8,
    coef_log2_denom: u8,
    vdr_rpu_normalized_idc: u8,
    bl_video_full_range_flag: u8,
}

/// The profile and full-range flag of FFmpeg's decoded Dolby Vision metadata.
fn dolby_vision_header(side: &frame::SideData) -> Option<(u8, u8)> {
    let (data, length) = raw_bytes(side);
    if data.is_null() || length < size_of::<usize>() {
        return None;
    }
    // SAFETY: FFmpeg puts the header offset first in AVDOVIMetadata, as a native size_t.
    // The length check above covers this field and the frame owns the side data.
    let offset = unsafe { data.cast::<usize>().read_unaligned() };
    if offset < size_of::<usize>() || length.checked_sub(offset)? < size_of::<DolbyVisionHeader>() {
        return None;
    }
    // SAFETY: the prefix fits within the side data. FFmpeg fills these integer fields when
    // it attaches AV_FRAME_DATA_DOVI_METADATA. No padding is read as an integer.
    let header = unsafe {
        data.add(offset)
            .cast::<DolbyVisionHeader>()
            .read_unaligned()
    };
    Some((header.vdr_rpu_profile, header.bl_video_full_range_flag))
}

/// Whether FFmpeg takes the stream for the enhancement layer of a Dolby Vision video in two
/// tracks: its readers put the two streams into a group and name the enhancement layer in it.
/// The Matroska reader does so without `bl_present_flag`, which such a track often states as 1
/// there (`matroska_parse_dovi_streams`).
fn is_a_dolby_vision_enhancement_layer(input: &format::context::Input, stream: usize) -> bool {
    // SAFETY: the context is valid while `input` lives, and `stream_groups` holds
    // `nb_stream_groups` groups that FFmpeg made while it read the header.
    unsafe {
        let context = input.as_ptr();
        if (*context).stream_groups.is_null() {
            return false;
        }
        slice::from_raw_parts(
            (*context).stream_groups,
            (*context).nb_stream_groups as usize,
        )
        .iter()
        .filter_map(|group| group.as_ref())
        .any(|group| enhancement_layer_of(group) == Some(stream))
    }
}

/// The index of the stream a Dolby Vision group names as its enhancement layer, and `None` for
/// a group of another type.
///
/// # Safety
///
/// `group.streams` is null or points to `group.nb_streams` pointers, each null or to a stream
/// that is valid for the call, and the `layered_video` of a Dolby Vision group is null or points
/// to a value that is valid for the call. FFmpeg keeps both so while the format context of the
/// group is open.
unsafe fn enhancement_layer_of(group: &sys::AVStreamGroup) -> Option<usize> {
    if group.type_ != sys::AVStreamGroupParamsType::AV_STREAM_GROUP_PARAMS_DOLBY_VISION
        || group.streams.is_null()
    {
        return None;
    }
    // SAFETY: the type of the group says that `layered_video` is the member of its union that
    // FFmpeg set. `el_index` is one of the two names of one number in it. `streams` holds
    // `nb_streams` streams of the context, and `get` keeps the index inside them.
    unsafe {
        let layers = group.params.layered_video.as_ref()?;
        let streams = slice::from_raw_parts(group.streams, group.nb_streams as usize);
        let layer = streams
            .get(layers.__bindgen_anon_1.el_index as usize)?
            .as_ref()?;
        usize::try_from(layer.index).ok()
    }
}

/// Presence is distinct from a transform whose angle or crop cannot be represented.
fn has_display_transform(parameters: &codec::Parameters) -> bool {
    // SAFETY: parameters owns the side-data array for this call; only the returned pointer's
    // nullness is inspected, so its contents and size need not be interpreted.
    unsafe {
        let raw = parameters.as_ptr();
        [
            sys::AVPacketSideDataType::AV_PKT_DATA_DISPLAYMATRIX,
            sys::AVPacketSideDataType::AV_PKT_DATA_FRAME_CROPPING,
        ]
        .into_iter()
        .any(|kind| {
            !sys::av_packet_side_data_get((*raw).coded_side_data, (*raw).nb_coded_side_data, kind)
                .is_null()
        })
    }
}

/// A display matrix is nine 32-bit numbers.
const DISPLAY_MATRIX_NUMBERS: usize = 9;
const DISPLAY_MATRIX_NUMBER_BYTES: usize = size_of::<i32>();
const DISPLAY_MATRIX_BYTES: usize = DISPLAY_MATRIX_NUMBERS * DISPLAY_MATRIX_NUMBER_BYTES;

/// What the stream's display matrix asks for, when it has one that turns or mirrors the picture.
fn display_matrix(parameters: &codec::Parameters) -> Option<DisplayMatrix> {
    let bytes = stream_side_data(
        parameters,
        sys::AVPacketSideDataType::AV_PKT_DATA_DISPLAYMATRIX,
        DISPLAY_MATRIX_BYTES,
    )?;
    display_matrix_of(&bytes)
}

/// What each display matrix FFmpeg gave a decoded picture asks for, in the order FFmpeg gave
/// them: the container's first, which FFmpeg copies into every picture, then one the picture
/// states itself.
fn display_matrices(frame: &Video) -> Vec<Option<DisplayMatrix>> {
    // SAFETY: `frame` holds a frame the decoder just filled. `side_data` holds `nb_side_data`
    // pointers to entries, and the data of an entry is `size` readable bytes, which are read
    // before the next call into FFmpeg.
    unsafe {
        let raw = frame.as_ptr();
        let count = usize::try_from((*raw).nb_side_data).unwrap_or(0);
        if count == 0 || (*raw).side_data.is_null() {
            return Vec::new();
        }
        slice::from_raw_parts((*raw).side_data, count)
            .iter()
            .filter_map(|&entry| entry.as_ref())
            .filter(|entry| {
                entry.type_ == sys::AVFrameSideDataType::AV_FRAME_DATA_DISPLAYMATRIX
                    && entry.size == DISPLAY_MATRIX_BYTES
                    && !entry.data.is_null()
            })
            .map(|entry| display_matrix_of(slice::from_raw_parts(entry.data, entry.size)))
            .collect()
    }
}

/// What a display matrix of nine 32-bit numbers in the machine's byte order asks for.
fn display_matrix_of(bytes: &[u8]) -> Option<DisplayMatrix> {
    let mut matrix = [0_i32; DISPLAY_MATRIX_NUMBERS];
    for (number, bytes) in matrix
        .iter_mut()
        .zip(bytes.as_chunks::<DISPLAY_MATRIX_NUMBER_BYTES>().0)
    {
        *number = i32::from_ne_bytes(*bytes);
    }
    // SAFETY: the function reads nine numbers, which `matrix` holds.
    let angle = unsafe { sys::av_display_rotation_get(matrix.as_ptr()) };
    // A matrix that maps the picture onto a line or a point has no angle. The `ffmpeg` program
    // then turns nothing and shows the picture as stored, and so does the analysis.
    if !angle.is_finite() {
        return None;
    }
    #[expect(
        clippy::cast_possible_truncation,
        reason = "FFmpeg returns an angle from -180 to 180"
    )]
    DisplayMatrix::of(angle.round() as i32, &matrix)
}

/// The crop the container states for the stream: Matroska's `PixelCrop` elements or an MP4
/// clean aperture (`clap`), which FFmpeg's demuxers hand on as `AV_PKT_DATA_FRAME_CROPPING`, four
/// little-endian 32-bit numbers for the top, the bottom, the left and the right
/// (`libavcodec/packet.h`). FFmpeg states no crop when all four are 0.
fn container_crop(parameters: &codec::Parameters) -> Option<Crop> {
    /// The top, the bottom, the left and the right.
    const EDGES: usize = 4;
    const EDGE_BYTES: usize = size_of::<u32>();
    let bytes = stream_side_data(
        parameters,
        sys::AVPacketSideDataType::AV_PKT_DATA_FRAME_CROPPING,
        EDGES * EDGE_BYTES,
    )?;
    let mut edges = [0_u32; EDGES];
    for (edge, bytes) in edges.iter_mut().zip(bytes.as_chunks::<EDGE_BYTES>().0) {
        *edge = u32::from_le_bytes(*bytes);
    }
    let [top, bottom, left, right] = edges;
    Some(Crop {
        top,
        bottom,
        left,
        right,
    })
}

/// Where the first `count` samples of the stream's index start, in bytes, and their decoding times.
fn first_of_the_index(stream: &format::stream::Stream, count: usize) -> Vec<(u64, i64)> {
    // SAFETY: as in `packet_beyond`.
    unsafe {
        let raw = stream.as_ptr().cast_mut();
        (0..sys::avformat_index_get_entries_count(raw))
            .take(count)
            .filter_map(|entry| sys::avformat_index_get_entry(raw, entry).as_ref())
            .filter_map(|entry| Some((u64::try_from(entry.pos).ok()?, entry.timestamp)))
            .collect()
    }
}

/// The first entry of the stream's index that reaches past the end of the file, as its offset
/// and size. A file cut off at a frame boundary reads without an error, and only the index still
/// knows about the frames that are gone.
fn packet_beyond(stream: &format::stream::Stream, length: u64) -> Option<(u64, u64)> {
    // SAFETY: the stream is valid while its format context lives, which `stream` borrows. The
    // two functions only read the stream's index, and an entry pointer is valid until the next
    // call that takes the stream, which is after the entry was copied.
    unsafe {
        let raw = stream.as_ptr().cast_mut();
        (0..sys::avformat_index_get_entries_count(raw))
            .filter_map(|entry| sys::avformat_index_get_entry(raw, entry).as_ref())
            .filter_map(|entry| {
                Some((
                    u64::try_from(entry.pos).ok()?,
                    u64::try_from(entry.size()).ok()?,
                ))
            })
            .find(|(start, size)| start.saturating_add(*size) > length)
    }
}

/// FFmpeg's description of a pixel format, copied into plain values.
fn layout_of(pixel_format: format::Pixel) -> Option<Layout> {
    let descriptor = pixel_format.descriptor()?;
    // SAFETY: a descriptor points into FFmpeg's static table of pixel formats. `comp` has four
    // entries, of which the first `nb_components` are filled in.
    let (flags, components) = unsafe {
        let raw = &*descriptor.as_ptr();
        let components: Option<Vec<Component>> = raw
            .comp
            .iter()
            .take(usize::from(raw.nb_components))
            .map(|component| {
                Some(Component {
                    plane: usize::try_from(component.plane).ok()?,
                    step: usize::try_from(component.step).ok()?,
                    offset: usize::try_from(component.offset).ok()?,
                    shift: u32::try_from(component.shift).ok()?,
                    depth: u32::try_from(component.depth).ok()?,
                })
            })
            .collect();
        (raw.flags, components?)
    };
    Some(Layout {
        name: descriptor.name().to_owned(),
        flags,
        chroma_shift: (
            u32::from(descriptor.log2_chroma_w()),
            u32::from(descriptor.log2_chroma_h()),
        ),
        components,
    })
}

/// The most planes a frame has.
const PLANES: usize = 4;

/// One decoded frame, as FFmpeg stores it.
pub(crate) struct Picture {
    frame: Video,
    facts: FrameFacts,
    layout: Arc<Layout>,
    /// The bytes of a row that hold samples, per plane. 0 for a plane the format does not use.
    row_bytes: [usize; PLANES],
    /// The rows per plane.
    rows: [usize; PLANES],
    /// Whether the frame starts an edit of an MP4 edit list or follows a frame that such an edit
    /// shows in part, so that the step to it is no step of the frame rate.
    after_an_edit_boundary: bool,
    /// For the first picture the decoder returns, the time code of the MPEG-1 or MPEG-2 group of
    /// pictures header before it, which FFmpeg's `timecode` tag need not give.
    group_time_code: Option<String>,
}

impl Picture {
    /// Works out which bytes of the frame hold samples and checks that the frame has them.
    fn new(frame: Video, facts: FrameFacts, layout: Arc<Layout>) -> Result<Self, String> {
        let unusable = || {
            format!(
                "the decoder gave a {} frame it has no rows for",
                layout.name
            )
        };
        let width = c_int::try_from(facts.width).map_err(|_| unusable())?;
        let height = usize::try_from(facts.height).map_err(|_| unusable())?;
        let chroma_height = height.div_ceil(1 << layout.chroma_shift.1);
        let palette = layout.flags & flag::PALETTE != 0;
        let mut row_bytes = [0; PLANES];
        let mut rows = [0; PLANES];
        for plane in layout.components.iter().map(|component| component.plane) {
            if plane >= PLANES {
                return Err(unusable());
            }
            // SAFETY: the function reads only FFmpeg's static table of pixel formats.
            let bytes = unsafe {
                sys::av_image_get_linesize(
                    frame.format().into(),
                    width,
                    c_int::try_from(plane).map_err(|_| unusable())?,
                )
            };
            row_bytes[plane] = usize::try_from(bytes).map_err(|_| unusable())?;
            // FFmpeg's rule: the second and third plane have the chroma height.
            rows[plane] = if plane == 1 || plane == 2 {
                chroma_height
            } else {
                height
            };
        }
        if palette {
            // The second plane of a palette format is the palette: 256 colours of four bytes.
            row_bytes[1] = usize::try_from(sys::AVPALETTE_SIZE).map_err(|_| unusable())?;
            rows[1] = 1;
        }
        // SAFETY: `frame` holds a frame the decoder filled, so the pointer is valid, and `data`
        // and `linesize` have eight entries, more than `PLANES`.
        let (data, line_sizes) = unsafe {
            let raw = frame.as_ptr();
            ((*raw).data, (*raw).linesize)
        };
        for plane in 0..PLANES {
            let stored =
                usize::try_from(line_sizes[plane].unsigned_abs()).map_err(|_| unusable())?;
            // FFmpeg gives the palette no line size. Its buffer always holds 256 colours.
            let long_enough = stored >= row_bytes[plane] || (palette && plane == 1);
            if rows[plane] > 0 && (data[plane].is_null() || !long_enough) {
                return Err(unusable());
            }
        }
        Ok(Self {
            frame,
            facts,
            layout,
            row_bytes,
            rows,
            after_an_edit_boundary: false,
            group_time_code: None,
        })
    }

    /// What FFmpeg says about the frame.
    pub(crate) fn facts(&self) -> &FrameFacts {
        &self.facts
    }

    /// The timecode the decoder read for the frame from the stream, such as the time code of an
    /// MPEG-2 group of pictures header that starts with it. For the first picture of an MPEG-1 or
    /// MPEG-2 stream it is the time code of the stream's first group header: FFmpeg tags a frame
    /// with the last header it read, and with a header before every frame it reads the second
    /// before it returns the first frame.
    pub(crate) fn timecode(&self) -> Option<String> {
        self.group_time_code
            .clone()
            .or_else(|| timecode_tag(&self.frame.metadata()))
    }

    /// The frame at the time the edit list shows it.
    fn edited(shown: Shown<Self>) -> Self {
        let Shown {
            frame: mut picture,
            time,
            after_an_edit_boundary,
        } = shown;
        picture.facts.pts = Some(time.pts);
        picture.facts.best_effort = time.best_effort;
        picture.facts.duration = time.duration;
        picture.after_an_edit_boundary = after_an_edit_boundary;
        picture
    }

    /// Whether the frame starts an edit of an MP4 edit list or follows a frame that such an edit
    /// shows in part.
    pub(crate) fn after_an_edit_boundary(&self) -> bool {
        self.after_an_edit_boundary
    }

    /// The description of the frame's pixel format.
    pub(crate) fn layout(&self) -> &Arc<Layout> {
        &self.layout
    }

    /// The bytes of row `y` of a plane that hold samples, without the padding after them.
    ///
    /// # Panics
    ///
    /// When the plane has no such row.
    pub(crate) fn row(&self, plane: usize, y: usize) -> &[u8] {
        assert!(
            plane < PLANES && y < self.rows[plane],
            "plane {plane} of a {} frame has no row {y}",
            self.layout.name
        );
        // A row index is below the frame height, which came from a C int.
        let y = isize::try_from(y).expect("a row index fits a pointer offset");
        // SAFETY: `new` checked that the plane has a buffer and that a row of it is at least
        // `row_bytes[plane]` bytes long. An FFmpeg frame owns `rows[plane]` rows per plane, each
        // `linesize` bytes after the one before, and `linesize` is negative for a frame stored
        // bottom row first. The buffer lives as long as `self.frame`, which the slice borrows.
        unsafe {
            let raw = self.frame.as_ptr();
            let line_size =
                isize::try_from((*raw).linesize[plane]).expect("a C int fits a pointer offset");
            let start = (*raw).data[plane].offset(y * line_size);
            slice::from_raw_parts(start, self.row_bytes[plane])
        }
    }

    /// The colours of a palette format: 256 times four bytes.
    pub(crate) fn palette(&self) -> &[u8] {
        self.row(1, 0)
    }
}

/// FFmpeg's version text, for reports.
pub(crate) fn version() -> String {
    // SAFETY: the function returns a pointer to a static C string.
    unsafe { CStr::from_ptr(sys::av_version_info()) }
        .to_string_lossy()
        .into_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rate(numerator: i32, denominator: i32) -> Option<Rational> {
        Rational::new((numerator, denominator))
    }

    #[test]
    fn an_h264_header_that_cannot_be_read_is_named_before_the_gap_after_it() {
        let packet = crate::h264::tests::an_unread_field_before_the_number_0();
        assert_eq!(
            FrameNumbers::new(&[])
                .packet(&packet)
                .map_err(|gap| gap.to_string()),
            Err(
                "the H.264 stream goes from frame number 5 to 0, so at least one frame is missing"
                    .to_owned()
            )
        );
        let mut rule = PacketRule::H264(FrameNumbers::new(&[]));
        let Err(PacketFault::NotRead(message)) =
            Source::check_packet_rule(&mut rule, &Packet::copy(&packet), false)
        else {
            panic!("the header was read");
        };
        assert_eq!(message, Misplaced::Unread.to_string());
    }

    #[test]
    fn a_timecode_counts_on_from_a_label_it_shows_and_from_no_other() {
        let after = |text, (numerator, denominator), frames| {
            timecode_after(text, rate(numerator, denominator).expect("a rate"), frames)
        };
        for (text, at, frames, expected) in [
            ("10:00:00:00", (25, 1), 3, "10:00:00:03"),
            ("23:59:59:24", (25, 1), 1, "00:00:00:00"),
            ("01:00:00:00", (24_000, 1001), 24, "01:00:01:00"),
            // Drop frame leaves out the labels 00 and 01 of the minute.
            ("00:00:59;29", (30_000, 1001), 1, "00:01:00;02"),
            ("00:09:59;29", (30_000, 1001), 1, "00:10:00;00"),
        ] {
            assert_eq!(after(text, at, frames).as_deref(), Some(expected), "{text}");
        }
        for (text, at) in [
            // Labels the timecode never shows.
            ("10:00:00:25", (25, 1)),
            ("00:01:00;01", (30_000, 1001)),
            // Drop frame counts at 29.97 and 59.94 alone, and no timecode counts at 12.5.
            ("10:00:00;00", (25, 1)),
            ("10:00:00:00", (25, 2)),
            ("no timecode", (25, 1)),
            ("1o:00:00:00", (25, 1)),
            ("9999999:00:00:00", (25, 1)),
            ("10:00:00:00", (1_000_000, 1)),
        ] {
            // FFmpeg must not log an error, which would end the decoding of a file.
            let (found, lines) = log::traced(|| after(text, at, 1));
            assert_eq!(found, None, "{text} at {at:?}");
            assert!(lines.iter().all(|(is_error, _)| !is_error), "{lines:?}");
        }
    }

    #[test]
    fn a_matroska_rate_reduced_from_the_codec_s_rate_takes_the_codec_s_rate() {
        // FFmpeg's writer stores 1,001/120,000 s as 8,341,666 ns, and its reader states one
        // second over that as 29,011/242, its nearest fraction with no term above 30,000.
        // 8,341,667 ns, the duration rounded up, reduces to the same fraction.
        assert_eq!(
            approximated_codec_rate(MATROSKA, rate(29_011, 242), rate(120_000, 1001), None),
            rate(120_000, 1001)
        );
        // 1,001/60,000 s is 16,683,333 ns cut off and 16,683,334 ns rounded up, which FFmpeg's
        // reader states as 19,001/317 and 21,998/367.
        for average in [rate(19_001, 317), rate(21_998, 367)] {
            assert_eq!(
                approximated_codec_rate(MATROSKA, average, rate(60_000, 1001), None),
                rate(60_000, 1001)
            );
        }
    }

    #[test]
    fn an_mxf_rate_ffmpeg_rounded_takes_the_edit_rate_the_codec_states_too() {
        // FFmpeg rounds 119.88 frames a second to 120, the nearest rate of its list.
        assert_eq!(
            approximated_codec_rate(MXF, rate(120, 1), rate(120_000, 1001), rate(1001, 120_000)),
            rate(120_000, 1001)
        );
    }

    #[test]
    fn a_rate_the_codec_s_rate_does_not_explain_stays_as_ffmpeg_states_it() {
        for (container, average, codec, time_base) in [
            // The same rate.
            (MATROSKA, rate(30_000, 1001), rate(30_000, 1001), None),
            // Another rate: 25 frames a second are 40,000,000 ns, which FFmpeg states as 25.
            (MATROSKA, rate(50, 1), rate(25, 1), None),
            // 240,000/1,001 frames a second come back as 29,011/121, which no duration of
            // 120,000/1,001 reduces to.
            (MATROSKA, rate(29_011, 121), rate(120_000, 1001), None),
            // A codec that states no rate, or no stated rate.
            (MATROSKA, rate(29_011, 242), None, None),
            (MATROSKA, None, rate(120_000, 1001), None),
            // An edit rate the codec does not state.
            (MXF, rate(120, 1), rate(120_000, 1001), rate(1, 120)),
            // One field per edit unit: FFmpeg states twice the edit rate.
            (MXF, rate(50, 1), rate(25, 1), rate(1, 25)),
            // Another container.
            (
                "mov,mp4,m4a,3gp,3g2,mj2",
                rate(29_011, 242),
                rate(120_000, 1001),
                rate(1, 120_000),
            ),
        ] {
            assert_eq!(
                approximated_codec_rate(container, average, codec, time_base),
                None,
                "{container} {average:?} {codec:?} {time_base:?}"
            );
        }
    }

    #[test]
    fn retries_keep_every_timestamp_error_after_one_explanation() {
        // A 64 by 64, three-frame raw NUT recording written with -write_index 0.
        let diagnostics = ["nut: read_timestamp failed."; 5].join("; ");
        let error = crate::DecodeError::Damaged {
            position: crate::Position {
                frame: 0,
                byte: None,
            },
            message: diagnostics.clone(),
        };
        assert_eq!(
            error.to_string(),
            format!(
                "the file is damaged at frame 1: the final NUT index is missing or unreadable. This happens both when a \
                     recording ends early and when it was written without an index. \
                     FFmpeg reported: {diagnostics}"
            )
        );
    }

    #[test]
    fn a_failure_of_the_system_is_told_from_what_is_in_the_file() {
        for (error, interrupted) in [
            (ffmpeg::error::ENOMEM, true),
            (ffmpeg::error::ENOENT, true),
            // FFmpeg's readers return EIO for a file that is cut short, too. `failed_read` tells
            // the two apart.
            (ffmpeg::error::EIO, false),
        ] {
            let fault = Opening::Streams
                .stopped_by(&Sink::default(), ffmpeg::Error::Other { errno: error });
            assert_eq!(
                matches!(fault, OpenFault::Interrupted(_)),
                interrupted,
                "{fault:?}"
            );
        }
        for (kind, interrupted) in [
            (io::ErrorKind::PermissionDenied, true),
            (io::ErrorKind::Other, true),
            (io::ErrorKind::UnexpectedEof, false),
            (io::ErrorKind::InvalidData, false),
        ] {
            let fault = OpenFault::from(io::Error::from(kind));
            assert_eq!(
                matches!(fault, OpenFault::Interrupted(_)),
                interrupted,
                "{fault:?}"
            );
        }
    }

    #[test]
    fn damage_after_a_failed_read_is_not_blamed_on_the_file() {
        let path =
            Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/media/damaged-data-av1.ivf");
        let cause = |read_fails: bool| {
            let mut source = Source::open(&path, None).unwrap();
            if read_fails {
                // SAFETY: the format context and its reader are valid while `source` lives.
                unsafe {
                    (*(*source.input.as_mut_ptr()).pb).error =
                        ffmpeg::ffi::AVERROR(ffmpeg::error::EIO);
                }
            }
            loop {
                match source.next_picture() {
                    Ok(Some(_)) => {}
                    Ok(None) => panic!("the damage must be found"),
                    Err(fault) => break fault.cause,
                }
            }
        };

        assert_eq!(cause(false), FaultCause::Damaged);
        assert_eq!(cause(true), FaultCause::Interrupted);
    }

    #[test]
    fn an_opening_error_names_the_step_that_failed_before_the_diagnostic() {
        for (step, reason) in [
            (Opening::Streams, "cannot read the stream details"),
            (
                Opening::Settings(codec::Id::H264),
                "cannot read the codec settings for h264",
            ),
            (
                Opening::Decoder(codec::Id::H264),
                "cannot start the decoder for h264",
            ),
        ] {
            let path = Path::new("clip.mp4");
            let error = crate::video_file::opening_error(path, step.failed("Invalid argument"));
            let crate::DecodeError::OpenStep {
                path: found,
                message,
                ..
            } = &error
            else {
                panic!("the failure must name the operation");
            };
            assert_eq!(found, path);
            assert_eq!(message, "Invalid argument");
            assert_eq!(
                error.to_string(),
                format!("cannot open the file: {reason}. Invalid argument")
            );
        }
    }

    /// The side data of motion vectors whose `source` fields hold `sources`, all else zero.
    fn motion_vectors(sources: &[i32]) -> Vec<u8> {
        let size = size_of::<sys::AVMotionVector>();
        let source_offset = offset_of!(sys::AVMotionVector, source);
        let mut bytes = vec![0; size * sources.len()];
        for (vector, source) in bytes.chunks_exact_mut(size).zip(sources) {
            vector[source_offset..source_offset + size_of::<i32>()]
                .copy_from_slice(&source.to_ne_bytes());
        }
        bytes
    }

    #[test]
    fn a_frame_is_marked_damaged_by_its_flag_or_its_error_flags() {
        let mut frame = Video::new(format::Pixel::YUV420P, 16, 16);
        assert!(!marked_damaged(&frame));
        // SAFETY: the frame is valid, and the field is a plain integer.
        unsafe {
            (*frame.as_mut_ptr()).decode_error_flags =
                sys::FF_DECODE_ERROR_CONCEALMENT_ACTIVE as c_int;
        }
        assert!(marked_damaged(&frame));
        // SAFETY: as above.
        unsafe {
            (*frame.as_mut_ptr()).decode_error_flags = 0;
            (*frame.as_mut_ptr()).flags |= sys::AV_FRAME_FLAG_CORRUPT as c_int;
        }
        assert!(marked_damaged(&frame));
    }

    fn judged(bytes: &[u8]) -> LeadingB {
        // SAFETY: every byte of the slice is initialised.
        unsafe { LeadingB::of(Some((bytes.as_ptr(), bytes.len()))) }
    }

    #[test]
    fn a_leading_b_picture_is_judged_by_the_sources_of_its_vectors() {
        assert_eq!(judged(&motion_vectors(&[1, 1, 1])), LeadingB::FromItsGroup);
        assert_eq!(judged(&motion_vectors(&[1, -1, 1])), LeadingB::FromBefore);
        // A picture of intra macroblocks only and an allocation that failed look the same.
        // SAFETY: no bytes are given.
        assert_eq!(unsafe { LeadingB::of(None) }, LeadingB::WithoutVectors);
        assert_eq!(judged(&[]), LeadingB::WithoutVectors);
        // Bytes that are not whole vectors are not read as vectors from the group.
        let mut cut = motion_vectors(&[1]);
        cut.push(0);
        assert_eq!(judged(&cut), LeadingB::WithoutVectors);
        assert_eq!(judged(&[0]), LeadingB::WithoutVectors);
    }

    /// The first packet of a fixture with one stream.
    fn first_packet(name: &str) -> Packet {
        let path = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests/fixtures/media")
            .join(name);
        let mut input = format::input(&path).unwrap();
        let mut packet = Packet::empty();
        packet.read(&mut input).unwrap();
        packet
    }

    #[test]
    fn block_addition_1_is_an_alpha_picture_only_for_vp8_and_vp9() {
        let with_addition_1 = first_packet("vp9-alpha.webm");
        assert!(carries_a_coded_alpha_picture(
            codec::Id::VP9,
            &with_addition_1
        ));
        assert!(carries_a_coded_alpha_picture(
            codec::Id::VP8,
            &with_addition_1
        ));
        // The codec sets what the addition means, and only these two make it an alpha picture.
        assert!(!carries_a_coded_alpha_picture(
            codec::Id::H264,
            &with_addition_1
        ));
        assert!(!carries_a_coded_alpha_picture(
            codec::Id::VP9,
            &first_packet("vp9-block-addition-2.webm")
        ));
        assert!(!carries_a_coded_alpha_picture(
            codec::Id::VP9,
            &first_packet("vp9-420-8.webm")
        ));
    }

    fn mpeg_test_facts() -> FrameFacts {
        let path = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests/fixtures/media/mpeg2-interlaced-tff.ts");
        let mut source = Source::open(&path, None).unwrap();
        *source.next_picture().unwrap().unwrap().facts()
    }

    pub(super) fn mpeg_test_declaration() -> MpegPresentation {
        MpegPresentation {
            coding_type: crate::mpeg_video::CodingType::Intra,
            reference: 0,
            group: None,
            raster: (64, 32),
            period: Rational {
                numerator: 1,
                denominator: 25,
            },
            field_order: FieldOrder::TopFieldFirst,
            chroma_field_layout: ChromaFieldLayout::AlternateFieldRows420,
            field_pictures: false,
        }
    }

    #[test]
    fn h264_keeps_the_pictures_shown_before_a_repeated_time_or_an_unread_picture() {
        let facts = mpeg_test_facts();
        let picture = TransportPicture::H264 {
            picture: crate::h264::Presentation {
                raster: (64, 32),
                period: Rational {
                    numerator: 1,
                    denominator: 25,
                },
            },
            verified_time: true,
        };
        let repeat = "a PES time repeats, or comes at or before a picture already shown";
        // I at 133200 and P at 140400 come before the next P in decode order, and the B
        // picture at 136800 after it. Each late P has a fault the B picture does not share.
        for (late_pts, late, shown, condition, found) in [
            (
                Some(140_400),
                Ok(picture),
                2,
                FieldCondition::ExactTiming,
                repeat,
            ),
            (
                Some(144_000),
                Err(H264_UNREAD),
                3,
                FieldCondition::ReadFormat,
                H264_UNREAD,
            ),
            (
                None,
                Err(H264_UNREAD),
                3,
                FieldCondition::ExactTiming,
                NO_PES_TIME,
            ),
        ] {
            let mut times = MpegTimestamps {
                h264: true,
                ..MpegTimestamps::default()
            };
            times.sent(Some(133_200), Ok(picture));
            times.sent(Some(140_400), Ok(picture));
            times.sent(late_pts, late);
            times.sent(Some(136_800), Ok(picture));
            for (index, pts) in [Some(133_200), Some(136_800), Some(140_400), late_pts]
                .into_iter()
                .enumerate()
            {
                times.output(FrameFacts { pts, ..facts });
                if index < shown {
                    assert_eq!(times.latest.map(|latest| latest.2.timestamp), pts);
                    assert!(times.refused.is_none(), "{found}: {index}");
                }
            }
            let why = times.refused.expect(found);
            assert_eq!((why.condition, &*why.found), (condition, found));
        }
    }

    #[test]
    fn a_shared_program_picture_needs_a_readable_declaration_before_a_time() {
        let mut times = MpegTimestamps {
            program: Some(program::ProgramClock::default()),
            ..MpegTimestamps::default()
        };
        let clock = times.program.as_mut().unwrap();
        clock.unread(None, MPEG2_UNREAD);
        times.sent(None, Err(MPEG2_UNREAD));
        assert_eq!(times.refused, None);
        times.output(mpeg_test_facts());
        assert_eq!(
            times.refused,
            Some(Unproved::new(FieldCondition::ReadFormat, MPEG2_UNREAD))
        );
    }

    #[test]
    fn mpeg_presentation_matches_reordered_output_to_its_own_packet() {
        let facts = mpeg_test_facts();
        let top = mpeg_test_declaration();
        let bottom = MpegPresentation {
            field_order: FieldOrder::BottomFieldFirst,
            ..top
        };
        let mut times = MpegTimestamps::default();
        times.sent(Some(129_600), Ok(TransportPicture::Mpeg2(top)));
        times.sent(Some(140_400), Ok(TransportPicture::Mpeg2(bottom)));
        times.output(FrameFacts {
            pts: Some(129_600),
            ..facts
        });
        assert_eq!(
            times.latest.unwrap().2.source_field_order,
            Some(FieldOrder::TopFieldFirst)
        );
        times.sent(Some(133_200), Ok(TransportPicture::Mpeg2(top)));
        times.output(FrameFacts {
            pts: Some(133_200),
            ..facts
        });
        assert_eq!(times.latest.unwrap().2.timestamp, 133_200);
        times.sent(Some(136_800), Ok(TransportPicture::Mpeg2(top)));
        times.output(FrameFacts {
            pts: Some(136_800),
            ..facts
        });
        assert_eq!(times.latest.unwrap().2.timestamp, 136_800);
        times.output(FrameFacts {
            pts: Some(140_400),
            top_field_first: false,
            ..facts
        });
        let (index, _, last) = times.latest.unwrap();
        assert_eq!(index, 3);
        assert_eq!(last.timestamp, 140_400);
        assert_eq!(last.source_field_order, Some(FieldOrder::BottomFieldFirst));
        assert!(times.pending.is_empty());
    }

    #[test]
    fn an_mxf_track_is_timed_by_its_edit_units_only_with_one_picture_in_each() {
        let rate = |numerator, denominator| Rational {
            numerator,
            denominator,
        };
        assert_eq!(
            mxf_clock(Some(rate(25, 1)), rate(1, 25)),
            ContainerClock::Mxf
        );
        assert_eq!(
            mxf_clock(Some(rate(30_000, 1001)), rate(1001, 30_000)),
            ContainerClock::Mxf
        );
        for (frame_rate, found) in [
            (
                None,
                "the header of the MXF file gives no single, final frame rate for its video",
            ),
            (
                Some(rate(50, 1)),
                "the MXF track has 50/1 pictures a second and edit units of 1/25 s, not one \
                 picture per edit unit",
            ),
            (
                Some(rate(25, 2)),
                "the MXF track has 25/2 pictures a second and edit units of 1/25 s, not one \
                 picture per edit unit",
            ),
        ] {
            assert_eq!(
                mxf_clock(frame_rate, rate(1, 25)),
                ContainerClock::Unread(Unproved::new(FieldCondition::ExactTiming, found))
            );
        }
    }

    #[test]
    fn mpeg_presentation_does_not_replace_missing_or_ambiguous_source_pts() {
        let facts = mpeg_test_facts();
        let declaration = mpeg_test_declaration();
        let refused = |times: &MpegTimestamps| times.refused.as_ref().map(|why| why.condition);
        for (first, duplicate, found) in [
            (
                None,
                false,
                "a packet of the video holds a picture and no PES time",
            ),
            (
                Some(129_600),
                true,
                "a PES time repeats, or comes at or before a picture already shown",
            ),
        ] {
            let mut times = MpegTimestamps::default();
            times.sent(first, Ok(TransportPicture::Mpeg2(declaration)));
            if duplicate {
                times.sent(first, Ok(TransportPicture::Mpeg2(declaration)));
            }
            times.output(facts);
            assert!(times.latest.is_none());
            let why = times.refused.unwrap();
            assert_eq!(
                (why.condition, &*why.found),
                (FieldCondition::ExactTiming, found)
            );
        }
        for (changed, condition) in [
            (
                FrameFacts {
                    pts: None,
                    best_effort: Some(129_600),
                    ..facts
                },
                FieldCondition::ExactTiming,
            ),
            (
                FrameFacts {
                    pts: Some(133_200),
                    ..facts
                },
                FieldCondition::ExactTiming,
            ),
            (
                FrameFacts { width: 63, ..facts },
                FieldCondition::UncroppedPicture,
            ),
            (
                FrameFacts {
                    repeated_fields: 1,
                    ..facts
                },
                FieldCondition::ExactTiming,
            ),
            (
                FrameFacts {
                    top_field_first: false,
                    ..facts
                },
                FieldCondition::FieldOrder,
            ),
        ] {
            let mut times = MpegTimestamps::default();
            times.sent(Some(129_600), Ok(TransportPicture::Mpeg2(declaration)));
            times.output(changed);
            assert!(times.latest.is_none());
            assert_eq!(refused(&times), Some(condition), "{changed:?}");
        }
        let mut times = MpegTimestamps::default();
        times.sent(Some(129_600), Ok(TransportPicture::Mpeg2(declaration)));
        times.output(facts);
        times.sent(Some(129_600), Ok(TransportPicture::Mpeg2(declaration)));
        assert_eq!(refused(&times), Some(FieldCondition::ExactTiming));
        assert!(times.latest.is_none());
    }

    #[test]
    fn mpeg_ts_presentation_has_pes_times_and_sequence_intervals_through_flush() {
        for (name, order) in [
            ("mpeg2-interlaced-tff.ts", FieldOrder::TopFieldFirst),
            ("mpeg2-interlaced-bff.ts", FieldOrder::BottomFieldFirst),
        ] {
            let path = Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("tests/fixtures/media")
                .join(name);
            let mut source = Source::open_for_presentation(&path, None).unwrap();
            let mut count = 0;
            for expected in [
                129_600, 133_200, 136_800, 140_400, 144_000, 147_600, 151_200, 154_800, 158_400,
            ] {
                let picture = source.next_picture().unwrap().unwrap();
                assert_eq!(picture.facts().pts, Some(expected));
                let proof = source
                    .presentation_proof(picture.facts(), count)
                    .expect("source proof");
                assert_eq!(proof.timestamp, expected);
                assert_eq!(
                    proof.period,
                    Rational {
                        numerator: 1,
                        denominator: 25
                    }
                );
                assert_eq!(proof.origin, IntervalOrigin::Mpeg2Sequence);
                assert_eq!(proof.source_field_order, Some(order));
                assert_eq!(
                    proof.chroma_field_layout,
                    ChromaFieldLayout::AlternateFieldRows420
                );
                assert!(proof.known_row_parity);
                count += 1;
            }
            assert_eq!(count, 9);
            assert!(source.next_picture().unwrap().is_none());
        }
    }

    #[test]
    fn only_codecs_whose_pictures_do_not_depend_on_the_threads_get_several() {
        use ffmpeg::codec::threading::Type;

        for (name, expected) in [
            ("h264-at-30.h264", (Type::Frame, 4)),
            ("prores-422-10.mov", (Type::Frame, 4)),
            ("prores-4444-alpha.mov", (Type::Frame, 4)),
            ("damaged-data-ffv1.mkv", (Type::None, 1)),
        ] {
            let path = Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("tests/fixtures/media")
                .join(name);
            let allowed = Allowed {
                threads: 4,
                pixels: None,
            };
            let source = Source::open_within(&path, None, allowed).unwrap();
            let threading = source.decoder.threading();
            assert_eq!((threading.kind, threading.count), expected, "{name}");
        }
    }

    #[test]
    fn avi_source_proof_requires_the_current_picture_time_and_full_raster() {
        let path = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests/fixtures/media/ffv1-field-patch-tff.avi");
        let mut source = Source::open(&path, None).unwrap();
        let mut count = 0;
        while let Some(picture) = source.next_picture().unwrap() {
            let facts = picture.facts();
            let proof = source.presentation_proof(facts, count).unwrap();
            assert_eq!(
                proof.period,
                Rational {
                    numerator: 1,
                    denominator: 25
                }
            );
            assert_eq!(proof.origin, IntervalOrigin::AviStreamHeader);
            assert!(proof.known_row_parity);
            if count == 0 {
                assert_eq!(proof.timestamp, 0);
            }
            if count == 24 {
                assert_eq!(proof.timestamp, 24);
            }
            // The condition and the start of what showed it.
            let refusal = |proof: Result<SourcePresentationProof, Unproved>| {
                proof
                    .err()
                    .map(|why| (why.condition, why.found.into_owned()))
            };
            let refused = |proof, condition, found: &str| {
                let refusal = refusal(proof);
                assert!(
                    refusal
                        .as_ref()
                        .is_some_and(|(by, why)| *by == condition && why.starts_with(found)),
                    "{refusal:?}"
                );
            };
            refused(
                source.presentation_proof(facts, count + 1),
                FieldCondition::ExactTiming,
                "a picture does not come from the next chunk the AVI index lists",
            );
            let elsewhere = "a picture's time is not the AVI start plus its place among the chunks";
            let size = "the decoder gives a picture of";
            for (changed, condition, found) in [
                (
                    FrameFacts {
                        pts: Some(99),
                        ..*facts
                    },
                    FieldCondition::ExactTiming,
                    elsewhere,
                ),
                (
                    FrameFacts {
                        pts: None,
                        best_effort: None,
                        ..*facts
                    },
                    FieldCondition::ExactTiming,
                    elsewhere,
                ),
                (
                    FrameFacts {
                        width: 99,
                        ..*facts
                    },
                    FieldCondition::UncroppedPicture,
                    size,
                ),
                (
                    FrameFacts {
                        height: 63,
                        ..*facts
                    },
                    FieldCondition::UncroppedPicture,
                    size,
                ),
                (
                    FrameFacts {
                        repeated_fields: 1,
                        ..*facts
                    },
                    FieldCondition::ExactTiming,
                    "a picture repeats its first field",
                ),
            ] {
                refused(source.presentation_proof(&changed, count), condition, found);
            }
            count += 1;
        }
        assert_eq!(count, 25);
    }

    #[test]
    fn ffmpegs_pick_is_taken_when_it_is_a_real_video_stream() {
        assert_eq!(unattached(Some(2), &[0, 2]), Some(2));
    }

    #[test]
    fn the_first_real_video_stream_replaces_a_pick_that_is_an_attached_picture() {
        assert_eq!(unattached(Some(1), &[0, 2]), Some(0));
    }

    #[test]
    fn a_file_whose_only_pictures_are_attached_has_no_stream_to_decode() {
        assert_eq!(unattached(Some(1), &[]), None);
        assert_eq!(unattached(None, &[]), None);
    }

    #[test]
    fn a_stored_colour_tag_is_the_enumerator_with_its_number() {
        let number = |primaries| sys::AVColorPrimaries::from(primaries) as c_int;
        // FFmpeg numbers BT.709 as 1 and BT.2020 as 9 (`libavutil/pixfmt.h`).
        assert_eq!(
            tag(1, &PRIMARIES, number),
            Tag::Named(color::Primaries::BT709)
        );
        assert_eq!(
            tag(9, &PRIMARIES, number),
            Tag::Named(color::Primaries::BT2020)
        );
    }

    #[test]
    fn a_stored_colour_tag_without_an_enumerator_stays_a_number() {
        let number = |primaries| sys::AVColorPrimaries::from(primaries) as c_int;
        // FFmpeg has no enumerator numbered 13, and 200 fits the byte MPEG-2 stores.
        assert_eq!(tag(13, &PRIMARIES, number), Tag::Number(13));
        assert_eq!(tag(200, &PRIMARIES, number), Tag::Number(200));
        assert_eq!(tag(-1, &PRIMARIES, number), Tag::Number(-1));
    }

    /// Whether each of `times` in turn follows the one before by one `period`.
    fn followed(period: Option<i64>, times: &[Option<i64>]) -> Vec<bool> {
        let mut decoding = DecodingTimes::default();
        times
            .iter()
            .map(|&time| decoding.follows(time, period))
            .collect()
    }

    #[test]
    fn decoding_times_one_period_apart_follow_each_other() {
        let times = [Some(0), Some(24), Some(48), Some(72)];
        assert_eq!(followed(Some(24), &times), vec![true; 4]);
        assert_eq!(followed(Some(1), &[Some(7)]), vec![true]);
    }

    #[test]
    fn a_decoding_time_that_skips_a_period_or_steps_by_another_does_not_follow() {
        let skipped = [Some(0), Some(1), Some(3)];
        assert_eq!(followed(Some(1), &skipped), vec![true, true, false]);
        // Steps of 20 ticks of 1/600 s and then one of 21.
        let rounded = [Some(0), Some(20), Some(40), Some(61)];
        assert_eq!(followed(Some(20), &rounded), vec![true, true, true, false]);
        assert_eq!(followed(Some(20), &[Some(0), Some(24)]), vec![true, false]);
    }

    #[test]
    fn a_missing_time_or_period_does_not_follow() {
        assert_eq!(followed(Some(1), &[None]), vec![false]);
        assert_eq!(followed(Some(1), &[Some(0), None]), vec![true, false]);
        assert_eq!(followed(None, &[Some(0)]), vec![false]);
        assert_eq!(
            followed(Some(1), &[Some(i64::MAX), Some(i64::MAX)]),
            vec![true, false]
        );
    }

    #[test]
    fn the_sample_entries_of_avc_intra_are_told_from_those_of_other_h264() {
        for entry in [b"ai5q", b"ai15", b"AVin"] {
            assert!(is_avc_intra_entry(u32::from_le_bytes(*entry)));
        }
        // H.264 of any kind, XAVC, and no entry at all.
        for entry in [b"avc1", b"aivx", b"\0\0\0\0"] {
            assert!(!is_avc_intra_entry(u32::from_le_bytes(*entry)));
        }
    }

    #[test]
    fn ffmpeg_makes_up_the_six_sets_the_h264_reader_lists_and_each_states_the_full_range_and_bt709()
    {
        use crate::colour_descriptions::Description;

        // Each file with the place of its made-up set in the reader's list: 1920 wide
        // progressive and interlaced, 1440 wide progressive and interlaced, 1280 wide, 960 wide.
        for (name, place) in [
            ("h264-in-mxf-1920-wide.mxf", 0),
            ("h264-in-mxf-1920-wide-interlaced.mxf", 1),
            ("h264-in-mxf-1440-wide.mxf", 2),
            ("h264-in-mxf-1440-wide-interlaced.mxf", 3),
            ("h264-in-mxf-1280-wide.mxf", 4),
            ("h264-in-mxf-960-wide.mxf", 5),
            // AVC-Intra at 1920 by 1080, interlaced, and FFmpeg's MOV reader at 960 by 720.
            ("avc-intra-100.mxf", 1),
            ("avc-intra-50.mov", 5),
        ] {
            let path = Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("tests/fixtures/media")
                .join(name);
            let source = Source::open(&path, None).unwrap();
            let stream = source.input.stream(source.stream).unwrap();
            assert_eq!(
                crate::h264::made_up_sets_of(&extradata(&stream.parameters())),
                [(
                    place,
                    Description::SignalType {
                        full_range: true,
                        colours: Some([1, 1, 1]),
                    }
                )],
                "{name}"
            );
        }
    }

    #[test]
    fn the_mxf_walk_starts_only_at_a_packet_ffmpeg_gave_the_position_of() {
        // From the header on, the walk would reach the key the file ends inside, at byte 8192.
        let path = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests/fixtures/media/damaged-cut-inside-a-key.mxf");
        let mut tail = Tail::Mxf {
            path,
            furthest: None,
        };
        tail.read(-1);
        assert_eq!(tail.contradiction().expect("read"), None);
        tail.read(7168);
        tail.read(6144);
        assert!(
            matches!(
                tail,
                Tail::Mxf {
                    furthest: Some(7168),
                    ..
                }
            ),
            "the furthest packet is kept"
        );
        assert_eq!(
            tail.contradiction().expect("read").as_deref(),
            Some(
                "the file ends inside the header of the MXF item at byte 8192, after 7 bytes of \
                 its key and length"
            )
        );
    }

    #[test]
    fn a_corrupt_packet_keeps_its_mark_where_the_file_cannot_be_read_again() {
        let media = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/media");
        let missing = media.join("no-such-file");
        let avi = Tail::Avi {
            path: missing.clone(),
            found: None,
        };
        let mxf = Tail::Mxf {
            path: missing,
            furthest: Some(0),
        };
        assert_eq!(avi.ends_inside_the_packet_at(1888), None);
        assert_eq!(mxf.ends_inside_the_packet_at(8192), None);
        // The same packets of the files that are there.
        let avi = Tail::Avi {
            path: media.join("damaged-cut-inside-a-packet.avi"),
            found: None,
        };
        let mxf = Tail::Mxf {
            path: media.join("damaged-cut-inside-a-packet.mxf"),
            furthest: Some(0),
        };
        assert_eq!(
            avi.ends_inside_the_packet_at(1888).as_deref(),
            Some(
                "the file ends inside the AVI chunk at byte 1880, which states 301 bytes and has \
                 150"
            )
        );
        assert_eq!(
            mxf.ends_inside_the_packet_at(8192).as_deref(),
            Some(
                "the file ends inside the MXF item at byte 8192, which states 223 bytes and has 111"
            )
        );
    }

    #[test]
    fn dolby_vision_metadata_shorter_than_its_header_offset_is_unreadable() {
        let mut frame = Video::empty();
        let side = frame
            .new_side_data(
                frame::side_data::Type::DOVI_METADATA,
                size_of::<usize>() - 1,
            )
            .unwrap();
        assert_eq!(dolby_vision_header(&side), None);
    }

    #[test]
    fn a_dolby_vision_header_at_the_end_of_the_side_data_is_unreadable() {
        let mut frame = Video::empty();
        let end = size_of::<usize>() + size_of::<DolbyVisionHeader>();
        let mut side = frame
            .new_side_data(frame::side_data::Type::DOVI_METADATA, end)
            .expect("allocate the metadata");
        // SAFETY: this fresh buffer holds at least one size_t. Only its offset
        // is read, since there are no bytes at the position it names.
        unsafe {
            (*side.as_mut_ptr())
                .data
                .cast::<usize>()
                .write_unaligned(end);
        };
        assert_eq!(
            dolby_vision::frame_refusal(dolby_vision_header(&side)),
            Some("the Dolby Vision metadata of this HEVC frame has no readable header")
        );
    }

    #[test]
    fn the_bare_dolby_vision_fixtures_carry_metadata_only_on_the_third_picture() {
        for (name, expected) in [
            ("unproven-dolby-vision-profile-5.hevc", (0, 1)),
            ("dolby-vision-profile-8-hdr10.hevc", (1, 0)),
        ] {
            let path = Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("tests/fixtures/media")
                .join(name);
            let mut source = Source::open(&path, None).unwrap();
            assert!(
                matches!(source.dolby_vision, DolbyVisionCheck::FrameHeaders),
                "{name}"
            );
            // Inspect the metadata that would stop the profile 5 stream.
            source.dolby_vision = DolbyVisionCheck::Complete;
            for header in [None, None, Some(expected)] {
                let picture = source.next_picture().unwrap().unwrap();
                let side = picture
                    .frame
                    .side_data(frame::side_data::Type::DOVI_METADATA);
                assert_eq!(
                    side.as_ref().map(|s| dolby_vision_header(s).unwrap()),
                    header,
                    "{name}"
                );
            }
        }
    }

    #[test]
    fn the_containers_hand_on_the_dolby_vision_configuration_of_a_stream_that_is_read() {
        // Version 1.0, profile 8, level 1, a reshaping stream, no enhancement layer, a base
        // layer, the compatibility 1 and no compression. Without the configuration these files
        // would be read the same way, so this holds the fixtures to what they are for.
        for name in [
            "dolby-vision-profile-8-hdr10.mp4",
            "dolby-vision-profile-8-hdr10.mkv",
        ] {
            let path = Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("tests/fixtures/media")
                .join(name);
            let source = Source::open(&path, None).unwrap();
            let stream = source.input.stream(source.stream).unwrap();
            assert_eq!(
                dolby_vision_configuration(&stream.parameters()).as_deref(),
                Some(&[1, 0, 8, 1, 1, 0, 1, 1, 0][..]),
                "{name}"
            );
        }
    }

    #[test]
    fn a_dolby_vision_configuration_counts_for_the_stream_it_belongs_to() {
        // The first video track of this file states a base layer and the second an enhancement
        // layer alone. The record of the first: version 1.0, profile 7, level 1, no reshaping
        // stream, no enhancement layer, a base layer, the compatibility 6 and no compression.
        let path = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests/fixtures/media/dolby-vision-profile-7-in-two-tracks.mp4");
        let source = Source::open(&path, Some(0)).unwrap();
        let stream = source.input.stream(source.stream).unwrap();
        assert_eq!(
            dolby_vision_configuration(&stream.parameters()).as_deref(),
            Some(&[1, 0, 7, 1, 0, 0, 1, 6, 0][..])
        );
        let Err(OpenFault::Stopped(fault)) = Source::open(&path, Some(1)) else {
            panic!("the track of the enhancement layer opens");
        };
        assert_eq!(fault.cause, FaultCause::NotRead);
        assert_eq!(
            fault.message,
            "the Dolby Vision configuration of the video, as FFmpeg reads it, has profile 7 and \
             no base layer in the stream (`bl_present_flag` 0), so the stream does not hold the \
             pictures a player shows"
        );
    }

    #[test]
    fn the_enhancement_layer_ffmpeg_pairs_with_a_base_layer_is_not_read_whichever_track_it_is() {
        // Two Matroska files with the same two tracks in either order. One track has a
        // configuration that states an enhancement layer and a base layer in the stream, and
        // the other track has none.
        let media = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/media");
        for (name, enhancement_layer, base_layer) in [
            (
                "unproven-dolby-vision-enhancement-layer-track-first.mkv",
                0,
                1,
            ),
            ("dolby-vision-profile-7-base-layer-track-first.mkv", 1, 0),
        ] {
            let path = media.join(name);
            assert!(Source::open(&path, Some(base_layer)).is_ok(), "{name}");
            let Err(OpenFault::Stopped(fault)) = Source::open(&path, Some(enhancement_layer))
            else {
                panic!("the track of the enhancement layer of {name} opens");
            };
            assert_eq!(fault.cause, FaultCause::NotRead, "{name}");
            assert_eq!(
                fault.message,
                "FFmpeg takes the video stream for the enhancement layer of a Dolby Vision \
                 video in two tracks, and a player does not show the pictures of an \
                 enhancement layer alone",
                "{name}"
            );
        }
    }

    /// The stream a group of this type names as its enhancement layer when it states this
    /// place, where the group holds two streams with the file's indexes 4 and 7.
    fn named_by_a_group(type_: sys::AVStreamGroupParamsType, place: u32) -> Option<usize> {
        // SAFETY: these C structs are numbers and pointers, for which all zero bytes are valid
        // values, and each enum in them has a member 0.
        let (mut first, mut second, mut layers, mut group) = unsafe {
            (
                std::mem::zeroed::<sys::AVStream>(),
                std::mem::zeroed::<sys::AVStream>(),
                std::mem::zeroed::<sys::AVStreamGroupLayeredVideo>(),
                std::mem::zeroed::<sys::AVStreamGroup>(),
            )
        };
        first.index = 4;
        second.index = 7;
        layers.__bindgen_anon_1.el_index = place;
        let mut streams = [&raw mut first, &raw mut second];
        group.type_ = type_;
        group.nb_streams = 2;
        group.streams = streams.as_mut_ptr();
        group.params.layered_video = &raw mut layers;
        // SAFETY: the group points to two streams and to `layers`. All of them live until the
        // call returns, and nothing else reads or writes them after the pointers were taken.
        unsafe { enhancement_layer_of(&group) }
    }

    #[test]
    fn a_jpeg_2000_picture_is_refused_unless_its_file_says_what_it_was_decoded_as() {
        use jp2_header::Stated::{Other, Rgb, Unusable, YCbCr};

        let unstated = Tag::Named(color::Space::Unspecified);
        let rgb = Tag::Named(color::Space::RGB);
        let bt709 = Tag::Named(color::Space::BT709);
        // The header of the packet, that of the track, the decoded format, the matrix.
        for (in_packet, of_track, format, matrix, refused) in [
            // Nothing but the matrix of R'G'B' stands in for a header, and only for R'G'B'.
            (None, None, format::Pixel::RGB24, unstated, true),
            (None, None, format::Pixel::RGB24, rgb, false),
            (None, None, format::Pixel::RGB24, bt709, true),
            (None, None, format::Pixel::YUV444P, bt709, true),
            // Either header is enough.
            (Some(Rgb), None, format::Pixel::RGB24, unstated, false),
            (None, Some(Rgb), format::Pixel::RGB24, unstated, false),
            (Some(YCbCr), None, format::Pixel::YUV444P, unstated, false),
            (None, Some(YCbCr), format::Pixel::YUV444P, bt709, false),
            // The picture is something else than the header names.
            (Some(YCbCr), None, format::Pixel::RGB24, unstated, true),
            (Some(YCbCr), None, format::Pixel::RGB24, rgb, true),
            (Some(Rgb), None, format::Pixel::YUV444P, unstated, true),
            (Some(Other), None, format::Pixel::RGB24, unstated, true),
            (Some(Other), None, format::Pixel::RGB24, rgb, true),
            (Some(Other), None, format::Pixel::YUV444P, unstated, true),
            // The matrix contradicts the header.
            (Some(Rgb), None, format::Pixel::RGB24, bt709, true),
            // The header of the packet counts before that of the track.
            (
                Some(Rgb),
                Some(YCbCr),
                format::Pixel::RGB24,
                unstated,
                false,
            ),
            (Some(YCbCr), Some(Rgb), format::Pixel::RGB24, unstated, true),
            (
                Some(Rgb),
                Some(Unusable),
                format::Pixel::RGB24,
                unstated,
                false,
            ),
            // Subsampled chroma and grey need no header.
            (None, None, format::Pixel::YUV422P, unstated, false),
            (None, None, format::Pixel::GRAY8, unstated, false),
            (Some(Other), None, format::Pixel::GRAY8, unstated, false),
            // What FFmpeg does not apply counts against every picture.
            (None, Some(Unusable), format::Pixel::RGB24, rgb, true),
            (None, Some(Unusable), format::Pixel::YUV422P, unstated, true),
            (None, Some(Unusable), format::Pixel::GRAY8, unstated, true),
            (
                Some(Unusable),
                Some(Rgb),
                format::Pixel::RGB24,
                unstated,
                true,
            ),
        ] {
            assert_eq!(
                contradicted_outside_mxf(in_packet, of_track, &layout_of(format).unwrap(), matrix),
                refused,
                "{in_packet:?} {of_track:?} {format:?} {matrix:?}"
            );
        }
    }

    #[test]
    fn a_group_names_an_enhancement_layer_only_as_a_dolby_vision_group() {
        let dolby_vision = sys::AVStreamGroupParamsType::AV_STREAM_GROUP_PARAMS_DOLBY_VISION;
        assert_eq!(named_by_a_group(dolby_vision, 0), Some(4));
        assert_eq!(named_by_a_group(dolby_vision, 1), Some(7));
        assert_eq!(named_by_a_group(dolby_vision, 2), None);
        // An LCEVC group has the same member of the union, and its enhancement is no video.
        let lcevc = sys::AVStreamGroupParamsType::AV_STREAM_GROUP_PARAMS_LCEVC;
        assert_eq!(named_by_a_group(lcevc, 1), None);
    }

    #[test]
    fn a_stream_ffmpeg_pairs_that_states_no_base_layer_is_the_enhancement_layer_of_its_group() {
        // The first track of this Matroska file states profile 7, an enhancement layer and no
        // base layer, so it is refused for its configuration before the group is looked at.
        // This holds the fixture to what it is for: FFmpeg pairs the two tracks all the same.
        let path = Path::new(env!("CARGO_MANIFEST_DIR")).join(
            "tests/fixtures/media/unproven-dolby-vision-enhancement-layer-track-first-without-a-base-layer.mkv",
        );
        let source = Source::open(&path, Some(1)).unwrap();
        assert!(is_a_dolby_vision_enhancement_layer(&source.input, 0));
        assert!(!is_a_dolby_vision_enhancement_layer(&source.input, 1));
    }

    #[test]
    fn a_configuration_that_states_both_layers_on_the_one_track_of_a_file_makes_no_pair() {
        // Version 1.0, profile 7, level 1, a reshaping stream, an enhancement layer, a base
        // layer, the compatibility 6 and no compression, on the one video track of the file.
        let path = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests/fixtures/media/dolby-vision-profile-7-in-one-track.mkv");
        let source = Source::open(&path, None).unwrap();
        let stream = source.input.stream(source.stream).unwrap();
        assert_eq!(
            dolby_vision_configuration(&stream.parameters()).as_deref(),
            Some(&[1, 0, 7, 1, 1, 1, 1, 6, 0][..])
        );
        // SAFETY: the context is valid while `source` lives.
        assert_eq!(unsafe { (*source.input.as_ptr()).nb_stream_groups }, 0);
    }
}
