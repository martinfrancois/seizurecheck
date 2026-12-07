# The README's demo

`session.sh` is the terminal session the README shows. `record.sh` records it with asciinema into
`demo.cast`, writes its text to `demo.txt`, and draws it with agg as `demo-light.gif` and
`demo-dark.gif`, with a still of the last frame of each. [The README](../agents/readme.md#the-demo)
says how to record it again and how the images are checked.

The two clips the session checks are not stored: `cargo xtask demo-clips DIR` writes them from the
smoke test's picture.

Licence: Apache-2.0, like the rest of seizurecheck; the copyright is the one in `NOTICE` at the
root. The images show text drawn by agg in DejaVu Sans Mono, whose licence lets anyone use it
freely: [DejaVu fonts licence](https://dejavu-fonts.github.io/License.html).
