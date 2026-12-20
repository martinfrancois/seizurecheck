//! FFmpeg's own reading of an H.264 stream, for the differential test of the frame-number reader
//! (`crate::h264::differential`): the frame number of each slice FFmpeg's decoder logs with
//! `debug=pict`, and whether it logs an error, which ends the decoding of a file in seizurecheck.

use std::ptr;

use ffmpeg_next as ffmpeg;
use ffmpeg_sys_next as sys;

use ffmpeg::util::frame::video::Video;
use ffmpeg::{Dictionary, Packet, codec};

use super::log::{self, Sink};
use super::{ERROR_DETECTION, ERROR_DETECTION_OPTION, initialise};

/// What FFmpeg made of a stream.
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct Reading {
    /// The frame number of each slice FFmpeg logged with `debug=pict`, in decoding order, also
    /// after an error, with the packet the slice is in, counted from 0. A slice header FFmpeg
    /// refuses after it read the frame number has no line and so no number here.
    pub(crate) numbers: Vec<(usize, u32)>,
    /// The first error FFmpeg logged or returned, which ends the decoding in seizurecheck.
    pub(crate) error: Option<Failure>,
    /// Each frame-number gap FFmpeg found, as the packet it logged the gap in, counted from 0,
    /// the number it read and the first number it logs for the gap, which is the one before the
    /// gap where the gap is short.
    pub(crate) gaps: Vec<(usize, u32, u32)>,
    /// The packets, counted from 0, in which FFmpeg read the header of a data partition A, a
    /// unit of type 2, which it passes over.
    pub(crate) partitions: Vec<usize>,
}

/// An error of FFmpeg's.
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct Failure {
    /// How many slice headers FFmpeg had logged before it.
    pub(crate) slices_before: usize,
    /// The packet FFmpeg was given last, counted from 0; `None` for an error while it opened.
    pub(crate) packet: Option<usize>,
    pub(crate) message: String,
}

/// Decodes `packets` with FFmpeg's H.264 decoder, which first reads `configuration` as the
/// stream's extradata, on one thread, with the error detection seizurecheck uses.
pub(crate) fn reading<P: AsRef<[u8]>>(configuration: &[u8], packets: &[P]) -> Reading {
    reading_stopping(configuration, packets, None)
}

/// As [`reading`], but stops feeding packets and skips flushing once FFmpeg logs or returns an
/// error with at most `limit` slice headers logged before it.
pub(crate) fn reading_stopping<P: AsRef<[u8]>>(
    configuration: &[u8],
    packets: &[P],
    stop_after_error_at_or_before: Option<usize>,
) -> Reading {
    initialise();
    let sink = Sink::default();
    sink.within(|| {
        let mut parser = TraceParser::default();

        let (opened, lines) = log::traced(|| open_decoder(&sink, configuration));
        parser.absorb(None, lines);
        let mut decoder = match opened {
            Ok(decoder) => decoder,
            Err(returned) => {
                parser.record_error(None, returned);
                let _logged = sink.take();
                return parser.into_reading();
            }
        };
        if parser.should_stop(stop_after_error_at_or_before) {
            drop(decoder);
            let _logged = sink.take();
            return parser.into_reading();
        }

        let mut frame = Video::empty();
        let mut last_packet = None;
        for (index, data) in packets.iter().enumerate() {
            last_packet = Some(index);
            let ((), lines) = log::traced(|| {
                // With one thread, FFmpeg reads all slices before `send_packet` returns.
                if let Err(error) = decoder.send_packet(&Packet::copy(data.as_ref())) {
                    log::trace(true, &format!("send_packet: {error}"));
                }
                drain(&mut decoder, &mut frame);
            });
            parser.absorb(Some(index), lines);
            if parser.should_stop(stop_after_error_at_or_before) {
                drop(decoder);
                let _logged = sink.take();
                return parser.into_reading();
            }
        }

        let ((), lines) = log::traced(|| {
            if let Err(error) = decoder.send_eof() {
                log::trace(true, &format!("send_eof: {error}"));
            }
            drain(&mut decoder, &mut frame);
            drop(decoder);
        });
        parser.absorb(last_packet, lines);
        // The sink holds the same errors; it is emptied so that none counts as a stray.
        let _logged = sink.take();
        parser.into_reading()
    })
}

/// Accumulates slice frame numbers, errors, gaps and data-partition packets from FFmpeg's log.
#[derive(Default)]
struct TraceParser {
    numbers: Vec<(usize, u32)>,
    error: Option<Failure>,
    gaps: Vec<(usize, u32, u32)>,
    partitions: Vec<usize>,
}

