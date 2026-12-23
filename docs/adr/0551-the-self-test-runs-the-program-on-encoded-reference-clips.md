---
status: accepted
date: 2026-12-23
decision-makers: [implementing coding agent]
consulted: []
informed: [martinfrancois, Future maintainers and coding agents working on this repository]
---

# The self-test runs the program on encoded reference clips

## Context and Problem Statement

Somebody who installs seizurecheck can't see whether their copy gives the verdicts the project
measured: the reference videos are rendered by the test suite only.
[Issue 597](https://github.com/martinfrancois/seizurecheck/issues/597) asks for
`seizurecheck --self-test`. It proposes to render some of the Trace Center's definitions and a few
patterns in memory, to pass them to the analysis, and to decode one tiny encoded clip besides. What
does the self-test check, and by which path?

## Decision Drivers

* It has to show what a user relies on: the verdicts of this copy, on this machine.
* The expected verdicts come from a reference and never from seizurecheck's own output.
* The program gains little size, no code that only the self-test uses, and no crate.
* A failed self-test must be told from one that could not run.

## Considered Options

* Encoded clips, checked by the program in a second process
* Encoded clips, checked inside the running process
* Render the definitions in memory, and decode one clip
* A download of the reference videos

## Decision Outcome

Chosen option: "Encoded clips, checked by the program in a second process", because every case then
goes the whole way of a user's file, from the decoder to the report and the exit code, and the
program needs neither the renderer nor the definitions.

* The program holds 26 clips, about 211 kB in all: 20 videos of the Trace Center's test media and 6
  tests of seizurecheck's pattern set. Each rule set has a clip that passes and one that fails, and
  most lie next to a limit.
* A case is one clip under one rule set for which its source gives a verdict. There are 72.
* No published list gives verdicts on flashes under NHK/JBA, so that rule set has cases for patterns
  only. WCAG 2.3.1 has cases for the number and the area of luminance flashes only, because Trace's
  lists have no red flash for it. The guide says both.
* H.264 in lossless RGB keeps every value of the rendered frames. Three clips store Y'CbCr with the
  BT.709 matrix, two of them in 4:2:0, so the conversion of the colours is part of the test.
* The exit code is 0 when every case matches, 1 when one does not or a clip is refused, and 3 when
  a clip could not be checked and nothing else went wrong, for example for want of memory or
  because the process crashed. A wrong verdict found before or after counts first. This keeps
  the meaning of code 3 from
  [ADR 0521](0521-a-refused-file-and-an-unfinished-run-have-exit-codes-of-their-own.md).
* `--self-test` takes no other argument, like `--version`
  ([ADR 0106](0106-the-command-takes-one-file-and-options-for-rule-sets-viewing-and-reports.md)), so
  nobody takes its code for the verdict on a file.
* The smoke test of a release runs it on each archive, on the platform the archive is for. The smoke
  test of every check leaves it out, because the tests have run it on that program.

### Consequences

* Good, because a wrong build of the decoder, the analysis or the report shows.
* Good, because the analysis needs no second entrance: the self-test calls the command as it is.
* Bad, because the self-test needs a place for temporary files and the right to start the program.
* Bad, because a clip has to be encoded again when it changes, with a container.
* Bad, because NOTICE has to carry the licence text of Trace's test media. A file of its own in the
  archives would not reach every user: the Homebrew formula installs the files it names.
* Neutral, because the clips cover SDR video in one codec. The guide lists what they leave out.

### Confirmation

In `crates/seizurecheck-cli/src/self_test/tests.rs`,
`the_expected_verdicts_are_those_of_the_reference_lists` compares each expected verdict with its
source, and `every_clip_decodes_to_the_rendered_original` each frame with the renderer.
`crates/seizurecheck-cli/tests/self_test.rs` runs the command. `cargo xtask smoke-test --archive`
runs it on a release archive.

## Pros and Cons of the Options

### Encoded clips, checked by the program in a second process

`include_bytes!` puts the clips into the program. The self-test writes each to a temporary folder
and starts its own file with `--json -`.

* Good, because the exit code and the report are tested, not only the analysis.
* Good, because a crash on one clip is an answer and not the end of the self-test.
* Bad, because each clip starts a process.

### Encoded clips, checked inside the running process

The same clips, passed to the functions behind the command.

* Good, because it starts no process.
* Bad, because the check prints its summary and places its reports itself, so it would need a second
  form without them that only the self-test uses.

### Render the definitions in memory, and decode one clip

The proposal of the issue: the generator of the tests becomes part of the program.

* Good, because no clip has to be encoded.
* Bad, because the program would hold the generator, its CSV reader and Trace's masks, code that a
  user's check never runs.
* Bad, because the frames would enter the analysis beside the decoder, so a mistake between the two
  would show in one clip only.

### A download of the reference videos

A release publishes the videos, and the user checks them.

* Good, because the program stays as it is.
* Bad, because it needs a network, and the user has to compare the verdicts by hand.

## More Information

Measured on 2026-12-23 with the archives `cargo xtask dist` builds for x86_64 Linux, with and without
the self-test:

| | Without | With | Added |
| --- | --- | --- | --- |
| Program | 40.57 MB | 40.94 MB | 375 kB (0.9%) |
| Archive | 15.73 MB | 15.87 MB | 140 kB (0.9%) |

Three runs of the self-test took 26 to 30 seconds and about 42 seconds of processor time each, on a
machine that was busy with other work. Ten starts of `--version` took 14 ms with either program in
the fastest of five rounds. The other rounds differed too much to show a difference.

With `LEAST_CHANGE_PERCENT` of the Trace rule set lowered from 10 to 9 on purpose, 71 of 72 cases
gave the expected verdict and the exit code was 1.
