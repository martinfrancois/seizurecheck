# Tasks

## 1. Tests first

- [x] 1.1 Unit tests of the parser on streams written field by field: each start code, the order
      of the elements, one whole picture in a packet, each header field at the ends of its
      table (aspect ratio codes 4 and 5, 14 and 15; frame rate codes 8 and 9; 2,800 and 2,801
      lines, 2,784 and 2,785 interlaced; vector range codes 9 and 10; 10 and 11 bits of DC;
      4:2:2 and 4:4:4), the flags of a frame, the extensions, the slices and their order, zero
      bytes, end codes, the encoder mark at positions 20 and 21, the decoder configuration, B
      pictures before the second reference picture, and which refusals are damage
- [x] 1.2 Unit tests of the stuffing rule and the held packets on what the parser reads
- [x] 1.3 Fixtures FFmpeg decodes without an error: the last row missing, a slice written
      twice, a group that starts with a P picture, a sequence extension after a group header, an
      extension start code in MPEG-1, a reserved start code, a field picture, user data and a
      sequence end code at the end; a stream that starts inside a sequence; a picture cut short;
      zero bytes before the first start code; a stream that starts with an open group, and the
      same marked closed
- [x] 1.4 Command tests: the whole line of a refusal for a layout that is not read, a damaged
      first frame as frame 1, a file that is no video named once, and the B pictures decoded on
      the word of a closed group listed in the reports

## 2. Implementation

- [x] 2.1 `Syntax`, `Outside` and `PacketFacts` in `crates/seizurecheck-decode/src/mpeg_video.rs`
- [x] 2.2 `HeldPackets` and `Groups` in `stuffing.rs` on `PacketFacts`, without the refusals
      the parser took over
- [x] 2.3 `DecodeError::NotRead`, frames from 1 in `Position`, the path once in `Open`
- [x] 2.4 `explode` for MPEG-1 and MPEG-2 video, the parser's reason where FFmpeg fails to open
      a stream, and the count of B pictures decoded on the word of a closed group in `Notes`
- [x] 2.5 The interpretation `closed-gop-flag-taken-at-its-word` in the command

## 3. Records and evidence

- [x] 3.1 ADR 0186, a sentence each in ADR 0172, 0174 and 0185, `docs/README.md`, `CONTEXT.md`
      and the fixtures' README
- [x] 3.2 The attack streams of every review, the ordinary files and FFmpeg's samples on `main`
      and on this change, the pictures against libmpeg2, and the decoding time
- [x] 3.3 `docs/research/mpeg-samples-of-ffmpegs-test-suite.md`
- [x] 3.4 The three MPEG clips of the real footage keep their pinned results
- [x] 3.5 `ci/run`

## Workflow follow-up

Archive the change in the same pull request with
`openspec archive read-mpeg-video-inside-a-closed-set --yes`.
