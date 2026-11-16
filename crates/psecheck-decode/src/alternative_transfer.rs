//! Follows the alternative transfer characteristics messages of an H.264 or HEVC stream, SEI
//! messages of payload type 147 that state a transfer function in place of the one the sequence
//! parameter sets state. HLG broadcasts carry one that says HLG, with sets that say BT.2020.
//!
//! FFmpeg gives the frames the transfer function of the last message its decoder read, to the
//! end of the stream (`h264_init_ps` in `libavcodec/h264_slice.c`,
//! `export_stream_params_from_sei` in `libavcodec/hevc/hevcdec.c`). Its HEVC decoder hands that
//! message from one frame thread to the next. Its H.264 decoder does not
//! (`ff_h264_update_thread_context`), which is why ADR 0197 asks more of H.264.
//!
//! So a frame is read with the transfer function of a message that belongs to it only where the
//! messages state one value and come with every packet of an H.264 stream, or with every picture
//! that starts a coded video sequence of an HEVC stream. Any other stream with such a message gets
//! no verdict. Why:
//! `docs/adr/0197-a-stream-gets-a-verdict-on-its-alternative-transfer-function-only-where-every-part-carries-it.md`.
//! psecheck decodes on one thread (`docs/adr/0200-the-decoder-runs-on-one-thread.md`), which
//! keeps the message of an H.264 stream as the HEVC decoder does; issue 185 is about applying the
//! rule of a coded video sequence to H.264 as well.

use std::fmt;

/// The type of an SEI message that states an alternative transfer function.
const ALTERNATIVE_TRANSFER_CHARACTERISTICS: u32 = 147;
/// The transfer function a message can state that FFmpeg passes over: unspecified.
const UNSPECIFIED: u8 = 2;
/// The highest transfer function FFmpeg names, `AVCOL_TRC_ARIB_STD_B67`. FFmpeg passes over a
/// message with a higher one.
const HIGHEST_NAMED: u8 = 18;

/// Which pictures must come with a message once a stream has one.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Scope {
    /// The pictures of every packet, which ADR 0197 asks of an H.264 stream. Issue 185 is about
    /// asking it only of the pictures that start a coded video sequence, as of HEVC.
    Packet,
    /// Every picture that starts a coded video sequence, and every picture before the first
    /// message.
    Sequence,
}

impl Scope {
    /// What the scope is called, one and several.
    fn names(self) -> (&'static str, &'static str) {
        match self {
            Self::Packet => ("packet", "packets"),
            Self::Sequence => ("coded video sequence", "coded video sequences"),
        }
    }
}

/// Messages of one stream that do not give every frame the transfer function of its own part.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Mixed {
    /// Two messages state different transfer functions.
    Values {
        codec: &'static str,
        scope: Scope,
        first: u8,
        other: u8,
    },
    /// Some parts of the stream have the message and some do not.
    Missing {
        codec: &'static str,
        scope: Scope,
        value: u8,
    },
}

impl fmt::Display for Mixed {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match *self {
            Self::Values {
                codec,
                scope,
                first,
                other,
            } => write!(
                formatter,
                "the alternative transfer characteristics messages of the {codec} stream state \
                 two transfer functions ({first}, then {other}), and FFmpeg can give a frame the \
                 transfer function of another {} than its own",
                scope.names().0
            ),
            Self::Missing {
                codec,
                scope,
                value,
            } => {
                let (one, many) = scope.names();
                write!(
                    formatter,
                    "the {codec} stream has {many} with an alternative transfer characteristics \
                     message (transfer function {value}) and {many} without one, and FFmpeg can \
                     give a frame the transfer function of the message of another {one}"
                )
            }
        }
    }
}

/// The alternative transfer characteristics messages of one stream, against which every picture
/// is held.
#[derive(Debug)]
pub(crate) struct Transfers {
    codec: &'static str,
    scope: Scope,
    /// The transfer function of the first message FFmpeg takes.
    first: Option<u8>,
    /// Whether the decoder configuration has a message, which FFmpeg reads before every frame
    /// thread starts.
    configured: bool,
    /// Whether a message came after the last picture. In the scope of a packet, also whether
    /// the packet's first picture was held already, which covers the rest.
    since_last_picture: bool,
    /// Whether a picture that needed a message came before the first message.
    picture_before_first_message: bool,
    mixed: Option<Mixed>,
}

impl Transfers {
    pub(crate) fn new(codec: &'static str, scope: Scope) -> Self {
        Self {
            codec,
            scope,
            first: None,
            configured: false,
            since_last_picture: false,
            picture_before_first_message: false,
            mixed: None,
        }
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

    /// Starts a packet. In the scope of a packet a message of an earlier packet counts for
    /// nothing.
    pub(crate) fn packet(&mut self) {
        if self.scope == Scope::Packet {
            self.since_last_picture = false;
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
    /// coded video sequence.
    pub(crate) fn picture(&mut self, starts_sequence: bool) {
        let needed = self.scope == Scope::Packet || starts_sequence || self.first.is_none();
        let had = self.since_last_picture || self.configured;
        self.since_last_picture = self.scope == Scope::Packet;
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
                scope: self.scope,
                first,
                other: value,
            });
        }
        if self.picture_before_first_message {
            self.missing();
        }
    }

