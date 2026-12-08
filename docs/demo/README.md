# The README's demo

**Do not play `teaser.mp4`.** Half of its picture changes between black and white 12.5 times a
second, and then a red square changes between red and black as fast: it is made to fail every
rule set. `intro.mp4` is the clip that passes: the same picture, changing once a second.

The README shows the terminal only, never the clips, and `record.sh` fails unless each animated
GIF of the two recordings passes every rule set. The README's Get started checks `intro.mp4`. `clips.sh` writes both clips from the smoke test's
picture with `cargo xtask demo-clips` and encodes them as H.264 in MP4;
`crates/seizurecheck-cli/tests/readme.rs` checks that `intro.mp4` still passes every rule set and
that `teaser.mp4` still fails each one with the same kinds of failure as the animated PNG it was
encoded from.

The README shows two recordings: `pass`, in which `seizurecheck intro.mp4` passes, and `fail`, in
which `seizurecheck teaser.mp4` fails. `session.sh DIR CLIP CODE` is the terminal session of one clip.
`record.sh` records each with asciinema into `NAME.cast`, writes its text to `NAME.txt`, and draws
it with agg as `NAME-light.gif` and `NAME-dark.gif`, which play once and stop on their last frame,
with a still of that frame for each. [The README](../agents/readme.md#the-demo) says how to record
them again and how the images are checked. The sessions run on copies of the two clips in a
scratch directory, which also takes the HTML reports the runs write.

Licence: Apache-2.0, like the rest of seizurecheck, for the recording, the images and the two
clips; the copyright is the one in `NOTICE` at the root. The images show text drawn by agg in
DejaVu Sans Mono, whose licence lets anyone use it freely:
[DejaVu fonts licence](https://dejavu-fonts.github.io/License.html).
