---
status: accepted
date: 2026-12-24
decision-makers: ["implementing coding agent, under martinfrancois's autonomy rule of 2026-11-13"]
consulted: []
informed: [martinfrancois, Future maintainers and coding agents working on this repository]
---

# Pictures of another size are enlarged to the largest picture of the video

## Context and Problem Statement

The picture size of a video can change partway. A recording of a live stream changes size where the player
switched the quality. A browser that records a window writes the new size when the window is resized.
Players show such a file without trouble, and seizurecheck gave it no verdict
([issue 475](https://github.com/martinfrancois/seizurecheck/issues/475)). The analysis compares each pixel
with the same pixel of the frames before, so all frames need one size. Which size do the frames get, and
how does a picture of another size get there?

## Decision Drivers

* A flash that spans the change counts.
* A flash or a pattern that one part of the file fails for on its own also fails the whole file. Joining
  the part to other pictures must not hide it.
* The result is the same on every platform.

## Considered Options

* Enlarge every picture to the largest one, and refuse a change of the shape
* Stretch every picture to fill the largest one, whatever its shape
* Fit every picture into the largest one with its shape kept, and black beside it
* Scale every picture to the first one
* Analyse each size on its own and carry the history of each pixel over the change

## Decision Outcome

Chosen option: "Enlarge every picture to the largest one, and refuse a change of the shape", because each
part then keeps its windows and its stripes, and the share of the picture of every area many pixels wide and
high. So a part fails in the whole file as it does on its own, except for a flash in single rows or columns,
which can count with two thirds of its share from 720 to 1080 lines (see the consequences).

* A picture is enlarged by repeating whole columns and rows, each pixel being the stored one under its
  centre, as [ADR 0436](0436-the-picture-is-stretched-to-square-pixels-by-repeating-whole-columns-or-rows.md)
  makes pixels square. No sample is mixed with another, so stripes keep their contrast. A mean of the
  samples would turn stripes one pixel wide into grey when 1280 columns become 1366.
* The sizes count in square pixels, and each stored picture is brought to the size of the largest one in one
  step. A picture of pixels that are not square is not enlarged first and stretched after: rounding twice
  makes neighbouring stripes up to two pixels unequal, and a pattern of fine stripes could pass.
* No picture is shrunk, because that would lose stripes. The largest picture is at least as wide and as
  high as every other. Two pictures of which one is wider and the other higher give no verdict.
* Two pictures have the same shape when their widths over their heights, in square pixels, differ by at most
  1 part in 100. Encoders round a side to a multiple of 2, 8 or 16: 848 by 480 pixels go with 1920 by 1080,
  0.6 % apart. The windows of WCAG and Trace and the width of stripes change by no more than that.
* A picture of another shape gives no verdict. The windows of WCAG and Trace follow from the shape of the
  frame. A block that fails in a picture of 720 by 1280 pixels can pass once that picture is stretched to a
  square one. Fitted into a frame of 1280 by 720 with bars beside it, the picture covers a third of the
  frame, and a flash over half of it stays under the quarter of the frame that the other rule sets allow.
  [Issue 924](https://github.com/martinfrancois/seizurecheck/issues/924) keeps the ways to give such a file a
  verdict.
* The decoder starts at the size of the first picture and reports a larger one as it comes. The command
  then reads on without analysis to find the largest picture, up to the first one after the margin of a
  time range, and starts the analysis again once. It does the same where the first picture is the largest and
  its pixels are not square. A file of one size is read as before.
* A size that changes in interlaced video gives no verdict. The lines of a woven picture belong to two
  moments, and enlarging would mix them. The video counts as interlaced when a picture or the stream says so.
* A pixel format or colour tags that change still give no verdict, because all frames of the analysis
  share one description. Neither does a change of the height that gives a video without full colour tags
  other colours, such as from 480 to 720 lines ([ADR 0042](0042-photometric-model-per-standard-and-content-type.md)).
  On its own, each part would be read in its own colours
  ([issue 917](https://github.com/martinfrancois/seizurecheck/issues/917)).
* A header of a picture that states pixels that are not square gives no verdict where the size changes, as
  ADR 0436 has it for the first picture.
* Another shape, an interlaced picture and such a header give no verdict wherever they are, also before the
  size changes. A file must not get a verdict only because its parts come in another order.
* MPEG-1 and MPEG-2 video whose size changes is refused at its second sequence header, before a picture is
  decoded
  ([ADR 0185](0185-every-mpeg-sequence-end-code-is-checked-and-a-sequence-header-keeps-its-values.md)).

The report lists an interpretation that says how many frames were enlarged, when, and to which size. Another
one names the first pixel shape that was not square, as for a file of one size.

Deciding step of the [four-step procedure](0015-four-step-procedure-for-interpretations.md): the stricter
reading, as no standard speaks of it.

### Consequences

* Good, because recorded live streams get a verdict.
* Bad, because the browser recording of a resized window still gets none.
* Bad, because a file whose size grows is read up to three times.
* Bad, because repeated rows and columns weigh more than the others. From 720 to 1080 lines every second row
  is shown twice, so a flash in the other rows alone covers a third of the area it is spread over, and not
  half. One that covers up to 37 % of a picture on its own stays under a limit of 25 % then. A flash in
  every second row of the top 60 % of a picture covers 30 % of it on its own, which ITU-R fails, and 20 % in
  the whole file, which passes. ADR 0436 has the same effect for pixels that are not square.
  [Issue 930](https://github.com/martinfrancois/seizurecheck/issues/930) keeps the ways to end it. Refusing
  such factors would refuse the switch between 720 and 1080 lines, the case this record is for.
* Neutral, because the analysis versions stay: every file this changes had no verdict.

### Confirmation

`crates/seizurecheck-decode/tests/decode/sizes.rs` checks the frames, the columns of an enlarged picture,
the size found for the largest one, which frames count as enlarged, and each refusal. A unit test in
`crates/seizurecheck-decode/src/video_file.rs` checks which sizes have the same shape, on both sides of 1 part
in 100. `a_flash_that_spans_a_change_of_the_picture_size_is_counted` in
`crates/seizurecheck-cli/tests/cli.rs` checks a flash that neither part of the file would fail for alone, for
a picture that grows once, grows twice and shrinks.
`fine_stripes_before_a_larger_picture_of_other_pixels_still_fail` in
`crates/seizurecheck-cli/tests/findings.rs` checks fine stripes on their own and before a larger picture whose
pixels are not square.

## Pros and Cons of the Options

### Enlarge every picture to the largest one, and refuse a change of the shape

Each frame has the size of the largest picture, and a smaller picture of the same shape fills it with repeated
columns and rows.

* Good, because each part keeps its windows, its stripes, and its shares of the picture but for those of
  single rows and columns.
* Bad, because the largest size is known only once it comes, and a change of the shape gets no verdict.

### Stretch every picture to fill the largest one, whatever its shape

Each frame has the size of the picture with the most pixels, and every other picture is stretched to it.

* Good, because every change of the size gets a verdict, and the shares of the picture stay.
* Bad, because the windows of WCAG and Trace get another size than on the part alone, so a fail can turn
  into a pass.

### Fit every picture into the largest one with its shape kept, and black beside it

This is what a browser shows in a box of fixed size.

* Good, because shapes stay as they are.
* Bad, because a flash over the whole of a part covers a smaller share of the frame than of the part, and a
  player that resizes its window shows the part whole.

### Scale every picture to the first one

Each frame has the size of the first picture, whatever comes later.

* Good, because the file is read once.
* Bad, because a recorded live stream often starts at a low quality, and the fine stripes of the later
  pictures would be lost at that size.

### Analyse each size on its own and carry the history of each pixel over the change

Each part is measured at the size it was stored with, and what the analysis remembers of each pixel moves to
the new size.

* Good, because no picture is scaled, and each part has its own windows.
* Bad, because the history has to be scaled in its place, in every part of the analysis.
