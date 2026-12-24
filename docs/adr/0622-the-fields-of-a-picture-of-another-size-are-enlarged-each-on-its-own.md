---
status: accepted
date: 2026-12-24
decision-makers: ["implementing coding agent, under martinfrancois's autonomy rule of 2026-11-13"]
consulted: []
informed: [martinfrancois, Future maintainers and coding agents working on this repository]
---

# The fields of a picture of another size are enlarged each on its own

## Context and Problem Statement

A recording of a television channel goes from 576i to 1080i where the programme changes. The picture gets
larger, and usually the colours change too. seizurecheck gave no verdict to interlaced video that does so
([issue 941](https://github.com/martinfrancois/seizurecheck/issues/941)), because each picture holds two fields
of two moments in alternate rows. A row of the smaller picture that is repeated in the frame lands on a
row of the other field, so a field taken out of the enlarged frame would show both moments. How do the pictures
of such a video get the size and the colours of the others?

An interlaced file is measured twice, as frames and as fields
([ADR 0364](0364-an-interlaced-file-is-measured-as-frames-and-as-fields.md)). This decision narrows ADR 0264,
ADR 0563, ADR 0613 and ADR 0614.

## Decision Drivers

* A flash or a pattern that one part of the file fails for on its own also fails the whole file, in the frames
  and in the fields.
* A flash that spans the change counts.
* No row of a field shows the light of the other field.

## Considered Options

* Enlarge the woven frame for the frames, and each field after it is taken out for the fields
* Enlarge the two fields inside the woven frame, each into its own rows, for both
* Measure the frames only
* Give no verdict

## Decision Outcome

Chosen option: "Enlarge the woven frame for the frames, and each field after it is taken out for the fields",
because each of the two measurements then sees a part exactly as it sees that part alone, and enlarged.

* The frames show the woven picture as decoded. It is enlarged like a progressive one, by whole rows and columns
  ([ADR 0563](0563-pictures-of-another-size-are-enlarged-to-the-largest-picture-of-the-video.md)). A repeated row
  still holds the light of one moment. Each row keeps its share of the picture, and stripes keep their width.
* For the fields, the model of
  [ADR 0264](0264-interlaced-presentation-is-an-explicit-spatial-bob-assumption.md) first makes two full
  pictures from the stored one. Each of them holds one field and has a chroma value for each pixel of 4:2:0
  video. Only then are they converted to the colours of the frames, enlarged and put in black.
* The fields are read as often as the frames: once in each colour description
  ([ADR 0614](0614-a-video-whose-colour-tags-change-is-measured-once-in-each-description.md)) and, where the shape
  changes, once for each way in which a picture of another shape stands in the frame
  ([ADR 0613](0613-a-video-whose-shape-changes-is-measured-in-frames-of-the-shape-of-the-screen.md)). All readings
  have to find the same fields and the same changes, or there is no verdict.
* A caller of the library that takes an enlarged or a converted picture from the decoder gets no known field for
  its rows, and the field model refuses it. The decoder's own field iterator does the steps in the right order.
* The field model goes on where the size, the shape or the colours change. It still stops where the field order
  changes, and so where interlaced pictures turn into progressive ones or back. The frames are measured to the
  end, what the fields found before stays in the verdict, and the report says when and why they ended. A change
  of the order can put two fields of one parity after each other or leave a gap, and the model has no rule for
  that. Where a progressive picture follows, the report names that as the reason.
* A file whose first picture is progressive has its frames measured only, as before.

Deciding step of the [four-step procedure](0015-four-step-procedure-for-interpretations.md): the stricter
reading, as no standard speaks of it.

### Consequences

* Good, because recordings that go from 576i to 1080i get a verdict, for their fields too.
* Bad, because a file that changes its colours and its shape has its frames and its fields each read twice for
  every colour description.
* Bad, because the fields after a change to progressive pictures and back are not measured.
* Neutral, because the analysis versions stay: every file this changes had no verdict.

### Confirmation

`the_fields_of_a_picture_of_another_size_are_enlarged_each_on_its_own` in
`crates/seizurecheck-decode/tests/decode/presentation.rs` reads fields of one colour each, from pictures that grow,
shrink and change their colours, and finds no pixel of the other field. Other tests there check the time of a change
of the colours and of a gap at 29.97 pictures a second, a change of the field order and one to progressive pictures.
In `crates/seizurecheck-cli/tests/findings.rs`,
`a_flash_between_the_fields_counts_across_a_change_of_the_size_and_the_colours` joins two parts that each pass,
`an_interlaced_part_gets_the_verdicts_it_has_on_its_own` joins a part with larger pictures, other colours and
another shape, and `a_change_from_interlaced_to_progressive_pictures_ends_the_measurement_of_the_fields` checks what
the report says of such a change.

## Pros and Cons of the Options

### Enlarge the woven frame for the frames, and each field after it is taken out for the fields

Both measurements start from the stored picture, and each enlarges what it measures.

* Good, because the steps for progressive pictures are used as they are, after the fields are apart.
* Bad, because a picture that is enlarged for the frames cannot be used for the fields.

### Enlarge the two fields inside the woven frame, each into its own rows, for both

Repeated rows of the upper field fill even rows of the frame, those of the lower field odd ones.

* Good, because one frame serves both measurements.
* Bad, because still stripes of the woven picture get torn: stripes one row high stay one row high
  while the picture grows, and thicker ones get jagged edges. A pattern that the part fails for on its own could
  pass.

### Measure the frames only

The report would say that the fields were not measured from the change on.

* Good, because it is a small change.
* Bad, because a strobe between the fields after the change is missed.

### Give no verdict

The file is refused, as before.

* Good, because nothing is enlarged.
* Bad, because recordings that every player shows stay unchecked.
