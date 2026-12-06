---
status: accepted
date: 2026-11-17
decision-makers: ["orchestrating and implementing coding agents, under the owner's autonomy rule of 2026-11-13; the owner has yet to confirm it"]
consulted: []
informed: [martinfrancois, Future maintainers and coding agents working on this repository]
---

# An ASF file whose packets hold more frames than FFmpeg reads gets no verdict

Narrowed by [ADR 0243](0243-count-coded-pictures-in-asf-media-objects.md), which counts supported coded-picture layouts of the four excluded codecs.

## Context and Problem Statement

GStreamer 1.28.3's `asfmux` wrote an ASF file of 50 WMV2 frames, and FFmpeg's ASF reader handed
on 41 of them without logging anything. seizurecheck analysed the 41 and passed the file
([issue 220](https://github.com/martinfrancois/seizurecheck/issues/220)). A pass that leaves out
frames is the worst kind of wrong answer: the frames left out may be the ones that flash.

The cause is how the two read a data packet that is shorter than the fixed packet size. Every
ASF data packet has the size the File Properties Object states, 4,800 bytes here. The last packet
of the file holds 2,988 bytes of payloads and 1,812 bytes of padding:

* `asfmux` writes the packet length as the packet size less the padding, and the padding as the
  rest
  ([`gst_asf_mux_flush_payloads`](https://gitlab.freedesktop.org/gstreamer/gstreamer/-/blob/1.28.3/subprojects/gst-plugins-bad/gst/asfmux/gstasfmux.c#L1629-L1647)):
  2,988 and 1,812.
* FFmpeg's reader (`asf_get_packet` in
  [`libavformat/asfdec_f.c`](https://github.com/FFmpeg/FFmpeg/blob/n9.0.2/libavformat/asfdec_f.c#L996-L999),
  FFmpeg 9.0.2) takes the padding as part of the packet length, and the gap to the packet size as
  more padding. It reads 2,988 − 1,812 − 13 = 1,163 bytes of payloads and skips the rest of the
  packet, with the 9 frames in it, without an error. VLC's reader adds the gap to the padding
  the same way
  ([`DemuxASFPacket`](https://code.videolan.org/videolan/vlc/-/blob/3.0.21/modules/demux/asf/asfpacket.c#L467-L471)).
* GStreamer's own reader, `asfdemux`, subtracts the stated padding from the packet size and
  reads all 50 frames
  ([`gst_asf_demux_parse_packet`](https://gitlab.freedesktop.org/gstreamer/gstreamer/-/blob/1.28.3/subprojects/gst-plugins-ugly/gst/asfdemux/asfpacket.c#L721-L743)).

On other files of `asfmux` the same reading makes FFmpeg log an error, such as an invalid
padding size, and seizurecheck refuses them as damaged
([ADR 0080](0080-an-error-in-ffmpegs-log-ends-the-decoding.md)). In a trial of 35 `asfmux` files
of 3 to 50 frames in packets of 300 to 4,800 bytes, FFmpeg read 6 files whole, logged an error on
21, and read fewer frames than the file holds without an error on 8.

`asfmux` has left the padding out of the packet length since
[GNOME bug 607555](https://bugzilla.gnome.org/show_bug.cgi?id=607555) of 2010, so that Windows
Media Player would play its files streamed over MMSH. A search of GStreamer's issues for `asfmux`
found no report that FFmpeg or VLC read its files short.

FFmpeg has a second ASF reader, `asf_o` (`libavformat/asfdec_o.c`). FFmpeg 8.1.3's
`ffprobe -f asf_o` refused every file of the trial with "Invalid data found when processing
input", an ASF file of 50 frames from FFmpeg's own writer included. FFmpeg 9.0.2, which seizurecheck
links, was not tried.

What should seizurecheck do with an ASF file whose frames FFmpeg does not all read?

## Decision Drivers

* A verdict must cover every frame of the file
  ([ADR 0222](0222-a-container-that-states-its-length-refuses-a-file-that-falls-short-of-it.md)).
* The check must not depend on knowing every way a writer and FFmpeg's reader can disagree.
* An ASF file FFmpeg reads whole must keep its verdict.

## Considered Options

* Count the frames the data packets hold, and give no verdict where FFmpeg reads fewer
* Read the data packets as `asfmux` writes them and hand FFmpeg the frames it skips
* Take FFmpeg's `asf_o` reader

## Decision Outcome

Chosen option: "Count the frames the data packets hold, and give no verdict where FFmpeg reads
fewer", because it finds every frame FFmpeg leaves out, whatever the cause, without seizurecheck
reading the frames itself.

* seizurecheck reads the whole data packets of an ASF file whose packets all have one size, as
  [ADR 0222](0222-a-container-that-states-its-length-refuses-a-file-that-falls-short-of-it.md)
  already does for their count. In each packet it reads the payloads by the payload headers the
  packet states, as many as it states, and counts each payload of the video stream that ends a
  media object, where its offset and length reach the size of the object, and each media object
  in a payload of compressed objects. A media object of a video stream is one frame, and
  FFmpeg's reader hands on one packet for each whose end it reads. The video stream is the one
  FFmpeg picks; FFmpeg numbers it as the file does.
* Where a packet holds several payloads, each runs for the length it states, whatever packet
  length and padding the packet states, so that a payload FFmpeg leaves out counts too. A single
  payload runs to the packet length less the padding, as FFmpeg reads it, so that the count never
  takes more of such a packet than FFmpeg does.
* For H.264, HEVC, MPEG-4 Part 2 and MPEG-2 video, FFmpeg's reader hands on no packet for each
  object: it runs a parser on the first three and on MPEG-2 video with the code `DVR `
  (`asf_read_stream_properties`), which joins an object without a picture, such as one of
  parameter sets alone, to the next, and it drops an MPEG-2 object of zeros, whatever its code
  (`asf_parse_packet`). seizurecheck counts no frames of these codecs, so an ASF file
  of them that FFmpeg reads short is not found.
* The packets run to the end of the Data Object, or of the file where the file is written as it
  was sent or the Data Object states a size under 100 bytes, as `asfmux` and FFmpeg's writer do
  on a pipe. FFmpeg reads such a size as none; the count of
  [ADR 0222](0222-a-container-that-states-its-length-refuses-a-file-that-falls-short-of-it.md)
  reads it the same way. A frame cut off with the file ends in no whole packet and does not
  count, as FFmpeg hands on none. Nor does the end of a frame whose start the file does not
  hold, as in a recording that starts in a frame: FFmpeg skips a payload that does not start a
  frame where none of its stream is under way (`asf_parse_packet`).
* Once FFmpeg has read the last packet, a file whose packets hold more frames of the video than
  FFmpeg handed on gets no verdict: "seizurecheck does not read" the file, with both counts. A file
  that is also short of what its header states is refused as damaged first, as before.
* Where seizurecheck cannot follow a packet, such as one whose fields run past its end or a payload
  that states no size of its object, the file gets no count and FFmpeg's reading stands, as
  before.

### Consequences

* Good, because a file from `asfmux` that FFmpeg reads short gets no verdict in place of a pass on
  part of it, and so does any other ASF file whose frames FFmpeg leaves out without an error.
* Good, because the count needs no knowledge of why FFmpeg leaves a frame out.
* Bad, because such a file gets no verdict at all, where a reader of its packets could analyse it
  whole.
* Bad, because seizurecheck reads every data packet of an ASF file once more, a pass over the file
  that takes little time against the decoding.
* Bad, because an ASF file of H.264, HEVC, MPEG-4 Part 2 or MPEG-2 video that FFmpeg reads short
  still gets a verdict. `asfmux` writes Windows Media video, which the count covers.
* Neutral, because a file whose packets have no one size, which ASF does not allow, gets no count.

### Confirmation

The unit tests in `crates/seizurecheck-decode/src/asf.rs` count the payloads that end an object,
compressed payloads, single payloads to their padding, and give no count for a packet whose
payload runs past its end or states no size of its object. They take the packets to the end of
the file where FFmpeg reads no data size, and leave out an object cut off with the file and the
end of an object whose start the file does not hold. A unit test in
`crates/seizurecheck-decode/src/ffi/mod.rs` leaves out the codecs FFmpeg parses.

In `crates/seizurecheck-decode/tests/decode/asf_frames.rs`, the test
`an_asf_file_whose_packets_hold_more_frames_than_ffmpeg_reads_is_not_read` decodes the fixture
`asfmux-packet-length-without-its-padding.asf`, three frames that `generate.sh` writes with
`asfmux` in packets of 1,000 bytes, of which FFmpeg reads 2: the decoder yields 2 frames and
ends with the reason that names 3 and 2. The test
`a_file_written_to_a_pipe_and_cut_in_a_frame_is_read` decodes
`written-to-a-pipe-and-cut-in-the-second-frame.asf`, which FFmpeg wrote to a pipe and which is
cut in its second frame, to its first frame without an error. Every other ASF fixture decodes to
its pinned digest.

Run by hand, seizurecheck gave no verdict on the 50-frame file of issue 220, nor on its packets under
the header `asfmux` writes to a pipe. It decoded whole a sound H.264 ASF file whose parameter
sets are a media object of their own, and files of FFmpeg's writer written to a pipe and cut at
a packet boundary or started inside a frame. None of these files is in the repository.

## Pros and Cons of the Options

### Count the frames the data packets hold, and give no verdict where FFmpeg reads fewer

seizurecheck counts the media objects of the video stream in the data packets and compares the count
with the packets FFmpeg hands on.

* Good, because it catches every frame FFmpeg leaves out.
* Bad, because a file that holds all its frames gets no verdict, though a reader of its packets
  could analyse them.

### Read the data packets as `asfmux` writes them and hand FFmpeg the frames it skips

seizurecheck would read the frames FFmpeg skips from the packets and hand them to the decoder.

* Good, because the file would get a verdict on all its frames.
* Bad, because seizurecheck would demux ASF itself next to FFmpeg, for one writer's reading of the
  packet length that FFmpeg and VLC read the other way.

### Take FFmpeg's `asf_o` reader

seizurecheck would open ASF files with FFmpeg's second reader.

* Good, because it would need no code of seizurecheck's own if it read the files.
* Bad, because `asf_o` read no frame of any file of the trial, FFmpeg's own included.

## More Information

The trial files and scripts were made with Alpine 3.24's FFmpeg 8.1.3 and GStreamer 1.28.3. The
ASF specification is not quoted here, because its text could not be fetched for this record;
FFmpeg's and VLC's readers agree on the reading seizurecheck counts against.
