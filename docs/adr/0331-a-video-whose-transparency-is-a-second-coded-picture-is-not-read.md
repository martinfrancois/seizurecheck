---
status: accepted
date: 2026-12-07
decision-makers: ["implementing coding agent, on the plan of the issue the pre-release review filed"]
consulted: []
informed: [martinfrancois, Future maintainers and coding agents working on this repository]
---

# A video whose transparency is a second coded picture is not read

## Context and Problem Statement

VP8 and VP9 have no alpha channel. A WebM or Matroska file gives such a video transparency by
storing a second coded picture beside each frame, whose luma is the opacity: a block addition
with `BlockAddID` 1, the number Matroska leaves to the codec, under a track that says
`AlphaMode` 1. Chromium plays such a file with its transparency.

FFmpeg's own VP8 and VP9 decoders, the ones the built-in FFmpeg has, do not read the second
picture. They hand out opaque `yuv420p` frames, and FFmpeg passes the bytes on as packet side
data that nothing uses. So the backdrop of
[ADR 0076](0076-transparent-pictures-are-put-on-a-white-backdrop.md) never applied, and
seizurecheck gave a verdict on the colour planes alone.
[Issue 440](https://github.com/martinfrancois/seizurecheck/issues/440) has the case: a black
clip that switches between opaque and fully transparent five times a second flashes between
black and white on a white page, and it passed WCAG 2.3.1.

What does the decoder do with a video that carries such pictures?

## Decision Drivers

* A missed hazard is the worse error. A verdict must be about the pictures a viewer sees.
* A file that states something seizurecheck cannot read is refused with the reason
  ([ADR 0317](0317-a-damaged-file-or-one-no-tool-writes-is-refused-with-its-reason.md)).
* Players do not agree on when the second picture counts. Chromium opens its alpha decoder only
  when the track says `AlphaMode` 1, shows a frame without the addition opaque, and drops an
  addition whose number is neither 1 nor 4 (`media/formats/webm/webm_video_client.cc`,
  `media/formats/webm/webm_cluster_parser.cc` and `media/filters/vpx_video_decoder.cc`, read on
  2026-12-07). FFmpeg with libvpx gives addition 1 of a packet to its alpha decoder, whatever
  the track says (`libavcodec/libvpxdec.c` of FFmpeg 9.0.2).
* The change is a release blocker and must stay small. Another change to the same file of the
  decoder is under way.

## Considered Options

* Refuse a video once a packet carries block addition 1
* Refuse a video whose track says `AlphaMode` 1
* Refuse only where the track says `AlphaMode` 1 and a packet carries the addition
* Decode the second picture with a second decoder now
* Keep the verdict on the colour planes and list the gap as a limit

## Decision Outcome

Chosen option: "Refuse a video once a packet carries block addition 1", because that is the one
sign that a player may show other pictures than FFmpeg decodes, and it needs a few lines.

* The decoder ends with "seizurecheck does not read the layout of the video" at the first packet
  of the chosen video stream that brings a Matroska block addition with the number 1, and the
  reason names the transparency. The frames before that packet are handed out first.
* Only a VP8 or VP9 stream is refused so. The codec sets what addition 1 means, and
  `libavcodec/libvpxdec.c`, which decodes these two, is the one decoder of FFmpeg 9.0.2 that
  reads the side data as a picture.
* FFmpeg hands on one block addition for a packet, the last one of the block that it does not
  skip, because `av_packet_add_side_data` keeps one entry of a type. It skips none in a WebM
  file, and in another Matroska file it skips a number other than 1 that the track does not
  map. A block with addition 1 and a later addition that FFmpeg hands on therefore keeps its
  verdict. FFmpeg with libvpx gets the same one addition and decodes no opacity for such a
  frame, and Chromium refuses a block with more than one (`webm_cluster_parser.cc`). No file of
  that kind was at hand.
* The track's `AlphaMode` is not looked at. With the addition and without `AlphaMode`, Chromium
  shows the video opaque and FFmpeg with libvpx shows it with its transparency, so no single
  picture is the one a viewer sees. With `AlphaMode` 1 and without any addition, both show the
  video opaque, and seizurecheck analyses it. FFmpeg 8.1.3 writes that second kind of file when
  it encodes a transparent WebM again and its own decoder has dropped the opacity.
* A block addition with another number is passed over, as before. Matroska gives the other
  numbers to other data, such as time codes and ITU-T T.35 messages, and what those mean for a
  verdict is not part of this record.
* Transparency that FFmpeg's decoder returns as an alpha plane is not touched and goes on the
  backdrop of ADR 0076: ProRes 4444, the animated image formats, and HEVC with an alpha layer.

### Consequences

* Good, because a flash through the opacity of a WebM video no longer gets a pass.
* Good, because the check is in one place, where the packet is read, and the change that
  decodes the second picture removes it there.
* Bad, because a transparent WebM that Chromium plays gets no verdict until
  [issue 492](https://github.com/martinfrancois/seizurecheck/issues/492), which decodes the
  second picture, is done.
* Bad, because a file with the additions and no `AlphaMode`, which Chromium shows opaque, gets
  no verdict either. To make FFmpeg 8.1.3 write one for the fixture, a copy had to set the
  stream tag `alpha_mode=0`.

### Confirmation

`a_video_whose_frames_carry_a_coded_alpha_picture_does_not_open`,
`an_alpha_picture_that_first_comes_with_a_later_frame_ends_the_decoding_there`,
`a_track_that_states_transparency_and_stores_no_alpha_picture_is_read_as_opaque` and
`a_block_addition_with_another_number_is_passed_over` in
`crates/seizurecheck-decode/tests/decode/coded_alpha.rs`,
`block_addition_1_is_an_alpha_picture_only_for_vp8_and_vp9` in
`crates/seizurecheck-decode/src/ffi/mod.rs`, and
`a_video_with_a_coded_alpha_picture_gets_no_verdict` in `crates/seizurecheck-cli/tests/cli.rs`.
They pin the refusal, so the change that decodes the second picture replaces them and this
record.

## Pros and Cons of the Options

### Refuse a video once a packet carries block addition 1

Each packet of the video stream is checked for FFmpeg's side data of the type "Matroska block
additional" whose first eight bytes hold the number 1. The first such packet ends the decoding.

* Good, because it refuses the files whose packets FFmpeg hands on with addition 1, which
  are the ones FFmpeg with libvpx gives to its alpha decoder.
* Good, because a stale `AlphaMode` over opaque pictures still gets its verdict.
* Bad, because it refuses a file that Chromium shows opaque for want of `AlphaMode`.

### Refuse a video whose track says `AlphaMode` 1

The stream tag `alpha_mode`, which FFmpeg's Matroska reader sets from the track, would end the
opening.

* Good, because it refuses before the first packet.
* Bad, because FFmpeg 8.1.3 writes `AlphaMode` 1 over opaque VP9 pictures when it encodes a
  transparent WebM again, and a text tag `ALPHA_MODE=1`, which FFmpeg reads back under the same
  name, when it encodes one to H.264 in Matroska. Opaque files would get no verdict.
* Bad, because a file with the additions and without `AlphaMode` would keep its verdict on the
  colour planes, while FFmpeg with libvpx shows its transparency.

### Refuse only where the track says `AlphaMode` 1 and a packet carries the addition

Both signs together, which is when Chromium shows transparency.

* Good, because it follows Chromium.
* Bad, because it follows one player where another shows other pictures, and errs toward a
  pass.

### Decode the second picture with a second decoder now

A second VP8 or VP9 decoder would decode the addition of each packet, and its luma plane would
become the alpha plane of the frame.

* Good, because the file gets a verdict on the backdrop, as ProRes 4444 does.
* Bad, because the frame the decoder hands on would hold planes of two FFmpeg frames, which
  changes how every picture is stored, and frames without an addition and damaged alpha pictures
  need rules of their own. That is issue 492, not a change for the days before the first release.

### Keep the verdict on the colour planes and list the gap as a limit

Nothing would change in the decoder, and the limits page would name the case.

* Good, because no file loses its verdict.
* Bad, because a full-frame flash at 5 flashes a second passes, in a format Chromium plays.
  martinfrancois's rule is that a known miss is closed where a refusal is cheap.

## More Information

Measured on 2026-12-07 with FFmpeg 9.0.3 built in. The clip of issue 440 (VP9, 320 by 240, 3 s,
opaque for 3 frames and transparent for 3) and `vp8_alpha/vp8_video_with_alpha.webm` of FFmpeg's
test suite passed every rule set before the change and are refused by it. `hevc/alpha.mp4` of
the same suite gets its verdicts with the note that 50 frames have transparent pixels: FFmpeg's
HEVC decoder returns the alpha layer as a plane. None of the eight WebM and Matroska files of
the real footage list carries a block addition.

The six fixtures are described in `crates/seizurecheck-decode/tests/fixtures/README.md` under
"Transparency as a second coded picture".
