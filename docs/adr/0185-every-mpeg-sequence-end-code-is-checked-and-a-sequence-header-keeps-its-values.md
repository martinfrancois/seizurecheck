---
status: accepted
date: 2026-11-15
decision-makers: ["implementing coding agent, under martinfrancois's autonomy rule of 2026-11-13; he has yet to confirm it"]
consulted: []
informed: [martinfrancois, Future maintainers and coding agents working on this repository]
---

# Every MPEG sequence end code is checked, and a sequence header keeps its values

Narrowed by
[ADR 0186](0186-mpeg-video-gets-a-verdict-only-inside-a-set-seizurecheck-reads-itself.md),
which replaces the refusals of this record with a set of streams seizurecheck reads itself, in
`Syntax` in `crates/seizurecheck-decode/src/mpeg_video.rs`, where a code FFmpeg reads past is refused
at the end of the stream too, a repeated sequence header keeps its display extension, every
packet holds one whole picture, and the decoder configuration holds one sequence header.

## Context and Problem Statement

[ADR 0174](0174-a-sequence-end-code-after-the-last-slice-of-a-picture-is-left-out.md) checks a
sequence end code `00 00 01 B7` only where it ends a packet right after the last slice of a
picture, which is where FFmpeg's parser puts it. seizurecheck did not see any other code:

* after user data or a `sequence_error_code` at the end of a picture;
* at the start of a packet, or alone in a packet of 4 bytes, as a Matroska file can store it;
* with bytes after it in the same packet.

FFmpeg reads past such a code. It takes the next sequence header as a repeat of the one before
and keeps settings that the new sequence does not set again: `low_delay`, and for an MPEG-1
sequence after an MPEG-2 one the coding of coefficients (`intra_dc_precision`, `q_scale_type`,
`alternate_scan`, `intra_vlc_format`). A decoder that follows the standards ends the sequence at
the code and starts the next one afresh.

FFmpeg does the same with a sequence header that changes its values without any code before it,
which the standards do not allow: a repeated sequence header may change only its quantiser
matrices (clause 6.1.1.6 of ISO/IEC 13818-2 as decoders cite it).

