# Proposal

## Why

FFmpeg's MPEG-1 and MPEG-2 video decoder accepts many streams the standards do not allow and
decodes some of them, without an error, to pictures no other decoder shows. seizurecheck kept a list
of such layouts to refuse. Six rounds of review each found one more, and five are open: a last
macroblock row that goes missing, a group of pictures without its I picture, an extension after a
group header, extension data in MPEG-1, and a lone field picture in Matroska. A list of refusals
has no end.

The messages had two faults. A refusal of a layout the standards allow said "the file is
damaged". A refusal of a file seizurecheck cannot open named the file twice, and a refusal at a frame
counted frames from 0.

Issues:
[MPEG-2 pictures with an odd number of macroblock rows can lose their last row without an
error](https://github.com/martinfrancois/seizurecheck/issues/106),
[MPEG streams that break header rules FFmpeg does not check get a
verdict](https://github.com/martinfrancois/seizurecheck/issues/107),
[A refusal of a legal MPEG layout says the file is
damaged](https://github.com/martinfrancois/seizurecheck/issues/115),
[An MPEG-2 quantiser matrix extension before the first picture header gets a
verdict](https://github.com/martinfrancois/seizurecheck/issues/116),
[MPEG-1 picture extension data that FFmpeg reads as quantiser matrices gets a
verdict](https://github.com/martinfrancois/seizurecheck/issues/117),
[MPEG-2 field pictures in Matroska get a verdict when a frame has only one
field](https://github.com/martinfrancois/seizurecheck/issues/118) and
[A refusal names the file twice and counts frames from
0](https://github.com/martinfrancois/seizurecheck/issues/126).

## What Changes

- The decoder reads every start code of an MPEG-1 or MPEG-2 video stream, every header and
  extension, and the start of every slice. The stream gets a verdict only when each is inside
  the set that ADR 0186 states. The macroblocks stay FFmpeg's to read.
- The set has the start codes of a video stream in the order of the syntax, header values FFmpeg
  decodes as the standards say, one whole frame picture in each packet, and slices that start in
  raster order and leave no macroblock row of an MPEG-2 picture out.
- seizurecheck itself refuses 3 or more zero bytes after the last slice of a picture that the rule of
  ADR 0172 does not show to be stuffing. Before, FFmpeg read such a packet whole.
- FFmpeg decodes MPEG-1 and MPEG-2 video with the error detection `explode`, so a macroblock no
  slice decoded fails the packet.
- B pictures before the second I or P picture of a stream are decoded when their group is marked
  closed, and every verdict then lists the interpretation `closed-gop-flag-taken-at-its-word`. In
  an open group FFmpeg leaves them out, as before.
- A refusal of a layout outside the set starts "seizurecheck does not read the layout of the video".
  "The file is damaged" stays for damage. `DecodeError::NotRead` is a new variant of the public
  error.
- A message counts frames from 1, and a file that cannot be opened is named once.
- **BREAKING** for files, not for the interface: the layouts listed in ADR 0186 under "What gets
  no verdict that had one" had a verdict and get none now.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `decoding`: MPEG-1 and MPEG-2 video is yielded only inside the set; the refusal says whether
  the file is damaged or its layout is not read; frames in a message count from 1.
- `command-line`: a file that cannot be opened is named once, and a verdict that rests on the
  `closed_gop` flag lists that.

## Impact

`crates/seizurecheck-decode/src/mpeg_video.rs` (new), `stuffing.rs`, `ffi/mod.rs`, `error.rs`,
`video_file.rs`, `info.rs`; `crates/seizurecheck-cli/src/decoder.rs`; the decoder's fixtures and their
tests; ADR 0186 and a sentence each in ADR 0172, 0174 and 0185.
