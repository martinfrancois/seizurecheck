---
status: accepted
date: 2026-11-18
decision-makers: [implementing coding agent]
consulted: []
informed: [martinfrancois]
---

# H.264 picture sets retain their sequence description

Narrowed by [ADR 0265](0265-h264-counts-follow-the-active-sequence.md): counts follow the active slice number properties,
not parameter-set map updates.

## Context and Problem Statement

The frame-number reader resolves a picture parameter set's sequence number at each slice.
FFmpeg 9.0.2 instead retains the sequence parameter set that existed when the picture parameter
set was read. Replacing that sequence number without replacing the picture set makes the two
readers use different frame-number widths. This is the binding case in
[issue 27](https://github.com/martinfrancois/seizurecheck/issues/27).
How should the reader retain the same description without implementing the other open cases?

## Decision Drivers

* A replaced sequence number must not silently change an existing picture set's description.
* A real frame-number gap must still be reported with the correct previous and current numbers.
* A picture set read before its sequence is known must not acquire a later sequence automatically.
* The existing reset policy and unresolved parameter-set validation remain separate work.

## Considered Options

* Copy the resolved sequence description into each picture set
* Resolve the sequence number again at every slice
* Import all parameter-set parsing and reset changes together

## Decision Outcome

Chosen option: "Copy the resolved sequence description into each picture set", because the
reader's small `Sequence` value holds the fields its slice reader needs. It can retain those
fields independently of later changes to the sequence map, just as FFmpeg retains the object.
The PPS also retains the named SPS identifier: changing that identifier still resets the count,
even when the two descriptions have equal fields.

This narrows ADR 0085's description of retained parameter sets. An existing PPS keeps its
resolved `Sequence` when the SPS map replaces or forgets that number. A newly read PPS binds
the description available then. A PPS without a readable sequence remains unbound until read
again with a readable sequence. This does not complete FFmpeg's PPS validation: a refused PPS
replacing an existing PPS remains part of issue 27. The reader's conservative count reset on a
new or changed set remains; avoiding that reset is also separate work.

### Consequences

* Good, because replacing an SPS no longer changes the width read through an existing PPS.
* Good, because each PPS retains its own description even when several share an SPS number.
* Bad, because each PPS holds a copy of the sequence fields rather than just its number.
* Neutral, because decoder acceptance and refusal change without changing any analysis rule.
  No analysis-version or reference-verdict pin changes are required.

### Confirmation

The packet-level tests in `crates/seizurecheck-decode/src/h264.rs` cover retained four-bit numbers
and a true gap, a replacement PPS using eight-bit numbers, three PPS IDs, an initially unknown
sequence, and an unreadable replacement SPS. Existing valid-file decoder tests and fixture
digests remain the public file controls. These packet-header tests establish reader behavior;
they are not a reproduction of a whole-file hazardous pass.

## Pros and Cons of the Options

### Copy the resolved sequence description into each picture set

Store the resolved `Sequence` value at PPS parsing and read it directly at each slice.

* Good, because a copied value has the lifetime needed without reference-counting machinery.
* Bad, because future fields read from the SPS must also be retained in that value.

### Resolve the sequence number again at every slice

Keep only the SPS number and use the newest sequence-map entry for every slice.

* Good, because each PPS stores less data.
* Bad, because it disagrees with FFmpeg after that sequence number is replaced.

### Import all parameter-set parsing and reset changes together

Change binding, full PPS validation, special set numbers, unit filtering, configuration handling
and reset policy in one change.

* Good, because it would address more of the known differences.
* Bad, because each has distinct source conditions and regressions, beyond this binding fix.

## More Information

The pinned helper v9.0.2-1 identifies FFmpeg's
[9.0.2 source archive](https://ffmpeg.org/releases/ffmpeg-9.0.2.tar.xz) with SHA-256
`8c3850283eb25fa026482078a04051e0be17347b09ef81a0849bec15a96e002e` in BUILD-INFO.
In `libavcodec/h264_ps.c`, `ff_h264_decode_picture_parameter_set` retains
`ps->sps_list[pps->sps_id]` in `pps->sps`. `remove_sps` does not remove dependent PPS
objects: that loop is inside `#if 0`. In `libavcodec/h264_slice.c`, the slice reader uses
`sps = pps->sps`. Verify those three paths when the dependency changes; the nearby comment
about dropping PPS objects does not describe the enabled code.
