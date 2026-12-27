# field-presentation Specification

## Purpose
Define the opt-in same-field reconstruction, exact source timing and sample identities used
by analysis, reports and still replay.

## Requirements

### Requirement: Explicit same-field presentation

The library SHALL provide one `spatial-bob-repeat` presentation adapter, as the
interpretation recorded in ADR0264. Stored pictures SHALL stay the library's default.
The adapter SHALL preserve full width, full height, colour values and sample aspect ratio.
It SHALL retain every selected field row and fill missing rows by repeating the preceding
row of that field, using the following row only at the top boundary. It MUST NOT blend fields or claim to recover an unknown display.

#### Scenario: A top-first field-rate flash

- **GIVEN** 25 top-first pictures at 25 pictures per second, each with a white top field and
  black bottom field in a 40% patch, and exact source durations
- **WHEN** the caller selects spatial-bob-repeat
- **THEN** the adapter emits 50 full-height progressive samples at exact 1/50-second intervals
- **AND** luminance-flash analysis fails for that declared presentation

#### Scenario: Bottom-first order

- **GIVEN** the same samples declared bottom-first
- **WHEN** the caller selects spatial-bob-repeat
- **THEN** each source picture emits the black field before the white field

#### Scenario: Progressive pictures

- **GIVEN** progressive pictures with the required source metadata
- **WHEN** the caller selects spatial-bob-repeat
- **THEN** each picture is emitted once with unchanged pixels and timestamp

### Requirement: Timing and source identity remain explicit

Every prepared sample SHALL name its source picture and field and retain an exact interval.
Every source picture SHALL carry actual per-picture field flags, repeated-field metadata,
original timing values and timing provenance. A guessed frame rate, an unexplained decoded
duration, or the last observed timestamp gap MUST NOT establish the last picture's duration.

#### Scenario: Missing final duration provenance

- **GIVEN** pictures with strictly increasing timestamps but no independently established duration
  of one picture
- **WHEN** the command measures the fields
- **THEN** the model refuses that picture
- **AND** when it is the first picture, the frames as decoded give the verdict alone
- **AND** when it comes later, the fields before it keep what they found and the report says
  where they stopped

#### Scenario: Unsupported source state

- **GIVEN** repeated fields, changed field order, mixed progressive/interlaced pictures, a timing
  gap or repair, uncertain crop parity, or chroma whose field assignment is not established
- **WHEN** explicit field presentation is requested
- **THEN** preparation reports the unsupported condition without treating it as damaged video

### Requirement: Fields of pictures of another size or other colours

The field presentation SHALL separate the fields of a picture as it is stored, and only then convert them to the
colours of the frames and enlarge them. The size, the shape and the colours may change from one picture to the next.
The bit depth, the field order and the duration SHALL stay the same.
The record is ADR 0622 (`docs/adr/0622-the-fields-of-a-picture-of-another-size-are-enlarged-each-on-its-own.md`).

#### Scenario: Pictures that grow

- **WHEN** interlaced pictures of 64 by 64 pixels whose fields have one colour each come before ones of 96 by 96
- **THEN** each field fills a frame of 96 by 96 pixels with its own colour

#### Scenario: Pictures that grow and change their colours

- **WHEN** the larger pictures are stored in BT.709 and the smaller ones in BT.601
- **THEN** each field has one colour, converted once to the colours of the frames

#### Scenario: An enlarged picture

- **WHEN** a caller takes the pictures of such a video from the decoder at the size of the largest one
- **THEN** the smaller ones have no known rows of their fields, and the field model refuses them

### Requirement: Both measurements use the declared presentation

Flash and pattern analysis SHALL consume the prepared sequence exactly once. Reports SHALL
name the model, its reconstruction assumption, timing provenance and separate source-picture
and presentation-sample counts. The model MUST NOT claim universal interlace coverage.

#### Scenario: A static comb has alternating fields under repeat bob

- **GIVEN** identical stored pictures with alternating black and white rows
- **WHEN** repeat-bob presentation measures them
- **THEN** the measurements apply to alternating reconstructed fields
- **AND** the report identifies this as a declared reconstruction, not inferred source motion

### Requirement: Source mapping has bounded state

The fixed-order domain SHALL map presentation indices to source pictures and fields using
bounded state rather than retaining an entry per picture.

#### Scenario: A later source picture

