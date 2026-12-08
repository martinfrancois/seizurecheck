---
status: accepted
date: 2026-12-07
decision-makers: [martinfrancois, "the agent that coordinates the README work, which chose two recordings from his suggestion"]
consulted: ["implementing coding agent, which measured the options"]
informed: [Future maintainers and coding agents working on this repository]
---

# The demo is two recordings that play once

## Context and Problem Statement

[ADR 0350](0350-the-readme-serves-six-goals-for-the-person-with-a-video.md) put one terminal
recording at the top of the README: `seizurecheck intro.mp4`, then `seizurecheck teaser.mp4`, in
one window, looping, with the last frame held for 6 seconds. martinfrancois, on 7 December 2026
(copyedited):

> The asciinema in the README definitely doesn't give enough time to read the output. I'm also
> wondering if it wouldn't be better to have two videos, for example one with the pass and one
> with the fail.

and later the same evening:

> The recording could just stay at the final frame forever.

How should the demo show a pass and a fail so that a reader has time to read each?

## Decision Drivers

* A reader reads the result at their own pace, however long that takes.
* A reader sees at a glance which clip passes and which fails.
* Each image is no taller than its own output needs.
* Nothing in the README may itself be a seizure risk: each animation passes every rule set
  ([ADR 0350](0350-the-readme-serves-six-goals-for-the-person-with-a-video.md)).

## Considered Options

* Two recordings that play once and stop on their last frame
* Two looping recordings that hold their last frame for 0.3 seconds a word, at least 6 seconds
* One looping recording with a longer hold

## Decision Outcome

Chosen option: "Two recordings that play once and stop on their last frame", because
martinfrancois suggested two recordings and asked that the recording stay on its final frame, and
a frame that stays needs no hold that is right for every reader.

* `docs/demo/session.sh DIR CLIP CODE` runs `seizurecheck CLIP` and fails unless it ends with
  exit code CODE. `docs/demo/record.sh` records one
  session per clip: `pass` for `intro.mp4` and `fail` for `teaser.mp4`, each in a window as tall
  as its own output, at most 48 rows.
* agg draws each with `--no-loop` and a last frame of 1 second. The GIF then has no loop
  extension and stops on its last frame. The still for readers who ask for less motion is that
  last frame.
* The README shows them one under the other, labelled "Passes" and "Fails", with one text block
  per recording under "Text of the recordings".

### Consequences

* Good, because the result stays on screen as long as the reader needs.
* Good, because the pass image is shorter than the fail image: 403 against 582 pixels as recorded
  on 2026-12-08.
* Bad, because a reader who scrolls past an image before it ends sees its last frame only when
  they scroll back, and a reload is the only way to see it play again.
* Bad, because the recorded files in `docs/demo` double from six to twelve: a cast, a text and
  four GIFs per recording.
* Bad, because the two images are 1,545 pixels tall together before GitHub scales them, against
  1,030 for the one recording before, so the command and the three facts of the README's opening
  move further below the first screen.

### Confirmation

`ci/run docs/demo/record.sh check` compares the text of both sessions with `pass.txt` and
`fail.txt`. The test `the_readme_holds_the_text_of_both_recordings` in
`crates/seizurecheck-cli/tests/readme.rs` checks the README's two text blocks. `record.sh` fails
unless every animated GIF passes every rule set, and when an animated GIF has the NETSCAPE2.0 or
ANIMEXTS1.0 extension, which make a GIF loop.

## Pros and Cons of the Options

### Two recordings that play once and stop on their last frame

Each clip gets its own recording; the GIF plays once and its last frame stays.

* Good, because no hold time has to be chosen.
* Good, because each image is sized to its own output.
* Bad, because a reader who looks away during the typing, under a second (0.90 and 0.94 s),
  misses it, though it shows nothing the last frame does not.

### Two looping recordings that hold their last frame for 0.3 seconds a word, at least 6 seconds

Each clip gets its own recording, which loops and holds its last frame for a time computed from
the words on screen.

* Good, because the recording plays again without a reload.
* Bad, because the recorded output has 195 words for the pass and 479 for the fail, so the
  holds would be about 59 and 144 seconds, and a reader who wants to look again waits that long.
* Bad, because any fixed rate is too fast for some readers and too slow for others.

### One looping recording with a longer hold

The recording of ADR 0350 with a longer last frame.

* Good, because it changes the least.
* Bad, because the window is as tall as the fail output, and the pass result scrolls away while
  the fail output prints.
* Bad, because it keeps the problem martinfrancois named: the pass is on screen only for the
  pause before the second command.

## More Information

Measured on 2026-12-08 with asciinema 3.2.1 and agg as pinned in `mise.toml`, on the summary
format of ADR 0362. Window width 110 columns, font size 16. On the summary format of ADR 0355 on
2026-12-07 the pass took 22 rows, 515 pixels and 195 words, and the fail 45 rows, 1,030 pixels and
479 words.

| Recording | Rows | GIF size | Plays for, which varies with the analysis time | Words on screen |
| --- | --- | --- | --- | --- |
| `pass` | 17 | 1,079 x 403 | 2.33 s | 77 |
| `fail` | 25 | 1,079 x 582 | 2.70 s | 192 |

GitHub serves a README's images from the repository as they are: the GIF of the demo it served on
2026-12-07 had the same SHA-256 as the file in the repository, so the missing loop extension
reaches the reader. The still and the last frame of the animation differ only in palette
rounding, on the edges of the letters: by at most 12 of 255 in any channel.
