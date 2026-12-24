---
status: accepted
date: 2026-12-20
decision-makers: ["implementing coding agent, on [issue 618](https://github.com/martinfrancois/seizurecheck/issues/618)"]
consulted: []
informed: [martinfrancois, Future maintainers and coding agents working on this repository]
---

# The report names the other field order a container states as not checked

Narrowed by [ADR 0630](0630-one-list-with-ids-names-everything-a-pass-leaves-out.md): the JSON report
names the case in `not_covered`, with the id `other-field-order`.

## Context and Problem Statement

[ADR 0368](0368-the-field-model-reads-the-clock-of-mxf-mp4-and-mov-files.md) measures the fields
of an interlaced MXF, MP4 or MOV file in the order the decoder flags on each picture, and does not
read the order the container states. The two can disagree. FFmpeg's MOV writer stores 9, bottom
field first shown first, in the `fiel` atom of the top-field-first ProRes and MPEG-2 files it
writes, and an MXF descriptor can state a field dominance that differs from its stream. A player
that follows the container shows each pair of fields the other way round, and that changes the
count: with 0 for a dark field and 1 for a lit one, frames `01|00|10` change 4 times between
fields in the measured order and 2 times in the other. Before this record the report said nothing
about it. [Issue 618](https://github.com/martinfrancois/seizurecheck/issues/618) offered two
ways out: measure both orders and fail on either, or name the disagreement in the report. Which
one does seizurecheck do?

## Decision Drivers

* A missed hazard is the worse error, and a reader must not take a pass for more than was measured.
* A file whose container and stream agree, or whose container states no order, keeps its report as
  it was.
* The summary, the JSON report and the HTML report say the same thing.
* The field pass already costs a second decode at twice the frame rate (ADR 0368).

## Considered Options

* Name the other order as not checked
* Measure the fields in both orders

## Decision Outcome

Chosen option: "Name the other order as not checked", because it tells the reader exactly which
playback the verdict does not cover with the means every report already has, the list of what is
not checked. Measuring both orders would need a second field timeline in the failures, the stills
and all three outputs, and a third decode of every such file. Issue 618 accepts either outcome.

How it works:

* The decoder reads the order each MOV, MP4 or MXF track states before
  `avformat_find_stream_info`, because that call can replace it with an order a parser or
  decoder finds in the stream.
  FFmpeg's names put the field shown first second: `TT` and `BT` show the top field first, `BB`
  and `TB` the bottom field first. FFmpeg 9.0.2 takes an MXF order only from a descriptor that
  gives the lines where the two fields start, its video line map, and the field dominance.
  FFmpeg's MXF writer gives a line map only for the picture heights of television, such as 576
  and 1080 rows, so its MXF files of other heights state no order and get no item.
* When the fields were measured and the selected track states the other interlaced order, the
  command adds one item to `not_checked`, such as "flashes when a player shows the bottom field
  first as the container states (the fields were measured top field first)". The summary and the
  HTML report list the same item.
* A track that states no order, a progressive order or the measured order adds nothing. A file
  whose fields were not measured gets no item, because its report already names flashes between
  the fields as not checked.
* The verdicts do not change, so no analysis version moves.

This narrows ADR 0368, which did not use the container's field order at all. The fields are still
measured in the decoder's order.

### Consequences

* Good, because a reader of a ProRes or MPEG-2 MOV file that FFmpeg wrote learns that a player
  following its `fiel` atom shows the fields the other way round, and that the verdict does not
  cover that.
* Good, because files whose orders agree keep their reports byte for byte.
* Bad, because a flash that only the container's order shows can still pass. The reader has to
  find out which order their player follows.
* Neutral, because `docs/what-a-pass-does-not-cover.md` gets one row for each order, as every
  other item of `not_checked` has.

### Confirmation

`the_reports_name_the_other_field_order_only_when_the_container_disagrees` in
`crates/seizurecheck-cli/tests/cli.rs` runs both ProRes fixtures, a copy of an MXF fixture given
a line map and the other field dominance, and copies whose container agrees or states no order.
`the_page_of_what_a_pass_does_not_cover_has_a_row_for_everything_a_report_names_as_not_checked`
in `crates/seizurecheck-core/tests/rule_set.rs` ties both items to their rows.

## Pros and Cons of the Options

### Name the other order as not checked

Compare the order the selected track states with the order the fields were measured in, and when
they differ, name flashes in the other order as not checked in the summary, the JSON report and
the HTML report.

* Good, because the existing list of what is not checked carries it, with no new field in the
  JSON schema.
* Good, because no file takes longer to check.
* Bad, because the other order stays unmeasured.

### Measure the fields in both orders

Run the field pass a second time with each pair of fields swapped, and fail a rule set when
either order fails.

* Good, because a flash that only one order shows fails.
* Bad, because each failure, each still and each count would need to say which order found it,
  which changes the JSON schema and the HTML report.
* Bad, because every file with a disagreement, which is every interlaced ProRes or MPEG-2 MOV file
  FFmpeg writes, takes a third decode; the 6 s 1080i25 strobe in ADR 0368 took 42.3 s with one
  field pass.

## More Information

ADR 0368 has the FFmpeg evidence: its MOV writer stores `AV_FIELD_TB` for a frame flagged top
field first, and [Trac ticket 8991](https://trac.ffmpeg.org/ticket/8991) about it is open. Look at
this record again if a user reports a flash that only the container's order shows, or if the field
pass becomes cheap enough to run twice.
