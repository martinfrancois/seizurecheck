---
status: accepted
date: 2026-12-12
decision-makers: [implementing coding agent]
consulted: []
informed: [martinfrancois]
---

# A PNG file that holds a second PNG after the first is refused

## Context and Problem Statement

FFmpeg's `png_pipe` reader reads each PNG picture in a file as one frame. When a file holds a
second PNG after the first PNG's `IEND` chunk, FFmpeg hands the second PNG to the decoder as a
later packet. seizurecheck then analyses both pictures, while a viewer that stops at the first
`IEND` chunk shows only the first. No tool found writes such a file
([issue 386](https://github.com/martinfrancois/seizurecheck/issues/386)).

Measured on 2026-12-01 with FFmpeg 9.0.2:

| File | Frames seizurecheck reads |
| --- | --- |
| `still.png` from the decoder fixtures | 1 |
| `still.png` written twice into one file | 2 |
| `apng-rgb-8.apng` | 53 |
| `apng-rgb-8.apng` written twice into one file | 53 |

For an animated PNG, FFmpeg stops at the first `IEND` chunk and the bytes after it change
nothing.

How should seizurecheck treat a PNG file read through `png_pipe` that holds a second PNG after the
first?

## Decision Drivers

* A frame that a viewer does not show must not change a verdict.
* The check belongs where the packets FFmpeg reads are already checked.
* The reason must name where the second PNG starts.

## Considered Options

* Refuse when a second packet starts with a PNG signature after the first picture
* Keep the current reading

## Decision Outcome

Chosen option: "Refuse when a second packet starts with a PNG signature after the first picture",
because it rejects the only case where FFmpeg's `png_pipe` reader exposes a second PNG as another
frame, and it names the byte where that second PNG starts.

The rule:

* For a PNG stream read through FFmpeg's `png_pipe` reader, once a picture has been read, a later
  packet whose data starts with a PNG or MNG signature is refused.
* The message names the byte where the second PNG starts: "a second PNG starts at byte N".
* Animated PNG files read through the `apng` reader are not changed by this check.

### Consequences

* Good, because a still PNG file with a second PNG appended no longer gets a verdict based on a
  picture a viewer does not show.
* Good, because the byte in the message points at the start of the second PNG.
* Neutral, because animated PNG files are unchanged: FFmpeg's APNG reader does not expose bytes
  after the first `IEND` chunk as a later frame.

### Confirmation

`a_png_file_that_holds_a_second_png_after_the_first_is_refused` in
`crates/seizurecheck-decode/tests/decode/images.rs` reads `still-written-twice.png`, which
`crates/seizurecheck-decode/tests/fixtures/generate.sh` writes by concatenating `still.png` twice.
Run `cargo test --locked -p seizurecheck-decode --test decode -- images::a_png_file_that_holds_a_second_png_after_the_first_is_refused`.

## Pros and Cons of the Options

### Refuse when a second packet starts with a PNG signature after the first picture

Refuse a later packet that starts with a PNG or MNG signature once a first picture has been
read, and name the byte where it starts.

* Good, because it is a small check next to the other packet checks and gives a precise location.
* Bad, because it relies on FFmpeg delivering the second PNG as a packet that starts at the PNG
  signature.

### Keep the current reading

Keep reading every PNG picture FFmpeg's `png_pipe` reader hands on, as today.

* Good, because no file is refused.
* Bad, because a file can pass or fail on a picture no viewer shows after the first `IEND` chunk.

## More Information

The fixture `still-written-twice.png` is 268 bytes: two copies of the 134-byte `still.png`
fixture, so the second PNG starts at byte 134.

A file refused this way holds two PNGs written one after the other. Split it at the byte the
reason names and check each part on its own: with `N` for that byte, `head -c N file.png >
first.png` keeps the first PNG, and `tail -c +$((N + 1)) file.png > second.png` keeps the second.
If a third PNG follows, its refusal names the next byte, and the same split applies again.
