## MODIFIED Requirements

### Requirement: MPEG-2 in MXF and MOV passes the header checks of a transport stream

The field model SHALL admit an MPEG-2 picture in MXF or MOV only when the headers of every
picture sent to the decoder so far pass the checks of the transport stream path and state the
container's frame rate. For a frame coded as two field pictures in one packet, the model SHALL
check both pictures for a non-zero pan-scan offset and, in 4:2:0, require each picture's
`chroma_420_type` to match its `progressive_frame` flag. Refer to ADR 0368 and ADR 0414.

#### Scenario: MPEG-2 field pictures in a transport stream, MXF or MOV

- **GIVEN** an MPEG-2 stream of frames coded as two field pictures in a transport stream, MXF or MOV
  whose headers pass the transport stream checks and whose two field pictures are centered
- **WHEN** the field model opens it
- **THEN** it admits the pictures, taking the field order from the parity of the first coded field
  picture, and emits two field samples per source picture (ADR 0414)

#### Scenario: MPEG-2 field pictures with a pan-scan offset on the second field

- **GIVEN** an MPEG-2 frame coded as two field pictures whose first field picture is centered and
  whose second field picture carries a non-zero pan-scan offset in its picture display extension
- **WHEN** the MPEG-2 syntax reader checks the packet
- **THEN** it clears the presentation proof for that frame so the field model refuses it

#### Scenario: Only the second field picture has the wrong 4:2:0 chroma flag

- **GIVEN** a pair of centered MPEG-2 field pictures in 4:2:0 with `chroma_420_type` different
  from `progressive_frame` on the second picture alone
- **WHEN** the MPEG-2 syntax reader checks the packet
- **THEN** it accepts the frame for the stored-picture measurement and clears the presentation
  proof for the field measurement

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

#### Scenario: A program stream of field pictures

- **GIVEN** an MPEG-2 program stream whose frames are coded as two field pictures
- **WHEN** the command checks it
- **THEN** the frames get their verdict, the fields are not measured and the summary names
  field pictures in a program stream as the reason (ADR 0414)

### Requirement: A program stream time counts only when its PES header is well formed

The field model SHALL use a PES presentation time of an MPEG program stream only when the
PES header states it with the prefix its flags require and with every marker bit set.
Otherwise it SHALL treat the time as unverified and stop the field pass as for a missing
or conflicting time. It SHALL give the time only to a picture with the temporal reference
of the first picture that starts in the packet's payload.

#### Scenario: A PES timestamp has a broken marker bit or prefix

- **WHEN** the first picture's PES time has a cleared marker bit or the prefix of a DTS
- **THEN** the fields are not measured, the frames get their verdict and the summary names
  the video PES header

#### Scenario: A PES packet starts with the second field of an earlier frame

- **GIVEN** a PES packet that starts with the second field picture of I4, with or without a
  time, and in which B3 starts after that field
- **WHEN** the field model reads the time FFmpeg gives B3
- **THEN** it takes B3's time from the clock and removes the time from the packet before
  decoding, because the first picture in the packet's payload has another temporal reference
- **AND** B3 keeps its fields and the field pass stops at I4
