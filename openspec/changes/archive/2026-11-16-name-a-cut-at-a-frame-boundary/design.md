# Design

## Approach

- `DisplayOrder` holds the places of the pictures, sequence by sequence. At the end it sorts the
  last sequence and counts the places a hole leaves out, when every step outside the last 16 is
  the smallest step, at least two even steps come before the first hole, and every earlier
  sequence that says where it starts starts there.
- H.264 reads `pic_order_cnt_lsb` after the frame number of a slice that starts a picture, and
  derives the count as 8.2.1.1 does; a set of picture order count type 2 places the pictures in
  decoding order. HEVC reads `slice_pic_order_cnt_lsb` with the fields its picture parameter set
  adds, and leaves out the pictures FFmpeg does not decode. MPEG video takes the temporal reference
  of each picture it holds, and a group starts at 0 unless FFmpeg leaves out its first B pictures.
- `Unwrapped` follows the highest bits of a counter that wraps.
- MPEG video does not take the hole from `Shown`, which follows the same temporal references to
  decide zero bytes: one rule finds the hole for all three codecs, and taking it from `Shown`
  would give MPEG video a rule of its own.

## Why a note and not an error

The frames after a hole keep the times FFmpeg and players give them, so the verdicts are those of
the file as it is shown. ADR 0217 has the trial and the other options.
