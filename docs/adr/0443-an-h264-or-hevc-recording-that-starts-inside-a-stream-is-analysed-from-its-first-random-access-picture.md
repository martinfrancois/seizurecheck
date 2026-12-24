---
status: accepted
date: 2026-12-20
decision-makers: ["implementing coding agent, under martinfrancois's full-send instruction for milestone 0.4.0; he has yet to confirm it"]
consulted: []
informed: [martinfrancois, Future maintainers and coding agents working on this repository]
---

# An H.264 or HEVC recording that starts inside a stream is analysed from its first random access picture

Narrowed by [ADR 0560](0560-an-h264-field-picture-without-the-other-field-of-its-frame-is-refused.md): a
field without the other field of its frame is refused wherever it stands, so no message about a missing
reference waits for a second field.

## Context and Problem Statement

A capture of a broadcast starts where the recorder did, which is almost never at the start of a
coded video sequence. Its first pictures are P or B pictures that predict from pictures before
the cut, and the parameter sets they name may come only with the next random access picture.
[ADR 0198](0198-an-mpeg-recording-cut-out-of-a-longer-stream-is-analysed-between-its-cuts.md)
gave such an MPEG-1 or MPEG-2 recording a verdict on its pictures from the first sequence header
on. An H.264 or HEVC recording cut the same way got none:
[issue 407](https://github.com/martinfrancois/seizurecheck/issues/407).

FFmpeg logs errors for the cut. Before the first parameter sets its H.264 decoder logs that the
slice names a picture parameter set it does not hold ("non-existing PPS 0", "no frame!"), and its
HEVC decoder that the number is out of range ("PPS id out of range: 0"). After an H.264 I picture
with a recovery point message, a later picture can mark a reference picture from before the cut
as unused, and FFmpeg logs "mmco: unref short failure". Each of these ends the decoding under
[ADR 0080](0080-an-error-in-ffmpegs-log-ends-the-decoding.md). The fixtures of this change, cut
from an x264 and an x265 stream with open and closed groups of 12 pictures, were all refused this
way. An HEVC stream whose first picture is a clean random access picture passed already, without
a word about the leading pictures FFmpeg skips.

Does seizurecheck analyse such a recording, from which picture, and what does the report say
about the rest?

## Decision Drivers

* A verdict on pictures that a decoder following the standard shows differently is the error to
  avoid. A refusal of a legal stream is the lesser one.
* What an ordinary capture holds gets a verdict.
* seizurecheck analyses no picture that was decoded from a picture or a parameter set the file
  does not hold.
* A report names what was not analysed, because a flash there is not checked.
* Damage after the start still gets no verdict
  ([ADR 0317](0317-a-damaged-file-or-one-no-tool-writes-is-refused-with-its-reason.md)).

## Considered Options

* Leave out the packets before the first random access picture and say so in the report
* Start only at an IDR picture
* Send every packet to FFmpeg and analyse the frames it outputs
* Keep refusing

## Decision Outcome

Chosen option: "Leave out the packets before the first random access picture and say so in the
report", because every picture seizurecheck then analyses is one that the standard says decodes
whole when decoding starts there, from parameter sets the file holds, and the report says what
the verdict does not cover.

### The start

A random access picture, here, is a picture decoding can start at:

* in H.264, an IDR picture, or a picture used for reference whose access unit has a recovery
  point message with a recovery frame count of 0 and the exact match flag before its first slice,
  and whose slices are all I slices. Such a message says that the picture and every picture after
  it in output order are shown whole when decoding starts at it, exactly as a decode from an
  earlier IDR picture shows them (ITU-T H.264 D.2.8). Without the exact match flag they may differ
  from that decode, as where they predict from the grey frame a decoder stands in for a picture the
  file does not hold, which another decoder may fill otherwise. A P or B slice of the picture could
  still predict from a picture before the cut (ITU-T H.264 7.4.3, Table 7-6), so every slice of
  it counts. The next picture in the same packet, such as the second field of a frame, is another
  picture;
* in HEVC, an intra random access point picture of the types FFmpeg decodes: a broken link
  access, IDR or clean random access picture (ITU-T H.265 7.4.2.2, Table 7-1).

The picture also has to name a picture parameter set the decoder holds, which names a sequence
parameter set it holds, and in HEVC that one a video parameter set it holds, each surely in the
form the stream means at that picture. seizurecheck is sure of a set that came in a configuration
record of the container, in a packet sent before, or in the same packet before the slice. A new
decoder configuration that a packet carries as side data, or as the H.264 packet itself in the
form of a configuration record, counts from that packet on, as FFmpeg's decoders take it, and only
when the packet is sent: the decoder never gets that of a packet left out.

Three kinds of set the decoder holds are not sure:

* A set that only a configuration with start codes carried, as a transport stream, a program
  stream, a raw stream or an AVI file has. Where the container states none, FFmpeg makes it while
  it opens the file, from the first packets it reads that carry sets, and those can lie after the
  first random access picture (`avformat_find_stream_info` in `libavformat/demux.c`). The decoder
  then holds a set from further on in the stream, which may differ from the one the stream means
  at the start. A packet left out that carries the same form makes it sure. An IDR picture that is
  the first picture of the stream may still start with it, as FFmpeg decodes such a stream without
  seizurecheck.
* A set that a packet left out carried in another form than the one the decoder holds under its
  number. The decoder still holds the old form, which the stream no longer means.
* A set that the decoder took while it held another form of the set it names. FFmpeg's H.264
  decoder keeps a picture parameter set with the sequence parameter set it held when it took the
  picture set, even after another form of the sequence set comes (`h264_ps.c`), so a picture that
  names it is decoded with the old sequence set and no error.

FFmpeg's HEVC decoder instead drops the sets that name a video or sequence set when another form of
that set comes, and the sets that name those (`remove_vps` and `remove_sps` in `hevc/ps.c`).
seizurecheck follows it, so a picture whose picture set was dropped is no start.

A packet sent that carries the set makes it sure again. Once decoding has started inside a longer
stream, seizurecheck reads the sets and the numbers of the sets each picture names in every packet,
as a set sent later can still leave a picture set taken with an earlier form of the set it names.
A picture that names a set it is not sure of is refused, with a reason that says so: FFmpeg would
decode it with the form it holds and log no error.

When the first picture of the stream is such a picture, every packet is sent, as before. When it
is not, the stream starts inside a longer one. seizurecheck then leaves out every packet from the
first picture up to the packet with the first random access picture: neither FFmpeg's decoder nor
seizurecheck's own readers of the stream get them. A packet before the first picture that holds no
picture, such as one with parameter sets alone, is sent. A stream in which no picture is a random
access picture is refused when the file ends, with a reason that says so.

The I picture without a recovery point message is no start, though FFmpeg's H.264 decoder starts
showing pictures after one by a heuristic of its own. Nothing in such a stream says that the
pictures after it predict only from pictures after it, so the conservative reading refuses the
stream when it holds no other start. A recovery point message with a recovery frame count above
0, which streams coded with a gradual intra refresh carry, is no start either: the pictures until
the recovery point are shown with parts predicted from pictures before the cut.

### The messages FFmpeg logs at the start

FFmpeg decodes the first pictures of a stream while it opens the file, to learn the size of the
video, and logs errors for the cut there. When the stream starts inside a longer one, the errors
that its own read-ahead decoders and its parser of the stream log for a packet before the first
parameter sets do not end the decoding: that a slice names a picture parameter set they do not hold
("non-existing PPS", "PPS id out of range"), and in H.264 that the packet gave no picture ("no
frame!") or that a picture names a reference picture the decoder does not hold, in the three
messages below. FFmpeg reads more pictures ahead when the stream does not say how many pictures a
decoder holds back, so it can log those too. seizurecheck tells them by the format of FFmpeg's
message, not by its words, and an HEVC number out of range only where it is below 64: FFmpeg logs
the same words for a picture parameter set numbered 64 or more, which no stream may have (ITU-T
H.265 7.4.3.3). The decoder seizurecheck opens logs each of them again, in the same words, for every
packet it gets, so none is lost for a packet it decodes. The parser logs the same error on the
context of the read-ahead decoders while seizurecheck reads a packet it leaves out or the packet
after it, and that does not end the decoding either.

Every other error read ahead still ends the decoding. Unlike in ADR 0198, which lets every
read-ahead error of an MPEG stream pass, FFmpeg's H.264 and HEVC parsers log errors of their own,
such as "missing picture in access unit" for an HEVC access unit without a picture, for packets the
decoder seizurecheck opens gets later without the parser reading them again.

After an H.264 random access picture that is no IDR picture, the pictures can still name pictures
from before the cut in their memory management operations. FFmpeg stands a grey frame in for each
missing reference picture and logs "mmco: unref short failure" when a picture marks one of those as
unused, and "number of reference frames (...) exceeds max (...), discarding one" when the stand-ins
and the pictures since the start are more than the stream keeps. The recovery point message says
that no picture from the start on is shown with data from them. seizurecheck asks FFmpeg's decoder
for its trace of each slice and each operation (the `debug` flags `pict` and `mmco`) while it reads
the start, and forgives these two messages only when the picture named or discarded is not one
decoded since the start.

FFmpeg stands no grey frames in when the random access picture has a frame number so low that no
number seems to be missing before it, 0 or 1 where the frame numbers have just started again. A
later slice then lists more references than the decoder has pictures, as x264 writes them after a
recovery point. FFmpeg logs "Missing reference picture, default is ..." and puts the first picture
of the list in that place. The recovery point message with the exact match flag says that no picture
shown from the start on uses such an entry.

A picture lost after the start gives the same message, so seizurecheck forgives it only where the
list can still hold a picture from before the start and nothing is missing since:

* The reference frames decoded since the start, less those an operation marked unused, are fewer
  than the stream keeps (`max_num_ref_frames`). An encoder marks its oldest picture unused first
  where no operation says otherwise (ITU-T H.264 8.2.5.3), so from then on every picture it holds
  comes from after the start. After an operation on long-term pictures seizurecheck counts from 0
  again, because it does not follow which picture that operation marks.
* The frame number is that of the reference picture before, or the next one.
* Each field picture so far has the second field of its frame right after it. Both fields of a frame
  have one frame number, so the numbers show no gap where one field is lost. FFmpeg drops the frame
  without a message of its own, and the only sign is that a later list lacks a picture.

That picture can be the field left of the frame itself: where the first field of a frame is lost, the
second one lists a reference too few. So a message about a field that opens a frame waits until the
second field of the frame comes, and becomes an error where another picture or the end of the stream
comes first. An IDR field is another picture: it never is a second field, though FFmpeg joins it to a
field left alone whose frame number is 0 too. After an operation that marks every picture unused the
picture that carries it has the frame number 0, as in FFmpeg. So where that picture is a field left
alone, it is not joined to a field of the next frame.

A field lost after the start where no later list lacks a picture gives no message at all, and FFmpeg
drops its frame. That holds for whole streams of field pictures too, and
[ADR 0560](0560-an-h264-field-picture-without-the-other-field-of-its-frame-is-refused.md) covers it.

The forgiving stops for good where one of the three does not hold, at the next IDR picture, at an
operation that marks every picture unused, and once the frame number has changed more often than the
16 reference frames a stream keeps at most (ITU-T H.264 A.3.1). When FFmpeg has no picture at all for
the list it logs another error, which stays, as does every other message.

Only a decoder on one thread logs the trace in the order the operations apply. A decoder with
frame threads, which a caller asks for under
[ADR 0395](0395-frame-threaded-decoding-with-single-thread-fallback.md), is not asked for it: its
messages at the start stay errors, and the caller decodes the file again on one thread, as for any
other error.

### What is still refused

* A packet lost after the start: H.264 shows it in the frame numbers
  ([ADR 0085](0085-a-frame-missing-from-an-h264-stream-is-found-by-its-frame-numbers.md)),
  counted from the first random access picture.
* A track whose stream starts inside a longer one and whose edit list shows media from before the
  time of the first random access picture. FFmpeg decodes no packet left out and no leading
  picture, so the frames the list shows there are not decoded. An edit list that starts at that
  picture or later is applied: a stream copy into MP4 of a recording cut at a random access
  picture writes one.
* A start that names a long-term reference picture from before the cut, or a picture in its
  reference list reordering: FFmpeg's messages for those are not forgiven.
* A picture after the start that names a set seizurecheck is not sure of, as above.
* A recording whose parameter sets come in a packet before its first random access picture, and with
  pictures that are no start in between, where FFmpeg decodes one of those while it opens the file and
  logs another error than those above: "co located POCs unavailable" for an H.264 B picture, or "Could
  not find ref with POC" and "Error constructing the frame RPS" for an HEVC picture. The reason it
  gives is damage. Encoders that repeat their sets write them right before a random access picture, so
  a cut leads to it only with sets sent between two of those or with a recovery point that is no
  start.

### The containers

* An AVI index lists the chunks of the packets left out too. seizurecheck checks each of them
  against the index as it checks a packet it sends
  ([ADR 0221](0221-an-avi-file-gets-a-verdict-only-where-its-indexes-agree-with-ffmpeg.md)), so the
  index and FFmpeg still agree on the packets after it.
* The field pass of an interlaced H.264 stream in a transport stream joins the PES time of each
  picture sent to a picture FFmpeg returns
  ([ADR 0425](0425-h264-transport-streams-need-a-time-for-each-frame.md)). A picture after the first
  random access picture in decoding order whose PES time is earlier is a leading picture, which
  FFmpeg does not return, so the pass waits for none.

### What the reports say

Each thing left out is an interpretation of the verdict, with a count:

* `start-before-the-first-random-access-picture-left-out`: how many packets came before the first
  random access picture. It also says that the times of the report count from the first frame
  analysed.
* `leading-pictures-left-out`: how many pictures FFmpeg left out after the first random access
  picture because they are shown before it and predict from pictures before the cut: the leading
  pictures of an open group. seizurecheck counts them until so many pictures shown after the start
  came that FFmpeg has returned the first one. The two fields of a frame count as one picture. A
  picture that marks every earlier picture as unused starts the order count of H.264 again, so
  seizurecheck looks for that operation in the header of each slice that starts a reference picture
  while it counts. Pictures after such a first frame are shown after it, and a later picture with the
  operation ends the count. FFmpeg can leave pictures out all the same. It does not expect the
  operation when it puts the picture that has it in order, so it can drop one that states a lower
  count than a picture before. It also counts on from the old count until the next reference picture,
  and can then put the pictures in another order than the stream. In both cases seizurecheck states no
  number, and also where the second field of a frame has the operation or the header cannot be read
  that far. It cannot count them either where it does not read when a picture is shown, or where one
  comes after a picture shown later than the start, which FFmpeg may leave out or show. In all these
  cases the interpretation says that seizurecheck cannot tell how many pictures FFmpeg left out, if any,
  and names both reasons for which FFmpeg does so.

Each says that a player may show pictures from what was left out.
`docs/what-a-pass-does-not-cover.md` has a row.

A user who reads only "Passes 6 of 6 rule sets" would take it for the whole file. So for any
recording that starts inside a stream, MPEG included, the terminal summary says right under that
line, labelled "Left out", how long the part before the first frame analysed is and that the
verdicts say nothing about it. The HTML report says it under its counts, and the JSON report has it
in `video.start_left_out`. Where seizurecheck cannot count the leading pictures and the packets
state no time before the first frame analysed, it does not know whether there are any. The three
then say that possibly some were left out, with `certain` false in the JSON report. The length
counts from the earliest time the container states for a picture of the video to the first frame
analysed. It is unknown in a bare stream, whose packets state no times, and in a track with an edit
list, which says itself where the video starts.

The timecode a container states belongs to the first picture in the file, not to the first frame
analysed. So for any recording whose start was left out, MPEG included, seizurecheck counts it on
by the length left out, and every time in the report keeps the timecode an editor shows for its
frame ([ADR 0437](0437-a-time-in-the-report-gives-its-frame-and-the-file-s-timecode.md)). Where that
length is unknown, or is no whole number of frames, the report gives no timecode rather than one
that may be wrong. A timecode read from the video stream belongs to the first frame decoded and
stays.

Seeking for the replay of a failing range starts the stream again at a keyframe, which would not
leave out the same packets, so seizurecheck does not seek in such a stream and decodes it from the
start instead.

The analysis versions are not raised for this change. `main` already raised all six since the last
release, 0.4.0, and a file that was refused before and gets a verdict now has no
cached result to tell apart.

### Consequences

* Good, because a capture of an H.264 or HEVC broadcast gets a verdict on the pictures from its
  first random access picture on. The fixtures cut at frame 1 of a stream with open groups of 12
  decode to frames 12 to 23 of the whole stream, the frames a decode of the whole stream gives for
  the same pictures.
* Good, because an HEVC stream that starts at a clean random access picture now says how many
  leading pictures FFmpeg skipped, which no report said before.
* Bad, because a player may show what seizurecheck left out, and a flash there is not checked. A
  player that starts at the first packet shows pictures predicted from grey frames, or nothing
  until the first random access picture. The interpretations, the summary and the page say so.
* Bad, because a stream that starts inside a longer one and has no IDR picture and no recovery
  point message with a count of 0 and the exact match flag, such as one coded with a gradual intra
  refresh, gets no verdict. Some of these had one before this change: an H.264 stream whose first
  picture is an I picture without such a message, or with one that lacks the exact match flag, was
  analysed from that picture on where FFmpeg logged no error. seizurecheck could not tell whether
  another decoder shows the same pictures, and no report said so. Such a stream is now refused, or
  analysed from a later start with what comes before it left out.
* Bad, because a track whose edit list starts at a packet left out stays refused, as a stream copy
  into MP4 that keeps the packets before the first key frame writes it.
* Bad, because a recording cut inside a stream whose random access pictures do not repeat their
  sets, and whose container has no configuration record, stays refused where no packet left out
  carries the sets FFmpeg found further on. Broadcast encoders repeat the sets with each random
  access picture, and the fixtures do.
* Bad, because a MOV file with a timecode track and an edit list, whose start was left out, gets no
  timecode: the edit list hides how long the part left out is.
* Neutral, because only the first start in a file is found this way. Where a file joins two recordings,
  FFmpeg drops pictures of an HEVC stream in the middle of the file without a message, which
  [ADR 0484](0484-pictures-ffmpeg-drops-where-an-hevc-sequence-starts-are-counted.md) counts.
* Bad, because the trace of FFmpeg's decoder is read by its words. A version of FFmpeg that logs
  other words leaves the messages unforgiven, and such a stream is refused again. The fixtures
  show it.
* Neutral, because the times of a report count from the first frame analysed, as in every other
  file.

### Confirmation

`crates/seizurecheck-decode/src/stream_start.rs` tests where a stream starts: at an IDR picture, at
a recovery point, not at one without the exact match flag, not at a recovery point picture with a
P slice but at one followed by a P field, at a random access picture without its sets, not with a
set that a packet left out changed, directly or through the sequence set it names, not with a
picture set the decoder took with an earlier form of its sequence set, with the sets
of a configuration record, of a record in a packet and of a new configuration in a packet sent but
not in one left out, after a record cut short, at an HEVC clean random access picture, and a stream
without a start. It tests that the sets of a configuration with start codes start a whole stream
but not one inside a longer stream until a packet carries them, with start codes of three or four
bytes, and that an H.264 or HEVC picture after the start that names a set a packet left out changed,
or an H.264 picture set taken with an earlier form of its sequence set, also once every set was
sure, is refused until a packet sent carries the set again, and that another form of an HEVC video
set drops the sets that name it. It tests which of
FFmpeg's messages about references are forgiven: an operation that names a picture from before the
start, a discarded frame from before the start, a list with more references than pictures, a field
picture, the end at an IDR picture, after 16 changes of the frame number, once the stream can hold no
picture from before the start, at a field without its other field and at a gap in the frame numbers,
a message about a first field whose second field does not come or is an IDR picture, also where the
field left alone carries an operation that marks every picture unused, and other errors, which stay. `crates/seizurecheck-decode/src/h264.rs` tests that a picture shown before the
first one after a later one is not counted, that two fields count as one picture, and what is said where
the order count starts again at the first or a later frame, with a higher or a lower count than the
pictures before, or in a field, and where FFmpeg counts on in another way.
It finds the operation behind each field a slice header can have. The two fixtures
`h264-order-count-starts-again-at-the-*-picture.h264` are not said to have pictures left out.
`crates/seizurecheck-decode/src/ffi/log.rs` tests that the sink keeps the traces in order with the
errors and never takes a trace for an error, which errors a packet before the start gives, HEVC
numbers 64 and above not among them, and that it tells when every error read ahead is one of them.
`crates/seizurecheck-decode/src/edit_list.rs` tests whether an edit list shows media from before a
time.

`crates/seizurecheck-decode/tests/decode/starts_inside_a_stream.rs` decodes the fixtures of
`generate.sh`: the four whole streams leave nothing out; `h264-open-groups-cut-inside.ts`,
`h264-open-groups-cut-at-frame-12.ts`, `h264-closed-groups-cut-inside.ts`,
`hevc-open-groups-cut-inside.ts` and `hevc-closed-groups-cut-inside.ts` give frames 12 to 23 of the
whole stream with the packets and leading pictures left out; `h264-without-a-start.ts` is refused
for having no start, and `damaged-h264-open-groups-cut-inside.ts`, which lost the packet of a P
picture after the start, is refused as damaged.
`hevc-open-groups-cut-inside-ending-with-an-access-unit-delimiter.hevc` is refused for the error
FFmpeg's parser logs while it opens the file. `h264-open-groups-cut-inside.avi` and
`h264-open-groups-cut-at-frame-12.mp4` give frames 12 to 23, and `h264-open-groups-cut-inside.mp4`,
whose edit list starts at a packet left out, is refused. The field pass of
`h264-interlaced-open-groups-cut-inside.ts` shows the 24 fields of frames 12 to 23.
`h264-open-groups-cut-at-frame-12-timecode-10h.mov`, whose timecode track starts three pictures
before the first frame analysed, gives that frame 10:00:00:03, and its copy with an edit list gives
no timecode. `h264-four-open-groups-cut-at-frame-36.ts` gives frames 36 to 47 of its whole stream, though FFmpeg
logs references it does not hold. The notes count the packets left out from the first frame on, and
give the length of the start left out. `h264-field-pictures-from-a-recovery-point.h264` decodes to
the levels it was written with, though FFmpeg logs references it does not hold while it opens the
file and after, and the two copies of such a stream that lost a bottom field, near the start and
further on, and the copy that lost a top field, are refused as damaged. In the command line,
`decoder.rs` tests the words of the two interpretations, and `reports.rs` the line under the answer
and the JSON field. The tests of the report crate check the words of the HTML report.

A sweep outside the repository cut 14 streams of x264 and x265, with closed and open groups, one to
eight B pictures, pyramids, several slices and interlaced frames, at each of 33 packets and inside
three of them, 504 copies in all. Every copy that got a verdict decoded to the last frames of its
whole stream byte for byte, and the packets and leading pictures left out were all the others, but
for the packet a copy was cut inside, which holds no whole picture.

## Pros and Cons of the Options

### Leave out the packets before the first random access picture and say so in the report

seizurecheck starts at the first picture the standard lets a decoder start at, with sets it
holds, and lists what it left out as interpretations of the verdict.

* Good, because FFmpeg decodes no packet that predicts from data the file does not hold.
* Good, because it covers what broadcast encoders write: IDR pictures, recovery point messages,
  and HEVC clean random access pictures.
* Bad, because a part of the file is not analysed, and the user has to read the report to know.
* Bad, because forgiving FFmpeg's messages about missing references rests on its debug trace.

### Start only at an IDR picture

seizurecheck leaves out every packet before the first IDR picture, and takes no other picture as
a start.

* Good, because no message about a missing reference can come, and nothing is forgiven.
* Bad, because many broadcast encoders write an IDR picture rarely or only at the start of a
  programme, and mark the other starts with a recovery point message or as a clean random access
  picture. Such a recording would lose minutes or get no verdict at all.

### Send every packet to FFmpeg and analyse the frames it outputs

FFmpeg itself shows no H.264 picture before a recovery point and skips the leading pictures of an
HEVC clean random access picture.

* Good, because seizurecheck reads nothing of the start itself.
* Bad, because FFmpeg's errors before the start would all have to be forgiven, and ADR 0080 has no
  way to tell them from damage.
* Bad, because FFmpeg also starts by a heuristic after an I picture without a recovery point
  message, whose pictures may predict from pictures before the cut.

### Keep refusing

seizurecheck refuses an H.264 or HEVC stream whose first picture is no IDR picture, as before.

* Good, because no part of a file with a verdict is left out.
* Bad, because almost every capture of an H.264 or HEVC broadcast gets no verdict, and the remux
  that would cut it at a random access picture is work the user cannot be expected to know.

## More Information

FFmpeg 9.0.2 logs the trace this change reads in `h264_slice_init` of `libavcodec/h264_slice.c`
(one line per slice with its frame number, picture structure and whether it is an IDR picture) and
in `ff_h264_execute_ref_pic_marking` and `remove_short` of `libavcodec/h264_refs.c` (one line per
memory management operation, and one for the frame it drops when there are too many). On one
thread a picture's slices come before its operations, and those before the next picture's slices.
`ff_h264_build_ref_list` logs a missing reference before the line of the slice it belongs to. For a
picture kept as a reference, "no mmco here" or its operations come first and "short term list:" last.

The fixtures were made with x264 and x265 in the pinned fixture container, with groups of 12
pictures, 3 B pictures and, for the open groups, `open-gop=1`. In the H.264 stream with open groups
the picture at frame 12 is an I picture with a recovery point message, and in the HEVC one a clean
random access picture. A decode of each cut file with FFmpeg's command line, with every frame kept,
gave frames 12 to 23 of the whole stream byte for byte.
