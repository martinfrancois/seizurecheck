# Tasks

## 1. Tests first

- [x] 1.1 Unit tests of the cut: 3 and 324 zero bytes after a slice, the last slice code, the
      byte after a last set bit, 1 and 2 zero bytes, zero bytes after a header, a packet without
      zero bytes at its end and a packet of zero bytes only
- [x] 1.2 Unit tests of the proof: a confirming next group and one a picture off either way,
      temporal references with a gap, a repeat or not from 0, or out of the order the pictures
      are shown, a forbidden or reserved coding type, drop-frame and broken-link groups
      before and after, a rate change, a group header or user data after the zero bytes, a
      picture outside a group, reserved rates, 1,024 against 1,025 packets, a wrap, 29.97
      counted as 30, the last group, a group without stuffing, and the held packets
- [x] 1.3 Copies of `mpeg1.m1v`: stuffing after the first group and in the middle of a group
      decodes to its pictures; stuffing in the last group, set bits in the stuffing, zeros in
      place of a picture in the middle, first or last of a group, a whole group, two pictures,
      the last picture, a sequence header, a slice, and a picture a B picture is shown before
      with the time code set to match are refused; zeros in place of a joined clip or a
      sequence end code decode to the pictures of the join, and zeros in place of the last
      picture of a group of I and P pictures with the time code set to match decode to the rest
- [x] 1.4 The decoder's note counts the pictures and gives the first one's byte, and every verdict
      lists it as an interpretation

## 2. Implementation

- [x] 2.1 `Groups` and `HeldPackets` in `crates/seizurecheck-decode/src/stuffing.rs`, and the
      shortened packets in the decoder's packet loop
- [x] 2.2 `LeftOutStuffing` in the decoder's notes and the `zero-stuffing-left-out`
      interpretation

## 3. Records

- [x] 3.1 ADR 0172, the fixtures' README, the real-footage results, findings and write-up, and
      issue 98 for MPEG-2
- [x] 3.2 `ci/run`

## Workflow follow-up

Archive the change in the same pull request with `openspec archive leave-out-mpeg1-zero-stuffing --yes`.
