---
status: accepted
date: 2026-11-18
decision-makers: [implementing coding agent]
consulted: []
informed: [martinfrancois]
---

# H.264 counts follow the active sequence

Narrowed by
[ADR 0619](0619-the-frame-numbers-0-and-1-of-an-h264-stream-can-show-a-missing-frame.md): the numbers 0 and 1
show a missing frame like any other.

## Context and Problem Statement

The frame-number reader clears its count whenever a parameter-set map entry changes, including
an unused PPS. Adding a valid unused PPS immediately before the 3-to-5 gap in the generated
missing-frame fixture makes the decoder accept that damaged file to EOF. The unchanged complete
nine-frame control still decodes identically with the same insertion. This reproduces the reset
case of [issue 27](https://github.com/martinfrancois/seizurecheck/issues/27).
When should a parameter-set change restart frame-number comparisons?

## Decision Drivers

* An unused parameter set must not hide a demonstrated missing-frame diagnostic.
* Numbers read at different widths or under different gaps flags need separate counts.
* Existing complete files, IDR handling, unknown descriptions and zero/one restarts must retain
  their behavior.
* The four remaining parsing differences of issue 27 are separate work.

## Considered Options

* Compare the active number properties at each slice
* Restart at every new or changed parameter set
* Restart only when a previously used map entry changes

## Decision Outcome

Chosen option: "Compare the active number properties at each slice", because the PPS selected
by the slice determines how its frame number is read. Keep the preceding reference number
with its resolved Sequence. Start a new count when the next slice's frame-number width or
`gaps_allowed` differs. Receiving a set alone does not change the count.

This narrows the reset policies of ADRs 0085 and 0258. A switch between SPS IDs with equal
number properties no longer resets the count. The PPS still retains the description it bound
when read; its SPS identifier no longer needs storage for reset comparison. A missing slice
description still clears the count. IDR and the existing 0/1 allowance remain unchanged.

### Consequences

* Good, because the complete-file missing-frame diagnostic survives an unused PPS insertion.
* Good, because selecting a different gaps flag starts a count at the slice that uses it,
  avoiding a false gap when switching back to a gaps-forbidden description.
* Bad, because the reader keeps a copied Sequence alongside its preceding reference number.
* Neutral, because this changes decoder refusal without changing an analysis rule or version.

### Confirmation

Run `cargo test --locked -p seizurecheck-decode`. The public test
`an_unused_picture_set_does_not_hide_a_missing_h264_frame` checks four emitted frames, damage
at byte 2060, the exact 3-to-5 diagnostic and termination after the error. Its valid-file control
compares all nine Frames, including pixels, format and timestamps, with the original.
Packet tests cover unused sets, active width and gaps-flag switches, equivalent descriptions
under different IDs, retained bindings, IDR, unknown descriptions and wraparound.

The fixtures come only from the repository's generated picture sequence. The insertion is
`00 00 00 01 68 5b c0 6b cb`, a complete PPS 1 naming SPS 0 before packet 4. It is the existing
PPS `68 ef 01 af 2c` with its first unsigned Exp-Golomb value changed from 0 to 1 and trailing
alignment adjusted. No original bytes are removed. This proves a complete-file decoder
acceptance defect; it does not demonstrate an omitted seizure hazard in that synthetic source.

## Pros and Cons of the Options

### Compare the active number properties at each slice

Use the selected PPS's retained sequence width and gaps flag to decide count continuity.

* Good, because receiving unused sets and selecting equivalent descriptions preserve the count.
* Good, because selecting different number properties starts a new count at the right place.
* Bad, because the reader stores the previous description as well as its number.

### Restart at every new or changed parameter set

Clear the count whenever either parameter-set map changes.

* Good, because the policy needs no comparison between selected descriptions.
* Bad, because a valid unused PPS hides the reproduced 3-to-5 missing-frame diagnostic.

### Restart only when a previously used map entry changes

Keep the count for new IDs but clear it when a map entry is replaced.

* Good, because it avoids some resets for unused IDs.
* Bad, because map replacement still need not change the description selected by the next slice,
  and selecting another existing PPS can change the width or gaps flag without a map update.

## More Information

The pinned helper v9.0.2-1 identifies the
[FFmpeg 9.0.2 source archive](https://ffmpeg.org/releases/ffmpeg-9.0.2.tar.xz), SHA-256
`8c3850283eb25fa026482078a04051e0be17347b09ef81a0849bec15a96e002e`.
`ff_h264_decode_picture_parameter_set` in `libavcodec/h264_ps.c` stores a PPS in its indexed
list. `libavcodec/h264_slice.c` selects `pps->sps`, reads the frame number at that SPS's width
and compares it with the preceding number in `h264_field_start`. Adding an unused PPS does
not reset that preceding number. FFmpeg fills the known missing-frame case without an error;
seizurecheck's independent check must therefore retain its history to refuse it.
