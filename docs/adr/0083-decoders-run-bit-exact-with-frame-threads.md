---
status: accepted
date: 2026-11-14
decision-makers: ["implementing coding agent, under martinfrancois's autonomy rule of 2026-11-13"]
consulted: []
informed: [martinfrancois, Future maintainers and coding agents working on this repository]
---

# Decoders run bit-exact with frame threads

Narrowed by [ADR 0200](0200-the-decoder-runs-on-one-thread.md): the decoder runs on one thread,
because with frame threads where damage was found depended on timing, and with a time range so
did whether there was a verdict at all; the bit-exact flags and the plain inverse transform stay.

## Context and Problem Statement

seizurecheck promises the same verdict on Linux, macOS and Windows, on x86-64 and ARM64. FFmpeg's
decoders use hand-written processor code that differs per platform. For codecs whose standard
fixes every output bit, such as H.264, HEVC, VP9 and AV1, all of them give the same samples. MPEG-2,
MPEG-4 Part 2 and Motion JPEG leave the inverse transform to the decoder within a tolerance, and
FFmpeg's fast transforms differ between platforms by a code value here and there. Decoding is
also the slowest step before the analysis. With which settings do the decoders run?

## Decision Drivers

* The same file must decode to the same samples on every platform.
* Decoding should use the processors the machine has
  ([ADR 0018](0018-cpu-only-and-a-benchmark-instead-of-a-speed-target.md)).
* The number of threads must not change any sample.

## Considered Options

* Bit-exact flags, the plain integer transform, and frame threads on all processors
* FFmpeg's defaults
* Bit-exact settings on one thread
* Slice threads

## Decision Outcome

Chosen option: "Bit-exact flags, the plain integer transform, and frame threads on all
processors", because the first two take the platform out of the samples and the third is the
largest measured gain.

* `flags=+bitexact` asks every decoder for its reproducible path.
* `idct=simple` chooses FFmpeg's plain integer inverse transform for the codecs that let the
  decoder choose.
* Frame threads with a count of 0 let FFmpeg use one thread per processor. A frame-threaded
  decoder gives the same frames in the same order as a single thread.

### Consequences

* Good, because the digest of every fixture's decoded frames is one value for all platforms.
* Good, because a 1080p H.264 video decodes at more than ten times its frame rate on a desktop
  machine.
* Bad, because the plain transform is slower than the tuned ones for MPEG-2, MPEG-4 Part 2 and
  Motion JPEG. The later measurement below found no useful difference on two synthetic files.
* Bad, because frame threads hold several decoded frames in memory at once, about one per
  thread.
* Neutral, because with frame threads an error surfaces a few frames later than the damage. See
  [ADR 0080](0080-an-error-in-ffmpegs-log-ends-the-decoding.md).

### Confirmation

`every_fixture_decodes_to_its_pinned_digest` in `crates/seizurecheck-decode/tests/decode/digests.rs`
compares the decoded frames of every fixture with a pinned SHA3-256 digest. The hosted workflow
runs it on Linux x86-64, macOS ARM64 and Windows x86-64. The speed can be measured again with
`cargo run --release --package seizurecheck-decode --example decode_speed -- <video file>`.

## Pros and Cons of the Options

### Bit-exact flags, the plain integer transform, and frame threads on all processors

The decoder options are set once, in `DECODER_OPTIONS` and `open_decoder` of
`crates/seizurecheck-decode/src/ffi/mod.rs`.

* Good, because the settings are FFmpeg's own, made for comparing its output across platforms.
* Bad, because a decoder that has no frame threading still decodes on one thread.

### FFmpeg's defaults

No option would be set.

* Good, because every decoder would run at its fastest.
* Bad, because the samples of the three codecs above could differ between x86-64 and ARM64, and
  one code value can decide a verdict at a limit.

### Bit-exact settings on one thread

The same options without threads.

* Good, because an error would surface at the frame it belongs to.
* Bad, because it is 2.7 to 7 times slower on the measured files.

### Slice threads

The slices of one frame would be decoded in parallel.

* Good, because no extra frames are held.
* Bad, because it only helps files encoded with several slices per frame, which most are not.

## More Information

Measured on 2026-11-14 with the release profile in the CI container, on a machine with an Intel
Core Ultra 9 285 and 24 logical processors, FFmpeg 9.0.2 from build `v9.0.2-1`. The files are 900
frames of 1920 by 1080 at 30 frames per second, H.264 High profile, 8-bit 4:2:0, made with x264
from a moving test picture with noise. Each number is the middle one of three runs of the
`decode_speed` example, which decodes the whole file into frames of the core.

