//! Follows the alternative transfer characteristics messages of an H.264 or HEVC stream, SEI
//! messages of payload type 147 that state a transfer function in place of the one the sequence
//! parameter sets state. HLG broadcasts carry one that says HLG, with sets that say BT.2020.
//!
//! FFmpeg gives the frames the transfer function of the last message its decoder read, to the
//! end of the stream (`h264_init_ps` in `libavcodec/h264_slice.c`,
//! `export_stream_params_from_sei` in `libavcodec/hevc/hevcdec.c`). For H.264 that needs one
//! decoder thread: each of FFmpeg's frame threads of H.264 keeps the message of its own packets
//! (`ff_h264_update_thread_context`), and seizurecheck runs no frame threads
//! (`docs/adr/0200-the-decoder-runs-on-one-thread.md`).
//!
//! So a frame is read with the transfer function of a message that belongs to it only where the
//! messages state one value and come with every picture that starts a coded video sequence. A
//! message of an unspecified or unknown transfer function states a value of its own. Any other
//! stream with such a message gets no verdict. Why:
//! `docs/adr/0197-a-stream-gets-a-verdict-on-its-alternative-transfer-function-only-where-every-part-carries-it.md`,
//! as narrowed by
//! `docs/adr/0201-every-coded-video-sequence-carries-the-alternative-transfer-message-and-an-unspecified-one-counts.md`.

use std::fmt;

/// The type of an SEI message that states an alternative transfer function.
const ALTERNATIVE_TRANSFER_CHARACTERISTICS: u32 = 147;
/// Messages of one stream that do not give every frame the transfer function of its own part.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Mixed {
    /// Two messages state different transfer functions.
    Values {
        codec: &'static str,
        first: u8,
        other: u8,
    },
    /// Some coded video sequences of the stream have the message and some do not.
    Missing { codec: &'static str, value: u8 },
    /// Pictures come before the first message, as in a stream cut inside a coded video sequence.
    Before { codec: &'static str, value: u8 },
}

impl fmt::Display for Mixed {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match *self {
            Self::Values {
                codec,
                first,
                other,
            } => write!(
                formatter,
                "the alternative transfer characteristics messages of the {codec} stream state \
                 two transfer functions ({first}, then {other}), and FFmpeg can give a frame the \
                 transfer function of another coded video sequence than its own"
            ),
            Self::Missing { codec, value } => write!(
                formatter,
                "the {codec} stream has coded video sequences with an alternative transfer \
                 characteristics message (transfer function {value}) and coded video sequences \
                 without one, and FFmpeg can give a frame the transfer function of the message of \
                 another coded video sequence"
            ),
            Self::Before { codec, value } => write!(
                formatter,
                "the {codec} stream has pictures before its first alternative transfer \
                 characteristics message (transfer function {value}), and FFmpeg gives them \
                 another transfer function than the pictures after it"
            ),
        }
    }
}

/// The alternative transfer characteristics messages of one stream, against which every picture
/// is held.
#[derive(Debug)]
pub(crate) struct Transfers {
    codec: &'static str,
    /// The transfer function of the first message FFmpeg takes.
    first: Option<u8>,
    /// Whether the decoder configuration has a message, which FFmpeg reads before the pictures
    /// that follow it.
    configured: bool,
    /// Whether a message came after the last picture.
    since_last_picture: bool,
    /// Whether a picture that needed a message came before the first message.
    picture_before_first_message: bool,
    mixed: Option<Mixed>,
}

impl Transfers {
    pub(crate) fn new(codec: &'static str) -> Self {
        Self {
            codec,
            first: None,
            configured: false,
            since_last_picture: false,
            picture_before_first_message: false,
            mixed: None,
        }
    }

    /// Whether any alternative transfer characteristics message has been seen so far.
    pub(crate) fn saw_message(&self) -> bool {
        self.first.is_some()
    }

    /// Whether the first message states HLG over parameter sets whose transfer function,
    /// `stated`, is the BT.2020 curve that a display without HLG shows. H.273 numbers BT.2020 as
    /// 14 and 15 and HLG as 18.
    pub(crate) fn hlg_over_bt2020(&self, stated: Option<u8>) -> bool {
        self.first == Some(18) && matches!(stated, Some(14 | 15))
    }

