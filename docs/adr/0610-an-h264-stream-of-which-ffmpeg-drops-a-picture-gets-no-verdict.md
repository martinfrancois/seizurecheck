---
status: accepted
date: 2026-12-24
decision-makers: ["implementing coding agent, under martinfrancois's instruction to bring the milestones to version 1.0.0; he has yet to confirm it"]
consulted: []
informed: [martinfrancois, Future maintainers and coding agents working on this repository]
---

# An H.264 stream of which FFmpeg drops a picture gets no verdict

## Context and Problem Statement

The pictures of an H.264 stream can come in another order than they are shown in. FFmpeg holds pictures
back to put them in order. Where it held back too few, it has already returned a later picture when an
earlier one comes. It then drops the earlier one and says so only in a line for debugging, "no picture
ooo" (`h264_select_output_frame` in `libavcodec/h264_slice.c`). A verdict missed that picture and did
not say so ([issue 919](https://github.com/martinfrancois/seizurecheck/issues/919)). In some of these ways
FFmpeg also returns pictures in the wrong order and says nothing about it, which can turn a fail into a
pass:

* The stream states how many pictures come before one that is shown earlier (`max_num_reorder_frames`),
  and states too few.
* The stream states nothing. FFmpeg then learns the number from the pictures it sees, and drops one each
  time a stream needs more than before. A stream of 17 pictures lost one of them.
* A picture marks every earlier picture as unused for reference, which starts the order count again
  without an IDR picture. All earlier pictures are shown before it (ITU-T H.264 8.2.1). FFmpeg places
  it by the count its header states, and holds the pictures after it against the count from before.
* A stream that states that no picture is out of order goes on with one that needs pictures held back, as in
  a joined recording. FFmpeg holds back none up to there. Where both streams write their order counts out
  (type 0), it then compares the first pictures of the second with the last count of the first, and drops them.
* A picture comes after 16 or more that are shown later. FFmpeg takes it for the start of a new order, returns
  it after them and logs a line at its verbose level, "Invalid POC".
* The frame numbers decide the order (types 1 and 2), the stream may skip some, and it skips the number 0,
  where the numbers start again. FFmpeg fills the skipped numbers in and misses that start. It then puts the
  picture before those it still holds back, or drops it, depending on how many it holds.

A valid stream can do each of these but the first. What does seizurecheck do with a stream of which FFmpeg drops a
picture, or shows one in the wrong place?

## Decision Drivers

* A pass must not hide a picture that was never analysed.
* A stream that states its reordering rightly, or states none, keeps its verdict.
* The pictures are analysed in the order they are shown in.

## Considered Options

* Hold back what the level allows, and refuse a stream of which FFmpeg still drops a picture
* Analyse the rest and count the pictures dropped
* Always hold back 16 pictures

## Decision Outcome

Chosen option: "Hold back what the level allows, and refuse a stream of which FFmpeg still drops a
picture", because the first part gives every stream that states nothing its whole verdict, and what is
left is a stream that FFmpeg gets wrong.

* seizurecheck opens FFmpeg's H.264 decoder with its option `strict`. Where a stream states no number,
  FFmpeg then holds back as many pictures as the level of the stream allows for its picture size, up to
  15. The standard infers that number up to 16 (ITU-T H.264 E.2.1), and none for a stream whose profile
  says that it holds only intra pictures. FFmpeg holds pictures back there too, which changes no frame.
* A line "no picture ooo" or "Invalid POC" from the decoder that seizurecheck opened ends the decoding. The
  lines of the decoders FFmpeg opens itself, to learn what the file holds, do not count, and neither do those
  after a seek, when seizurecheck reads single frames again for the report.
* Where the order count starts again, FFmpeg can also drop a picture without that line, or return two
  pictures in the wrong order. seizurecheck therefore reads the operation in the header of every
  reference picture and ends the decoding in two cases: the picture states a lower count than one shown
  before it, or FFmpeg counts two of the pictures up to the next reference picture by different turns of
  the count. It does not follow order counts of type 1, which few encoders write, so there each such
  operation ends the decoding. So does every one in the second field of a frame with a count of type 0, whose
  order seizurecheck does not compare either, and a slice header that it cannot read up to the operations. In a
  stream of type 2 the pictures are shown in the order of the stream, and FFmpeg keeps that through such an
  operation.
* A field that marks every earlier picture as unused has the number 0 from then on, and the other field of its
  frame has to state 0 (7.4.3). FFmpeg leaves the frame out without a line where it does not. As seizurecheck now
  reads the operation, it takes a second field with the number 0 only after such a first one. Any other pair of
  different numbers is a field without the other field of its frame
  ([ADR 0560](0560-an-h264-field-picture-without-the-other-field-of-its-frame-is-refused.md)).
* In a stream of type 1 or 2, seizurecheck ends the decoding at a picture whose frame number is lower than that
  of the picture before it and not 0. A picture that starts the order count again counts as number 0 there.

Each refusal says that seizurecheck does not read the stream. It does not call the file damaged, because
a valid stream can be the reason.

FFmpeg's HEVC decoder drops no picture there. It returns one that comes too late after the later one
(`ff_hevc_output_frames` in `libavcodec/hevc/refs.c`), so an HEVC stream that states too small a number comes
back whole and in the wrong order. [ADR 0616](0616-an-hevc-stream-whose-pictures-ffmpeg-returns-out-of-order-gets-no-verdict.md)
is about that.

### Consequences

* Good, because every picture of a stream that states no number is analysed.
* Good, because two lost fields around the frame number 0 no longer pass for one frame.
* Good, because the count of pictures left out near the start of a recording
  ([ADR 0443](0443-an-h264-or-hevc-recording-that-starts-inside-a-stream-is-analysed-from-its-first-random-access-picture.md))
  no longer has to allow for most of the places where the order count starts again.
* Bad, because a stream that states too small a number gets no verdict, though players without FFmpeg may
  show it whole.
* Bad, because a valid stream whose order count starts again at a picture with a lower count gets no
  verdict, also where FFmpeg happens to return all its pictures in order.
* Bad, because a valid stream with a picture that comes after exactly 16 shown later gets no verdict. FFmpeg
  holds back 15 at most.
* Bad, because a stream that skips the frame number 0 gets no verdict, also where FFmpeg returns all its
  pictures in order.
* Bad, because the joined recording above gets no verdict, although both streams are valid. x264 writes no
  such first stream, as without B pictures it uses type 2, and recordings of it joined in either order keep
  every picture. FFmpeg would keep them all if it held one picture back from the start on. That also delays the
  pictures of every other stream by one, and a transport stream that lost a time then loses its verdict.
* Bad, because the decoder holds more pictures of a stream that states nothing: at most as many as the
  level allows, 4 at 1920x1080 and level 4, 15 for a small picture. Those 4 take less than 1 % of what an
  analysis of that size is estimated to need
  ([ADR 0572](0572-the-memory-estimates-are-for-one-pass-and-spare-memory-buys-speed.md)), so the estimate stays.
* Neutral, because the analysis version of every rule set goes up
  ([ADR 0032](0032-tool-version-and-analysis-version-per-standard.md)): a stream that states no number can get
  pictures it was missing, which can change its verdict.

### Confirmation

`crates/seizurecheck-decode/tests/decode/h264_order.rs` decodes a stream that needs more reordering after
its sixth picture. It gets all 13 pictures in order where it states the right number and where it states none,
and an error where it states one too few. A picture that comes 15 places late is put in its place, and one 16
places late gives an error. So do four streams whose order count starts again, two of them in a second field,
and a stream that skips the frame number 0, while one that skips other numbers gives all its frames in order.
`crates/seizurecheck-decode/tests/decode/h264_field_pictures.rs` decodes a stream whose first field of a frame
starts the order count again, and refuses one whose second field then keeps its number, and one that lost two
fields around the number 0.
`crates/seizurecheck-decode/src/h264.rs` tests both sides of each rule, near the start of a stream and
far into it. Two joined streams, of which only the second has pictures out of order, get an error.

5,000 small streams from a script, with pictures out of order, restarts of the order count and leading
pictures in random places, checked the whole rule once. 3,216 were decoded, each with every picture in its
order. 1,784 were refused, all of them with a restart. FFmpeg returned 469 of those in the right order. Of
1,500 pairs of these streams, joined, 534 were decoded, each with every picture in its order. In 866 pairs
one stream is refused on its own, and 100 were refused for the join. A second script wrote 2,000 streams of
all three types, with a picture 10 to 19 places late or with skipped frame numbers. 1,140 were decoded, each
with every picture in its order. 860 were refused, of which FFmpeg returned 8 in the right order. A third
one wrote 2,000 streams of frames and field pictures, with restarts in a frame or in either field. 939 were
decoded, each with every picture in its order. 1,061 were refused, of which FFmpeg returned 786 in the right
order. A fourth one wrote 2,000 more of these, in part with a second field that keeps its frame number after the
first field started the order count again, which FFmpeg does not join to a frame. 861 were decoded, each with
every picture in its order. 1,139 were refused, of which FFmpeg returned 740 in the right order. The scripts are
not in the repository.

## Pros and Cons of the Options

### Hold back what the level allows, and refuse a stream of which FFmpeg still drops a picture

FFmpeg gets the number the standard infers, and the decoding ends at the first picture it drops.

* Good, because no verdict misses a picture.
* Bad, because a wrong header that no player minds takes the verdict away.

### Analyse the rest and count the pictures dropped

The report would say how many pictures FFmpeg dropped, as
[ADR 0484](0484-pictures-ffmpeg-drops-where-an-hevc-sequence-starts-are-counted.md) does for HEVC.

* Good, because such a stream keeps a verdict.
* Bad, because the loss has no bound. In one test stream FFmpeg drops 4 of 9 pictures, and in a longer one it
  would drop every picture up to the next IDR picture. ADR 0484 is about a join of two recordings, where a
  few pictures are lost at a known place.
* Bad, because pictures in the wrong order would need another note.

### Always hold back 16 pictures

FFmpeg would hold back the most pictures any H.264 stream may need, whatever the stream states.

* Good, because a stream that states too small a number would get its whole verdict.
* Bad, because each 3840x2160 stream would need memory for 11 or more further pictures.
* Bad, because the order after a picture that starts the count again would still be wrong.

## More Information

FFmpeg 9.0.3. Its option `strict` has one other effect on H.264: it ignores a stated mastering display
luminance whose minimum is 0, which seizurecheck does not read.
