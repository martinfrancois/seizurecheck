---
status: accepted
date: 2026-11-16
decision-makers: ["implementing coding agent, under the owner's autonomy rule of 2026-11-13; the owner has yet to confirm it"]
consulted: []
informed: [martinfrancois, Future maintainers and coding agents working on this repository]
---

# An MPEG recording cut out of a longer stream is analysed between its cuts

## Context and Problem Statement

A capture of a broadcast starts and stops where the recorder did. Its MPEG-1 or MPEG-2 video
starts inside a picture or with pictures that predict from ones before the cut, and it stops
inside its last picture. A file that a recorder split by size is cut the same way.

[ADR 0186](0186-mpeg-video-gets-a-verdict-only-inside-a-set-seizurecheck-reads-itself.md) reads a
stream from a sequence header that an I picture follows and wants one whole picture in each
packet, so seizurecheck refused every such file.
[ADR 0183](0183-zero-stuffing-is-judged-by-the-order-the-pictures-are-shown-in.md) also refused a
recording at a constant bit rate that stops between two pictures of its last group: the picture
missing at the end leaves a gap in the numbers of the pictures, and the zero bytes at the end of
the file could stand where that picture was.
[Issue 133, MPEG recordings cut out of a longer stream get no
verdict](https://github.com/martinfrancois/seizurecheck/issues/133) has the files and the messages.
Of the 23 files with MPEG-2 video in FFmpeg's test suite, 5 were refused for a cut alone.

Does seizurecheck analyse the whole pictures of such a recording, and if it does, where does it
start and stop, and what does the report say about the rest?

## Decision Drivers

* A verdict on pictures a decoder that follows the standards would show differently is the error
  to avoid. A refusal of a legal stream is the lesser one.
* What an ordinary capture holds gets a verdict.
* seizurecheck analyses no picture that was decoded from a picture or a table the file does not
  hold.
* A report names what was not analysed, because a flash there is not checked.
* Damage inside a stream still gets no verdict.

## Considered Options

* Leave out the packets before the first sequence header and a last picture that stops before
  its last row, and say so in the report
* Start at the first I picture, with the sequence header FFmpeg finds later in the file
* Send the cut pictures to FFmpeg and analyse what it makes of them
* Keep refusing

## Decision Outcome

Chosen option: "Leave out the packets before the first sequence header and a last picture that
stops before its last row, and say so in the report", because every picture seizurecheck then
analyses is decoded from data the file holds, by the same reading as in a whole stream, and the
report says which parts of the file the verdict does not cover.

### The start

A stream starts inside a sequence when its first packet holds no sequence header and seizurecheck
refuses it for one of these reasons of ADR 0186:

* it does not start with a start code, so it starts inside a picture or a header;
* it starts with a start code that cannot come first, such as a slice;
* it has no sequence header, and the container stores none for the stream;
* its picture is not an I picture.

seizurecheck then leaves out that packet and every packet after it up to the first one that holds a
sequence header, and reads that packet as the first of the stream. If that packet is outside
the set, the file is refused for that reason. That holds also when the packet starts inside a
sequence itself: a P picture follows its header, or the header is not at its start. The decoder
seizurecheck opens never gets a packet that was left out. A file in which no packet holds a sequence
header is refused with the reason of its first packet, where FFmpeg takes it for MPEG video at all:
it does not open an elementary stream without a sequence header.

Only a packet without a sequence header is left out, because FFmpeg reads the packets of a file
while it opens it, the ones seizurecheck leaves out among them. From the first sequence header it
finds, FFmpeg takes the decoder configuration, `low_delay` and the colour description with it,
and the frame rate that times a stream without stored times. The decoder seizurecheck opens starts
from them. With a first sequence header before a P picture and a second one before an I
picture, a file would be read from the second header with values of the first. So the first
sequence header of the file has to be the one the stream is read from.

FFmpeg takes the same values from two extensions of a sequence header wherever it finds them, with
or without the header before them (`mpegvideo_extract_headers` in `libavcodec/mpegvideo_parser.c`,
`decode_chunks` in `libavcodec/mpeg12dec.c`): the frame delay and the frame rate from a sequence
extension, and the colours from a sequence display extension. Its decoder keeps those colours for a
sequence that states none. Left out, a packet with a sequence display extension that states BT.2020
and PQ would tag every frame of a stream that states no colours. So a packet before the first
sequence header that holds a sequence extension or a sequence display extension is not left out
either: the file is refused for it. A recording has such a packet when it is cut inside a sequence
header or between the header and its extensions. More Information has what was measured for the rest
of what a packet that is left out can hold.

A container stores a sequence header for a stream when the stream has a decoder configuration
before FFmpeg reads any packet, as a Matroska track can. For every other stream, an elementary,
program or transport stream among them, FFmpeg makes the configuration from the first packet
that holds a sequence header: the bytes of that packet up to the first start code after the
header and its extensions. In a cut recording that packet is not the first. ADR 0186 read a
first packet without a sequence header with whatever configuration FFmpeg gave. seizurecheck now
does that only when the container stores the configuration (`open_input` in
`crates/seizurecheck-decode/src/ffi/mod.rs`). Otherwise it leaves out every packet before the first
that holds a sequence header, also one that would read as a start with the header that comes
after it. It reads the configuration FFmpeg made as ADR 0186 says, so the packet the
configuration came from has to start with the same sequence header.

The start is a sequence header and not the first I picture, because a sequence header sets the
quantiser matrices anew, to the default ones or to the ones it loads (M2 6.3.11). An I picture
before the file's first sequence header was coded with the matrices of a header before the cut and,
in MPEG-2, of every quantiser matrix extension since, and the file holds none of them. FFmpeg would
decode such a picture with the header it finds later in the file, which is right only when the
matrices never change.

The B pictures that follow the first I picture in the stream and are shown before it predict
from the last picture of the group before, unless their group is marked `closed_gop`. FFmpeg
leaves them out, as ADR 0186 describes. seizurecheck now counts them, for any stream that starts
with an open group, cut or not.

Only the start of the stream is read this way. A sequence after a sequence end code that starts
with a P picture stays outside the set.

FFmpeg decodes the first pictures of a stream while it opens the file, to learn the size of the
video, and logs "Invalid frame dimensions 0x0" for each picture before the first sequence
header. An error in the log ends the decoding
([ADR 0080](0080-an-error-in-ffmpegs-log-ends-the-decoding.md)). seizurecheck now lets the errors of that
read-ahead pass when FFmpeg's own video decoders logged all of them and the stream starts inside
a sequence. seizurecheck's decoder reads every packet that is not left out again, with every error
FFmpeg has for it. An error of the container while the file opens still ends the decoding.

### The end

seizurecheck leaves out the last packet of an MPEG-2 stream when its picture has no slice for its last
macroblock row and no sequence end code follows the slices it has. That is what a recording that
stops inside a picture looks like, in all but the last row. The decoder seizurecheck opens never gets
the packet. With it, FFmpeg would fill the missing rows from the picture before, and for a picture
with an odd number of rows that lacks only the last one it reports no error at all.

The picture left out is the last the stream stores, which need not be the last shown. When it is
a B picture, the I or P picture stored before it is shown after it, and seizurecheck analyses that
picture as the frame after the last B picture that is whole. Where the container times the
frames, the frame before the gap lasts one frame longer.

seizurecheck holds such a packet back until the next packet or the end of the stream shows whether
it is the last. When a packet follows it, or a sequence end code stands after its slices, the
picture is damage, as before.

Three cuts at the end stay refused, each with the reason it had:

* a cut inside the slice of the last row, which seizurecheck cannot see without reading macroblocks.
  FFmpeg reports it;
* a cut inside the headers of the last picture;
* any cut inside an MPEG-1 picture, whose slices may run on into the next rows, so that no row
  shows where the picture stops.

[Issue 175, an MPEG recording that stops inside the last slice or the headers of a picture gets
no verdict](https://github.com/martinfrancois/seizurecheck/issues/175) is about them, and about a
transport stream that stops inside a packet which states its length: FFmpeg's reader marks the
picture before the cut one as corrupt.

### Zero bytes at the end of the stream

ADR 0183 takes 4 or more zero bytes after the last slice of a picture for stuffing when the
pictures shown after them are numbered without a gap, and decided the zero bytes of the last
packet the same way: when the pictures left at the end of the stream do not count on, seizurecheck
refused the file. A recording at a constant bit rate that stops between two pictures of a group
was refused for that.

The zero bytes of the stream's last packet now end the stream whatever the pictures left show.
The stream holds no picture after them, and without them it is a stream that stops one picture
earlier, which is in the set and always was. The gap in the numbers says that the stream once
went on, which is as true of a cut without zero bytes. seizurecheck sends such zero bytes to FFmpeg
and does not count them as stuffing, because nothing shows that they are.

Zero bytes before the last packet are decided as before, and so are zero bytes before a sequence
end code, where the stream itself says that it is whole.

When the last picture is left out because it is cut short, the packet before it is the last one
analysed, and the cut picture comes after its zero bytes. The file holds the headers of that
picture whole, and seizurecheck decides the zero bytes with them as with those of any picture. A B
picture whose temporal reference does not follow the picture shown before it shows that a picture is
missing before it, and so does an I or P picture when the I or P picture stored before it does not
follow. The file is refused then. The picture missing is one among the pictures analysed in every
case but one: zeros in place of the P picture right before a cut B picture hide a picture that would
be shown last, and the numbers do not tell that case from the others. The cut picture itself is
never shown. Zero bytes that are still not decided stand right before a cut I or P picture. A
picture missing in them would be shown after every picture analysed, so they end the stream as
the zero bytes of a last packet do. `Shown::end_stream` and `Shown::end_inside_a_picture` in
`crates/seizurecheck-decode/src/stuffing.rs` have the rules.

### What the reports say

Each thing left out is an interpretation of the verdict, with a count:

* `start-of-a-cut-recording-left-out`: how many packets came before the first sequence header.
  It also says that the times of the report count from the first frame analysed.
* `b-pictures-before-the-first-i-picture-left-out`: how many B pictures FFmpeg left out after the
  first I picture.
* `cut-last-picture-left-out`: the last picture the stream stores stops before its last row. It
  also says that a player shows a B picture before the last frame analysed.

Each says that a player may show pictures from what was left out.
`docs/what-a-pass-does-not-cover.md` has a row for the three.

The start is counted in packets, where issue 133 asked for pictures. seizurecheck does not read a
packet it leaves out, and the first one may hold only the end of a picture. In an elementary,
program or transport stream each packet after that one holds one picture.

Issue 133 also asked that a report place a failure where a player shows it. Players differ in
the time they give to the first picture they show of a stream that starts inside a sequence, so
the report counts from the first frame analysed, as for every other file, and says so.

### Consequences

* Good, because a capture cut at both ends gets a verdict on its whole pictures. Of the 23 files
  with MPEG-2 video in FFmpeg's test suite, 8 get a verdict, 3 more than before, and so do 12 of
  their 21 elementary streams, 6 more.
* Good, because the frames of a cut stream are the frames the whole stream gives for the same
  pictures: the fixtures cut from `mpeg2.m2v` decode to its frames 4 to 8, or to all but its
  frame 7.
* Good, because a last picture that lacks only its last row is no longer handed to FFmpeg at
  the end of a stream, where FFmpeg decodes it without an error.
* Good, because a stream that starts with an open group now says how many B pictures were not
  analysed, which no report said before.
* Bad, because a player may show what seizurecheck left out, and a flash there is not checked. A
  player that starts decoding at the first picture shows the pictures before the first I
  picture predicted from nothing, as grey or broken pictures that change from one to the next.
  The interpretations and the page say so. Nothing but a remux that drops those pictures
  changes what such a player shows.
* Bad, because the packets before the first sequence header are left out even when the first I
  picture comes earlier and would decode right. A stream with a sequence header before every
  group, which FFmpeg's encoders and DVD video write, loses nothing to this.
* Bad, because a recording whose first sequence header comes before a P picture stays refused.
  Encoders write the header before the I picture of a group, so a capture rarely starts that
  way.
* Bad, because an MPEG-2 recording that starts inside its first sequence header or between
  that header and its extensions stays refused, and so does a recording that starts inside the
  last slice before the header. FFmpeg joins what is left of that slice to the packet with the
  header, and seizurecheck reads no packet that starts inside a picture. Issue 175 has the counts.
* Bad, because the frame times of an MPEG-1 elementary stream have one frame period too many
  near its start
  ([issue 189, an MPEG-1 elementary stream gets one frame period too many near its
  start](https://github.com/martinfrancois/seizurecheck/issues/189)). A recording cut right before
  its first sequence header has them: it starts with an open group, where the first frame lasts
  four periods, and `main` times a whole stream that starts that way the same. A recording whose
  packets left out hold a B picture does not: FFmpeg sees that picture while it opens the file
  and times every frame analysed one frame period after the one before.
* Good, because a stream that starts at a group header, with its sequence header gone, gets a
  verdict from the next sequence header on. FFmpeg alone refuses its first pictures while it
  opens the file, and ADR 0186 gave no verdict for that message.
* Bad, because zeros in place of the last picture of a stream are no longer refused. They leave
  the same pictures as a file cut before that picture, which had a verdict already. Zeros in
  place of a picture that is shown before one that is analysed stay refused, also right before
  a last picture that is cut short.
* Bad, because the three cuts under "The end" stay refused.
* Neutral, because the times of a report count from the first frame analysed, as in every other
  file. A container's own times for the pictures left out do not move it.

### Confirmation

`crates/seizurecheck-decode/src/stuffing.rs` tests `HeldPackets`: the packets left out for each way a
stream starts inside a sequence, a first sequence header before a P picture or inside a packet, a
packet before the first sequence header with and without a stored configuration, a stream with no
sequence header at all, a sequence extension or a sequence display extension before the first
sequence header, a P picture after a sequence end code, the B pictures of an open and of a
closed first group, a last picture without its last row at the end of the stream, before another
packet and before a sequence end code, zero bytes at the end of a stream that stops inside a group,
and zero bytes before a cut B, I or P picture with and without a picture missing in them.
`crates/seizurecheck-decode/src/ffi/log.rs` tests that a sink tells the messages of FFmpeg's read-ahead
decoders from the others.

`crates/seizurecheck-decode/tests/decode/cut_recordings.rs` decodes the fixtures of `generate.sh`:
`cut-at-the-start.m2v`, `cut-in-the-last-picture.m2v`, `cut-at-both-ends.m2v` and
`cut-in-the-last-picture-at-a-constant-bit-rate.m2v` give the frames of the file they were cut
from, `cut-at-both-ends.ts` gives 4 frames at the container's times, `cut-before-the-last-row.m2v`
loses its last picture, and `accepted-zeros-for-the-last-picture.m1v` decodes with no stuffing
counted. `cut-before-a-group-header.m2v` and `cut-before-a-group-header.mkv` start with a group
whose sequence header, with a flat intra matrix, is gone: their first group is left out, where
FFmpeg's decoder would read it with the default matrices of the next header.
`mpeg2-first-sequence-header-only-in-the-container.mkv` has the same packets and stores that
header, and decodes whole. `unproven-zeros-for-a-b-picture-before-a-cut-last-picture.m2v` is
refused for its zero bytes. `mpeg_set.rs` pins the refusal of
`unproven-cut-recording-without-an-i-picture.m2v` and of
`unproven-cut-recording-with-a-sequence-header-before-a-p-picture.m2v`, which goes on with a whole
stream, and of
`unproven-cut-recording-with-a-display-extension-before-the-first-sequence-header.m2v`, whose first
packet states BT.2020 and PQ before a whole stream that states no colours. `cut_recordings.rs`
pins the refusal of `unproven-colours-only-in-a-later-sequence-header.mkv`, which stores a sequence header without colours and
goes on with one that states BT.709: decoding ends where FFmpeg's tags change. In the command line,
`decoder.rs` tests the words of the three interpretations.

## Pros and Cons of the Options

### Leave out the packets before the first sequence header and a last picture that stops before its last row, and say so in the report

seizurecheck starts at the first packet that holds a sequence header, which has to start with it,
stops before a last picture without its last row, and lists what it left out as
interpretations of the verdict.

* Good, because FFmpeg decodes only packets that seizurecheck read whole and found inside the set.
* Good, because the start is a point where a decoder needs nothing from before it.
* Bad, because a part of the file is not analysed, and the user has to read the report to know.

### Start at the first I picture, with the sequence header FFmpeg finds later in the file

FFmpeg hands the first sequence header of the file to the decoder as its configuration, so the
decoder can start at an I picture that comes before that header.

* Good, because it analyses up to one group more.
* Bad, because the matrices of that group are not in the file. A stream that loads its own
  matrices with one header and goes back to the default ones with the next would be decoded
  with the wrong ones, with no error.

### Send the cut pictures to FFmpeg and analyse what it makes of them

FFmpeg gets every packet of the file, and seizurecheck analyses the frames it returns.

* Good, because the report covers every picture of the file.
* Bad, because FFmpeg predicts the first pictures from nothing and fills the rows a cut picture
  lacks from its neighbours. Another decoder shows other pictures, so a verdict on FFmpeg's
  would be the error this project avoids first.
* Bad, because FFmpeg reports the cut as an error, which ends the decoding under ADR 0080.

### Keep refusing

A file that starts inside a sequence or stops inside a picture gets no verdict, as under
ADR 0186.

* Good, because no part of a file with a verdict is left out.
* Bad, because most captures of a broadcast get no verdict, and no remux removes a cut last
  picture without a tool that reads the stream.

## More Information

Measured on 2026-11-16 with FFmpeg 9.0.2, against `main` at 85cde20.

`docs/research/mpeg-samples-of-ffmpegs-test-suite.md` has the samples of FFmpeg's test suite,
with the reason for each one that still has no verdict. The frames seizurecheck analyses of the 6
sample streams that gained a verdict were compared with those of libmpeg2 0.5.1, which starts
at the first sequence header too: 310 frame pairs differ by 0.075 of 255 at most, in the mean
absolute difference of the luma of a pair. That is the rounding of two inverse transforms.

A stream whose first group lost the sequence header that loaded its intra matrix, with the
default matrices in the next header, gives the frames of the whole stream from that header on:
as an elementary stream, in a transport stream and in a Matroska track without a configuration.

The streams of the reviews of ADR 0186 and ADR 0183 ran on both builds: 819 built to get a
verdict on other pictures than a stream holds, and 232 from ordinary encoders. 4 of the first
kind gain a verdict and none loses one. One has a last picture without the slice of its last
row and no sequence end code, and that picture is left out. Three start with a sequence end
code in a packet of its own, that packet is left out, and every picture is analysed. The
streams with a sequence end code after a picture without its last row stay refused as damaged.
Of the second kind, a 1080i transport stream without 1,400 transport packets at its two ends
gains a verdict, as it is and as an elementary stream, and nothing else changes.

What FFmpeg's read-ahead takes from a packet that is left out was measured on streams of
FFmpeg's encoders. A stream of 24, 30,000/1,001, 50 or 60 pictures a second, MPEG-1 or MPEG-2,
that starts at the second, third, fourth or sixth picture of its first group of 12 is timed at
its own rate: its 48 frames last 2 s, 1.6016 s, 0.96 s and 0.8 s. FFmpeg states a stream with
a picture before its first sequence header as progressive, whatever its pictures are. The
report takes interlacing from each frame it analyses too, and names interlaced fields for the
same streams with and without a P picture of a progressive or an interlaced stream before
them.

The first review of this change cut 15 streams of FFmpeg's encoders at 1,695 places: MPEG-1
and MPEG-2 of 30 pictures, with and without B pictures, with closed groups, interlaced, 4:2:2
and at a constant bit rate, as elementary, transport and program streams, cut at arbitrary
bytes and the transport streams between transport packets. 1,367 cuts get a verdict, on 24,494
frames. Each frame is a frame of its whole stream, in order, by the SHA-1 of its luma. None of
the 720 cuts at the start alone is refused. Issue 175 has the counts for the end.

The same review built 63 streams by hand. 19 have a first sequence header that cannot start
the stream, with another frame rate, `low_delay`, other colours or a group header marked
closed before it. The first build of this change left that header out and gave verdicts at
the wrong times, in the wrong picture order or on pictures predicted from nothing. 4 have
zeros in place of a picture before a last picture that is cut short. All 23 are refused now,
and the other 40 keep their exit codes.

The second review put headers into packets that are left out: 331 streams built by hand, and 1,501
cuts of 30 more streams of FFmpeg's encoders, with other options and muxers, audio and a mux rate,
411 of them aimed at the picture before a sequence header and at the header itself. A sequence
display extension in a packet that was left out set the colours of every frame, and a sequence
extension there changed the frame delay of an MPEG-1 stream: the 63 streams with a sequence display
extension in such a packet and the 11 with a sequence extension are refused now, and so are 58 of
the aimed cuts, which start inside a sequence header. A group header marked closed, user data that
names an encoder, a sequence end code, a sequence error code and a picture in a packet that is left
out change no frame and no colour against the same stream without the packet, and neither do times
of a container that put those packets earlier, at one time or at none. The durations stay the same
too, but for one case: a B picture left out of an MPEG-1 elementary stream makes FFmpeg time every
frame analysed one frame period after the one before, as a player shows them, where the stream
without that packet has the frame period too many of issue 189. The 816 cuts with a verdict give
18,852 frames, each a frame of its whole stream, in order.

The third review compared each cut with the same stream from its first sequence header on: 198
cuts of elementary streams at every packet boundary, MPEG-1 and MPEG-2 at five frame rates; 64
streams with other elements in packets that are left out (a quantiser matrix extension, a picture
display extension, the copyright and scalable extensions, closed captions, active format and bar
data, the flags of a picture coding extension); 209 cuts of transport and program streams; and
Matroska tracks whose blocks that are left out split a start code of an extension. None changed a
frame or a colour. Field pictures in a packet that is left out are refused, as field pictures are
anywhere (issue 104). FFmpeg reads each Matroska block on its own, so it never sees a
start code split between two.

A stream of 72 pictures with one group of 60, cut so that 58 packets are left out and 12 frames
stay, has every frame one frame period after the one before, at 24, 30,000/1,001, 50 and 60 pictures
a second, MPEG-1 and MPEG-2. The frame rate FFmpeg works out over all packets it reads does not move
the frames that are analysed.

Decoding 3,000 frames of 720 by 576 takes 2.46 s of processor time with this change and 2.47 s
without it (`examples/decode_speed.rs`, the median of 20 runs each, in turns, on 24 processors
at a load of 27 to 42). The new code runs once for each packet. It copies the parser's state
only until the stream has started, and searches a packet for a sequence end code only when its
picture lacks its last row.
