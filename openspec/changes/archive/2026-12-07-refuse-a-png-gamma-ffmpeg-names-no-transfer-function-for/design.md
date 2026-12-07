# Design

## Context

`populate_avctx_color_fields` in FFmpeg's `libavcodec/pngdec.c` sets a transfer tag from a `gAMA` chunk only for 45,356 to 45,554, 35,615 to 35,813, 38,363 to 38,561 and 99,901 to 100,099. For any other value the frame has no transfer tag, and `colour::describe` fills in sRGB as it does for a PNG without colour chunks. The decoder cannot tell the two apart from the frame.

`png.rs` already reads the colour chunks of each picture of a PNG stream (ADR 0196), and the bridge has a packet rule per codec.

## Goals / Non-Goals

**Goals:**

- The file of issue 511 gets no verdict, with the stated gamma in the message.
- A PNG without a `gAMA` chunk, with a `gAMA` chunk of 0, or whose frames carry the transfer tag FFmpeg has for its `gAMA` value keeps its result.
- No range of FFmpeg's decoder is copied into seizurecheck.

**Non-Goals:**

- Measuring such a file with the exponent it states. Issue 521 holds that.
- Reading an ICC profile (issue 435), and the values beside 1 / 2.2 that FFmpeg turns into code 4 (issue 505).

## Decisions

`png::stated_gamma` walks the chunks before the first `IDAT` or `IEND` chunk. It gives the gamma of the one `gAMA` chunk there when its value is not 0 and no `iCCP` chunk stands there, nothing when there is none, and an error when there are several or when the chunk is not four bytes long: FFmpeg reads the first four bytes of a longer chunk and takes a shorter one as 0, and libpng passes over both.

For a PNG stream, `ColourChunks` keeps the gamma of the first picture. Its comparison of the pictures (ADR 0196) now also holds on which side of the picture data a colour chunk stands, because FFmpeg sets the tags of a frame at its first `IDAT` chunk and libpng passes over a colour chunk after it. For an animated PNG, `AnimationGamma` reads the configuration of the stream, which holds the chunks before the first `fcTL` chunk, and then the first packet, which holds the chunks from there on: FFmpeg's reader splits the file there, and both FFmpeg's decoder and libpng read a `gAMA` chunk in either part.

`picture` in the bridge refuses a frame whose transfer tag is unspecified when the stream states a gamma. The check is on the frame's tag, so the four ranges stay FFmpeg's alone: a value inside one gives a tagged frame, which is measured or refused by its code. An `sRGB` chunk and a `cICP` chunk that names a transfer function give a tagged frame too. Several `gAMA` chunks are refused when the packet is read, whatever tag the frame gets.

The refusal is a "does not read" error with the place of the frame, like the other colour statements a stream makes that seizurecheck cannot follow (ADR 0196).

## Risks / Trade-offs

- PNG files written by FFmpeg before 6.0 from video tagged BT.709 state 50,994 with a `cHRM` chunk and get no verdict. Issue 521 holds the model that would measure them.
- A file with an `iCCP` chunk and a `gAMA` chunk is still read as sRGB. FFmpeg fails a frame whose profile does not decompress, so the chunk cannot be a way past the check on a frame that decodes, but a profile a browser cannot use makes the browser fall back on the `gAMA` chunk. Issue 435 holds the profile.
- A `cICP` chunk that names no transfer function leaves the frames without a tag, so a file with such a chunk and a `gAMA` chunk gets no verdict also when the value is one FFmpeg has a transfer function for, such as 45,455. An animated PNG of that kind got no verdict before either, because FFmpeg gives its later frames the tag of the gamma. A stream of PNG pictures that each have both chunks was read as sRGB before, by FFmpeg's code and not by a run.
- The first frame decides. FFmpeg keeps the gamma for the later frames of an animated PNG, and a frame whose tags differ from the first ends the decoding as before.
