//! What of a packet of JPEG 2000 video FFmpeg's decoder leaves out.
//!
//! The decoder reads one code stream of a packet (`jpeg2000_decode_frame` in
//! `libavcodec/jpeg2000dec.c`). An interlaced track can hold the two fields of a frame as two code
//! streams in one packet, and the decoder then returns the first field as the whole picture, with no
//! message. Why:
//! `docs/adr/0483-jpeg-2000-with-a-picture-for-each-field-is-refused.md`.

/// The marker that ends a code stream. No byte pair of coded data has this value (Rec. ITU-T T.800,
/// Annex A.1 and B.10.1). A length in a header can have it by chance, and refuses a whole picture
/// only where [`START`] follows by chance too.
const END: [u8; 2] = [0xff, 0xd9];
/// The marker that starts a code stream, and the marker of the image size, which follows it at once
/// (Annex A.3). Coded data can hold these four bytes by chance.
const START: [u8; 4] = [0xff, 0x4f, 0xff, 0x51];
/// The bytes from the start of a code stream to the number of components in the image size (Annex
/// A.5.1), which the two fields of a frame share.
const HEAD: usize = 42;

/// Whether a packet holds another code stream than the first: one that starts after an end marker,
/// or one with the image size of the first, where the first lacks its end marker.
pub(crate) fn holds_two_pictures(packet: &[u8]) -> bool {
    let mut starts = packet
        .windows(START.len())
        .enumerate()
        .filter_map(|(at, markers)| (markers == START).then_some(at));
    let Some(first) = starts.next() else {
        return false;
    };
    let end = packet[first..]
        .windows(END.len())
        .position(|pair| pair == END)
        .map(|end| first + end);
    let head = |at: usize| packet.get(at..at + HEAD);
    starts.any(|at| {
        end.is_some_and(|end| end < at) || head(at).is_some_and(|other| Some(other) == head(first))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A code stream with an image size of this width, without its end marker.
    fn open_stream(width: u8) -> Vec<u8> {
        let mut stream = START.to_vec();
        stream.extend([0, 47, 0, 0, 0, 0, 0, width]);
        stream.extend([0; HEAD - 12]);
        stream.extend([7; 9]);
        stream
    }

    #[test]
    fn a_second_code_stream_is_found_behind_the_end_of_the_first() {
        let one = &[open_stream(64), END.to_vec()].concat()[..];
        assert!(!holds_two_pictures(one));
        assert!(holds_two_pictures(&[one, one].concat()));
        // As a second box of a JP2 file, and after filling bytes.
        assert!(holds_two_pictures(&[one, b"\0\0\0\x12jp2c", one].concat()));
        assert!(holds_two_pictures(&[one, &[0; 9], one].concat()));
        assert!(holds_two_pictures(&[one, &open_stream(32)].concat()));
        // Filling bytes alone, and a start cut short.
        assert!(!holds_two_pictures(&[one, &[0; 9]].concat()));
        assert!(!holds_two_pictures(&[one, &one[..3]].concat()));
        assert!(!holds_two_pictures(&[]));
    }

    #[test]
    fn without_the_end_marker_the_second_code_stream_has_the_size_of_the_first() {
        let first = &open_stream(64)[..];
        assert!(!holds_two_pictures(first));
        assert!(holds_two_pictures(&[first, first].concat()));
        // Four bytes of coded data that look like a start.
        assert!(!holds_two_pictures(&[first, &open_stream(32)].concat()));
        assert!(!holds_two_pictures(
            &[first, &START, &[7; 50], &END].concat()
        ));
        assert!(!holds_two_pictures(&[first, &START].concat()));
    }
}
