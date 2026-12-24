---
status: accepted
date: 2026-12-20
decision-makers: [implementing coding agent]
consulted: []
informed: [Future maintainers and coding agents working on this repository]
---

# H.264 transport streams need a time for each frame

## Context and Problem Statement

In [issue 613](https://github.com/martinfrancois/seizurecheck/issues/613) a 24 Hz strobe
passes ITU-R BT.1702-3 and Ofcom in a 1080i25 recording. Most frames weave a lit field
with a dark one. Copying the same H.264 stream into MP4 makes both checks fail because
the model measures the fields there. How does a transport stream establish their times?

## Decision Drivers

- The last frame needs its own duration even though no later timestamp follows it.
- B pictures arrive out of display order.
- A missing timestamp must leave the check of woven frames available.

## Considered Options

- Match each picture time to its active sequence
- Use the decoder's estimated rate

## Decision Outcome

Chosen option: "Match each picture time to its active sequence", because it supplies
independent evidence of both the start and the duration of the picture.

The field pass reads each presentation timestamp from the packetised elementary stream
without filling gaps. It keeps the active sequence declaration with that packet until
a decoded picture has the same timestamp. The existing bound of 16 pending pictures
applies. A picture must be a frame, with its first row intact. The decoded raster must
match the visible dimensions after any right or bottom crop. As in MP4, the decoder
supplies the field order and the model checks it on each frame.

FFmpeg's H.264 parser fills a missing presentation time from picture timing
messages when the stream describes the hypothetical reference decoder (HRD).
The field pass therefore reads the packet at the position FFmpeg reports. It
checks the selected video PID, the 33 bits of the presentation time and the
three marker bits. The complete optional PES header must fit in that transport
packet, even when only the decoding time spills into the next packet.
A missing time stays missing even when the parser supplies the expected value.

A frame lasts two ticks of the H.264 video usability information. The model checks that
successive pictures in display order start exactly that far apart. The fixed frame rate
flag alone cannot establish those start times. In the recording below it was zero.
A missing time, a repeated field or a mismatch stops the field pass. The frame pass
keeps its existing clock.

The H.264 field pass uses one decoder thread. With frame threading, the decoder read a
packet without a time while it still held earlier pictures. On the 25 Hz test stream,
five decoder threads delivered only 30 of the 38 fields before that gap. A single
decoder thread delivers all 38. When the frame clock also lacks a duration to estimate
the next time, the field pass reports the missing PES time and keeps the earlier fields.

Even one decoder thread holds pictures for reordering. An untimed picture counts
towards the pending limit while the decoder returns earlier pictures. If FFmpeg
gives a time that the header does not confirm, the model uses it only to match
the packet to its picture. The field pass stops at that picture in display order.
Removing the time from packet 21 of the reordered patch or clearing its last
marker bit leaves 38 fields before the gap.

Every other fault of an H.264 picture waits for display order in the same way: a
PES time that another waiting picture already states, and a picture whose packet
does not describe one frame with a sequence clock, as after a splice into a
stream without video usability information. Stopping when such a packet is sent
would drop the pictures the decoder still holds, and a flash shown in them would
pass. When the sixth packet of the reordered patch repeats the time of the P
picture the decoder holds, the field pass keeps the fields up to 0.16 s and the
flash at 0.14 s fails.

The frame pass lets FFmpeg correct a 33-bit timestamp wrap. The field pass reads
the stored values and stops when they go backwards in display order. On the
strobe whose clock wraps from 8589930992 ticks to zero, the frame pass reads all
27 pictures and the field pass keeps the flashes it found in the first 38 fields.

This narrows [ADR 0264](0264-interlaced-presentation-is-an-explicit-spatial-bob-assumption.md).
[ADR 0368](0368-the-field-model-reads-the-clock-of-mxf-mp4-and-mov-files.md) still governs
the sample table in MP4 and MOV and the edit rate in MXF.

### Consequences

- Good, because a strobe hidden by weaving the fields now contributes to the verdict.
- Bad, because a stream without a presentation time for every frame still lacks a
  complete field measurement.

### Confirmation

Run `cargo test --locked -p seizurecheck-decode --test decode h264_transport_fields`
and `cargo test --locked -p seizurecheck-cli --test cli h264`. The fixtures include
reordered pictures, missing times and a 30 Hz declaration on pictures timed at 25 Hz.

## Pros and Cons of the Options

### Match each picture time to its active sequence

Use the picture's sequence timing for its duration and its packet timestamp for its
start. The report names this interval origin as `h264_vui`.

- Good, because a missing time stays visible and the last picture has a duration.
- Bad, because the decoder must retain a declaration for every pending picture.

### Use the decoder's estimated rate

Take the frame rate the demuxer reports and divide each frame into two equal fields.

- Good, because this works even when the sequence omits timing information.
- Bad, because a missing timestamp or a varying interval goes undetected.

## More Information

A six-second 1080i25 strobe encoded with FFmpeg 7.1.1 and libx264 had 150 pictures,
including 108 B pictures. A stream copy into MP4 gave identical decoded frame hashes.
The first five presentation times in packet order were 133200, 147600, 140400,
136800 and 144000 on the 90 kHz clock. In display order all steps were 3600 ticks.
The sequence gave one tick per 1/50 second, consistent with 25 frames a second.
The bottom crop removed eight of the 1088 coded rows.
