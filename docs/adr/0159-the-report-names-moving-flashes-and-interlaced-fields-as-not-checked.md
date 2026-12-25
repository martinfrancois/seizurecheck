---
status: accepted
date: 2026-11-15
decision-makers: ["implementing coding agent, under martinfrancois's autonomy rule of 2026-11-13"]
consulted: []
informed: [martinfrancois, Future maintainers and coding agents working on this repository]
---

# The report names moving flashes and interlaced fields as not checked

Narrowed by [ADR 0630](0630-one-list-with-ids-names-everything-a-pass-leaves-out.md): the JSON report
lists the cases in `not_covered`, each with an id, and `not_checked` is gone.

Narrowed by [ADR 0362](0362-the-summary-is-one-aligned-line-per-rule-set-in-the-readers-order.md): the case reads "flashes on an object that moves across the picture",
so that nobody takes it for motion, which counts as flashing.

Narrowed by [ADR 0364](0364-an-interlaced-file-is-measured-as-frames-and-as-fields.md): a report
whose fields the field model measured to the end does not name flashes between the two fields,
and the test of this note runs on `mpeg2-field-pictures-bottom-first.ts`, which the model does not
admit.

Narrowed by [ADR 0463](0463-a-moving-flash-is-warned-of-from-the-lit-area-of-the-frame.md): a video in which a moving object
may flash also draws a warning. The case stays named as not checked in every report.

Narrowed by [ADR 0465](0465-a-flash-that-moves-is-counted-over-the-whole-frame.md): most flashes on an object that
moves fail now, so the case reads "some flashes on an object that moves across the picture".

## Context and Problem Statement

`docs/reading-the-output.md` promised that the summary and both reports name each kind of hazard
seizurecheck does not check yet. The list behind that promise, `NOT_CHECKED_YET` in
`crates/seizurecheck-core/src/analysis.rs`, had been empty since the pattern check, and a test kept it
empty. Two things the analysis does not do were known and named nowhere in a report:

