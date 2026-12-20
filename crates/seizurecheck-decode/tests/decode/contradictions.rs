//! Lengths and names that contradict the file, and features FFmpeg does not implement. FFmpeg
//! reads past each of them without an error, so seizurecheck refuses the file with the reason and
//! the byte where it is. Why:
//! `docs/adr/0319-lengths-and-names-that-contradict-the-file-are-refused.md`.
//!
//! The AVI copies come from `unstated-length-written-to-a-pipe.avi`, three Motion JPEG pictures
//! in chunks at bytes 1248, 1576 and 1880; the MXF copies that end early from
//! `mpeg2-written-to-a-pipe.mxf`, whose picture items start at bytes 6144, 7168 and 8192. FFmpeg
//! gives the position of an AVI chunk's data, 8 bytes after its start, and of an MXF item's key.
//! Each count is of the frames before the refusal, and the error names the frame after them;
//! FFmpeg's MPEG-2 decoder holds the last picture it was sent until the next one, so an MXF file
//! counts one picture fewer than it read.

use seizurecheck_decode::DecodeError;

use crate::{decoded, error_of};

/// Decodes each file and checks that it is refused as damaged, after the frames given, with the
/// whole error given.
fn assert_damaged(files: &[(&str, usize, &str)]) {
    for &(name, frames, expected) in files {
        let (decoded, error) = error_of(name);
        assert!(
            matches!(error, DecodeError::Damaged { .. }),
            "{name}: {error:?}"
        );
        assert_eq!(
            (decoded, error.to_string().as_str()),
            (frames, expected),
            "{name}"
        );
    }
}

#[test]
fn an_avi_chunk_or_list_that_contradicts_the_file_is_damage_where_it_is() {
    assert_damaged(&[
        (
            "damaged-chunk-named-for-no-stream.avi",
            2,
            "the file is damaged at frame 3, at or shortly before the packet at byte 1888: the \
             AVI chunk at byte 1576 is named \"0Xdc\", which names no stream of the file",
        ),
        // The third chunk starts 8 bytes later, after the header of the JUNK chunk.
        (
            "damaged-junk-chunk-holding-a-picture.avi",
            2,
            "the file is damaged at frame 3, at or shortly before the packet at byte 1896: the \
             JUNK chunk at byte 1576 holds a chunk of stream 0 at byte 1584",
        ),
        (
            "damaged-junk-chunk-reaching-past-the-end.avi",
            1,
            "the file is damaged at frame 2, at or shortly before the packet at byte 1256: the \
             file ends inside the AVI chunk at byte 1576, which states 1000000 bytes and has 606",
        ),
        // FFmpeg marks the packet it reads from the cut chunk as corrupt.
        (
            "damaged-cut-inside-a-packet.avi",
            2,
            "the file is damaged at frame 3, at or shortly before the packet at byte 1888: the \
             file ends inside the AVI chunk at byte 1880, which states 301 bytes and has 150",
        ),
        (
            "damaged-cut-inside-a-chunk-header.avi",
            2,
            "the file is damaged at frame 3, at or shortly before the packet at byte 1584: the \
             file ends inside the header of the AVI chunk at byte 1880, after 3 of its 8 bytes",
        ),
        // The list starts at byte 1236 and its data at 1244; the file has 2190 bytes. The
        // second gives the list 736 bytes, to byte 1980.
        (
            "damaged-list-movi-reaching-past-the-end.avi",
            3,
            "the file is damaged at frame 4, at or shortly before the packet at byte 1888: the \
             file ends inside the AVI list movi at byte 1236, which states 2000 bytes and has 946",
        ),
        (
            "damaged-chunk-reaching-past-the-list-movi.avi",
            3,
            "the file is damaged at frame 4, at or shortly before the packet at byte 1888: the \
             AVI chunk at byte 1880 states 301 bytes, which reach past the end of the list at byte \
             1236, which states 736 bytes",
        ),
        // The second chunk renamed `00wb` inside a JUNK chunk at byte 1576.
        (
            "damaged-junk-chunk-holding-a-chunk-named-as-audio.avi",
            2,
            "the file is damaged at frame 3, at or shortly before the packet at byte 1896: the \
             JUNK chunk at byte 1576 holds a chunk of stream 0 at byte 1584",
        ),
        // The second chunk renamed `00pc`, a change of palette, inside a JUNK chunk at byte 1576.
        (
            "damaged-junk-chunk-holding-a-palette-change.avi",
            2,
            "the file is damaged at frame 3, at or shortly before the packet at byte 1896: the \
             JUNK chunk at byte 1576 holds a chunk of stream 0 at byte 1584",
        ),
        // A list of 12 bytes of header and type at byte 1576, and one at byte 1880, which move
        // the data of the third chunk to byte 1900.
        (
            "damaged-chunk-reaching-past-its-list-rec.avi",
            3,
            "the file is damaged at frame 4, at or shortly before the packet at byte 1900: the \
             AVI chunk at byte 1588 states 295 bytes, which reach past the end of the list at byte \
             1576, which states 207 bytes",
        ),
        (
            "damaged-list-shorter-than-its-type.avi",
            3,
            "the file is damaged at frame 4, at or shortly before the packet at byte 1900: the \
             AVI list at byte 1880 states 2 bytes, fewer than the 4 of its type",
        ),
        // A part `AVIX` of 3 bytes at byte 1880 moves the data of the third chunk to byte 1900.
        (
            "damaged-avix-part-shorter-than-its-type.avi",
            3,
            "the file is damaged at frame 4, at or shortly before the packet at byte 1900: the \
             AVI list at byte 1880 states 3 bytes, fewer than the 4 of its type",
        ),
        // 17 lists of 12 bytes of header and type from byte 1880, the 17th at byte 2072, move the
        // data of the third chunk to byte 2092.
        (
            "damaged-list-inside-16-others.avi",
            3,
            "the file is damaged at frame 4, at or shortly before the packet at byte 2092: the \
             AVI list at byte 2072 lies inside 16 lists inside the list movi, and seizurecheck \
             follows lists only 16 deep",
        ),
    ]);
}