impl TraceParser {
    /// What FFmpeg logs for each slice with `debug=pict` (`h264_slice_init` in
    /// `libavcodec/h264_slice.c`), before the frame number.
    const SLICE_LINE: &str = "slice:";
    const FRAME_NUMBER: &str = " frame:";
    /// What FFmpeg logs for each frame a gap leaves out (`h264_field_start` in
    /// `libavcodec/h264_slice.c`): the number it read, then the one before, which it counts up.
    /// FFmpeg shortens a long gap first, so for one the first line need not give the number
    /// before the gap.
    const GAP_LINE: &str = "Frame num gap ";
    /// What FFmpeg logs for the header of a data partition A (`h264_parse_nal_header` in
    /// `libavcodec/h2645_parse.c`), which `decode_nal_units` in `libavcodec/h264dec.c` then passes
    /// over.
    const DATA_PARTITION: &str = "nal_unit_type: 2(";

    fn absorb(&mut self, packet: Option<usize>, lines: Vec<(bool, String)>) {
        for (is_error, line) in lines {
            if is_error {
                self.record_error(packet, line);
            } else if line.starts_with(Self::DATA_PARTITION) {
                let packet = packet.unwrap_or_default();
                if self.partitions.last() != Some(&packet) {
                    self.partitions.push(packet);
                }
            } else if let Some(pair) = line.strip_prefix(Self::GAP_LINE) {
                let mut pair = pair.split(' ').filter_map(|number| number.parse().ok());
                if let (Some(found), Some(before)) = (pair.next(), pair.next())
                    // One line per frame left out, after FFmpeg shortened a long gap: the first
                    // gives the number before a short gap.
                    && self.gaps.last().is_none_or(|&(_, last, _)| last != found)
                {
                    self.gaps.push((packet.unwrap_or_default(), found, before));
                }
            } else if line.starts_with(Self::SLICE_LINE)
                && let Some(number) = line
                    .split_once(Self::FRAME_NUMBER)
                    .and_then(|(_, after)| after.split(' ').next()?.parse().ok())
            {
                self.numbers.push((packet.unwrap_or_default(), number));
            }
        }
    }

    fn record_error(&mut self, packet: Option<usize>, message: String) {
        self.error.get_or_insert(Failure {
            slices_before: self.numbers.len(),
            packet,
            message,
        });
    }

    fn should_stop(&self, limit: Option<usize>) -> bool {
        limit.is_some_and(|limit| {
            self.error
                .as_ref()
                .is_some_and(|failure| failure.slices_before <= limit)
        })
    }

    fn into_reading(self) -> Reading {
        Reading {
            numbers: self.numbers,
            error: self.error,
            gaps: self.gaps,
            partitions: self.partitions,
        }
    }
}

/// Opens FFmpeg's H.264 decoder with `configuration` as extradata and the error detection
/// seizurecheck uses. The caller opens and drops the decoder inside `sink.within`.
fn open_decoder(sink: &Sink, configuration: &[u8]) -> Result<codec::decoder::Video, String> {
    let found = codec::decoder::find(codec::Id::H264).ok_or("no H.264 decoder")?;
    let mut context = codec::context::Context::new_with_codec(found);
    context.set_threading(codec::threading::Config {
        kind: codec::threading::Type::None,
        count: 1,
    });
    // SAFETY: the context is valid and not open yet. The caller keeps `sink` alive until after
    // the returned decoder is dropped. FFmpeg frees `extradata` with the context, and the buffer
    // has the padding FFmpeg reads past its end.
    unsafe {
        let raw = context.as_mut_ptr();
        (*raw).opaque = sink.as_opaque();
        if !configuration.is_empty() {
            let padded = configuration.len() + sys::AV_INPUT_BUFFER_PADDING_SIZE as usize;
            let buffer = sys::av_mallocz(padded).cast::<u8>();
            if buffer.is_null() {
                return Err("no memory for the configuration".to_owned());
            }
            ptr::copy_nonoverlapping(configuration.as_ptr(), buffer, configuration.len());
            (*raw).extradata = buffer;
            (*raw).extradata_size =
                i32::try_from(configuration.len()).map_err(|error| error.to_string())?;
        }
    }
    let mut options = Dictionary::new();
    options.set("debug", "pict");
    options.set(ERROR_DETECTION_OPTION, ERROR_DETECTION);
    context
        .decoder()
        .open_as_with(found, options)
        .and_then(codec::decoder::Opened::video)
        .map_err(|error| error.to_string())
}

/// Takes every frame the decoder holds. An error other than "none yet" and "no more" goes into
/// the trace as an error.
fn drain(decoder: &mut codec::decoder::Video, frame: &mut Video) {
    loop {
        match decoder.receive_frame(frame) {
            Ok(()) => {}
            Err(ffmpeg::Error::Eof) => return,
            Err(ffmpeg::Error::Other { errno }) if errno == ffmpeg::util::error::EAGAIN => return,
            Err(error) => {
                log::trace(true, &format!("receive_frame: {error}"));
                return;
            }
        }
    }
}
