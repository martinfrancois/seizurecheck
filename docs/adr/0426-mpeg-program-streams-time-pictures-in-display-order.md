---
status: accepted
date: 2026-12-20
decision-makers: [implementing coding agent]
consulted: []
informed: [Future maintainers and coding agents working on this repository]
---

# MPEG program streams time pictures in display order

## Context and Problem Statement

In [issue 614](https://github.com/martinfrancois/seizurecheck/issues/614) the frame
check misses flashes between fields. One packet of an MPEG program stream often
holds several pictures. Only the first picture that begins in the packet has a
presentation time. How does the model time the other pictures?

## Decision Drivers

- The final picture needs a duration even if no later timestamp follows it.
- The decoder displays B pictures before the reference picture that precedes
  them in the file.
- A disagreement between the clocks must leave the frame verdict available.

## Considered Options

- Check the sequence clock against the packet times
- Require one recorded timestamp per picture

## Decision Outcome

Chosen option: "Check the sequence clock against the packet times", because the
sequence and picture headers also give the times of pictures sharing one packet.

The first picture must start its group at temporal reference zero and carry a PES
presentation timestamp. A frame lasts the period of the MPEG-2 sequence, expressed
as a whole number of stream ticks. Each picture's temporal reference counts from
the start of its group and wraps after 1,024 pictures. Each I or P picture releases
the preceding reference picture. Each B picture must take the next place in
display order before the waiting reference picture. The decoder releases the
last reference picture when the stream ends.

FFmpeg reports a file position on the first parsed picture of a new packet. That
picture needs a timestamp. The model reads that timestamp again from the
packet's own PES header and uses it only when the prefix and all three marker
bits are right and the value equals FFmpeg's: FFmpeg's program stream reader
returns a time even when a marker bit is cleared. A PES time belongs to the
first picture that starts in the packet's payload (H.222.0 2.4.3.7), but FFmpeg
gives it to the first frame that starts there. When the payload starts with the
second field picture of a frame FFmpeg read before, the next frame gets that
field's time, or no time when the packet states none. The model reads the
temporal reference of the first picture in the payload and treats a frame with
another temporal reference as sharing the packet, without a time of its own.
Every recorded presentation time must agree with the display position and
period. The model refuses broken links, a change of rate, and a picture
displaced by 16 or more places. The existing checks for frame pictures, row
order, chroma layout and repeated fields still apply, and a picture that shares
a packet is checked against them before its time, so a refusal names the header
that failed.

Only the field pass uses this clock. A disagreement stops it and leaves the
frame pass and the fields already measured available. A reference picture
reaches the decoder before the B pictures shown ahead of it, so the model
records a problem with its time at its place in display order and stops there.
The B pictures and the preceding reference that are shown earlier keep their
fields. Stopping when the bad picture is read would drop them, and a flash in
them would pass. A picture whose headers fail the checks still states its type
and temporal reference, so the model stops at its place in the same way. When
the clock cannot place a picture at all, as with a broken link or a picture out
of display order, it stops where the decoder shows that picture at the earliest:
a B picture at once, and an I or P picture after the reference picture it
releases. When B pictures are missing before a reference picture, the decoder
shows the reference picture it held at the place of the first of them, and the
model stops there. When P6 claims the temporal reference of P3, the field pass keeps
P3's fields and stops at 0.16 s. When B1 claims the place of P3, the decoder
shows B1 at once, so the pass keeps only I0's fields and stops at 0.04 s. This
narrows
[ADR 0264](0264-interlaced-presentation-is-an-explicit-spatial-bob-assumption.md).

### Consequences

- Good, because the model measures flashes between fields in a shared packet.
- Bad, because an edit with a broken link ends the field measurement even when
  the decoder can show the pictures after it.

### Confirmation

Run `cargo test -p seizurecheck-decode --test decode mpeg_ps` and
`cargo test -p seizurecheck-cli --test cli mpeg_ps`. The tests check the last field,
swap two picture numbers, remove the first timestamp, clear a marker bit, change a
timestamp prefix and move the time of a reference picture that arrives before the
flash in the B picture shown ahead of it. They also damage the chroma flag of a
reference picture stored before the B pictures shown ahead of it.

## Pros and Cons of the Options

### Check the sequence clock against the packet times

Count the pictures in display order and check the result at each stored timestamp.

- Good, because the last field has an exact end time.
- Bad, because a fractional period in stream ticks stops the measurement.

### Require one recorded timestamp per picture

Apply the MPEG-2 transport stream rule to every program stream.

- Good, because a picture with a missing time always stops the field pass.
- Bad, because a single packet of 25 pictures leaves 24 without times.

## More Information

The 25 Hz patch starts at tick 48,600 on a 90 kHz clock. Its first four pictures
in file order are I0, P3, B1 and B2. Their display times are 48,600, 59,400,
52,200 and 55,800. The 50th field ends at tick 138,600.
The real-footage clip `iss-lab-interlaced-sd.mpg` starts at tick 48,003, advances
3,003 ticks per frame and yields 240 fields.
