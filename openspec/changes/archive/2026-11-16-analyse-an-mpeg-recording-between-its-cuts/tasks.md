# Tasks

## 1. Tests first

- [x] 1.1 Unit tests of `HeldPackets`: the packets left out for each way a stream starts inside
      a sequence, a sequence header before a P picture, a stream with no sequence header, a P
      picture after a sequence end code, the B pictures of an open and of a closed first
      group, a last picture without its last row at the end of the stream, before another
      packet and before a sequence end code, zero bytes at the end of a stream that stops
      inside a group and before a last picture that is cut short, and a packet before the first
      sequence header that holds a sequence extension or a sequence display extension
- [x] 1.2 Unit test of the log sink: messages of FFmpeg's own video decoders and others
- [x] 1.3 Fixtures: a stream cut at its start, in its last picture, before its last row and at
      both ends, a transport stream cut at both ends, a constant bit rate stream cut in its
      last picture, a cut recording with no I picture after a sequence header, one with a
      sequence display extension before its first sequence header, zeros for a picture before
      a cut last picture, and a stream that starts at a group header, alone, in a Matroska
      track without a configuration and in one that stores the lost sequence header, also with
      colours that only a later sequence header states
- [x] 1.4 Integration tests in `tests/decode/cut_recordings.rs` that compare the frames with the
      whole stream's, and a command-line test of the three interpretations

## 2. Implementation

- [x] 2.1 `Outside::starts_inside_a_sequence`, `holds_a_sequence_header`,
      `holds_an_extension_of_a_sequence_header` and `ForwardReference` in `mpeg_video.rs`
- [x] 2.2 `HeldPackets` leaves out the start and the cut last packet, and `Shown::end_stream`
- [x] 2.3 Read-ahead messages in `ffi/log.rs` and `check_the_opening`, and the streams with a
      stored configuration in `open_input`
- [x] 2.4 Notes and the three interpretations

## 3. Records and docs

- [x] 3.1 ADR 0198, the notes in ADR 0080, ADR 0183 and ADR 0186, and the index
- [x] 3.2 The row in `docs/what-a-pass-does-not-cover.md`, the fixtures' README, and the page
      on the samples of FFmpeg's test suite

## 4. Measurements

- [x] 4.1 The samples of FFmpeg's test suite, the frames of the gained ones against libmpeg2,
      the crafted streams of the earlier reviews, and the time to decode

## Workflow follow-up

Archive the change in the same pull request with
`openspec archive analyse-an-mpeg-recording-between-its-cuts --yes`.
