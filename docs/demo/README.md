# The README's demo

**Do not play `teaser.mp4`.** Half of its picture changes between black and white 12.5 times a
second, and then a red square changes between red and black as fast: it is made to fail every
rule set. `intro.mp4` is the clip that passes: the same picture, changing once a second.

The README shows the terminal only, never the clips, and `record.sh` fails unless each GIF of
the recording passes every rule set. The README's Get started checks `intro.mp4`. `clips.sh` writes both clips from the smoke test's
picture with `cargo xtask demo-clips` and encodes them as H.264 in MP4;
`crates/seizurecheck-cli/tests/readme.rs` checks that `intro.mp4` still passes every rule set and
that `teaser.mp4` still fails each one with the same kinds of failure as the animated PNG it was
encoded from.

`session.sh` is the terminal session the README shows. `record.sh` records it with asciinema into
`demo.cast`, writes its text to `demo.txt`, and draws it with agg as `demo-light.gif` and
`demo-dark.gif`, with a still of the last frame of each. [The README](../agents/readme.md#the-demo)
says how to record it again and how the images are checked. The session runs
`seizurecheck intro.mp4` and `seizurecheck teaser.mp4` on copies of the two clips in a scratch
directory, which also takes the HTML reports the runs write.

Licence: Apache-2.0, like the rest of seizurecheck, for the recording, the images and the two
clips; the copyright is the one in `NOTICE` at the root. The images show text drawn by agg in
DejaVu Sans Mono, whose licence lets anyone use it freely:
[DejaVu fonts licence](https://dejavu-fonts.github.io/License.html).
