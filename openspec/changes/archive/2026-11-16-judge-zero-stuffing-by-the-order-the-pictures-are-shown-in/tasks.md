# Tasks

## 1. Tests first

- [x] 1.1 Unit tests of `Shown`: pictures numbered on in the order shown and out of it, a gap, a
      repeat, a wrap at 1,024, B pictures before the first I picture without a group header, a
      time code that counts, miscounts and cannot be counted, a drop-frame time code, a
      repeated field, a bare group header, the end of the stream, a sequence end code and
      1,024 packets held
- [x] 1.2 Unit tests of the parser: 3 and 4 zero bytes after the last slice, after a picture
      coding extension, after a group header and after user data, 16 and 17 zero bytes between
      two slices of an MPEG-2 picture and 7 and 8 in MPEG-1, and a set bit after 22 and after 23
      zero bits in a slice and in user data
- [x] 1.3 Fixtures: zero stuffing in the last group and after the last picture of an MPEG-1
      stream, after the last slice and in the middle of a group of an MPEG-2 stream, an MPEG-2
      stream at a constant bit rate, the same cut in its last picture, zeros for a picture of
      an MPEG-2 stream, a set bit after 100 zero bytes, 16 zero bytes between two slices, and
      zeros from the middle of one picture to the middle of the next
- [x] 1.4 Command tests: the words of the interpretation and its place in every verdict

## 2. Implementation

- [x] 2.1 `Shown` and `Unproven` in `stuffing.rs`, and `HeldPackets` on them
- [x] 2.2 `Outside::ZerosAfter`, `Outside::ZerosBetweenSlices` and `Outside::BitsAfterZeros` in
      `mpeg_video.rs`
- [x] 2.3 `MPEG_VIDEO_ERROR_DETECTION` in `ffi/mod.rs`, and packets sent with their zero bytes
- [x] 2.4 `ZeroStuffing` in the notes and the interpretation `zero-bytes-read-as-stuffing`

## 3. Records and evidence

- [x] 3.1 ADR 0183, a sentence each in ADR 0172, ADR 0174 and ADR 0186, `docs/README.md` and
      the fixtures' README
- [x] 3.2 The attack streams, the ordinary files, FFmpeg's samples and the constant-bit-rate
      encodes on `main` and on this change, the pictures against libmpeg2, and the decoding
      time
- [x] 3.3 `docs/research/mpeg-samples-of-ffmpegs-test-suite.md`
- [x] 3.4 The three MPEG clips of the real footage keep their pinned results
- [x] 3.5 `ci/run`

## Workflow follow-up

Archive the change in the same pull request with
`openspec archive judge-zero-stuffing-by-the-order-the-pictures-are-shown-in --yes`.
