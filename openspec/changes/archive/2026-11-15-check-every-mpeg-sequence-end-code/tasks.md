# Tasks

## 1. Tests first

- [x] 1.1 Unit tests: a code after headers, alone, after user data and after a sequence error
      code, alone in the stream and followed by a packet; a code with a sequence or a byte after
      it in its packet; a code FFmpeg reads past after a new sequence; the code named before the
      header after it; sequence headers with the same values, other matrices, another rate,
      MPEG-1 after MPEG-2 and the other way round, another `low_delay`, a display extension added,
      left out and changed, and a packet that ends after a header; a start code cut between two
      packets, a picture cut before a slice, a first packet that starts with other bytes, a
      decoder configuration with another sequence or with a picture, a header cut short, zero
      bytes after a sequence extension, more than one frame in a packet, and the TMPGEnc mark
- [x] 1.2 Fixtures: the code after user data and after a sequence error code, at the start of a
      Matroska packet and alone in one, an MPEG-1 sequence after an MPEG-2 one and a `low_delay`
      sequence without a code are refused; a stream that ends in user data and the code, and a
      join whose second header loads other matrices, decode; a sequence header cut after its
      prefix, a picture cut before its first slice, an MPEG-2 configuration for an MPEG-1
      stream and two frames in one packet, all in Matroska, and user data with the TMPGEnc mark
      are refused
- [x] 1.3 The check of each frame against the first on H.264 joins

## 2. Implementation

- [x] 2.1 `SequenceEnds`, `Parameters::kept_by` and the endings of `HeldPackets` in
      `crates/seizurecheck-decode/src/stuffing.rs`

## 3. Records

- [x] 3.1 ADR 0185, the sentence in ADR 0174, `docs/README.md` and the fixtures' README
- [x] 3.2 The three MPEG clips of the real footage keep their pinned results
- [x] 3.3 `ci/run`

## Workflow follow-up

Archive the change in the same pull request with
`openspec archive check-every-mpeg-sequence-end-code --yes`.
