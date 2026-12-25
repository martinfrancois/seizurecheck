---
status: accepted
date: 2026-12-07
decision-makers: ["implementing coding agent, under martinfrancois's rule of 2026-12-03 that evidence settles whether content fails"]
consulted: []
informed: [martinfrancois, Future maintainers and coding agents working on this repository]
---

# A PNG that states a gamma FFmpeg names no transfer function for gets no verdict

Narrowed by [ADR 0424](0424-png-icc-profiles-are-recognised-by-their-contents.md)
for PNG files whose embedded ICC profile determines the colours.

Narrowed by [ADR 0441](0441-a-png-that-states-a-gamma-is-measured-with-that-exponent-and-on-the-srgb-curve.md):
a PNG whose `gAMA` value FFmpeg names no transfer function for is measured with the power it
states and on the sRGB curve. Codes 17 and 8, two `gAMA` chunks, a chunk of the wrong length
and a chunk after the image data still get no verdict.

## Context and Problem Statement

A `gAMA` chunk holds a gamma times 100,000. FFmpeg 9.0.3 names a transfer function for four
ranges of that value (`populate_avctx_color_fields` in `libavcodec/pngdec.c`): 45,356 to 45,554
becomes transfer code 4, 35,615 to 35,813 code 5, 38,363 to 38,561 code 17 and 99,901 to 100,099
code 8. [ADR 0332](0332-content-that-states-a-display-gamma-of-2-2-is-measured-with-that-power.md)
measures code 4 with a 2.2 power and code 5 as SDR video, and
[ADR 0075](0075-colour-tags-are-taken-as-stated-or-refused-by-name.md) refuses codes 17 and 8 by
name.

Every other value leaves the frame without a transfer tag. Such a frame looks like one of a PNG
without colour chunks, which ADR 0075 reads as sRGB. ADR 0332 left that as it was.

