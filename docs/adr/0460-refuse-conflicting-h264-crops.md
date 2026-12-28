---
status: accepted
date: 2026-12-20
decision-makers: [implementing coding agent]
consulted: []
informed: [martinfrancois, maintainers]
---

# Refuse conflicting H.264 crops

## Context and Problem Statement

The first sequence in [issue 823](https://github.com/martinfrancois/seizurecheck/issues/823)
hides the right half of the picture. The next sequence replaces the sequence parameter
set (SPS) under the same number and removes the crop. A slice uses the old picture
parameter set (PPS). FFmpeg keeps the crop it read with the PPS. OpenH264 shows the
whole picture, including the flashing half. Which pictures can a verdict cover?

## Decision Drivers

* A viewer can see a flash that none of the frames from FFmpeg contains.
* An encoder can repeat a header or send one that no slice uses.
* Frame numbering must still follow the decoder. See [ADR 0258](0258-h264-picture-sets-retain-their-sequence-description.md).

## Considered Options

* Refuse conflicting H.264 crops
* Accept the crop that FFmpeg uses
* Refuse every replacement of a sequence set

## Decision Outcome

Chosen option: "Refuse conflicting H.264 crops", because a slice that selects two
different visible rectangles across readers gives no single picture to measure.

Keep the SPS number beside the description stored with each PPS. When a slice selects
that PPS, compare its visible rectangle with the one the current SPS under that number
describes. Compare all four edges in luma samples, including the origin. If both
rectangles are known and differ, stop before sending the packet to FFmpeg. Keep the
bound description for frame numbers. A new PPS binds the current SPS as before.

### Consequences

* Good, because a crop that conceals a flash can no longer produce a pass in this case.
* Bad, because a file can get no verdict even where the intended player agrees with FFmpeg.

### Confirmation

In `crates/seizurecheck-decode/tests/fixtures/media`, compare the dimensions and luma
means for both joins with FFmpeg 8.1.3 and OpenH264 2.6.0. These commands print frame
statistics without playing the flashing pictures.

```sh
for name in old resent; do
  ffmpeg -nostdin -hide_banner -c:v libopenh264 -f h264 -i "h264-crop-$name.h264" \
    -vf showinfo -f null -
  seizurecheck --json - "h264-crop-$name.h264"
done
```

OpenH264 shows 20 pictures at 64 by 96, then 20 at 128 by 96 in each file. Before
this change the command passed the first file under every rule set and refused the
second at picture 21. The first now exits 2 with no verdict. The second did too until
[ADR 0563](0563-pictures-of-another-size-are-enlarged-to-the-largest-picture-of-the-video.md)
gave a video whose picture size changes a verdict, and it now fails every rule set. The
uncropped control fails ITU-R. The decoder tests also move a crop without changing its width.

## Pros and Cons of the Options

### Refuse conflicting H.264 crops

Compare the bound and current rectangles only when a slice selects the picture set.

* Good, because a repeated set with the same rectangle can still be used.
* Bad, because the reader must retain both the sequence number and the bound rectangle.

### Accept the crop that FFmpeg uses

Measure every frame with the crop that FFmpeg applies.

* Good, because this follows the decoder used for analysis.
* Bad, because the entire flashing area can be outside that crop.

### Refuse every replacement of a sequence set

Stop when a new description arrives under a number already in use.

* Good, because the reader could decide as soon as it reads the header.
* Bad, because a replacement may never affect a picture.

## More Information

[ITU-T H.264 (08/2024)](https://www.itu.int/rec/T-REC-H.264-202408-I/en),
clauses 7.4.1.2.1 and 7.4.2.1.1, describes parameter set activation and crop units.
The refusal addresses the difference observed between decoders. It makes no claim
about which files a player must accept.