    fn missing(&mut self) {
        if let (None, Some(value)) = (self.mixed, self.first) {
            self.mixed = Some(Mixed::Missing {
                codec: self.codec,
                scope: self.scope,
                value,
            });
        }
    }
}

/// The transfer functions that the alternative transfer characteristics messages of an SEI unit
/// state, those FFmpeg takes, in their order. The messages are read as FFmpeg reads them, up to
/// one cut short (`ff_h264_sei_decode` in `libavcodec/h264_sei.c`, `ff_hevc_decode_nal_sei` in
/// `libavcodec/hevc/sei.c`).
fn values(payload: &[u8]) -> Vec<u8> {
    /// The last byte of a unit: its stop bit.
    const STOP: u8 = 0x80;
    let mut found = Vec::new();
    let mut rest = payload;
    while rest.len() > 1 || rest.first().is_some_and(|&byte| byte != STOP) {
        let Some((kind, after)) = number(rest) else {
            break;
        };
        let Some((size, after)) = number(after) else {
            break;
        };
        let Some((message, after)) = usize::try_from(size)
            .ok()
            .and_then(|size| after.split_at_checked(size))
        else {
            break;
        };
        if kind == ALTERNATIVE_TRANSFER_CHARACTERISTICS
            && let Some(&value) = message.first()
            && value != UNSPECIFIED
            && value <= HIGHEST_NAMED
        {
            found.push(value);
        }
        rest = after;
    }
    found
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
        check
            .err()
            .map(|mixed| mixed.to_string())
            .unwrap_or_default()
    }

    #[test]
    fn the_messages_ffmpeg_takes_are_read() {
        assert_eq!(values(&hlg()), [18]);
        // Another message first, a type above 255, and the values FFmpeg passes over.
        let other = sei(&[(5, &[1; 17]), (147, &[14])]);
        assert_eq!(values(&other), [14]);
        let long_type = [&[255, 1, 1, 0][..], &hlg()].concat();
        assert_eq!(values(&long_type), [18]);
        assert_eq!(values(&sei(&[(147, &[2]), (147, &[19]), (147, &[])])), []);
        // A message cut short ends the reading.
        assert_eq!(values(&[147, 5, 18]), []);
    }

    #[test]
    fn hevc_needs_the_message_at_every_start_of_a_sequence() {
        let mut transfers = Transfers::new("HEVC", Scope::Sequence);
        for _ in 0..2 {
            transfers.packet();
            transfers.unit(&hlg());
            transfers.picture(true);
            transfers.packet();
            transfers.picture(false);
            assert_eq!(transfers.check(), Ok(()));
        }
        transfers.packet();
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
        let mut transfers = Transfers::new("HEVC", Scope::Sequence);
        transfers.picture(true);
        transfers.picture(false);
        assert_eq!(transfers.check(), Ok(()));
        transfers.unit(&hlg());
        assert_eq!(
            transfers.check(),
            Err(Mixed::Missing {
                codec: "HEVC",
                scope: Scope::Sequence,
                value: 18
            })
        );
        // The same message in a new configuration that a packet brings along.
        let mut transfers = Transfers::new("HEVC", Scope::Sequence);
        transfers.picture(true);
        transfers.configuration_unit(&hlg());
        assert_eq!(
            transfers.check(),
            Err(Mixed::Missing {
                codec: "HEVC",
                scope: Scope::Sequence,
                value: 18
            })
        );
    }

    #[test]
    fn a_message_of_the_configuration_counts_for_every_sequence() {
        let mut transfers = Transfers::new("HEVC", Scope::Sequence);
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
        let mut transfers = Transfers::new("HEVC", Scope::Sequence);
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
                scope: Scope::Sequence,
                value: 18
            })
        );
    }

    #[test]
    fn h264_needs_the_message_in_every_packet() {
        let mut transfers = Transfers::new("H.264", Scope::Packet);
        transfers.packet();
        transfers.unit(&hlg());
        transfers.picture(true);
        // A second picture in the same packet, such as the second field.
        transfers.picture(false);
        transfers.packet();
        transfers.unit(&hlg());
        transfers.picture(false);
        assert_eq!(transfers.check(), Ok(()));
        transfers.packet();
        transfers.picture(false);
        assert!(message(transfers.check()).starts_with(
            "the H.264 stream has packets with an alternative transfer characteristics message"
        ));
    }

    #[test]
    fn a_stream_without_messages_is_read() {
        let mut transfers = Transfers::new("H.264", Scope::Packet);
        for _ in 0..3 {
            transfers.packet();
            transfers.unit(&sei(&[(5, &[0; 16])]));
            transfers.picture(true);
        }
        assert_eq!(transfers.check(), Ok(()));
    }
}