- **GIVEN** a fixed top-first sequence with at least 200 emitted samples
- **WHEN** the caller asks for sample 199
- **THEN** the mapping names picture 99, bottom field, without a per-picture mapping table

### Requirement: The model reads the clock of MXF, MP4 and MOV files

The field model SHALL admit MPEG-2, H.264, ProRes and DNxHD video in MXF, MP4 and MOV files
whose container states the time of every picture: one picture per edit unit in MXF, one duration
for every picture in the sample table of MP4 and MOV. The field order SHALL come from the
decoder's flag on each picture. Refer to ADR 0368
(`docs/adr/0368-the-field-model-reads-the-clock-of-mxf-mp4-and-mov-files.md`).

#### Scenario: A strobe sampled at 1080i25 in MXF or MOV

- **GIVEN** 24 full-frame flashes a second sampled at 50 fields a second and woven into 25
  interlaced frames a second, in MXF or MOV
- **WHEN** the command measures the file
- **THEN** ITU-R BT.1702-3 and Ofcom fail on a luminance flash found in the fields

#### Scenario: A sample table with two durations

- **GIVEN** an interlaced MOV file whose sample table gives one picture twice the duration of
  the others
- **WHEN** the field model opens it
- **THEN** it refuses the first picture, because the field model cannot prove the exact time of each
  picture

#### Scenario: A fragmented MP4 file

- **GIVEN** an interlaced H.264 file written in fragments
- **WHEN** the field model opens it
- **THEN** it refuses the first picture, because the field model cannot prove the exact time of each
  picture where seizurecheck reads it

#### Scenario: A MOV file that states the opposite field order

- **GIVEN** a MOV file whose `fiel` atom says bottom field first and whose decoder flags every
  picture top field first
- **WHEN** the field model measures it
- **THEN** it shows the top field of each picture first

### Requirement: Motion JPEG fields come in the order in which they are coded

A Motion JPEG frame that FFmpeg weaves from two fields SHALL count as interlaced. The field model SHALL admit such
frames in AVI, MP4 and MOV files under the timing rules of those containers, and SHALL show the field coded first
before the other. Refer to ADR 0623 (`docs/adr/0623-the-fields-of-motion-jpeg-are-its-pictures-in-order.md`).

#### Scenario: A flash between the fields of Motion JPEG

- **GIVEN** 25 equal Motion JPEG frames whose first coded field is white and whose other field is black in a patch of
  40% of the picture, in AVI or MOV
- **WHEN** the command checks the file under WCAG 2.3.1, with no option
- **THEN** it measures 50 field samples and the rule set fails on a failure found in the fields
- **AND** the JSON report gives `coded_order` as the origin of the field order

#### Scenario: Motion JPEG format B and one picture for both fields

- **GIVEN** the same frames in Motion JPEG format B, or with Avid's codec tag `AVRn` and one picture for both fields
- **WHEN** the command checks the file
- **THEN** the rule set fails on a failure found in the fields too

#### Scenario: The container states the other order for Motion JPEG

- **GIVEN** a MOV track that states that the top field is coded first and the bottom field shown first
- **WHEN** the command checks the file
- **THEN** it measures the top field first
- **AND** "Not checked" names flashes when a player shows the bottom field first

#### Scenario: Motion JPEG fields with the rows of each other

- **GIVEN** a MOV track that states that the bottom field is coded first and shown second, or pictures that FFmpeg turns
  upside down because of a comment in them
- **WHEN** the command checks the file
- **THEN** it measures the frames only and says why the fields were not measured

#### Scenario: One picture a frame

- **GIVEN** a Motion JPEG file whose packets each hold one picture with all the rows of the frame
- **WHEN** it is decoded
- **THEN** its frames are progressive

#### Scenario: Pictures the decoder does not show whole

- **GIVEN** a Motion JPEG file whose packets hold a picture that FFmpeg does not show and that is no smaller preview,
  one field alone in format B, two fields coded as JPEG-LS, a change of the field that comes first, or no picture header
- **WHEN** it is decoded
- **THEN** decoding ends at the first frame with a reason and without a verdict

### Requirement: Uncompressed Avid fields come in the order in which they are stored

A frame of `AVRn` or `AVUI` video that FFmpeg weaves from two fields SHALL count as interlaced. The field model SHALL
admit such frames in AVI, MP4 and MOV files under the timing rules of those containers, and SHALL show the field stored
first before the other. Refer to ADR 0624
(`docs/adr/0624-the-fields-of-uncompressed-avid-video-are-measured-in-the-order-they-are-stored.md`).

