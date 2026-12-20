## ADDED Requirements

### Requirement: MPEG-2 pictures in a program stream can share a timed packet

For interlaced MPEG-2 frame pictures in a program stream the field model SHALL start its
clock at the first picture's PES presentation time and advance it in display order by the
sequence header's frame period, also across a shared packet. A later recorded time SHALL
agree with the clock. A missing first time, a conflicting time or an unsupported picture
SHALL stop the field pass at its place in display order, keeping the frame measurement and
the fields shown before it.

#### Scenario: A packet contains reordered pictures

- **GIVEN** 25 frame pictures in a packet with one presentation time, B pictures and
  a sequence rate of 25 pictures a second
- **WHEN** the field model prepares the pictures
- **THEN** it emits 50 fields in display order at intervals of 1/50 s
- **AND** the last field ends one second after the recorded start

#### Scenario: A packet begins without a presentation time for the first picture

- **WHEN** the first picture of the program stream has no PES time
- **THEN** the frame check continues and the field pass names the missing start time

#### Scenario: Two clocks disagree

- **WHEN** a later PES presentation time does not match the sequence period in display order
- **THEN** the fields already measured keep their results and the report names the discrepancy

#### Scenario: A reference picture with a wrong time arrives before earlier pictures are shown

- **GIVEN** a P picture whose PES time is one tick off, stored before the B picture that
  holds a flash and is shown before it
- **WHEN** the command checks WCAG 2.3.1 with 1 or 20 threads
- **THEN** the field pass stops at the P picture's display time and names the discrepancy
- **AND** the flash in the fields of the earlier B picture fails

#### Scenario: A reference picture claims the place of the picture the decoder holds

- **GIVEN** P6 stating the temporal reference of P3, while the decoder still holds P3 and
  its flash
- **WHEN** the command checks WCAG 2.3.1
- **THEN** the field pass keeps the fields of P3, stops when the next picture is shown and
  names the picture out of display order
- **AND** the flash in P3's fields fails

#### Scenario: A picture sharing a packet has an unreadable header

- **GIVEN** P6 without a PES time of its own declaring a chroma layout the model does not
  read, stored before B4 and B5
- **WHEN** the command checks WCAG 2.3.1
- **THEN** the field pass keeps the fields of B4 and B5, stops at P6's display time and
  names the chroma layout, not a missing time

#### Scenario: A B picture claims the place of a reference picture

- **GIVEN** B1 and P3 with their temporal references swapped
- **WHEN** the command checks WCAG 2.3.1
- **THEN** the field pass keeps the fields of I0 only, stops at 0.04 s, where the decoder
  shows B1, and names the B picture out of display order

#### Scenario: A flash between fields in a program stream

- **GIVEN** a 24 Hz strobe woven from 50 fields a second in a 576i25 program stream
- **WHEN** the command checks ITU-R BT.1702-3 and Ofcom
- **THEN** both fail on a luminance flash in the fields
- **AND** both keep the pattern failures found in the woven frames

### Requirement: A program stream time counts only when its PES header is well formed

The field model SHALL use a PES presentation time of an MPEG program stream only when the
PES header states it with the prefix its flags require and with every marker bit set.
Otherwise it SHALL treat the time as unverified and stop the field pass as for a missing
or conflicting time.

#### Scenario: A PES timestamp has a broken marker bit or prefix

- **WHEN** the first picture's PES time has a cleared marker bit or the prefix of a DTS
- **THEN** the fields are not measured, the frames get their verdict and the summary names
  the video PES header
