---
status: accepted
date: 2026-12-01
decision-makers: [martinfrancois]
consulted: [implementing coding agent]
informed: [Future maintainers and coding agents working on this repository]
---

# A GIF that does not start with its signature is refused

## Context and Problem Statement

FFmpeg 9.0.2's GIF reader passes over any bytes before the first `GIF87a` or `GIF89a` in a file,
such as an ID3 tag (`resync` in `libavformat/gifdec.c`), and plays the GIF after them.
[ADR 0312](0312-a-gif-behind-other-bytes-is-checked-for-its-trailer-from-its-signature.md)
checks such a GIF for its trailer from that signature and leaves open which viewer it is timed
for. Chromium 156 does not show such a file. seizurecheck timed its frames half as browsers show a
GIF and half as FFmpeg reads it, and reported no play count
([issue 347](https://github.com/martinfrancois/seizurecheck/issues/347)).

Which viewer does a GIF that Chromium does not show get analysed for?

## Decision Drivers

* martinfrancois's policy of 2026-12-01: seizurecheck refuses, with the reason, a file that players
  or browsers would not show, and a file that only crafting produces.
* No tool is known to write a GIF behind an ID3 tag or other bytes; no such file was seen outside
  the tests.
* A player built on FFmpeg's GIF reader keeps a delay of 10 ms, where seizurecheck analysed 100 ms,
  so it can show the frames of such a file up to ten times as fast.

## Considered Options

* Refuse it, with the byte where the signature starts
* Analyse it as FFmpeg's players show it
* Analyse it as the same GIF without the bytes before it

## Decision Outcome

Chosen option: "Refuse it, with the byte where the signature starts", because martinfrancois decided
so on [issue 347](https://github.com/martinfrancois/seizurecheck/issues/347) under the policy above:
Chromium 156 does not show the file, and no tool is known to write one.

`plays::gif_statement` finds the first signature as FFmpeg does. Where it does not start at byte
0, the file is refused when the reading ends: `the GIF signature is at byte 10, not at the start
of the file, and Chromium does not show such a file`. A GIF that starts with its signature is
checked for its trailer as ADR 0304 says.

### Consequences

* Good, because no GIF is timed in two ways any more, and the case where a player shows faster
  frames than seizurecheck analysed goes away.
* Good, because the trailer check reads a GIF only from the start of the file again, so the part
  of ADR 0312 that read it from a later signature has nothing left to do.
* Bad, because a complete GIF behind other bytes, which players built on FFmpeg's GIF reader can
  play, gets no verdict.

### Confirmation

`a_gif_behind_other_bytes_is_refused_at_its_first_signature` in
`crates/seizurecheck-decode/src/plays.rs` covers an ID3 tag, bytes that start like a signature and a
signature inside the bytes before. `a_gif_behind_other_bytes_is_refused_at_its_signature` in
`crates/seizurecheck-decode/tests/decode/contradictions.rs` decodes the fixture
`damaged-gif-behind-an-id3-tag.gif` and pins the whole error. Run `cargo test --locked -p seizurecheck-decode`.

## Pros and Cons of the Options

### Refuse it, with the byte where the signature starts

The file gets no verdict, and the message names the byte where the GIF starts.

* Good, because it keeps one reading of a GIF, the one browsers show for a GIF that starts with
  its signature.
* Bad, because a file that FFmpeg-based players show gets no verdict.

### Analyse it as FFmpeg's players show it

FFmpeg's frame times throughout, without the lengthening of short delays of ADR 0224, and no play
count.

* Good, because it follows FFmpeg's GIF reader, which ffplay and mpv use; neither was run on
  such a file, so whether they show it this way is not measured.
* Bad, because a GIF then has two timings in seizurecheck, which must be kept in step.

### Analyse it as the same GIF without the bytes before it

The browser times of ADR 0224 and ADR 0227, and the play count.

* Good, because it is simple to explain.
* Bad, because no program is known to show this file with these times.

## More Information

This record supersedes ADR 0312: the trailer check no longer reads a GIF from a signature after
other bytes, because such a file is refused first. The measurements of ADR 0312 and issue 347
stay the reason: Chromium 156 failed to load `gif-transparent.gif` behind each of the bytes
measured there. Firefox, Safari, ffplay and mpv were not run on such a file.