#### Scenario: A flash between the fields of uncompressed Avid video

- **GIVEN** 25 equal frames of `AVRn` video in AVI or `AVUI` video in AVI or MOV whose field stored first is
  white and whose other field is black in a patch of 40% of the picture
- **WHEN** the command checks the file under WCAG 2.3.1, with no option
- **THEN** it measures 50 field samples and the rule set fails on a failure found in the fields
- **AND** the JSON report gives `coded_order` as the origin of the field order

#### Scenario: The rows of the field stored first

- **GIVEN** `AVRn` video whose configuration names the bottom field with 1, or `AVUI` video of 486 rows
- **WHEN** it is decoded
- **THEN** its frames are bottom field first

#### Scenario: An uncompressed Avid track that states another order

- **GIVEN** a MOV track of `AVUI` video of 576 rows that states that the bottom field is shown first, and either of the
  two as the field coded first
- **WHEN** the command checks the file
- **THEN** it measures the top field first
- **AND** "Not checked" names flashes when a player shows the bottom field first

#### Scenario: Uncompressed Avid fields with the rows of each other

- **GIVEN** a MOV track of `AVUI` video of 576 rows that states that the bottom field is coded first and shown second
- **WHEN** the command checks the file
- **THEN** it measures the frames only and says why the fields were not measured

#### Scenario: Whole pictures

- **GIVEN** `AVUI` video whose atom `APRG` has the value 1
- **WHEN** it is decoded
- **THEN** its frames are progressive

#### Scenario: Two fields with an odd number of rows

- **GIVEN** `AVRn` or `AVUI` video that stores two fields and has an odd number of rows
- **WHEN** it is decoded
- **THEN** decoding ends at the first frame with a reason and without a verdict

### Requirement: A picture that says it holds two fields is interlaced

Where the decoding library does not mark a frame of two fields, the picture SHALL decide: in Apple
Intermediate Codec, SpeedHQ, MagicYUV, and in Canopus video by the part `FIEL` of the tag `INFO`. The field
model SHALL admit Canopus HQ, HQA and HQX in AVI, MXF, MP4 and MOV under the timing rules of those containers, in
the stated order. For the others only the frames SHALL be measured. A report SHALL state no field order that
the file does not state (ADR 0626).

#### Scenario: A flash between the fields of Canopus HQ

- **GIVEN** 25 equal frames of Canopus HQ in AVI, MXF or MOV whose top rows are light and whose bottom rows are dark, and
  whose pictures state either field as the first
- **WHEN** the command checks the file under WCAG 2.3.1, with no option
- **THEN** it measures 50 field samples, the stated field first, and the rule set fails on a failure found in the fields

#### Scenario: Two fields without a stated order

- **GIVEN** an Apple Intermediate Codec, SpeedHQ or MagicYUV file whose pictures hold two fields and whose container
  states no field order
- **WHEN** the command checks the file
- **THEN** the scan is `interlaced` in the JSON report and "interlaced, field order not stated" in the summary
- **AND** "Not checked" names flashes between the two fields and says that the fields were not measured

#### Scenario: The container states the order

- **GIVEN** an Apple Intermediate Codec picture that holds two fields, in a MOV track that states the top field first
- **WHEN** the command checks the file
- **THEN** the scan is `top_field_first` and the fields are not measured

#### Scenario: Pictures that say they are whole

- **GIVEN** Apple Intermediate Codec or Canopus HQ video whose pictures say that they are whole
- **WHEN** it is decoded
- **THEN** its frames are progressive

### Requirement: The frame rate of an MXF track

Where the decoding library gives no average frame rate for an MXF track, the field model SHALL take the sample rate
that every picture descriptor of a final header states, and compare it with the edit rate of the track. Without
either, it SHALL refuse the file. Refer to ADR 0628
(`docs/adr/0628-the-descriptor-of-an-mxf-track-states-its-frame-rate-where-ffmpeg-gives-none.md`).

#### Scenario: ProRes in MXF

- **GIVEN** 25 equal frames of ProRes in MXF whose fields flash between them, for which the library gives no average
- **WHEN** the command checks the file under WCAG 2.3.1, with no option
- **THEN** it measures 50 field samples, and the rule set fails on a failure found in the fields

#### Scenario: Descriptors that state two rates

