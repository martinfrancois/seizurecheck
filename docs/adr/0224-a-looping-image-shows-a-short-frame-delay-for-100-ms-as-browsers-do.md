---
status: accepted
date: 2026-11-17
decision-makers: ["orchestrating and implementing coding agents, under the owner's autonomy rule of 2026-11-13; the owner has yet to confirm it"]
consulted: []
informed: [martinfrancois, Future maintainers and coding agents working on this repository]
---

# A looping image shows a short frame delay for 100 ms, as browsers do

Narrowed by [ADR 0227](0227-a-gif-frame-without-a-graphic-control-extension-lasts-100-ms.md): a
GIF image without a graphic control extension lasts 100 ms, as Firefox and Chromium show it, where
FFmpeg gives it the delay of the image before.

## Context and Problem Statement

[ADR 0078](0078-animated-images-are-analysed-as-loops.md) repeats the frames of an animated image
until 5 s after the end of its first pass, and says the extra work "has a limit that does not
depend on the file". It does depend on the file: the number of passes is 5 s divided by the length
of one pass. The fuzzer of [issue 21](https://github.com/martinfrancois/seizurecheck/issues/21) made
an AVIF sequence of three frames that last 92 µs together, and seizurecheck decoded it about 54,000
times, more than 160,000 frames in 45 s, where a viewer sees no such thing
([issue 225](https://github.com/martinfrancois/seizurecheck/issues/225)).

A browser never shows a frame that short. Chromium, Firefox and Safari show a frame whose delay is
10 ms or less for 100 ms, in one place that every format of animated image goes through:

* Chromium: `DeferredImageDecoder::FrameDurationAtIndex`,
  [`if (duration <= base::Milliseconds(10)) duration = base::Milliseconds(100);`](https://github.com/chromium/chromium/blob/c7e4b51181416869b72c1e2c7e7662a03c75f0ec/third_party/blink/renderer/platform/graphics/deferred_image_decoder.cc#L306-L311).
* Firefox: `FrameTimeout::FromRawMilliseconds`,
  [`if (aRawMilliseconds >= 0 && aRawMilliseconds <= 10) return FrameTimeout(100);`](https://github.com/mozilla-firefox/firefox/blob/f612f4a72980aeb8d7a868d53534ad698b2ee602/image/FrameTimeout.h#L53-L54).
* Safari and the other WebKit ports: `if (duration < 11_ms) return 100_ms;` in
  [`ImageDecoderCG::frameDurationAtIndex`](https://github.com/WebKit/WebKit/blob/401b6a23654e5043803092d8e2557cbb77bff876/Source/WebCore/platform/graphics/cg/ImageDecoderCG.cpp#L595-L596)
  and in
  [`ScalableImageDecoder::frameDurationAtIndex`](https://github.com/WebKit/WebKit/blob/401b6a23654e5043803092d8e2557cbb77bff876/Source/WebCore/platform/image-decoders/ScalableImageDecoder.cpp#L216-L218).

The three tests differ only where a delay is not a whole number of milliseconds, and in what each
engine does to a delay before the test:

| Format | Chromium | Firefox | Safari | All three show 100 ms for |
|---|---|---|---|---|
| GIF | hundredths × 10, then ≤ 10 ms | the same | < 11 ms | 0 and 10 ms; GIF states nothing between 10 and 20 ms |
| APNG | [`1000 * num / den` in whole ms](https://github.com/google/skia/blob/cd1d58d89934aabfe39e221ab0173b078c952143/rust/png/FFI.rs#L876-L880), then ≤ 10 ms | [whole ms](https://github.com/mozilla-firefox/firefox/blob/f612f4a72980aeb8d7a868d53534ad698b2ee602/image/decoders/nsPNGDecoder.cpp#L52-L68), then ≤ 10 ms | < 11 ms | every delay under 11 ms |
| WebP | [whole ms](https://github.com/chromium/chromium/blob/c7e4b51181416869b72c1e2c7e7662a03c75f0ec/third_party/blink/renderer/platform/image-decoders/webp/webp_image_decoder.cc#L635), then ≤ 10 ms | [whole ms](https://github.com/mozilla-firefox/firefox/blob/f612f4a72980aeb8d7a868d53534ad698b2ee602/image/decoders/nsWebPDecoder.cpp#L634), then ≤ 10 ms | < 11 ms | every delay under 11 ms |
| AVIF | [whole µs](https://github.com/chromium/chromium/blob/c7e4b51181416869b72c1e2c7e7662a03c75f0ec/third_party/blink/renderer/platform/image-decoders/avif/avif_image_decoder.cc#L521-L526), then ≤ 10 ms | [whole ms](https://github.com/mozilla-firefox/firefox/blob/f612f4a72980aeb8d7a868d53534ad698b2ee602/image/decoders/nsAVIFDecoder.cpp#L238-L240), then ≤ 10 ms | < 11 ms | every delay up to 10 ms |

So the browsers disagree in two places. Chromium keeps an AVIF delay between 10 and 11 ms, such as
10.5 ms, where Firefox and Safari show 100 ms. Safari on Apple platforms reads the delay as a
`float`, and the nearest `float` to 0.011 s is below 11 ms, so it shows a stated 11 ms for
100 ms where the others keep it.

Safari reads an AVIF sequence through Apple's ImageIO, whose source is closed, and runs WebKit's
test on the delay ImageIO returns. The AVIF row assumes that ImageIO returns the stated delay, or
at least never turns a delay of 10 ms or less into one of 11 ms or more and under 100 ms. Apple
documents a lower bound of 100 ms on the `DelayTime` ImageIO gives for a GIF, which only lengthens
a short delay, and documents nothing of the kind for AVIF.

FFmpeg's readers do part of this already, each in its own way. The GIF reader lengthens a delay
of 0 to 100 ms, as it does a delay it does not know, and keeps 10 ms. The WebP reader lengthens
every delay up to its `min_delay` of 10 ms to 100 ms. The APNG reader gives a delay of 0 one frame
at its `default_fps` of 15 frames per second. The AVIF reader keeps every delay.

How long should the analysis show a frame whose stated delay is that short, and how many passes
may a loop take?

## Decision Drivers

* The verdict must match what a viewer sees
  ([ADR 0078](0078-animated-images-are-analysed-as-loops.md)), and animated images are seen in a
  browser.
* Where the browsers disagree, the analysis must not be more lenient than the one that shows the
  most flashes.
* The work of a loop must have a limit that no file can raise.

## Considered Options

* Show a delay for 100 ms where all three browsers do, and refuse a loop of more than 1,000 passes
* Refuse a loop of more than 1,000 passes, and keep every delay as the file states it
* Show every delay under 11 ms for 100 ms, as Firefox and Safari do
* Keep every delay, and stop decoding after a fixed time

## Decision Outcome

Chosen option: "Show a delay for 100 ms where all three browsers do, and refuse a loop of more than
1,000 passes", because it gives the analysis the frames every browser shows, keeps the shorter
delay where one browser keeps it, and bounds the work for any file.

* The rule applies to an animated image as [ADR 0078](0078-animated-images-are-analysed-as-loops.md)
  defines it, in every pass.
* A frame of a GIF, an APNG or an animated WebP whose delay is above 0 and under 11 ms lasts
  100 ms. A frame of an AVIF sequence whose delay is above 0 and at most 10 ms lasts 100 ms. Every
  later frame of the pass starts later by what the frames before it gained, and the next pass
  starts again from the times the file states.
* A delay of 0 lasts 100 ms in a GIF, an APNG or an animated WebP. FFmpeg's GIF and WebP readers
  give it 100 ms already. seizurecheck sets the APNG reader's `default_fps` to 10 so that it does too,
  and sets the WebP reader's `min_delay` to 0, so that the short delays it would lengthen on its
  own are lengthened and counted with the others. The frames FFmpeg hands on do not show that a
  delay was 0, so seizurecheck counts those frames where it reads the file for the play count. In an
  AVIF sequence a delay of 0 starts the next frame at the same time, which the decoder already
  refuses, and leaves the last frame without a duration, which
  [ADR 0078](0078-animated-images-are-analysed-as-loops.md) refuses.
* Where the browsers disagree, the delay stays as the file states it: an AVIF delay between 10 and
  11 ms, and an APNG or WebP delay of exactly 11 ms. Each is the shorter of the two readings, and
  the shorter delay shows a flash at least as often. Two other delays stay for the same reason,
  although all three browsers lengthen them. Chromium counts AVIF delays in whole microseconds,
  so it lengthens a delay just over 10 ms, up to 10.001 ms, too. And where an APNG keeps
  FFmpeg's rounded times
  ([ADR 0170](0170-animated-png-delays-reach-the-analysis-at-their-stored-fraction.md)), a delay
  from 10.995 ms to under 11 ms is rounded to 11 ms and kept.
* The frames stay in the time base of the stream when it holds 100 ms as a whole number of ticks,
  as 1/100 s for GIF, 1/1,000 s for WebP and 1/100,000 s for APNG do. Otherwise they get a time
  base finer by the smallest factor that holds it, 5 for the fuzzer's AVIF file, whose ticks are
  1/33,564,672 s. Where that time base would not fit 32 bits, the stream's time base stays and
  100 ms is rounded up to its next tick. Every animated image FFmpeg reads has a time base of
  1/N s, and for those this happens only when N is above 214,748,364, so the frame lasts less than
  5 ns longer than 100 ms.
* A loop whose tail after the first pass would take more than 1,000 passes ends the decoding with
  an error that names the short frame delays and the loop tail. A pass ends when its last frame
  ends, and that frame lasts either 100 ms or more than 10 ms, so a pass is longer than 10 ms and
  the 5 s tail takes at most 500 passes: the bound refuses no file with the default tail. It
  bounds the work of every other tail too, as a caller of `seizurecheck-decode` can set a longer one.
* `Notes::lengthened_frame_delays` counts the frames of the first pass that state a delay of 0 or
  were lengthened. Above 0, the report lists the interpretation
  `short-frame-delays-shown-for-100-ms`, which names this record: "3 frame delays of the animated
  image were 0 or so short that Chromium, Firefox and Safari show the frame for 100 ms, and were
  analysed so."
* A verdict can change, so every rule set's analysis version goes up by one.

### Consequences

* Good, because the fuzzer's file is decoded in 17 passes, as a three-frame image at 100 ms a frame
  is, instead of 54,000.
* Good, because a GIF of 10 ms frames is analysed at the 10 frames per second every browser shows,
  not at the 100 a file states and no browser shows.
* Good, because every pass of an animated image now has a limit that holds for every file.
* Bad, because a player that keeps the delays the file states, as FFmpeg's own does for a GIF
  delay of 10 ms, shows such an image faster than the analysis does.
* Bad, because a caller of `seizurecheck-decode` that sets a tail longer than 1,000 passes of a short
  image gets an error where it got frames before.
* Neutral, because a delay between 11 and 17 ms is kept, although a 60 Hz display shows each frame
  for a whole refresh or skips it; the analysis keeps the delay the browser schedules.

### Confirmation

The unit tests in `crates/seizurecheck-decode/src/shown_delays.rs` hold the limits: 10.99 ms and 11 ms
for APNG, 10 ms and 10.01 ms for AVIF, the time base of the fuzzer's file, a time base whose finer
one does not fit 32 bits, a second pass, and a delay that is unknown. The unit tests in
`plays.rs` count the delays of 0 a GIF and a WebP state.
`crates/seizurecheck-decode/tests/decode/shown_delays.rs` decodes the fixtures:

* a GIF, an APNG, a WebP and an AVIF sequence of 10 ms frames, and a GIF and a WebP whose frames
  state 0, which are shown at 0, 100 and 200 ms and counted;
* the same four of 20 ms frames and the existing 100 ms fixtures, which keep their times;
* on the limits, an APNG of 10.5 ms frames, which are lengthened, and an APNG and a WebP of 11 ms
  frames and an AVIF sequence of 10.01 ms frames, which are kept;
* an AVIF sequence of frames of 1/10,000 s, which loops in 17 passes;
* a tail of 300 s and 301 s on a 0.3 s GIF, which takes 1,000 passes and is refused after the
  first pass.

The fuzzer's file itself is not a fixture, because every fixture is made by `generate.sh`; the
AVIF fixture has frames of the same kind. `each_note_of_the_decoder_is_an_interpretation` in
`crates/seizurecheck-cli/src/decoder.rs` and two tests in `crates/seizurecheck-cli/tests/reports.rs`, one
of them on an APNG whose frames state 0, check the interpretation.

## Pros and Cons of the Options

### Show a delay for 100 ms where all three browsers do, and refuse a loop of more than 1,000 passes

The decoder lengthens a delay where Chromium, Firefox and Safari all show it for 100 ms, keeps it
where one of them shows it as stated, and refuses a loop whose tail would take more passes.

* Good, because the analysis sees what every browser shows.
* Good, because where one browser shows the shorter delay, the analysis does too.
* Bad, because the rule follows three browsers' code, which can change, and Safari's AVIF reader
  cannot be read.

### Refuse a loop of more than 1,000 passes, and keep every delay as the file states it

A GIF of 10 ms frames would be analysed at 100 frames per second, and a file with shorter frames
would get no verdict.

* Good, because it is the smallest change.
* Bad, because a GIF of 10 ms frames, which browsers show at 10 frames per second, would get the
  verdict of a flash ten times as fast.
* Bad, because an AVIF or APNG file of very short frames, which every browser shows as an ordinary
  animation, would get no verdict at all.

### Show every delay under 11 ms for 100 ms, as Firefox and Safari do

The decoder would take one limit for every format, the one Firefox and Safari have.

* Good, because one limit serves every format.
* Bad, because Chromium shows an AVIF delay of 10.5 ms as it is, so the analysis would show fewer
  flashes than the browser most people use.

### Keep every delay, and stop decoding after a fixed time

The decoder would hand on the frames as the file states them until a fixed time has passed.

* Good, because it bounds the work of any file, not only of animated images.
* Bad, because the frames would still be analysed faster than any browser shows them.
* Bad, because a verdict would depend on the speed of the machine.

## More Information

The browser code was read at Chromium `c7e4b511`, Firefox `f612f4a7` and WebKit `401b6a23`, which
the links pin. No browser was run. Chromium's and WebKit's comments say they follow Firefox, whose
comment traces the rule to Internet Explorer 6 and Opera 7.
