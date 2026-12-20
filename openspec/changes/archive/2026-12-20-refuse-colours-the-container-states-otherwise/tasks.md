## 1. Decide

- [x] 1.1 Reproduce issue 788 and compare the options with ADR 0075, ADR 0192, ADR 0204 and the
  field order of issue 618, and record the choice in ADR 0440.
- [x] 1.2 Check which files FFmpeg's MP4 writer gives a `colr` box that differs from the stream.

## 2. Test first

- [x] 2.1 Add the stream copies of `h264-420-8-bt709.mp4` to `generate.sh`: sRGB in the stream only
  in MP4 and Matroska, sRGB in the container only, the full range in the stream only and the
  SMPTE 170M curve in the stream only.
- [x] 2.2 Test the decoder and the command on them and watch the tests fail.

## 3. Refuse

- [x] 3.1 Read the container's tags before `avformat_find_stream_info` and compare them with the
  description of the first frame.
- [x] 3.2 Update `CONTEXT.md`, the output guide and the pages of what a pass does not cover and
  what makes seizurecheck different.
- [x] 3.3 Let a BT.2020 curve over HLG frames agree where the parameter sets state that curve and
  the alternative transfer messages HLG, let the one MXF label of both gammas agree, and hold the
  container's curve to the constant-luminance matrix; add `mpeg2-gamma28.mxf` and a copy of
  `hevc-hlg-message-every-sequence.mp4` whose parameter sets state HLG.
- [x] 3.4 Run the decoder and command tests, Clippy, the formatting check, the record and wording
  checks, the specification check and the real footage.
