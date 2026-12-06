---
status: accepted
date: 2026-11-17
decision-makers: ["orchestrating and implementing coding agents, under the owner's autonomy rule of 2026-11-13; the owner has yet to confirm it"]
consulted: []
informed: [martinfrancois, Future maintainers and coding agents working on this repository]
---

# A GIF frame without a graphic control extension lasts 100 ms

## Context and Problem Statement

A GIF states the delay of an image in a graphic control extension before it. The extension is
optional. [ADR 0224](0224-a-looping-image-shows-a-short-frame-delay-for-100-ms-as-browsers-do.md)
analyses a frame for 100 ms where Chromium, Firefox and Safari all show it so, and takes the
other delays from FFmpeg. For an image without an extension, FFmpeg and the browsers read
different delays ([issue 229](https://github.com/martinfrancois/seizurecheck/issues/229)):

* FFmpeg's GIF parser keeps the delay of the last extension it read. It sets the delay only when it
  reads an extension
  ([`gif_parser.c` line 141](https://github.com/FFmpeg/FFmpeg/blob/n9.0.2/libavcodec/gif_parser.c#L141)),
  and gives each frame that delay, or 100 ms for 0
  ([line 194](https://github.com/FFmpeg/FFmpeg/blob/n9.0.2/libavcodec/gif_parser.c#L194)). An
  image without an extension gets the delay of the image before it.
* Firefox sets the delay to 0 after each image, before it reads the next
  ([`nsGIFDecoder2::EndImageFrame`](https://github.com/mozilla-firefox/firefox/blob/f612f4a72980aeb8d7a868d53534ad698b2ee602/image/decoders/nsGIFDecoder2.cpp#L311-L313)).
* Chromium decodes GIF with Wuffs, which sets the delay to 0 after each frame
  ([`wuffs_gif__decoder__reset_gc`](https://github.com/google/wuffs-mirror-release-c/blob/3bbda65fd6e7266f6cd80bc48f0c7ebce4e8f24b/release/c/wuffs-v0.3.c#L32884-L32889),
  called at [line 32864](https://github.com/google/wuffs-mirror-release-c/blob/3bbda65fd6e7266f6cd80bc48f0c7ebce4e8f24b/release/c/wuffs-v0.3.c#L32864)),
  at the revision Chromium `c7e4b511` pins.
* The WebKit ports other than Safari read each image into a new frame whose delay starts at 0
  ([`GIFImageReader::addFrameIfNecessary`](https://github.com/WebKit/WebKit/blob/401b6a23654e5043803092d8e2557cbb77bff876/Source/WebCore/platform/image-decoders/gif/GIFImageReader.cpp#L796-L800)).
  Safari reads GIF through Apple's ImageIO, whose source is closed, and takes 0 when ImageIO gives
  a frame no delay
  ([`ImageDecoderCG::frameDurationAtIndex`](https://github.com/WebKit/WebKit/blob/401b6a23654e5043803092d8e2557cbb77bff876/Source/WebCore/platform/graphics/cg/ImageDecoderCG.cpp#L580-L589)).

Every browser shows a delay of 0 for 100 ms. So a GIF whose first image states 500 ms and whose
second has no extension is analysed with the second frame on screen for 500 ms, where the browsers
show it for 100 ms. A frame held longer than a browser holds it can hide a flash rate a viewer
sees, so the verdict can pass a GIF that should fail.

Which delay should the analysis give a GIF image without a graphic control extension?

## Decision Drivers

* The verdict must match what a viewer sees in a browser
  ([ADR 0078](0078-animated-images-are-analysed-as-loops.md)).
* Where the readings differ, the analysis must not be more lenient than the browser that shows the
  most flashes.
* A file that decoded before must not be refused because seizurecheck and FFmpeg count its frames
  differently.

## Considered Options

* Give the image the delay of 0 the browsers read, and keep FFmpeg's times where its frames may
  differ from the images
* Keep FFmpeg's delays

## Decision Outcome

Chosen option: "Give the image the delay of 0 the browsers read, and keep FFmpeg's times where its
frames may differ from the images", because it gives the analysis the frames Firefox and Chromium
show, and changes no file whose frames seizurecheck cannot match to FFmpeg's.

* Where seizurecheck reads the GIF for its play count and its delays of 0
  ([ADR 0224](0224-a-looping-image-shows-a-short-frame-delay-for-100-ms-as-browsers-do.md)), it
  notes for each image the delay of the graphic control extension since the image before, or that
  there is none. An image without one has a delay of 0 and lasts 100 ms, and every later frame of
  the pass starts later or earlier by what that changes. The frames keep FFmpeg's time base of
  1/100 s, in which every GIF delay is a whole number of ticks.
* An image without an extension counts toward `Notes::lengthened_frame_delays` and the
  interpretation `short-frame-delays-shown-for-100-ms`, as a stated delay of 0 does. The text of
  the interpretation stays: the browsers read the delay as 0. For Safari that rests on the
  assumption under Consequences.
* The frames keep FFmpeg's times where FFmpeg may split the file into other frames than its
  images: where the blocks end at a byte that is no block, inside a block, or at a trailer with
  more bytes after it, such as a second GIF, where FFmpeg's parser starts again; and where a
  second image comes before the first extension, which FFmpeg's parser joins to the first. They
  keep them too where a graphic control extension is shorter than its 4 bytes or has a second
  block. Firefox and WebKit read 4 bytes from the start of a short block, past its end. FFmpeg
  reads the delay from the bytes of the block and, for a block of 1 or 2 bytes, from the length
  byte after it. Wuffs stops at such a block with an error. FFmpeg reads the delay of a second
  block again from that block, and Wuffs stops at it too. A frame whose time FFmpeg reads
  otherwise than seizurecheck computed ends the decoding with the error of
  [ADR 0170](0170-animated-png-delays-reach-the-analysis-at-their-stored-fraction.md), as an APNG
  delay does.
* A graphic control extension longer than 4 bytes states its delay in its first 4, as Firefox, the
  WebKit ports and FFmpeg read it. Wuffs stops at such a block with an error.
* A verdict can change, so every rule set's analysis version goes up by one.

### Consequences

* Good, because a GIF image without an extension is analysed for the 100 ms Firefox and Chromium
  show, so a flash rate the carried delay hid is seen.
* Good, because a GIF whose images all have an extension decodes as before.
* Bad, because the interpretation names Safari, and Safari shows the frame for 100 ms only if
  ImageIO gives a frame without an extension no delay, or one under 11 ms. If ImageIO carries the
  delay over as FFmpeg does, Safari shows that frame longer, and the analysis is the stricter of
  the two.
* Bad, because a GIF that FFmpeg may split otherwise, or with an unusual graphic control
  extension, keeps FFmpeg's carried delay, as Decision Outcome lists.

### Confirmation

The unit tests in `crates/seizurecheck-decode/src/plays.rs` give an image without an extension 100 ms
and count it, keep FFmpeg's times where the carried delay is 0 already, where the first image has
no extension, where an extension is shorter than 4 bytes or has a second block, where a second
image comes before any extension, after a stray byte, and where a second GIF follows the trailer,
and read the delay of a longer extension.
`crates/seizurecheck-decode/tests/decode/shown_delays.rs` decodes the fixture
`gif-without-a-graphic-control-extension-before-the-second-image.gif`, three frames of 500 ms
whose second extension `generate.sh` removes: the frames start at 0, 500 and 600 ms, the second
pass at 1,100 ms, and one delay is counted.

## Pros and Cons of the Options

### Give the image the delay of 0 the browsers read, and keep FFmpeg's times where its frames may differ from the images

seizurecheck reads the delay of each image from the file, gives an image without an extension 100 ms,
and keeps FFmpeg's times for a file whose frames it cannot match to its images.

* Good, because the analysis sees the frames Firefox and Chromium show.
* Good, because it reuses the exact times seizurecheck already gives an APNG.
* Bad, because seizurecheck reads GIF blocks a second time, as FFmpeg's parser does, and has to know
  where the parser splits frames.

### Keep FFmpeg's delays

Every frame keeps the delay FFmpeg's parser gives it, as before.

* Good, because it needs no code.
* Bad, because a frame that browsers show for 100 ms is analysed for as long as the frame before
  it, up to 655 s.

## More Information

The browser code was read at Chromium `c7e4b511`, Firefox `f612f4a7` and WebKit `401b6a23`, which
the links pin, and FFmpeg at 9.0.2. No browser was run.