#[test]
fn an_mxf_item_that_contradicts_the_file_is_damage_where_it_is() {
    assert_damaged(&[
        // FFmpeg marks the packet it reads from the cut item as corrupt.
        (
            "damaged-cut-inside-a-packet.mxf",
            1,
            "the file is damaged at frame 2, at or shortly before the packet at byte 8192: the \
             file ends inside the MXF item at byte 8192, which states 223 bytes and has 111",
        ),
        (
            "damaged-cut-inside-a-key.mxf",
            1,
            "the file is damaged at frame 2, at or shortly before the packet at byte 7168: the \
             file ends inside the header of the MXF item at byte 8192, after 7 bytes of its key \
             and length",
        ),
        // The fill item after the third of 48 pictures; the footer the header states is there.
        (
            "damaged-fill-item-reaching-past-the-end.mxf",
            2,
            "the file is damaged at frame 3, at or shortly before the packet at byte 8192: the \
             file ends inside the MXF item at byte 8430, which states 1048576 bytes and has 47927",
        ),
        // The fill item after the third picture item, which ends at byte 8435.
        (
            "damaged-fill-item-with-the-length-byte-80.mxf",
            2,
            "the file is damaged at frame 3, at or shortly before the packet at byte 8192: the \
             MXF item at byte 8435 gives no length, only the byte 0x80, which FFmpeg reads as 0",
        ),
        (
            "damaged-fill-item-with-the-length-byte-89.mxf",
            2,
            "the file is damaged at frame 3, at or shortly before the packet at byte 8192: the \
             MXF item at byte 8435 gives its length in 9 bytes, and FFmpeg reads at most 8",
        ),
    ]);
}

#[test]
fn a_corrupt_packet_says_the_file_ends_inside_its_chunk_before_an_earlier_finding() {
    // The chunk named for no stream at byte 1576 comes first in the file, and FFmpeg marks the
    // packet of the cut third chunk as corrupt before the reading ends.
    let (decoded, error) =
        error_of("damaged-chunk-named-for-no-stream-and-cut-inside-a-packet.avi");
    assert!(matches!(error, DecodeError::Damaged { .. }), "{error:?}");
    assert_eq!(
        (decoded, error.to_string().as_str()),
        (
            1,
            "the file is damaged at frame 2, at or shortly before the packet at byte 1888: the \
             file ends inside the AVI chunk at byte 1880, which states 301 bytes and has 150"
        )
    );
}

#[test]
fn a_feature_the_decoder_does_not_implement_is_damage() {
    // The four frames before the sample with the data partition, which starts at byte 2076.
    let (decoded, error) = error_of("damaged-missing-frame-after-a-data-partition.mp4");
    assert!(matches!(error, DecodeError::Damaged { .. }), "{error:?}");
    assert_eq!(
        (decoded, error.to_string().as_str()),
        (
            4,
            "the file is damaged at frame 5, at or shortly before the packet at byte 2076: \
             the decoder does not support the way this H.264 picture is split. h264: data \
             partitioning is not implemented"
        )
    );
}

#[test]
fn a_gif_behind_other_bytes_is_refused_at_its_signature() {
    // Its last frame starts at byte 989, 10 bytes after where it starts in `gif-transparent.gif`.
    let (decoded, error) = error_of("damaged-gif-behind-an-id3-tag.gif");
    assert!(matches!(error, DecodeError::Damaged { .. }), "{error:?}");
    assert_eq!(
        (decoded, error.to_string().as_str()),
        (
            3,
            "the file is damaged at frame 4, at or shortly before the packet at byte 989: the GIF \
             signature is at byte 10, not at the start of the file, and Chromium does not show \
             such a file"
        )
    );
}

#[test]
fn files_written_to_a_pipe_keep_every_frame() {
    for (name, frames) in [
        ("unstated-length-written-to-a-pipe.avi", 3),
        ("mpeg2-written-to-a-pipe.mxf", 3),
    ] {
        assert_eq!(decoded(name).0.len(), frames, "{name}");
    }
}
