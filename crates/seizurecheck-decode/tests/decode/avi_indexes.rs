//! The indexes of an AVI file: a reader that goes by them must take the chunks of the video that
//! FFmpeg takes. The files that keep their frames are in `lossless.rs`.

use seizurecheck_decode::DecodeError;

use crate::error_of;

#[test]
fn an_avi_file_whose_readers_take_other_chunks_of_the_video_than_ffmpeg_is_not_read() {
    let two_indexes = "an AVI file whose two indexes, idx1 and the OpenDML index, list different \
                       chunks of the video, so readers that go by one or the other show \
                       different pictures";
    let stored_order = "an AVI file that stores other chunks of the video than its index lists, \
                        or in another order, so a reader that reads the chunks in the order they \
                        are stored, as from a pipe, and one that goes by the index show different \
                        pictures";
    let unknown_chunk = "an AVI file with a chunk among its stored chunks that seizurecheck does not \
                         know, in which a reader that reads the chunks in the order they are \
                         stored, as from a pipe, can find other chunks of the video";
    let lengths = "an AVI file whose index gives a chunk of the video another length than the \
                   chunk stores, so a reader that goes by the index shows other pictures";
    let ffmpeg_and_vlc = "an AVI file whose index lists other chunks of the video as FFmpeg reads \
                          it than as VLC reads it, so the two show different pictures";
    let stream_numbers = "an AVI file with a stream before the video that VLC leaves out, so VLC \
                          takes other chunks for the video than FFmpeg";
    let none_listed = "an AVI file whose index lists chunks of other streams and none of the \
                       video, so a reader that goes by the index and one that reads the chunks in \
                       the order they are stored show different pictures";
    let stored_after = "an AVI file that stores chunks of the video after the last one its index \
                        lists, so a reader that stops where the index ends and one that reads on \
                        show different pictures";
    for (name, expected, frames) in [
        // FFmpeg reads the fifth chunk from the stored chunks, and a reader that goes by idx1
        // leaves it out.
        (
            "raw-in-avi-leaving-a-chunk-out-of-its-index.avi",
            stored_order,
            0,
        ),
        // FFmpeg reads the file by its index and shows the fifth chunk before the fourth, and a
        // reader that reads the chunks in the order they are stored shows them in that order.
        (
            "raw-in-avi-read-by-its-index-listing-two-chunks-in-another-order.avi",
            stored_order,
            0,
        ),
        // A reader that reads the chunks in the order they are stored searches the chunk of an
        // unknown name byte by byte.
        (
            "raw-in-avi-read-by-its-index-storing-a-chunk-of-an-unknown-name.avi",
            unknown_chunk,
            0,
        ),
        // The same with a chunk named as one of stream 99, which the file does not have.
        (
            "raw-in-avi-read-by-its-index-storing-a-chunk-of-a-stream-it-does-not-have.avi",
            unknown_chunk,
            0,
        ),
        // FFmpeg goes by the OpenDML index, and a reader of idx1 shows the seventh frame in
        // place of the fifth, or leaves the fifth out.
        (
            "raw-in-avi-whose-idx1-lists-another-chunk-than-its-opendml-index.avi",
            two_indexes,
            0,
        ),
        (
            "raw-in-avi-whose-idx1-leaves-out-a-chunk-its-opendml-index-lists.avi",
            two_indexes,
            0,
        ),
        // A reader that goes by the index reads the sixth chunk with the fifth.
        (
            "raw-in-avi-whose-index-gives-a-chunk-another-length.avi",
            lengths,
            0,
        ),
        // VLC shows the fourth chunk twice, and FFmpeg's index lists it once.
        (
            "raw-in-avi-whose-index-lists-a-chunk-twice-in-a-row.avi",
            ffmpeg_and_vlc,
            0,
        ),
        // FFmpeg reads the file by its index and stops after the ninth chunk, and VLC reads on
        // and shows the copy of the first chunk stored after idx1.
        (
            "raw-in-avi-read-by-its-index-storing-a-chunk-after-it.avi",
            stored_after,
            0,
        ),
        // VLC leaves out the audio, whose scale is greater than its rate, and takes the video,
        // the second stream, for its first, so it reads the chunks 00wb of the audio for it.
        (
            "raw-in-avi-after-audio-that-vlc-leaves-out.avi",
            stream_numbers,
            0,
        ),
        // VLC goes by idx1, which lists the audio alone, and FFmpeg reads the stored chunks.
        (
            "raw-in-avi-after-audio-whose-idx1-lists-the-audio-alone.avi",
            none_listed,
            0,
        ),
        // FFmpeg lines the first entry up with the first chunk and reads chunks 1 to 8 of the
        // file, and VLC counts the offsets from the tag `movi` and reads chunks 2 to 9.
        (
            "raw-in-avi-whose-idx1-starts-at-its-second-chunk.avi",
            ffmpeg_and_vlc,
            0,
        ),
    ] {
        let (decoded, error) = error_of(name);
        let DecodeError::NotRead { reason, .. } = error else {
            panic!("{name} is not refused as unread: {error}");
        };
        assert_eq!(reason, expected, "{name}");
        assert_eq!(decoded, frames, "{name}");
    }
}

#[test]
fn an_avi_file_with_a_chunk_longer_than_its_riff_size_is_not_read() {
    let riff_size = "an AVI file in which FFmpeg can take a chunk from the file that it searches \
                     for other chunks of the video from a pipe, a chunk longer than the size the \
                     RIFF header gives";
    for name in [
        // From a pipe, FFmpeg searches each chunk of the video, a byte longer than the size the
        // header RIFF gives and its 8 bytes, for other chunks.
        "raw-in-avi-without-an-index-whose-riff-size-is-a-chunk-less-9-bytes.avi",
        // From a pipe, FFmpeg searches the fifth chunk and finds the sixth inside it.
        "raw-in-avi-without-an-index-whose-fifth-chunk-holds-the-sixth.avi",
    ] {
        let (decoded, error) = error_of(name);
        let DecodeError::NotRead { reason, .. } = error else {
            panic!("{name} is not refused as unread: {error}");
        };
        assert_eq!(reason, riff_size, "{name}");
        assert_eq!(decoded, 0, "{name}");
    }
}
