## ADDED Requirements

### Requirement: The report names the slots of the frame rate that hold no frame

When the decoder reports slots of the frame rate that hold no frame, the JSON report SHALL give
them in `video.empty_frame_slots`, and the summary and the HTML report SHALL say how many there
are, where they are, and that a pass says nothing about them. No verdict SHALL change. Why:
`docs/adr/0206-frame-slots-that-hold-no-frame-are-named-in-the-report.md`.

#### Scenario: A frame missing from a constant rate

- **WHEN** a user checks a file of 25 frames per second that lacks its frame at 200 ms
- **THEN** the verdicts are those of the frames it has, and the summary says that one slot of the
  grid of 25 frames per second holds no frame, at 0:00.20

#### Scenario: Every slot holds a frame

- **WHEN** a user checks a file whose frames fill every slot of its rate
- **THEN** `video.empty_frame_slots` is null and neither report mentions slots