    /// Starts a decoder configuration. FFmpeg keeps the message of an earlier one in force, so a
    /// sequence after a configuration without the message needs a message of its own.
    pub(crate) fn configuration(&mut self) {
        self.configured = false;
    }

    /// Takes the messages of an SEI unit of the decoder configuration.
    pub(crate) fn configuration_unit(&mut self, payload: &[u8]) {
        for value in values(payload) {
            self.configured = true;
            self.take(value);
        }
    }

    /// Takes the messages of an SEI unit, given without its header and without the bytes that
    /// keep start codes out.
    pub(crate) fn unit(&mut self, payload: &[u8]) {
        for value in values(payload) {
            self.since_last_picture = true;
            self.take(value);
        }
    }

    /// Takes the first slice of a picture. `starts_sequence` says whether the picture starts a
    /// coded video sequence. That picture, and every picture before the first message, needs a
    /// message before it.
    pub(crate) fn picture(&mut self, starts_sequence: bool) {
        let needed = starts_sequence || self.first.is_none();
        let had = self.since_last_picture || self.configured;
        self.since_last_picture = false;
        if !needed || had {
            return;
        }
        if self.first.is_some() {
            self.missing();
        } else {
            self.picture_before_first_message = true;
        }
    }

    /// An error once the messages read so far leave a frame with the transfer function of
    /// another part than its own.
    pub(crate) fn check(&self) -> Result<(), Mixed> {
        self.mixed.map_or(Ok(()), Err)
    }

    /// Takes the value of a message. A message after pictures that needed one, also in a
    /// configuration a packet brings along, leaves those pictures without it.
    fn take(&mut self, value: u8) {
        let first = *self.first.get_or_insert(value);
        if first != value && self.mixed.is_none() {
            self.mixed = Some(Mixed::Values {
                codec: self.codec,
                first,
                other: value,
            });
        }
        if self.picture_before_first_message && self.mixed.is_none() {
            self.mixed = Some(Mixed::Before {
                codec: self.codec,
                value,
            });
        }
    }

    fn missing(&mut self) {
        if let (None, Some(value)) = (self.mixed, self.first) {
            self.mixed = Some(Mixed::Missing {
                codec: self.codec,
                value,
            });
        }
    }
}

/// The transfer functions that the alternative transfer characteristics messages of an SEI unit
/// state, in their order. The messages are read as FFmpeg reads them, up to one cut short
/// (`ff_h264_sei_decode` in `libavcodec/h264_sei.c`, `ff_hevc_decode_nal_sei` in
/// `libavcodec/hevc/sei.c`). A message that leaves the transfer function unspecified, or names
/// one FFmpeg does not know, counts too. FFmpeg keeps it as the last message, and the frames
/// after it do not get what it says. H.264 gives them, at every picture, the transfer function of
/// the sequence parameter set where the set states one, and the one before where it does not
/// (`h264_init_ps` in `libavcodec/h264_slice.c`). HEVC gives them the set's, or unspecified where
/// the set states none, wherever a set comes into use, as at the first picture
/// (`hevc_frame_start` in `libavcodec/hevc/hevcdec.c`), and the one before elsewhere.
fn values(payload: &[u8]) -> Vec<u8> {
    messages(payload)
        .filter(|&(kind, _)| kind == ALTERNATIVE_TRANSFER_CHARACTERISTICS)
        .filter_map(|(_, message)| message.first().copied())
        .collect()
}

/// The messages of an SEI unit's payload, without the bytes that keep start codes out: each
/// with its type and its bytes, up to the stop bit or the first message that does not fit.
pub(crate) fn messages(payload: &[u8]) -> impl Iterator<Item = (u32, &[u8])> {
    /// The last byte of a unit: its stop bit.
    const STOP: u8 = 0x80;
    let mut rest = payload;
    std::iter::from_fn(move || {
        if rest.len() <= 1 && rest.first().is_none_or(|&byte| byte == STOP) {
            return None;
        }
        let (kind, after) = number(rest)?;
        let (size, after) = number(after)?;
        let (message, after) = usize::try_from(size)
            .ok()
            .and_then(|size| after.split_at_checked(size))?;
        rest = after;
        Some((kind, message))
    })
}