[Issue 511](https://github.com/martinfrancois/seizurecheck/issues/511) shows what it does. An
animated PNG switches between black and the grey 80 five times a second and states 55,556, the
1 / 1.8 of older Macintosh software. It passed all six rule sets: the sRGB curve puts the grey
at 16.0 cd/m2. A power of 1.8 puts it at 24.8 cd/m2, and at that exponent a flash from black is
a transition from the grey 71 on, where sRGB needs the grey 90.

What viewers do with the chunk, read on 2026-12-07 in the sources of each project's main branch:

* The PNG specification (Third Edition, 11.3.2.2 and 13.13) defines the value so that the
  display output is the sample raised to 1 / gamma. A `cICP`, an `iCCP` or an `sRGB` chunk comes
  first when the file has one (4.3). A value of 0 means nothing, and a decoder passes over it.
* Chromium (`CreateColorProfile` in Skia's `SkPngRustCodec.cpp`) shows the samples through a
  pure power with the exponent 1 / gamma, with the primaries of the `cHRM` chunk or those of
  sRGB. Without a `cHRM` chunk and with gamma times 2.2 between 0.95 and 1.05 it applies
  nothing. It goes on to the `gAMA` chunk when it cannot use the `cICP` chunk or the profile.
* Firefox (`nsPNGDecoder.cpp`) builds a profile with the exponent 1 / gamma when the file also
  has a `cHRM` chunk. With `gAMA` alone it hands the value to libpng, which corrects for a
  screen gamma of 2.2 unless the product of the two is within 5% of 1. WebKit's libpng decoder
  does the same.
* A player built on FFmpeg gets the frames without a transfer tag, as it gets the frames of a
  PNG without colour chunks. No player was run.

So the browsers follow the chunk, and a program that goes by FFmpeg's tags cannot tell the file
from one that states nothing. Files with such values are in use: FFmpeg before 6.0 wrote 50,994, which is 1 / 1.961, with a `cHRM`
chunk and no `cICP` chunk into every PNG it encoded from frames tagged BT.709, SMPTE 170M,
SMPTE 240M or BT.2020 (`libavcodec/pngenc.c` of 4.4 and 5.1).

How is a PNG measured that states a gamma FFmpeg names no transfer function for?

## Decision Drivers

* A file never passes on a reading that the file contradicts. A missed hazard is the worse
  error.
* Material is not failed without evidence that it breaks a rule.
* The browsers follow the chunk and a program that goes by FFmpeg's tags does not see it, so
  one curve cannot stand for both groups of viewers.
* Every table behind a verdict is built once and pinned by its digest. An exponent the file
  chooses has no pinned table.
* seizurecheck does not copy the ranges of FFmpeg's decoder. It reads the tag of the frame.
* The defect blocks the first release, and the fix is the smallest change that ends the wrong
  pass.

## Considered Options

* No verdict, with the stated gamma in the reason
* Measure with a pure power of the stated exponent
* Measure on the stated power and on the sRGB curve, and fail when either fails
* Read a lone `gAMA` chunk within 5% of 1 / 2.2 as sRGB, as the browsers do, and refuse the rest
* Keep the sRGB reading and list the case on the limits page

## Decision Outcome

Chosen option: "No verdict, with the stated gamma in the reason", because it is the only option
that ends the wrong pass without a new photometric model, and neither single curve covers both
groups of viewers.

The rule:

* A PNG picture or an animated PNG states a gamma when a `gAMA` chunk with a value other than 0
  stands before its picture data and no `iCCP` chunk stands there. For an animated PNG the
  chunks before the data of the first frame count, before and after its first `fcTL` chunk:
  FFmpeg's reader hands on the first group as the configuration of the stream and the second
  with the first packet, and both its decoder and libpng read a `gAMA` chunk in either place.
* When a frame of such a file carries no transfer tag, the file gets no verdict. The message
  names the gamma: "the gAMA chunk of the PNG states a gamma of 0.55556, and FFmpeg gives the
  frames no transfer function to measure it with".
* A file with more than one `gAMA` chunk before its picture data gets no verdict either. The PNG
  specification allows one (5.6). FFmpeg reads the last, and libpng and the `png` crate Chromium
  uses read the first, so the tag of the frame says nothing about what a browser shows.
* So does a file whose `gAMA` chunk there is not four bytes long. FFmpeg reads the first four
  bytes of a longer chunk and takes a shorter one as 0, and libpng passes over both.
* The pictures of a PNG stream state the colours alike, as
  [ADR 0196](0196-frames-of-other-codecs-get-a-verdict-only-where-their-headers-describe-the-colours-alike.md)
  asks, only when their colour chunks also stand on the same side of the picture data. FFmpeg
  sets the tags of a frame at its first `IDAT` chunk and lets a frame keep the tags of the
  picture before, and libpng passes over a colour chunk after the data. Without this a picture
  with `gAMA`, `IDAT` and then `sRGB` would keep the sRGB tag of a picture before it that has
  both chunks in front, while libpng follows its `gAMA` chunk.

What stays as it was:

* A file whose frames carry the transfer tag FFmpeg has for its `gAMA` value is measured or
  refused by that code, as ADR 0332 and ADR 0075 say.
* A `gAMA` chunk of 0 states nothing, and the file is read as sRGB. The specification, FFmpeg,
  libpng and Chromium all pass over the value.
* A file with an `sRGB` chunk, or a `cICP` chunk that names a transfer function, has frames with
  a transfer tag and is read by it.
* A file with an `iCCP` chunk is read as sRGB, because the profile is not read.
  [Issue 435](https://github.com/martinfrancois/seizurecheck/issues/435) holds that, also for a
  profile Chromium cannot use, where it goes on to the `gAMA` chunk. FFmpeg fails a frame whose
  profile does not decompress, and it reports a chunk with a wrong check value as an error.
  Either file is damaged and gets no verdict. So a chunk before the data of a frame that decodes
  without an error means a profile on that frame.
* A `gAMA` chunk after the first `IDAT` chunk states nothing. FFmpeg has set the tags of the
  frame by then, and libpng and the `png` crate pass over a chunk in that place.

One more kind of file changes. A `cICP` chunk that names no transfer function (code 2), or a
code FFmpeg does not know, comes before the `gAMA` chunk and leaves the first frame without a
tag. A gamma stated beside it stands, also one of the values FFmpeg has a transfer function for
when the chunk stands alone, such as 45,455: Chromium goes on to the `gAMA` chunk there, and
FFmpeg does not. With 45,455 and no `cHRM` chunk Chromium then applies nothing, so no
difference between the pictures is shown for that value, and its refusal follows from the rule
on the tag of the frame alone. An animated PNG of that kind with 45,455 got no verdict before either, because
FFmpeg gives its later frames the tag of the gamma and the tags of the frames then differ. It
now gets the reason at its first frame. A stream of PNG pictures that each have both chunks
was not run: by FFmpeg's code its frames carry no tag, so it was read as sRGB and now gets no
verdict.

The numbers behind the choice, counted over all 32,640 pairs of 8-bit full-range greys with
white at 200 cd/m2. A pair counts when it is a transition under the rule set's critical
difference for SDR content. Three numbers in a cell are for ITU-R and WCAG, for the Trace
proposal and for NHK/JBA, and one number holds for all of them:

| `gAMA` value and its exponent | Pairs that count only at the stated exponent | Only on the sRGB curve | First grey that counts against black |
| --- | --- | --- | --- |
| 55,556 (1.8) | 1,273 | 200, 164, 157 | 71 |
| 50,994 (1.961) | 831 | 119, 94, 89 | 79 |
| 50,000 (2.0) | 719 | 94, 80, 76 | 81 |
| 33,333 (3.0) | 165, 144, 140 | 2,124 | 119 |

On the sRGB curve the first grey that counts against black is 90. Whichever curve is chosen, a
file can flash between two greys that only the other group of viewers sees as a transition.

### Consequences

* Good, because the file of issue 511 gets no verdict, and no PNG whose frames come without a
  transfer tag, and that has no `iCCP` chunk before its picture data, passes on the sRGB curve
  while its `gAMA` chunk states an exponent. A PNG that has an `sRGB` chunk, a `cICP` chunk
  that names a transfer function or an `iCCP` chunk before its picture data is read as before,
  whatever its `gAMA` chunk states.
* Good, because the rule follows the tag of the frame. When FFmpeg names a transfer function
  for more values, those files are measured or refused by that name without a change here.
* Bad, because a PNG that FFmpeg 4 or 5 wrote from HD video, with 50,994 and a `cHRM` chunk,
  gets no verdict until
  [issue 521](https://github.com/martinfrancois/seizurecheck/issues/521) is built. So does an
  older Macintosh file with 55,556.
* Bad, because a lone `gAMA` chunk within 5% of 1 / 2.2 and outside FFmpeg's range, such as
  45,000, gets no verdict although the browsers read above show it like a picture without the
  chunk.
* Neutral, because the version numbers stay at schema 1.0 and analysis version 1
  ([ADR 0329](0329-the-version-numbers-restart-at-the-first-release.md)). No pinned fixture
  digest and no recorded result of the real-footage set moves: the one PNG of that set has no
  `gAMA` chunk.

### Confirmation

Since ADR 0441 the files of issue 511 are measured in place of refused, so their tests have other
names: `a_png_that_states_a_gamma_ffmpeg_names_no_transfer_function_for_fails_at_that_exponent` in
`crates/seizurecheck-cli/tests/reports.rs` runs the command on the file of issue 511, with and
without a `cHRM` chunk and after a `PLTE` chunk, on a file with 50,994 and a `cHRM` chunk, and
on the twins without the chunk and with 45,455.
`a_gama_value_is_measured_unless_ffmpeg_names_an_unsupported_transfer_function_for_it` holds the last
value inside and the first outside each end of the four ranges. The tests beside them hold the value
0, the chunks that come before `gAMA`, a `cICP` chunk without a transfer function, two `gAMA`
chunks and a chunk of another length. The unit tests of
`crates/seizurecheck-decode/src/png.rs` hold where a chunk counts. In
`crates/seizurecheck-decode/tests/decode/refusals.rs` the fixtures named
`unproven-two-gama-chunks` and `unproven-gama-chunk-of-five-bytes` are refused, and three `damaged-` fixtures hold that a
profile that is no zlib stream, and a wrong check value of an `iCCP` or a `gAMA` chunk, are
damage. `unproven-colour-chunk-after-the-picture-data.mkv` is refused in `colour_descriptions.rs`
beside it, and `apng-gama-of-zero.apng` has the pinned digest of the same file without the
chunk.

## Pros and Cons of the Options

### No verdict, with the stated gamma in the reason

The decoder reads the `gAMA` chunk itself and refuses the file when its frames carry no
transfer tag.

* Good, because no curve is guessed for a file whose viewers disagree.
* Good, because it changes the decoder alone. The core, the report and the six rule sets stay
  as they are.
* Bad, because readable files get no verdict, among them the PNG output of FFmpeg 4 and 5.

### Measure with a pure power of the stated exponent

A new photometric model takes the exponent from the file and builds its table when the file is
opened.

* Good, because a browser shows such a file through that power.
* Bad, because a program that goes by FFmpeg's tags reads the file like one that states
  nothing, which is sRGB here. At 1.8, 200 pairs under ITU-R and WCAG count on the sRGB curve
  and not at the stated exponent. At 3.0 it is 2,124.
* Bad, because the table has no pinned digest, the report needs a way to name a free exponent,
  and all six rule sets need an interpretation for it. That is the work of issue 521.

### Measure on the stated power and on the sRGB curve, and fail when either fails

Both groups of viewers get their own photometry, and a failure under either fails the file.

* Good, because it covers every viewer read above.
* Bad, because it needs the free exponent of the option before and a second photometry and
  count per rule set, which issue 494 sizes at 500 to 999 lines for codes 4 and 5 alone.

### Read a lone `gAMA` chunk within 5% of 1 / 2.2 as sRGB, as the browsers do, and refuse the rest

The decoder copies the band of libpng and Chromium, and their rule that a `cHRM` chunk ends
it.

* Good, because fewer harmless files are refused.
* Bad, because it copies numbers of other programs into the decoder, beside FFmpeg's own
  ranges, which lie inside that band and are measured with a 2.2 power. Issue 505 and issue 494
  hold what is open around those values, and the band belongs to the same decision.

### Keep the sRGB reading and list the case on the limits page

Nothing changes in the code.

* Good, because no file loses its verdict.
* Bad, because a flash that 1,273 pairs of greys make visible in a browser keeps passing. The
  limits page is for readings that evidence supports, and here the file itself states another
  one.

## More Information

* The pair counts come from a script outside the code base that builds each curve with 60
  decimal digits and rounds as the core's tables do. It gives the counts of ADR 0332 for the
  2.2 power.
* Measured with the command on animated PNGs of 160 by 96 pixels, 30 frames, black and the grey
  80 in turn at 10 frames a second, built from the sources before and after the change. Before:
  no chunk, `gAMA` 45,455, `gAMA` 55,556 with or without `cHRM`, and `gAMA` 50,994 with `cHRM`
  all pass all six rule sets. After: the files with 55,556 and 50,994 get no verdict with exit
  code 2, and the other two keep their six passes.
* The same runs show what FFmpeg's decoder reads. A `gAMA` chunk of 45,455 between the first
  `fcTL` chunk and the picture data gives the frames transfer code 4. A chunk of 55,556
  followed by one of 45,455 gives code 4 too, so the last one counts.
* The fixtures were regenerated with the generator script. Every file that existed is the same
  byte for byte, and the 608 pinned lines of `digests.txt` are unchanged beside eleven new ones.
* Apple's ImageIO was not read. Its source is not public.
* Look at this record again when issue 521 or issue 494 is built.
