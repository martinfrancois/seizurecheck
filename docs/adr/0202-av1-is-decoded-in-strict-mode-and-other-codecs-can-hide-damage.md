---
status: accepted
date: 2026-11-16
decision-makers: ["implementing coding agent, under martinfrancois's autonomy rule of 2026-11-13; he has yet to confirm it"]
consulted: []
informed: [martinfrancois, Future maintainers and coding agents working on this repository]
---

# AV1 is decoded in strict mode, and other codecs can hide damage

Narrowed by [ADR 0610](0610-an-h264-stream-of-which-ffmpeg-drops-a-picture-gets-no-verdict.md): H.264 is decoded
in strict mode too, there so that FFmpeg holds back as many pictures as the level allows where the stream does not
say how many it needs, not to find damage.

## Context and Problem Statement

[ADR 0080](0080-an-error-in-ffmpegs-log-ends-the-decoding.md) refuses a file when FFmpeg logs an
error, fails a call, or marks a packet or a frame as damaged. For most codecs, damage in the coded
picture data does none of these: the decoder reads the changed bytes as other data and returns
other pictures, and the file gets a verdict on pictures it was not encoded with
([issue 193](https://github.com/martinfrancois/seizurecheck/issues/193)).

The trial behind this record encoded one clip, `testsrc2` at 160 by 120, 25 frames per second,
2 seconds, with FFmpeg 8.1.3 in each codec below, and made 40 damaged copies of each. Copy `i`
took its place, uniform over the file, from Python's `random.Random` seeded with the file's base
name and `i`; odd copies had that byte XORed with a value from 1 to 255, even copies had 16 bytes
of noise written from there. seizurecheck's decoder (FFmpeg 9.0.2, dav1d 1.5.4, one thread) read
each copy, and its frames and times were compared with those of the clean file:

| Codec, encoder | Refused | Same frames | Read, with other pictures | What finds the damage |
| --- | --- | --- | --- | --- |
| APNG | 40 | 0 | 0 | the checksum of each PNG chunk |
| Theora in Ogg | 40 | 0 | 0 | the checksum of each Ogg page, which covers any codec in Ogg |
| FFV1 level 3, slice checksums | 39 | 1 | 0 | the checksum of each slice |
| MPEG-4 Part 2 | 38 | 2 | 0 | the decoder's checks of the coded data |
| AV1, libaom, rav1e, SVT-AV1 | 94 | 2 | 24 | dav1d's checks of the coded data; in strict mode also the bits after each tile's last symbol |
| H.264, x264 | 31 | 0 | 9 | the decoder's checks of the coded data |
| MPEG-2 in MPEG-TS | 31 | 5 | 4 | the decoder's checks of the coded data |
| Motion JPEG | 20 | 0 | 20 | some invalid codes |
| GIF | 24 | 0 | 16 | some invalid LZW codes |
| WebP, lossless | 18 | 0 | 22 | some invalid codes |
| ProRes 422 HQ | 11 | 1 | 28 | the size fields of the frame and its slices |
| DNxHD | 8 | 30 | 2 | some invalid codes; most of the file is padding |
| HEVC, x265 | 2 | 4 | 34 | almost nothing |
| VP9 | 4 | 1 | 35 | almost nothing |
| WebP, lossy | 2 | 1 | 37 | almost nothing |
| FFV1 level 1 | 1 | 0 | 39 | nothing |
| VP8 | 0 | 0 | 40 | nothing |

None of FFmpeg's error detection switches changes a single one of these outcomes: with
`explode`, `careful`, `compliant` and `aggressive` added, each copy got the result it gets with
`crccheck`, `bitstream` and `buffer` alone. No frame of a copy that was read carried
`AV_FRAME_FLAG_CORRUPT` or `decode_error_flags`. One changed byte often changes many frames: in
a VP9 copy it changed 8 frames, and 58% of the luma samples of the frame that changed most, by
19 code values on average.

Where the format has nothing that a damaged byte breaks, no reader can tell the damage apart from
an encoder's choice: any bytes in a VP8 partition or an FFV1 level 1 slice decode to some picture.
HEVC slices end where a coded flag says so, and FFmpeg does not check that the slices of a picture
covered it (`hls_decode_entry` in `libavcodec/hevc/hevcdec.c`). VP9 checks the marker bit at the
start of a tile and not where its data ends (`decode_tiles` in `libavcodec/vp9.c`).

A trial of 20 damaged copies each of 10 more codecs, decoded with FFmpeg 8.1.3, read most of
them to other pictures too: 20 of 20 in raw video, HuffYUV and UtVideo, 19 in JPEG 2000 and
QuickTime RLE, 11 in Cinepak, 5 in DV and MS-MPEG4, 3 in MPEG-1 and H.263. FFmpeg has hundreds of
decoders that seizurecheck opens in the listed containers
([ADR 0079](0079-only-listed-containers-are-opened.md)); a codec this record does not name is one
whose damage seizurecheck may not see.

So seizurecheck can refuse every damaged file and no undamaged one only where a checksum covers the
coded data: PNG chunks, Ogg pages and FFV1 slices with checksums. In H.264, MPEG-1, MPEG-2 and
H.263 the decoder's checks find most of the damage, and in VP8, HEVC, lossy WebP, FFV1 level 1,
raw video, HuffYUV and UtVideo almost none. In MPEG-4 Part 2 the trial read no copy to other
pictures, but the format has no checksum either, so that is not shown to hold for every copy.
Without a checksum nothing in the file tells the damage that a decoder misses apart from an
encoder's choice.

AV1 has a check that comes close. A tile's data ends with a 1 bit and zeros after its last
symbol, and dav1d checks this when FFmpeg's `strict` option asks for compliance
(`check_trailing_bits_after_symbol_coder` in dav1d's `src/decode.c`). A damaged symbol shifts
where the symbols end, so the check finds most damage in the tile.

Can seizurecheck tell a damaged file from an undamaged one, and for which codecs?

## Decision Drivers

* A damaged file must not get a verdict on pictures it was not encoded with
  ([ADR 0080](0080-an-error-in-ffmpegs-log-ends-the-decoding.md)).
* An undamaged file must still get its verdict.
* The decoders are FFmpeg's and dav1d's as built, without changes of seizurecheck's own.

## Considered Options

* AV1 in strict mode, and the other codecs documented as they are
* Strict mode for every decoder
* The other codecs refused
* No change

## Decision Outcome

Chosen option: "AV1 in strict mode, and the other codecs documented as they are", because it
refuses the damaged AV1 files this record found and no undamaged one, and because no setting of
FFmpeg's finds the damage in the other codecs.

The decoder sets `strict` to `strict` for AV1 alone, in
`crates/seizurecheck-decode/src/ffi/mod.rs`. The trial made 520 damaged AV1 copies: the 120 above,
and 40 each of 10 more encoder settings (10 bit, 4:4:4, tiles, lossless, film grain, an AVIF
picture). Without strict mode 440 were refused, 5 decoded to the same frames and 75 were read
with other pictures. With it 514 are refused, 5 decode to the same frames, and one is read with
other pictures. That one is an SVT-AV1 file with a changed byte that gives two frames other
chroma samples: a change in the last bytes before the trailing bits can change the last symbols
without moving their end. Of the 239 copies of the `av1.ivf` fixture with one byte inverted, two
are read with other pictures, both in the last three bytes of a tile.

Strict mode refused none of the undamaged AV1 files the trial decoded with seizurecheck's decoder:
22 AV1 conformance streams of the Alliance for Open Media (8 and 10 bit, film grain, monochrome,
scalable streams, intra block copy, every quantiser), the AV1 fixtures, the 13 clean encoder
outputs above, the two AV1 clips of the real footage, 29 more encoder settings of libaom,
SVT-AV1 and rav1e, and 46 AVIF pictures from other sources.

For every other codec the damage stays as issue 193 describes it, and
`docs/what-a-pass-does-not-cover.md` names it. Whether seizurecheck should refuse whole codecs whose
damage it cannot see is left to martinfrancois, because it would refuse ordinary files.

### Consequences

* Good, because a damaged AV1 file is refused in almost every case where it was read before.
* Good, because the record tells for each codec it tried what finds damage and how often, so a
  reader of a verdict on a VP9, HEVC or ProRes file knows what a pass does not prove.
* Neutral, because strict mode in dav1d also refuses AV1 files that break other rules of the
  format, such as a forbidden bit that is set or a header without its trailing bits. A file like
  that is damaged or comes from a broken encoder.
* Bad, because a damaged file in VP8, VP9, HEVC, lossy WebP, FFV1 level 1, ProRes, Motion JPEG,
  GIF, lossless WebP, raw video and most other codecs, and less often in H.264, MPEG-2 and DNxHD,
  can still get a verdict on other pictures.
* Bad, because one AV1 copy in 520 still gets through: a change in the last bytes of a tile.

### Confirmation

`damaged_av1_data_is_found_by_the_bits_after_the_last_symbol_of_a_tile` in
`crates/seizurecheck-decode/tests/decode/refusals.rs` reads `damaged-data-av1.ivf`, the `av1.ivf`
fixture with one byte of its second frame inverted, and requires that decoding stops after the
first frame. Without strict mode the file decodes to its end with another second frame.
`every_fixture_decodes_to_its_pinned_digest` shows that no other fixture changes.

## Pros and Cons of the Options

### AV1 in strict mode, and the other codecs documented as they are

FFmpeg's `strict` option for the AV1 decoder alone, and a row in
`docs/what-a-pass-does-not-cover.md` for the damage the other codecs do not notice.

* Good, because it uses a check the format defines and dav1d already has.
* Good, because it refuses no undamaged file that was tried.
* Bad, because it leaves the other codecs as they are.

### Strict mode for every decoder

FFmpeg's `strict` option also changes what other decoders accept.

* Bad, because it found no damage in any other codec of the table above.
* Bad, because other decoders read it for other things: in H.264 it changes how many frames the
  decoder holds back before it hands one out, and PNG, DNxHD and JPEG 2000 read it too.

### The other codecs refused

Refuse every file in a codec whose damage seizurecheck cannot see.

* Good, because no damaged file of those codecs would get a verdict.
* Bad, because it refuses every VP9, HEVC, VP8, ProRes and Motion JPEG file, damaged or not,
  among them the 6 VP8 and VP9 clips of the real footage.

### No change

Every decoder keeps the options it has, and a damaged AV1 tile stays unnoticed.

* Good, because nothing new can refuse an undamaged file.
* Bad, because damaged AV1 files keep getting verdicts on other pictures, although the format
  lets a decoder find the damage.