/// A payload type or size: bytes of 255 that add up, then the last byte.
fn number(data: &[u8]) -> Option<(u32, &[u8])> {
    let mut sum = 0_u32;
    let mut rest = data;
    loop {
        let (&byte, after) = rest.split_first()?;
        sum = sum.checked_add(u32::from(byte))?;
        rest = after;
        if byte != u8::MAX {
            return Some((sum, rest));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// An SEI unit's payload with one message of each given type and data, and the stop bit.
    fn sei(messages: &[(u8, &[u8])]) -> Vec<u8> {
        let mut payload = Vec::new();
        for (kind, data) in messages {
            payload.push(*kind);
            payload.push(u8::try_from(data.len()).unwrap());
            payload.extend_from_slice(data);
        }
        payload.push(0x80);
        payload
    }

    /// A message that says HLG.
    fn hlg() -> Vec<u8> {
        sei(&[(147, &[18])])
    }

    fn message(check: Result<(), Mixed>) -> String {
        check.err().map_or_default(|mixed| mixed.to_string())
    }

    #[test]
    fn the_messages_ffmpeg_keeps_are_read() {
        assert_eq!(values(&hlg()), [18]);
        // Another message first, a type above 255, unspecified, one FFmpeg has no name for, and an
        // empty one, which FFmpeg does not keep.
        let other = sei(&[(5, &[1; 17]), (147, &[14])]);
        assert_eq!(values(&other), [14]);
        let long_type = [&[255, 1, 1, 0][..], &hlg()].concat();
        assert_eq!(values(&long_type), [18]);
        assert_eq!(
            values(&sei(&[(147, &[2]), (147, &[19]), (147, &[])])),
            [2, 19]
        );
        // A message cut short ends the reading.
        assert_eq!(values(&[147, 5, 18]), []);
    }

    #[test]
    fn the_message_is_needed_at_every_start_of_a_sequence() {
        let mut transfers = Transfers::new("HEVC");
        for _ in 0..2 {
            transfers.unit(&hlg());
            transfers.picture(true);
            transfers.picture(false);
            assert_eq!(transfers.check(), Ok(()));
        }
        transfers.picture(true);
        assert_eq!(
            message(transfers.check()),
            "the HEVC stream has coded video sequences with an alternative transfer \
             characteristics message (transfer function 18) and coded video sequences without \
             one, and FFmpeg can give a frame the transfer function of the message of another \
             coded video sequence"
        );
    }

    #[test]
    fn pictures_before_the_first_message_are_refused() {
        let mut transfers = Transfers::new("HEVC");
        transfers.picture(true);
        transfers.picture(false);
        assert_eq!(transfers.check(), Ok(()));
        transfers.unit(&hlg());
        assert_eq!(
            transfers.check(),
            Err(Mixed::Before {
                codec: "HEVC",
                value: 18
            })
        );
        // The same message in a new configuration that a packet brings along.
        let mut transfers = Transfers::new("HEVC");
        transfers.picture(true);
        transfers.configuration_unit(&hlg());
        assert_eq!(
            transfers.check(),
            Err(Mixed::Before {
                codec: "HEVC",
                value: 18
            })
        );
    }

    #[test]
    fn a_message_of_the_configuration_counts_for_every_sequence() {
        let mut transfers = Transfers::new("HEVC");
        transfers.configuration_unit(&hlg());
        transfers.picture(true);
        transfers.picture(true);
        assert_eq!(transfers.check(), Ok(()));
        transfers.unit(&sei(&[(147, &[14])]));
        assert_eq!(
            message(transfers.check()),
            "the alternative transfer characteristics messages of the HEVC stream state two \
             transfer functions (18, then 14), and FFmpeg can give a frame the transfer \
             function of another coded video sequence than its own"
        );
    }

    #[test]
    fn a_new_configuration_without_the_message_needs_it_in_the_sequences_after_it() {
        let mut transfers = Transfers::new("HEVC");
        transfers.configuration();
        transfers.configuration_unit(&hlg());
        transfers.picture(true);
        transfers.configuration();
        transfers.picture(false);
        assert_eq!(transfers.check(), Ok(()));
        transfers.picture(true);
        assert_eq!(
            transfers.check(),
            Err(Mixed::Missing {
                codec: "HEVC",
                value: 18
            })
        );
    }

    #[test]
    fn a_stream_without_messages_is_read() {
        let mut transfers = Transfers::new("H.264");
        for _ in 0..3 {
            transfers.unit(&sei(&[(5, &[0; 16])]));
            transfers.picture(true);
        }
        assert_eq!(transfers.check(), Ok(()));
    }
}
