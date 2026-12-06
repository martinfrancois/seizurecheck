---
status: accepted
date: 2026-11-30
decision-makers: [implementing coding agent]
consulted: []
informed: [martinfrancois]
---

# An animated PNG longer than FFmpeg's probe before its first frame is read as an animation

## Context and Problem Statement

FFmpeg 9.0.2 chooses the reader of a file from its first bytes (`av_probe_input_buffer2` in
`libavformat/format.c`). It reads 2,048 bytes first and keeps the best reader as soon as one
scores above 25. For a PNG file two readers answer:

* `png_probe` in `libavformat/img2dec.c` gives `png_pipe` 99 for the PNG signature alone.
  `png_pipe` reads each PNG picture in the file as one frame, which for an animated PNG is its
  default image.
* `apng_probe` in `libavformat/apngdec.c` gives `apng` 100 where it finds an `IHDR` chunk and then
  an `acTL` chunk before the first `IDAT` chunk. It walks the chunks one by one and gives 0 as soon
  as a chunk other than `IDAT` ends past the bytes it was given.

So an animated PNG with a large chunk before its first frame, such as a text or ICC profile chunk
after `IHDR` or after `acTL`, is read by `png_pipe`. seizurecheck then refused it as a still image,
and the same file written twice, one copy after the `IEND` chunk of the other, got a verdict on the
two default images only: a pass under every rule set where the animation fails
([issue 329](https://github.com/martinfrancois/seizurecheck/issues/329)).

Measured with seizurecheck's decoder and the pinned FFmpeg 9.0.2. Each file is `apng-rgba-8.apng`
(3 frames 100 ms apart, playing for ever) with the change in the first column, under the names
`.apng` and `.png`:

| File | Before this change | With a probe size of 50,000,000 | With the APNG reader |
| --- | --- | --- | --- |
| a text chunk of 108 bytes after `IHDR` (584 bytes) | `apng`, the 3 frames | the same | the same |
| a text chunk of 4,096 bytes after `IHDR` (4,572 bytes) | `png_pipe`, 1 frame | the same | `apng`, the 3 frames |
| a text chunk of 4,096 bytes after `acTL` | `png_pipe`, 1 frame | the same | `apng`, the 3 frames |
| the file with the chunk after `IHDR`, written twice | `png_pipe`, 2 frames, one per default image | the same | `apng`, the 3 frames of the first copy |
| the file with the chunk after `IHDR` or `acTL`, without `IEND` | refused at open, `png: 0 bytes left` | the same | the 3 frames, then the damage error of ADR 0304 |
| the same, cut 40 bytes before its end | refused at open, `png: chunk too big` | the same | 2 frames, then a damage error |

With the APNG reader, every complete file in the table gives the 3 frames of `apng-rgba-8.apng`,
the same pixels at the same times, and the play count. The FFmpeg 8.1.3 command line gives the same
readers and frames with `-probesize` and `-formatprobesize` of 5,000,000 and with `-f apng`.

How should seizurecheck open an animated PNG whose chunks before its first frame do not fit FFmpeg's
first probe?

## Decision Drivers

* A frame left out can be the one that flashes: missing a hazard is worse than a false rejection.
* The frames seizurecheck analyses are those FFmpeg's APNG reader reads from an animated PNG that fits
  the probe.
* Every other file keeps the reader FFmpeg chooses.

## Considered Options

* Run the test of FFmpeg's APNG probe on the whole file, and open a file that passes with the APNG reader
* Raise FFmpeg's probe size
* Refuse a PNG file that holds an `acTL` chunk but is read as a still picture

## Decision Outcome

Chosen option: "Run the test of FFmpeg's APNG probe on the whole file, and open a file that passes with the APNG reader", because it reads every
complete file in the table as the animation it is, and changes the reader only for a PNG file that
FFmpeg's own probe would give to the APNG reader if it read the whole file.

`apng::is_animated` repeats the test of `apng_probe` without its limit of bytes: the PNG
signature, then up to the first `IDAT` chunk an `IHDR` chunk of 13 bytes whose size
`av_image_check_size` takes, an `acTL` chunk of 8 bytes after it that states at least one frame,
and every chunk whole. Like `apng_probe`, it counts a second such `IHDR` chunk in place of the
`acTL` chunk. It reads only a regular file, since the bytes it reads from a pipe would be gone
before FFmpeg reads them. A file that passes is opened with FFmpeg's `apng` reader; any other file is
opened as before, with the reader FFmpeg chooses. Since every rule set can give another verdict on
such a file, every rule set's analysis version goes up by one.

### Consequences

* Good, because an animated PNG with a large chunk before its first frame gets the frames, times
  and play count of its animation, and a verdict on them.
* Good, because such a file written twice gets the animation of its first copy, as a browser shows
  it, where it passed on two default images before.
* Good, because such a file cut before its end is refused as damaged with the message of
  [ADR 0304](0304-a-gif-without-its-trailer-and-an-animated-png-without-its-iend-chunk-are-refused-as-cut.md).
* Neutral, because every regular file opened is read once more: a PNG file up to its first `IDAT`
  chunk, passing over the data of the chunks before it, and any other file up to its eighth byte.
* Bad, because the test repeats FFmpeg's code and can fall behind it when FFmpeg changes its probe.

### Confirmation

`an_animated_png_longer_than_ffmpeg_probes_before_its_first_frame_is_read_as_an_animation` in
`crates/seizurecheck-decode/tests/decode/images.rs` and `images_decode_to_the_source_on_a_white_backdrop`
in `lossless.rs` run the fixtures `apng-with-a-text-chunk-longer-than-ffmpeg-probes.apng` and
`apng-with-a-text-chunk-longer-than-ffmpeg-probes-written-twice.apng`, which `generate.sh` writes.
`an_animated_png_longer_than_ffmpeg_probes_before_its_first_frame_gets_the_verdict_of_its_frames`
in `crates/seizurecheck-cli/tests/cli.rs` checks that both fail under every rule set. The unit tests in
`crates/seizurecheck-decode/src/apng.rs` cover the signature, the order and lengths of `IHDR` and
`acTL`, a frame count of 0, the largest picture size, a chunk cut short and a length above
2^31 - 1.

## Pros and Cons of the Options

### Run the test of FFmpeg's APNG probe on the whole file, and open a file that passes with the APNG reader

seizurecheck reads the chunks up to the first `IDAT` chunk as `apng_probe` does, without its limit of
bytes, and names FFmpeg's `apng` reader when it opens a file that passes.

* Good, because FFmpeg's own APNG reader reads the file, with every check seizurecheck already has for
  it.
* Good, because it changes nothing for a file the probe already decides, since `apng` scores above
  `png_pipe` where both answer.
* Bad, because it reads each file once more up to its first frame.

### Raise FFmpeg's probe size

seizurecheck sets FFmpeg's `probesize` and `formatprobesize` options high enough for the chunks before
the first frame.

* Bad, because it changes nothing: `png_pipe` scores 99 on the first 2,048 bytes, so FFmpeg keeps
  it and reads no further, as the table shows at 50,000,000 bytes.

### Refuse a PNG file that holds an `acTL` chunk but is read as a still picture

seizurecheck refuses such a file with a reason that names the chunk FFmpeg's probe did not reach.

* Good, because no wrong verdict is given.
* Bad, because a complete animation that FFmpeg reads well gets no verdict.

## More Information

A PNG file whose `acTL` chunk comes after its first `IDAT` chunk is no animation under the APNG
format, and FFmpeg's probe does not take it either; it keeps the reader FFmpeg chooses. A default
image that is not part of the animation is
[issue 333](https://github.com/martinfrancois/seizurecheck/issues/333) and does not change here.