[Issue 112](https://github.com/martinfrancois/seizurecheck/issues/112) measured it: 6 MPEG-2 frames
that use those coding tools, then 50 MPEG-1 frames that flash between black and dark grey. With
the code at the start of the MPEG-1 packet in Matroska, FFmpeg decodes every MPEG-1 frame white,
and seizurecheck gave exit 0 on `main` before and after ADR 0174, while the MPEG-1 part alone fails.
The same join without any code also gave exit 0.

FFmpeg reads each packet of a Matroska, MP4 or AVI file on its own. Neither it nor seizurecheck sees
a start code cut between two packets, and FFmpeg drops without an error the slices of a packet
whose picture header is in the packet before. FFmpeg also reads the decoder configuration a
container stores for the stream before the first packet, and seizurecheck did not read it for MPEG.
The review of this change built files of each kind that got a verdict from the build before
these checks, on other pictures than the stream holds:

* a sequence end code cut after its first byte, after which B pictures of the new sequence
  predict from pictures before the code;
* a repeated MPEG-1 sequence header cut after its first byte, whose new quantiser matrices FFmpeg
  never loads;
* every other picture cut before its first slice, or before user data in front of its first
  slice, so that FFmpeg gives half the frames;
* an MPEG-1 stream with B pictures whose configuration is an MPEG-1 sequence header and an MPEG-2
  sequence extension with `low_delay` set, so that FFmpeg puts out the frames in the order they
  are coded;
* a configuration that holds a bright I picture after the stream's own sequence header, which
  FFmpeg puts out as a first frame the stream does not hold, so that five standards fail where
  one did;
* a packet that holds a B picture and the P picture after it, of which FFmpeg drops the P picture
  with only a warning, so that five standards pass where they failed;
* user data with the mark `\0TMPGEXS\0` of the TMPGEnc encoder, after which FFmpeg decodes every
  MPEG-1 picture with another DC precision and intra matrix, so that frames that flash pass.

The decoder already checks each frame against the first: its size, pixel format and colour tags
(`check_unchanged` in `crates/seizurecheck-decode/src/video_file.rs`). That check cannot see this:
FFmpeg's frames come out with the size, format and tags they had, as FFmpeg keeps the old
settings. Before this record it caught a change of size, chroma format or colour description in
MPEG-2, but not `low_delay`, the MPEG version, the coding of coefficients or the picture rate.

## Decision Drivers

* Wrong pictures with a verdict is the worst thing this tool can do. A file gets no verdict
  wherever seizurecheck cannot show that FFmpeg decodes the pictures the stream holds
  ([ADR 0107](0107-a-run-that-does-not-finish-its-check-exits-with-2-and-writes-no-report.md)).
* A stream whose syntax the standards allow as it stands gets a verdict, where that costs no
  doubt. Rare legal layouts may be refused, each with a message that names the reason.
* One mechanism for what the decoder reads in an MPEG packet before FFmpeg does: the held packets
  of [ADR 0172](0172-zero-stuffing-after-the-last-slice-of-an-mpeg-1-picture-is-left-out.md)
  and ADR 0174.

## Considered Options

* Refuse a code FFmpeg reads past where the stream goes on, and a sequence header with other values
* Apply the rule of ADR 0174 to every code
* Check only the codes
* Check only the sequence headers
* Rely on the check of each frame against the first

## Decision Outcome

Chosen option: "Refuse a code FFmpeg reads past where the stream goes on, and a sequence header
with other values", because these checks, with the one for a picture or start code cut between
two packets, close every way found to give FFmpeg a sequence it decodes with settings of
another, with little code in the place that already reads every packet, and the layouts they
refuse are rare or outside the standards.

### The rule

`SequenceEnds` in `crates/seizurecheck-decode/src/stuffing.rs` reads the decoder configuration the
container stores for an MPEG-1 or MPEG-2 video stream, as the sequence that comes first, and then
every packet, and refuses the file when:

* the decoder configuration holds more than sequence headers, their extensions, group headers
  and user data. FFmpeg decodes it before the first packet, and a picture in it would be a frame
  the stream does not hold;
* a packet after the first does not start with a start code, after any zero bytes, or holds a
  slice or an extension of a picture before its first picture header, or a packet ends right
  after a sequence header or in a start code prefix `00 00 01`: a picture, a sequence header with
  its extension, or a start code may be cut between two packets. FFmpeg's parser cuts the
  packets of elementary, program and transport streams before a picture's header and the
  headers before it, so this concerns a container that stores packets as a muxer wrote them.
  This comes before the checks below, so the message names the cut;
* a packet holds a sequence end code that is not its last 4 bytes, or more than one code. The
  bytes after the code belong to a new sequence that FFmpeg would read as a repeat. This comes
  before the check of the sequence header after it, so the message names the code;
* a packet ends in a code that does not come right after a slice (after user data, a
  `sequence_error_code` or a header, or alone), and another packet follows. At the end of the
  stream nothing follows such a code, and the packet goes to FFmpeg whole, as before;
* a sequence header differs from the stream's first, in the configuration or in the packets, in
  any value but the two flags that load quantiser matrices and the matrices after them, or the
  next start code cuts it short;
* the start code right after a sequence header is a sequence extension in a stream whose first
  header has none, or is not one in a stream whose first header has one: that extension is what
  makes a stream MPEG-2;
* a sequence extension, sequence display extension or sequence scalable extension, wherever it
  stands, differs from the stream's of its kind, or is of a kind the stream did not have. A
  repeated header may leave out the display and the scalable extension: their values hold for the
  whole sequence, in FFmpeg as in the standards;
* a packet holds more than one picture, and they are not a top and a bottom field of one frame:
  FFmpeg decodes the first and may drop the rest with no more than a warning;
* user data in a packet or in the decoder configuration holds the mark of the TMPGEnc encoder,
  `\0TMPGEXS\0`. FFmpeg then decodes every picture with a workaround for that encoder's streams
  (`mpeg_decode_user_data` in `libavcodec/mpeg12dec.c`), which another decoder does not apply.
  FFmpeg reads user data on to the end of the packet, start codes included, and compares the
  mark at the first 20 positions after its start code where more than 29 bytes follow. seizurecheck
  looks at those positions however many bytes follow, which errs on the side of no verdict.

Zero bytes before a start code are stuffing, which may stand before any start code: they are not
part of the header or extension before them.

A new sequence after a code that ADR 0174 leaves out is held to that record's rule, which asks
more: the same header byte for byte, matrices included.

Each refusal names its reason: "a picture in it would be a frame the stream does not hold" for
the first, "FFmpeg reads each packet on its own and misses what is cut" for the second, "FFmpeg
reads past such a code" for the next two, "FFmpeg reads it as a repeat and keeps settings of the
first" for the three on sequence headers and extensions, "FFmpeg decodes the first and may drop
the rest" for more than one frame in a packet, and "a workaround for that encoder" for the
mark.

### What gets no verdict that had one

These layouts got a verdict on `main` before and get none now. Each is rare or outside the
standards:

* a sequence end code at the start of a Matroska packet, or alone in one, before a sequence with
  the same parameters, which the standards allow. FFmpeg's own muxers do not write it: its parser
  ends a packet after each code;
* a code after user data or a `sequence_error_code` that a stream goes on after. The syntax has
  no user data there, and the error code marks damage;
* a code with bytes after it in its packet, even zero bytes at the very end of the stream;
* a repeated sequence header with other values than the first but its matrices, or one that adds
  a display or scalable extension the first did not have, which the standards do not allow;
* a joined stream of two sequences with other parameters and no code between them;
* a packet after the first that starts with other bytes than a start code, or holds a slice or
  an extension of a picture before its first picture header, or a packet that ends right after a
  sequence header or in `00 00 01`, which no muxer that stores one picture with the headers
  before it per packet writes;
* a decoder configuration with a picture, a sequence end code or anything else but sequence
  headers, their extensions, group headers and user data, which no muxer writes;
* a Matroska, MP4 or AVI file whose decoder configuration holds another sequence header or
  sequence extension than its packets;
* a Matroska, MP4 or AVI packet with more than one frame, which no muxer that stores one frame
  per packet writes;
* a stream from the TMPGEnc encoder whose user data holds its mark. FFmpeg's workaround may give
  the pictures that encoder meant, but no other decoder shows them the same way.

### Analysis versions

[ADR 0032](0032-tool-version-and-analysis-version-per-standard.md) raises an analysis version
"whenever a change could alter any verdict for that rule set". It does not say whether a file
that had a verdict and now gets none counts. No version moves: the change alters no verdict that
it lets stand, and the pinned results of the fixtures, the reference set and the real footage
stay the same.

### Consequences

* Good, because a stream whose sequences FFmpeg would decode with settings of another gets no
  verdict, wherever the code stands and with no code at all.
* Good, because each refusal says what seizurecheck found, and both checks run in the code that
  already reads every MPEG packet.
* Good, because the second shape of
  [issue 107](https://github.com/martinfrancois/seizurecheck/issues/107), a repeated sequence header
  that changes `low_delay`, gets no verdict now.
* Bad, because the legal layouts in the list above get no verdict.
* Bad, because a change of size, chroma format or colour description in MPEG-2 now stops at the
  sequence header, with a message that does not name what changed. The check of each frame
  against the first still names it for every other codec.

### Confirmation

Most of the tests named here went with the code that ADR 0186 replaced, and its own tests took their
place. Until then `crates/seizurecheck-decode/src/stuffing.rs` held the rule and its unit tests:
`a_sequence_end_code_ffmpeg_reads_past_is_sent_whole_only_at_the_end_of_the_stream`,
`a_code_ffmpeg_reads_past_after_a_new_sequence_stays_too`,
`a_code_with_bytes_after_it_is_named_before_the_header_after_it`,
`a_start_code_cut_between_two_packets_is_refused`,
`a_picture_cut_before_a_slice_is_refused`,
`a_packet_after_the_first_starts_with_a_start_code_and_no_part_of_a_picture`,
`the_decoder_configuration_holds_the_first_sequence_header`,
`a_decoder_configuration_with_a_picture_is_refused`,
`a_packet_with_more_than_one_frame_is_refused`,
`user_data_that_turns_on_an_encoder_workaround_in_ffmpeg_is_refused`,
`a_sequence_header_that_the_next_start_code_cuts_short_is_refused`,
`a_sequence_header_may_change_only_its_quantiser_matrices` and
`zero_bytes_before_a_start_code_are_not_part_of_the_header_or_extension_before_them`.

`crates/seizurecheck-decode/tests/decode/end_codes.rs` decodes the fixtures from `generate.sh`: the
code after user data, after a `sequence_error_code`, at the start of a Matroska packet and alone
in one, an MPEG-1 sequence after an MPEG-2 one and a sequence that sets `low_delay` without a
code, the MPEG-2 joins that change size, chroma format and colour description, a sequence header
cut after its prefix and a picture cut before its first slice in Matroska, and an MPEG-1 stream
in Matroska with an MPEG-2 configuration, two frames in one Matroska packet and user data with
the TMPGEnc mark are refused; a stream that ends in user data and the code decodes to the
pictures without them, and a join whose second header loads other matrices decodes. The Matroska files are written by `generate.sh` itself, as FFmpeg's muxers cannot store
these packets.
`crates/seizurecheck-decode/tests/decode/refusals.rs` keeps the check of each frame against the first
under test with H.264 joins.

`cargo xtask real-footage --offline` gives the pinned results on the three MPEG clips of the real
footage.

## Pros and Cons of the Options

### Refuse a code FFmpeg reads past where the stream goes on, and a sequence header with other values

Find every code in every packet and refuse the file when the stream goes on after one that FFmpeg
reads past, compare every sequence header and sequence extension with the stream's first,
including those of the decoder configuration, and refuse a packet that may hold part of a picture
or start code cut between two packets.

* Good, because it closes both ways in: a code FFmpeg does not see, and a header that changes
  without a code.
* Good, because it needs no change to what goes to FFmpeg.
* Bad, because some legal layouts get no verdict.

### Apply the rule of ADR 0174 to every code

Treat every code like one after the last slice: let the stream go on when a new sequence with the
same parameters, an I picture first and no B picture after it follows.

* Good, because a Matroska file with the code at the start of a packet and the same parameters
  after it keeps its verdict.
* Bad, because a code with a sequence after it in the same packet would need the packet cut in
  two, and FFmpeg reads a packet of only the code as the end of the stream and puts out the
  picture it holds back, which no fixture shows to be the same pictures.
* Bad, because it does nothing for a header that changes without a code.

### Check only the codes

Refuse a code FFmpeg reads past, and leave sequence headers to FFmpeg.

* Good, because it is the smallest change.
* Bad, because an MPEG-1 sequence joined to an MPEG-2 one without a code still decodes white with
  a verdict.

### Check only the sequence headers

Compare every sequence header with the first, and leave codes to FFmpeg.

* Good, because the change of settings is the cause of the wrong pictures.
* Bad, because a code FFmpeg reads past before a sequence with the same parameters that starts
  with a P picture, or with a B picture after its I picture in an open group, still gets a
  verdict: a decoder that starts afresh at the code has no picture to predict from.

### Rely on the check of each frame against the first

Leave it to `check_unchanged`, which already refuses a frame of another size, pixel format or
colour tags.

* Good, because it needs no change.
* Bad, because FFmpeg's frames keep the settings it carries over, so the check sees nothing of
  `low_delay`, the MPEG version, the coding of coefficients or the picture rate.

## More Information

The clause numbers of ISO/IEC 13818-2 are those decoders cite; no edition of its text was at
hand. The values a repeated sequence header must keep, and the extensions that belong to a
sequence, follow its syntax as FFmpeg's `mpeg12dec.c` reads it.