- **GIVEN** an MXF file without an average frame rate whose picture descriptors state 25 and 50 pictures a second
- **WHEN** the field model opens it
- **THEN** it refuses the first picture, because the header gives no single, final frame rate

#### Scenario: A header that is not final

- **GIVEN** interlaced ProRes in an MXF file whose header partition is marked as open and states 25 pictures a second
- **WHEN** the command checks the file
- **THEN** "Not checked" says that the header gives no single, final frame rate

#### Scenario: Another rate than the edit rate

- **GIVEN** interlaced ProRes in an MXF file whose descriptor states 50 pictures a second and whose edit rate is 25
- **WHEN** the command checks the file
- **THEN** "Not checked" says that the track does not have one picture per edit unit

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

### Requirement: A refusal names its condition

When the field model refuses a picture, it SHALL name the condition the file does not meet,
one of: a format whose field timing seizurecheck reads, the exact time of each picture, a top
row that is the top row stored, and a stated field order, and say what in the file showed it.

#### Scenario: A codec whose fields the model does not read

- **GIVEN** interlaced MPEG-4 Part 2 video in a MOV file
- **WHEN** the field model opens it
- **THEN** it refuses the first picture, because seizurecheck does not read the field timing of
  this file, and names the formats it reads

### Requirement: The field model checks H.264 picture times in an MPEG transport stream

For interlaced H.264 frame pictures in an MPEG transport stream, the field model SHALL
use the presentation time in each picture's packetised elementary stream header and
the interval of two clock ticks from its active sequence parameter set. Each picture
SHALL have its own stated time. In display order those times SHALL be one whole
picture interval apart. Refer to ADR 0425.

#### Scenario: A strobe in an H.264 broadcast recording

- **GIVEN** 24 flashes a second sampled at 50 fields a second and woven into 25 H.264
  frames a second with matching times in an MPEG transport stream
- **WHEN** the command checks the file
- **THEN** ITU-R BT.1702-3 and Ofcom fail on a luminance flash found in the fields

#### Scenario: The stream sends pictures out of display order

- **GIVEN** interlaced H.264 frame pictures with B pictures and a time on each picture
- **WHEN** the field model measures the file
- **THEN** each picture contributes two samples in display order at half the stated interval

#### Scenario: The stream omits a picture time

- **GIVEN** an H.264 transport stream with a missing presentation time
- **WHEN** the command checks the file
- **THEN** the field measurement stops and reports the missing time
- **AND** the command measures the frames to the end and keeps any earlier field failure

#### Scenario: The parser fills a missing time from a picture timing message

- **GIVEN** ten pictures at 25 Hz with the sixth PES time missing and a picture timing
  message from which FFmpeg reconstructs that time
- **WHEN** the model prepares the file
- **THEN** it keeps the first ten fields and stops at the sixth picture
- **AND** the frame check reads all ten pictures

#### Scenario: The stated interval disagrees with the pictures

- **GIVEN** an H.264 transport stream whose consecutive picture times disagree with
  the interval in the active sequence parameter set
- **WHEN** the field model encounters the disagreement
- **THEN** the report explains that the fields lack exact timing
- **AND** the frames still contribute their verdict

#### Scenario: A later picture repeats a time the decoder still holds

- **GIVEN** an H.264 transport stream whose sixth packet states the time of a P picture
  that the decoder has not yet shown, after a flash shown before both
- **WHEN** the command checks ITU-R BT.1702-3 and Ofcom with 1 or 20 threads
- **THEN** the field measurement stops at the first picture with the repeated time in
  display order and names the repeated time
- **AND** both rule sets fail on the earlier flash in the fields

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

### Requirement: The JSON report names where the field order comes from

When the field model measures a file, the JSON report SHALL give the origin of the field order: the decoder where it
flags the order, the header of the picture where the decoder flags none and the header states it, and the order of
coding otherwise. Refer to ADR 0626
(`docs/adr/0626-a-picture-that-says-it-holds-two-fields-is-interlaced.md`).

#### Scenario: The decoder flags the order

- **GIVEN** interlaced MPEG-2 video, whose decoder flags each frame as bottom field first
- **WHEN** the command checks the file
- **THEN** the JSON report gives `decoder_output` as the origin of the field order

#### Scenario: The header of each picture states the order

- **GIVEN** Canopus HQ video whose pictures state which field is shown first
- **WHEN** the command checks the file
- **THEN** the JSON report gives `picture_header` as the origin of the field order