| File | Frame threads | One thread |
| --- | --- | --- |
| 10 Mbit/s | 416 frames per second | 155 frames per second |
| 66 Mbit/s | 373 frames per second | 53 frames per second |

With frame threads, the calling thread spent 0.02 s of 2.09 s waiting for FFmpeg on the
10 Mbit/s file. The rest went into turning each decoded picture into a frame: 1.63 s reading the
samples into 16-bit values, 1.8 ms per frame, and 0.39 s in the checks of `Frame::new`, 0.43 ms
per frame. So with threads the copy, not the decoder, sets the speed, and it runs on one thread.
With one thread the same copy took 2.1 s and FFmpeg 3.6 s. A faster copy is worth trying only
once the analysis itself is faster than 400 frames per second.

## Inverse-transform cost on MPEG-2 and MJPEG

Measured for [issue 20](https://github.com/martinfrancois/seizurecheck/issues/20) on 2026-11-19,
from revision `fa4731dc5471509cc6cb8f1c4140e0ae31f78e7e`. The release `decode_speed` example
reads each file into core frames, including sample copying and frame validation. Two builds
differ only in `DECODER_OPTIONS`: the current `idct=simple` and an experimental `idct=auto`.
Both retain `flags=+bitexact` and the one-thread decoder of ADR 0200. Compilation is excluded.

The machine has an Intel Core Ultra 9 285. Each process was pinned to logical CPU 0.
The pinned static FFmpeg libraries are version 9.0.2, build revision
`6a78141cb0c32365551a22056a97ae14260d89fe`, and both binaries use the same release profile.
Each file has 300 frames at 1920 by 1080 and 30 frames per second. Six paired runs per file
alternate which build runs first. One-minute system load ranged from 0.59 to 0.81.

| File | Simple, median fps | Auto, median fps | Simple, fastest fps | Auto, fastest fps |
| --- | ---: | ---: | ---: | ---: |
| MPEG-2, 10 Mbit/s target | 474.7 | 471.9 | 477.9 | 476.3 |
| MJPEG, quality 5 | 312.0 | 313.4 | 314.3 | 314.3 |

Automatic selection is 0.6% slower on the MPEG-2 median and 0.5% faster on the MJPEG median.
These measurements establish no useful speed gain on these two workloads. They do not isolate
the inverse transform's CPU time or establish a cost for other content or processors. Keep
`idct=simple`; there is no measured reason here to change it.

A separate untimed pass digested every decoded frame using the format, timestamp, time base
and little-endian 16-bit samples, as in `tests/decode/digests.rs`. Both settings decoded all
300 frames and gave the same SHA3-256 for each file:

| File | Decoded digest |
| --- | --- |
| MPEG-2 | `8acca238cecd3f369af2eda627248959669a460c06b2f0bfe28b88db7396686f` |
| MJPEG | `95447f2bc7b3c1dcee345313ead1d9bedd00da2101ca0da1e7d15114dc3859be` |

This equality covers these two files on Linux x86-64 only. It does not establish cross-platform
equality for automatic selection. No decoder setting, fixture pin or analysis version changes.

### Reproduce the inputs and comparison

The inputs were generated with FFmpeg 8.1.3. That encoder is separate from the pinned FFmpeg
9.0.2 decoder used for both measurements. The moving `testsrc2` picture is synthetic content.

```sh
ffmpeg -hide_banner -loglevel error -nostdin \
  -f lavfi -i 'testsrc2=size=1920x1080:rate=30' -frames:v 300 -an \
  -c:v mpeg2video -threads 1 -b:v 10M -g 15 -bf 2 -pix_fmt yuv420p \
  -color_primaries bt709 -color_trc bt709 -colorspace bt709 mpeg2.mkv
ffmpeg -hide_banner -loglevel error -nostdin \
  -f lavfi -i 'testsrc2=size=1920x1080:rate=30' -frames:v 300 -an \
  -c:v mjpeg -threads 1 -q:v 5 -pix_fmt yuvj420p \
  -color_primaries bt709 -color_trc bt709 -colorspace bt709 mjpeg.mkv
ci/run cargo build --release --locked -p seizurecheck-decode --example decode_speed
```

Preserve the first executable outside the build directory. In a separate experimental checkout,
change only `("idct", "simple")` to `("idct", "auto")` in `crates/seizurecheck-decode/src/ffi/mod.rs`
and build the same example. Preserve that executable too. Run both with
`taskset -c 0 <executable> <file>` on the same host, alternating their order over six pairs for
each file. Use the example's reported frames per second, not container startup time.
All runs in this measurement completed successfully with 300 frames and no decoder diagnostic.