* Motion is not compensated. ITU-R BT.1702-3 Annex 3 lists motion estimation and compensation as
  steps of a measurement and gives no method. seizurecheck compares each pixel with itself from frame
  to frame ([ADR 0045](0045-flash-area-is-the-pixels-that-each-exceed-the-limit.md)), and two
  readings that take motion out of the count were measured and not adopted
  ([ADR 0140](0140-motion-stays-in-the-flash-count.md),
  [ADR 0156](0156-a-shift-test-with-a-return-test-is-not-adopted-either.md)). This works two ways.
  A moving edge counts as a flash, so harmless pans can fail, which
  [issue 72](https://github.com/martinfrancois/seizurecheck/issues/72) notes on the failure. And a
  patch that flashes while it moves fast can pass: no single pixel sees enough of its flashes.
* Interlaced video is not de-interlaced. Annex 3 says to de-interlace first and gives no method.
  The decode-only FFmpeg build has no filters, and its decoders hand out a frame with both fields
  woven into one picture and one timestamp, flagged as interlaced. seizurecheck measures that picture
  as decoded. Each row then shows its own field, and the analysis compares it with the same row of
  the next frame, so it sees each field's changes at the frame rate. A change from one field to
  the other within a frame is never compared in time: a picture whose fields alternate between
  bright and dark at the field rate, such as 50 times a second, gives no transition at all.
  The decoder knows the field order of every frame, and the stream's parameters may state one.

Which hazards does the report name as not checked, and where?

## Decision Drivers

* The docs must promise what the code does, and a pass must not read as covering what seizurecheck
  never measured ([ADR 0007](0007-definite-verdict-per-standard-and-version.md)).
* The list prints after the words "seizurecheck does not check", followed by "so a pass says nothing
  about them". An entry has to be a hazard a pass can miss.
* A note that holds for every file says less than one that holds for this file.
* The report's schema should not change for this ([ADR 0060](0060-json-report-is-a-versioned-contract-with-a-generated-schema.md)).

## Considered Options

* Name moving flashes in every report, and flashes between fields when a frame is interlaced
* One general sentence in the user docs
* Name motion as not compensated in every report
* De-interlace before the analysis
* Refuse interlaced files

## Decision Outcome

Chosen option: "Name moving flashes in every report, and flashes between fields when a frame is
interlaced", because both are hazards a pass can miss, the second applies only to some files, and
the decoder already says which files those are.

* `seizurecheck_core::analysis::not_checked(interlaced)` gives "flashes on a moving object" for every
  video, and adds "flashes between the two fields of an interlaced frame" when `interlaced` is
  true.
* The command passes `interlaced` as true when the first frame is interlaced, the decoder
  counted frames of another field order, or the stream's parameters say its frames are
  interlaced (`crates/seizurecheck-cli/src/decoder.rs`, `has_interlaced_frames`).
* The JSON report lists both in `not_checked`, the summary and the HTML report print them in one
  sentence, and `docs/reading-the-output.md` says what each one means. The field, its type and
  the schema version stay as they are.
* The other side of motion, a failure that motion alone may cause, is not in this list: a fail is
  not weakened by a hazard the analysis misses.
  [Issue 72](https://github.com/martinfrancois/seizurecheck/issues/72) names it on the failure.

### Consequences

* Good, because the promise in the user docs holds, and a report says what its pass does not
  cover.
* Good, because only an interlaced file carries the note about fields.
* Bad, because every report now names moving flashes, also for a video in which nothing moves.
* Bad, because the analysis of interlaced video stays as it was; only the report changes.

### Confirmation

`every_report_names_flashes_on_a_moving_object_as_not_checked` and
`a_report_of_interlaced_frames_also_names_flashes_between_their_fields` in
`crates/seizurecheck-core/tests/flash/analyzer.rs` pin the list.
`a_patch_that_flashes_fails_where_it_stands_still` and
`a_patch_that_flashes_fails_when_it_moves_its_width_in_ten_frames` in
`crates/seizurecheck-core/tests/flash/moving_flashes.rs` hold the measured case. The second one passed
until ADR 0465.
`an_interlaced_file_names_flashes_between_its_fields_as_not_checked` in
`crates/seizurecheck-cli/tests/reports.rs` runs the command on `mpeg2-interlaced-tff.ts`, and
`a_file_has_interlaced_frames_when_a_frame_or_the_stream_s_parameters_say_so` in
`crates/seizurecheck-cli/src/decoder.rs` pins when a file counts as interlaced. Remove an
entry in the change that starts checking it, and supersede this record then.

## Pros and Cons of the Options

### Name moving flashes in every report, and flashes between fields when a frame is interlaced

The core gives the list for a video, and the command tells it whether any frame is interlaced.

* Good, because each entry fits the sentence the report prints.
* Good, because the field note appears where it applies.
* Neutral, because the JSON field already holds a list of strings, so readers of schema 2.1 read
  the entries with no change.

### One general sentence in the user docs

`docs/reading-the-output.md` says that seizurecheck does not follow moving objects or de-interlace,
and the report stays silent.

* Good, because nothing in the code changes.
* Bad, because a reader of a report sees nothing of it, though the docs promise the report
  names it.

### Name motion as not compensated in every report

An entry such as "motion compensation" in the list.

* Good, because it names the step of Annex 3 that seizurecheck leaves out.
* Bad, because the sentence the report prints would say a pass says nothing about it, while the
  better known effect, a moving edge that counts as a flash, makes a fail more likely, not a pass
  wrong.

### De-interlace before the analysis

Split each interlaced frame into its two fields and analyse them at the field rate, the stage the
[analysis model](../architecture/analysis-model.md#open-points-for-measurement-on-real-footage)
keeps for it.

* Good, because it would check flashes between fields.
* Bad, because Annex 3 gives no method, the choice between methods changes verdicts, and it needs
  the measurement of step 2 of the
  [four-step procedure](0015-four-step-procedure-for-interpretations.md) on interlaced footage
  first.

### Refuse interlaced files

Exit with code 2 when a frame is interlaced.

* Good, because no verdict could miss a field flash.
* Bad, because interlaced broadcast recordings would get no verdict at all, though flashes at the
  frame rate and slower are still found.

## More Information

The moving patch of the test covers 300 of 1,000 columns, 30% of the frame, and changes between
white and black every second frame at 30 frames per second, so it flashes more than three times
within 0.77 s. Standing still, it fails ITU-R BT.1702-3, Ofcom and ISO 9241-391. Moving 30
columns a frame, it lies on each pixel for 10 frames, which sees at most six transitions there,
and all three pass.
