---
status: accepted
date: 2026-12-20
decision-makers: ["implementing coding agent, under martinfrancois's instruction of 2026-12-20 to pick the conservative option where a question is his to decide and to record it"]
consulted: []
informed: [martinfrancois, Future maintainers and coding agents working on this repository]
---

# A screen recording states the sRGB curve through its transfer tag

## Context and Problem Statement

A browser shows its pictures with the sRGB curve, but a screen recorder usually tags its file as
BT.709 video or leaves the transfer function untagged. seizurecheck then measures the recording
as television video, with a BT.1886 display, as
[ADR 0042](0042-photometric-model-per-standard-and-content-type.md) and
[ADR 0075](0075-colour-tags-are-taken-as-stated-or-refused-by-name.md) say. Black and #5A5A5A in
turn fail WCAG 2.3.1 as a GIF, measured with the sRGB curve, and pass as a BT.709 recording of
the same pictures.
[Issue 411](https://github.com/martinfrancois/seizurecheck/issues/411) asks for a guide to
recording web content and, for a BT.709 capture, either a pointer from the summary to the guide
or an option that states the sRGB curve, with the stated condition in the report. Which of these
should seizurecheck do?

## Decision Drivers

* The transfer tag says how the file's values are shown. seizurecheck takes it as stated or
  refuses it by name (ADR 0075), so a verdict depends on the file and the options, never on a
  guess about where the file came from.
* seizurecheck cannot tell a screen recording from a camera video. Most BT.709 files are
  television or camera video, which BT.1886 describes correctly.
* Issue 411 is a documentation issue of the 0.4.0 milestone. A new option or a new summary line
  changes what the program does and needs martinfrancois's decision on its name and its report
  fields.

## Considered Options

* Retag the recording, as a guide shows
* An option that states the sRGB curve
* A summary pointer to the guide for a BT.709 or untagged file

## Decision Outcome

Chosen option: "Retag the recording, as a guide shows", because it changes nothing in what
seizurecheck does and still gives a recording the sRGB light model: the recording's own tag then
says what the browser did, and the HTML and JSON reports already name the light model.
[Recording what a web page draws](../recording-web-content.md) shows how to confirm that a
recording holds the page's colour values before the tag is changed, and how to change the tag by
stream copy or by a lossless encode.

### Consequences

* Good, because every verdict still follows from the file and the options alone.
* Good, because the guide checks the recording's colours before the tag changes. An option could
  give the sRGB curve to a recording whose colours were already converted wrongly.
* Bad, because a person who records a web page must run FFmpeg once more before the check.
* Bad, because a person who never reads the guide gets the BT.1886 light model for a recording of
  a web page. The light model that the HTML and JSON reports name is the only sign.

### Confirmation

`docs/recording-web-content.md` lists the commands and the light model each test file got. The
help test `help_links_the_guide_to_recording_what_a_web_page_draws` in
`crates/seizurecheck-cli/tests/cli.rs` checks that `--help` links the guide.

## Pros and Cons of the Options

### Retag the recording, as a guide shows

The guide gives FFmpeg commands that set the transfer function to sRGB (code 13) in the stream
and in the container, and the lines of the HTML and JSON reports to check afterwards.

* Good, because the file carries its own description, and every other program that reads it sees
  the same.
* Good, because no option, report field or summary line is added before 1.0.0.
* Bad, because it takes an extra step with another tool.

### An option that states the sRGB curve

An option such as `--transfer srgb` would replace the file's transfer tag for every rule set, and
the report would record that the user stated it.

* Good, because it needs no other tool.
* Bad, because it sets aside a tag that ADR 0075 takes as stated, and seizurecheck could not check
  that the recording's colour values match the page.
* Bad, because its name, its interplay with the other colour tags and its report fields are
  martinfrancois's to decide.

### A summary pointer to the guide for a BT.709 or untagged file

The summary would add a line that points to the guide whenever the light model is BT.1886.

* Good, because it reaches people who never read the guide.
* Bad, because most such files are television or camera video, measured correctly, and the line
  would be noise for them.

## More Information

Measured on 2026-12-20 with FFmpeg 8.1.2 and seizurecheck at analysis version 3: the GIF of
black and #5A5A5A failed WCAG 2.3.1 with the sRGB curve, an H.264 recording of it tagged BT.709
passed with BT.1886, and the same recording retagged by stream copy failed with the sRGB curve.
The guide's last section has the commands. Look at this again if martinfrancois asks for an
option, or if a screen recorder that tags its files sRGB becomes common.
