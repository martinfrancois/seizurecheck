# decoding Specification

## Purpose
What psecheck reads from a video file or an animated image: which frames, timestamps and colour
description it hands to the analysis, what it reports about the file, how it reads what a file
leaves open, and when it refuses a file instead of analysing it.

## Requirements

### Requirement: Facts of a file

The decoder SHALL open a video file or an animated image by its path and report, before any frame
is taken from it: the container, the codec, the pixel format, which video stream is decoded and
how many the file has, the frame format every frame will have, the time base of the frame
timestamps, and whether the file is an animated image.

#### Scenario: An MP4 file with H.264 video

- **WHEN** an MP4 file with one H.264 stream of 16 by 8 pixels, 8 bits, 4:2:0 and BT.709 tags is
  opened
- **THEN** the container is reported as `mov,mp4,m4a,3gp,3g2,mj2`, the codec as `h264` and the
  pixel format as `yuv420p`
- **AND** the frame format is 16 by 8 pixels at 8 bits, progressive, with the BT.709 colour
  description

#### Scenario: A file that does not exist or is no video

- **WHEN** a missing file, an empty file or a text file is opened
- **THEN** opening fails with an error that names the path

### Requirement: What the file states about itself

The decoder SHALL report the frame rate, the duration, the number of frames, the field order, the
shape of a pixel and the rotation where the file states them, and SHALL report each as absent
where it does not.

#### Scenario: A file that states rate, duration and frame count

- **WHEN** an MP4 file of 9 frames at 25 frames per second is opened
- **THEN** the frame rate is reported as 25, the duration as 0.36 s and the number of frames as 9
- **AND** the pixel shape and the rotation are reported as absent

### Requirement: Frames in presentation order with unchanged code values

The decoder SHALL yield the frames of the stream one at a time, in the order they are shown, as
frames the analysis core accepts. Every frame SHALL have the frame format reported for the file.
The code values SHALL be the ones the decoder produced: no colour conversion, no scaling and no
change of bit depth.

#### Scenario: A lossless file

- **WHEN** a file encoded without loss from a known picture sequence is decoded
- **THEN** every sample of every frame equals the sample of the source

#### Scenario: A stream stored out of presentation order

- **WHEN** an H.264 file with B-frames at 25 frames per second in a time base of 1/12,800 s is
  decoded
- **THEN** the timestamps of the frames are 0, 512, 1,024 and so on, each higher than the one
  before

#### Scenario: The picture size changes inside a stream

- **WHEN** the third picture of a stream is 16 by 8 pixels after two of 64 by 32
- **THEN** two frames are yielded and then an error that says the picture size changes from 64 by
  32 to 16 by 8 at frame 2

#### Scenario: The pixel format changes inside a stream

- **WHEN** a stream of 4:2:0 pictures goes on with 4:2:2 pictures
- **THEN** decoding ends with an error that says the pixel format changes from `yuv420p` to
  `yuv422p`

#### Scenario: The colour tags change inside a stream

- **WHEN** a stream without colour tags goes on with pictures tagged BT.709
- **THEN** decoding ends with an error that says the colour description changes

### Requirement: Pixel formats a frame can hold

The decoder SHALL read every pixel format whose samples are whole numbers of 8 to 16 bits with
the same depth for every component, as R'G'B', as Y'CbCr with 4:4:4, 4:2:2 or 4:2:0 chroma, as
one grey component, or through a palette, in any plane order, packing and byte order. It SHALL
refuse any other pixel format with an error that names the format and the reason.

#### Scenario: Lowest depth

- **WHEN** a file with the pixel format `yuv420p`, 8 bits per component, is decoded
- **THEN** the frames are 4:2:0 Y'CbCr at 8 bits

#### Scenario: Highest depth

- **WHEN** a file with the pixel format `rgb48le`, 16 bits per component, is decoded
- **THEN** the frames are R'G'B' at 16 bits

#### Scenario: Below the lowest depth

- **WHEN** a file with the pixel format `rgb565le`, 5 and 6 bits per component, is opened
- **THEN** opening fails with an error that names `rgb565le`

#### Scenario: Above the highest depth

- **WHEN** a pixel format with 17 bits per component is met
- **THEN** it is refused with an error that names the format

#### Scenario: A chroma layout a frame cannot hold

- **WHEN** a file with the pixel format `yuv411p` is opened
- **THEN** opening fails with an error that names `yuv411p` and the chroma layout as the reason

#### Scenario: Floating-point samples

- **WHEN** a file with the pixel format `gbrpf32le` is opened
- **THEN** opening fails with an error that names `gbrpf32le`

#### Scenario: A grey picture that states the identity matrix

- **WHEN** a grey APNG file, which states the identity matrix as PNG does, is decoded
- **THEN** the frames are R'G'B' with three equal components

#### Scenario: A grey video

- **WHEN** a grey FFV1 file is decoded
- **THEN** the frames are 4:2:0 Y'CbCr with neutral chroma

### Requirement: Stated colour tags

The decoder SHALL take each colour property a file states as stated and mark it as stated. It
SHALL refuse a file that states a value the analysis core has no counterpart for, with an error
that names the property and the value.

#### Scenario: A file that states all four properties

- **WHEN** a file tagged BT.2020 primaries, PQ transfer, BT.2020 non-constant matrix and narrow
  range is opened
- **THEN** the colour description holds those four values and all four are marked as stated

#### Scenario: Primaries without a counterpart

- **WHEN** a file tagged with the Display P3 primaries is opened
- **THEN** opening fails with an error that names the primaries and the tag `smpte432`

#### Scenario: A tag number without a name

- **WHEN** an MPEG-2 stream whose primaries tag is the number 200 is opened
- **THEN** opening fails with an error that names the primaries and the number 200

### Requirement: Missing colour tags

For a colour property the file does not state, the decoder SHALL fill in a value and mark the
property as not stated: Y'CbCr is SDR video in narrow range, with the BT.709 matrix above 576
lines and the BT.601 matrix otherwise, and R'G'B' is sRGB in full range. This is an
interpretation, settled in `docs/adr/0042-photometric-model-per-standard-and-content-type.md` and
`docs/adr/0075-colour-tags-are-taken-as-stated-or-refused-by-name.md`.

#### Scenario: Untagged Y'CbCr of 576 lines

- **WHEN** a Y'CbCr file of 576 lines without colour tags is opened
- **THEN** the colour description is the BT.601 matrix, the 625-line primaries, SDR video and
  narrow range, and none of the four is marked as stated

#### Scenario: Untagged Y'CbCr of 577 lines

- **WHEN** a Y'CbCr file of 577 lines without colour tags is opened
- **THEN** the colour description is the BT.709 matrix and primaries, SDR video and narrow range

#### Scenario: Untagged R'G'B'

- **WHEN** an R'G'B' file without colour tags is opened
- **THEN** the colour description is sRGB primaries and transfer in full range, and the matrix is
  marked as stated

### Requirement: Transparent pixels on a backdrop

The decoder SHALL mix every sample of a picture that has opacity with a backdrop, in code values,
weighted by the opacity and rounded to the nearest whole number, and SHALL count the frames that
had a pixel below full opacity. The backdrop SHALL be white unless the caller asks for black.
This is an interpretation, settled in
`docs/adr/0076-transparent-pictures-are-put-on-a-white-backdrop.md`. A picture whose colours are
already multiplied by the opacity SHALL be refused.

#### Scenario: A fully transparent pixel on the white backdrop

- **WHEN** an 8-bit full-range R'G'B' picture with a fully transparent pixel is decoded
- **THEN** that pixel is 255, 255, 255

#### Scenario: The black backdrop

- **WHEN** the same picture is decoded with the black backdrop
- **THEN** that pixel is 0, 0, 0, and an opaque pixel keeps its colour

#### Scenario: A half-opaque sample

- **WHEN** an 8-bit sample of 100 with an opacity of 128 of 255 is mixed with white
- **THEN** the result is 177

#### Scenario: Narrow range

- **WHEN** an 8-bit narrow-range Y'CbCr picture with a fully transparent pixel is decoded
- **THEN** that pixel is 235, 128, 128 on the white backdrop and 16, 128, 128 on the black one

### Requirement: Timestamps in whole ticks that rise

The decoder SHALL give each frame the timestamp the file stores, as a whole number of ticks of
one time base. A timestamp that is not higher than the one before and gets no place by its
decoding time, or that does not fit the integer type, SHALL end decoding with an error.

#### Scenario: A variable frame rate

- **WHEN** a file with a time base of 1/1,000 s stores the times 0, 40, 120, 160 and 400 ms
- **THEN** the frames have exactly those times

#### Scenario: A time that does not rise

- **WHEN** a frame of a Matroska file has the same time as the frame before it
- **THEN** decoding ends with an error that gives both times

#### Scenario: A gap

- **WHEN** an MP4 file at 25 frames per second stores 28,800 and then 64,800
- **THEN** the frames have exactly those times

### Requirement: Frame times a coarse time base rounded

When a file states a frame rate whose frame duration is at least two ticks of the stream's time
base and not a whole number of them, the decoder SHALL use a finer time base that holds both, and
SHALL move a stored time that is less than one stream tick away from the frame grid onto the
grid, unless the frame before has that grid point. This is an interpretation, settled in
`docs/adr/0077-frame-times-are-exact-also-when-the-container-rounds-them.md`.

#### Scenario: Millisecond time base at 30,000/1,001 frames per second

- **WHEN** a Matroska file with a time base of 1/1,000 s and a frame rate of 30,000/1,001 stores
  the times 0, 33, 67 and 100 ms
- **THEN** the frames have the times 0, 1,001, 2,002 and 3,003 in a time base of 1/30,000 s

#### Scenario: A stored time less than one stream tick from the grid

- **WHEN** such a file stores 34 ms for its second frame, 19 ticks of 1/30,000 s from the grid
- **THEN** the frame has the time 1,001

#### Scenario: Two stored times at one grid point

- **WHEN** such a file stores 33 ms and then 34 ms, both less than 1 ms from the grid point 1,001
- **THEN** the two frames have the times 1,001 and 1,020

#### Scenario: The same stored time twice at one grid point

- **WHEN** such a file stores 33 ms for two frames in a row
- **THEN** decoding ends at the second with an error that gives the time 1,001 twice

#### Scenario: A stored time exactly one stream tick from the grid

- **WHEN** such a file stores 1,000 ms where the grid has 1,001 ms
- **THEN** the frame has the time 30,000, as stored

#### Scenario: A frame duration just above two stream ticks

- **WHEN** the time base is 1/1,000 s and the frame duration is 2.002 ms
- **THEN** the frames get a time base of 1/500,000 s

#### Scenario: A frame duration just below two stream ticks

- **WHEN** the time base is 1/1,000 s and the frame duration is 1.998 ms
- **THEN** the frames keep the time base of 1/1,000 s and their stored times

### Requirement: Frames without a stored time

A frame without a stored time SHALL start where the frame before it ends, and the first frame at
0. The decoder SHALL count such frames. A frame whose time cannot be worked out SHALL end decoding
with an error.

#### Scenario: A stream without timestamps

- **WHEN** a bare H.264 stream of 9 frames at 25 frames per second is decoded
- **THEN** the frames are 1/25 s apart, starting at 0, and 9 estimated timestamps are counted

#### Scenario: A file with timestamps

- **WHEN** an MP4 file that stores a time for every frame is decoded
- **THEN** no estimated timestamp is counted

### Requirement: Animated images repeat

The decoder SHALL treat a GIF, an APNG, an animated WebP or an AVIF sequence with two or more
frames as a loop: after the last frame it SHALL yield the frames again, with timestamps that
continue, and SHALL count the repeated passes. A video file and a file with a single picture
SHALL be yielded once. This is an interpretation, settled in
`docs/adr/0078-animated-images-are-analysed-as-loops.md`.

#### Scenario: Two or more frames

- **WHEN** a GIF, an APNG, an animated WebP and an AVIF sequence of three frames each are decoded
  with a loop tail as long as one pass
- **THEN** each yields six frames, the last three equal to the first three and one pass later

#### Scenario: A single picture

- **WHEN** a GIF with one frame is decoded
- **THEN** one frame is yielded and no repeated pass is counted

#### Scenario: A video file

- **WHEN** an MP4 file of 9 frames is decoded
- **THEN** 9 frames are yielded

### Requirement: The loop tail ends the repetition

The decoder SHALL stop a looping image before the first frame that would start at or after the
end of the first pass plus the loop tail. The loop tail SHALL be 5 seconds unless the caller sets
another.

#### Scenario: A GIF of 0.3 seconds

- **WHEN** a GIF of three frames, each 0.1 s long, is decoded
- **THEN** 53 frames are yielded, the last one at 5.2 s
- **AND** no frame starts at 5.3 s, the end of the first pass plus 5 seconds
- **AND** 17 repeated passes are counted

#### Scenario: A loop tail of one second

- **WHEN** an APNG of three frames, each 0.1 s long, is decoded with a loop tail of 1 s
- **THEN** 13 frames are yielded, the last one at 1.2 s

### Requirement: Damage is an error

The decoder SHALL end with an error, and SHALL never end as if the video were complete, when a
packet or a frame is marked as corrupt, when the index places a frame beyond the end of the file,
when a call into the decoding library fails, or when that library logs an error. The error SHALL
name the frame number at which it surfaced and, when known, the byte offset of the last packet
read, which is the damaged packet or one shortly after it.

#### Scenario: A file cut off before its last frame

- **WHEN** an MP4 file is cut right before the data of its last frame
- **THEN** opening fails with an error that says the index places a frame beyond the end of the
  file, with the file's length

#### Scenario: Damage the library only logs

- **WHEN** one byte inside a frame of an FFV1 file is changed, so that the slice checksum is wrong
- **THEN** decoding ends with an error that quotes the checksum mismatch

#### Scenario: A lost packet

- **WHEN** one 188-byte packet is missing from the middle of an MPEG transport stream
- **THEN** decoding ends with an error that says the packet is marked as corrupt

### Requirement: A frame number an H.264 stream skips

The decoder SHALL follow the frame numbers of an H.264 stream with the parameter sets the
decoding library holds, and SHALL end with an error at a picture, other than an IDR picture,
whose number is neither that of the last frame others depend on nor the next one. It SHALL NOT
report the numbers 0 and 1, a stream that states its frame numbers may have gaps, or a slice
whose parameter sets it does not hold, and SHALL start its count again after such a slice or a
new or changed parameter set.

#### Scenario: A frame missing from an MP4 file

- **WHEN** an MP4 file holds an H.264 stream of 9 frames that each depend on the one before, and
  the fifth was never written
- **THEN** decoding ends with an error that says the stream goes from frame number 3 to 5

#### Scenario: A frame missing from a bare stream

- **WHEN** the same stream is decoded without a container
- **THEN** decoding ends with the same error

#### Scenario: A frame missing between frames nothing depends on

- **WHEN** a stream of 9 frames holds two frames nothing depends on after each frame that others
  depend on, and its third frame that others depend on was never written
- **THEN** decoding ends with an error that says the stream goes from frame number 1 to 3

#### Scenario: A stream that starts without an IDR picture

- **WHEN** an H.264 stream holds the last 5 frames of a longer stream and starts at a key frame
  that is no IDR picture
- **THEN** 5 frames are yielded and no error

#### Scenario: A frame missing from a stream that starts without an IDR picture

- **WHEN** that stream is decoded without its third packet
- **THEN** decoding ends with an error that says the stream goes from frame number 5 to 7

#### Scenario: Parameter sets that change in the middle of a file

- **WHEN** an FLV file of 10 frames states new parameter sets for its second half, with frame
  numbers of four bits where the first half has five
- **THEN** 10 frames are yielded and no error

#### Scenario: A frame missing after the parameter sets changed

- **WHEN** that file is written without the third frame of its second half
- **THEN** decoding ends with an error that says the stream goes from frame number 1 to 3

### Requirement: Damage that leaves no sign

A file that lost frames and is still well formed can give none of the signs above. The decoder
SHALL decode such a file as it is, so a decoding without an error is no proof that the file is
complete. `docs/adr/0080-an-error-in-ffmpegs-log-ends-the-decoding.md` names the cases.

#### Scenario: A bare stream cut at a frame boundary

- **WHEN** a bare H.264 stream of 9 frames, which has no index and states no length, is cut
  right before its last packet
- **THEN** 8 frames are yielded and no error

#### Scenario: A missing frame that nothing depends on

- **WHEN** the stream with two frames nothing depends on after each other frame is written
  without the first of them
- **THEN** 8 frames are yielded and no error

### Requirement: Packets without data

The decoder SHALL leave out a packet of a Theora stream that holds no data and SHALL count it.
Such a packet stands for a repeat of the frame before, which stays on screen until the time of
the next frame. A packet without data in a stream of any other codec has no meaning, and the
decoder SHALL end with an error at it.

#### Scenario: A Theora file that repeats its first frame

- **WHEN** an Ogg file whose second and third packet hold no data is decoded
- **THEN** one frame is yielded and two packets without data are counted

#### Scenario: A raw video file with a packet without data

- **WHEN** a NUT file of raw video stores its third frame with a size of 0
- **THEN** decoding ends with an error that says the container gives a packet without data

### Requirement: Only containers that hold their own video

The decoder SHALL open only local files in the containers of its list, and SHALL refuse a file
that names other files to read, such as a playlist or a concatenation script. The decoder SHALL
give its caller the list.

#### Scenario: A concatenation script

- **WHEN** a text file that lists another video file for playback is opened
- **THEN** opening fails and the other file is not read

#### Scenario: Every container of the list

- **WHEN** a file in each container of the list is decoded
- **THEN** each reports that container and yields all its frames

#### Scenario: A still picture

- **WHEN** a PNG, a JPEG or a WebP file with one picture is decoded
- **THEN** one frame is yielded and the file is not reported as an animated image

### Requirement: One video stream

The decoder SHALL decode one video stream: the one the caller names by its index, or else the one
the decoding library prefers. A picture attached to a file, such as cover art, SHALL never be
decoded as video: when the library prefers one, the first video stream of the file is decoded.

#### Scenario: Two video streams

- **WHEN** a file with two video streams, the second marked as default, is opened without naming
  a stream
- **THEN** the second stream is decoded and the file is reported to have two video streams

#### Scenario: A named stream

- **WHEN** the same file is opened with stream 0 named
- **THEN** the first stream is decoded

#### Scenario: An index that is no video stream

- **WHEN** the same file is opened with stream 2 named
- **THEN** opening fails with an error that says stream 2 is not a video stream

#### Scenario: An audio file with cover art

- **WHEN** an M4A file whose only picture is its cover art is opened
- **THEN** opening fails with an error that says the file has no video stream

#### Scenario: Cover art the library prefers to the video

- **WHEN** the library's pick is an attached picture and streams 0 and 2 are video streams
- **THEN** stream 0 is decoded

### Requirement: The stored picture is not turned, stretched or de-interlaced

The decoder SHALL report the rotation and the pixel shape a file states and SHALL yield the
frames as stored, neither turned nor resampled. It SHALL yield interlaced frames as stored, with
the field order of the first frame in the frame format, and SHALL count later frames whose field
order differs.

#### Scenario: A rotated file with non-square pixels

- **WHEN** a file of 16 by 8 pixels that states a rotation of 90 degrees and a pixel shape of 4:3
  is opened
- **THEN** the rotation is reported as 90 and the pixel shape as 4:3
- **AND** the frames are 16 by 8 pixels

#### Scenario: Interlaced video

- **WHEN** an interlaced MPEG-2 file with the top field first is decoded
- **THEN** the field order of the frame format is top field first

#### Scenario: The field order changes inside a stream

- **WHEN** three frames with the top field first are followed by three with the bottom field
  first
- **THEN** six frames are yielded and three frames with another field order are counted

### Requirement: The same frames on every platform

The decoder SHALL produce the same code values and timestamps from the same file on Linux, macOS
and Windows, on x86-64 and ARM64, whatever the number of processors.

#### Scenario: The pinned digests

- **WHEN** the decoder fixtures are decoded on any supported platform
- **THEN** the SHA3-256 digest of each fixture's frames equals the value pinned in the repository

### Requirement: A frame time that does not rise takes its decoding time one frame on

When a stored timestamp does not rise and the stated frame rate has a whole number of ticks per
frame, the decoder SHALL place the frame one frame after the frame before if its decoding time is
there, or, when both frames store the same timestamp, between the two. Except after a placed
repeat, the next stored time SHALL be one frame later, or decoding SHALL end with an error.
Interpretation:
`docs/adr/0168-the-frame-after-a-placed-repeated-time-may-take-its-decoding-time-too.md`.

#### Scenario: A time that steps back after a key frame

- **WHEN** an MP4 file at 25 frames per second in ticks of 1/90,000 s stores 0, 3,600 and 7,200
  for its first frames, then 0 for a frame whose decoding time is 10,800, then 14,400
- **THEN** that frame has the time 10,800

#### Scenario: A repeated time with a decoding time one tick later

- **WHEN** after the same first three frames a frame stores 7,200 again, with a decoding time of
  7,201, and the frame after it stores 14,400
- **THEN** that frame has the time 10,800

#### Scenario: A decoding time one tick short of one frame later

- **WHEN** that frame's decoding time is 10,799 instead
- **THEN** that frame has the time 10,800

#### Scenario: A repeated time with the decoding time of the frame before

- **WHEN** that frame's decoding time is 7,200 instead
- **THEN** decoding ends at that frame with an error that gives the times 7,200 and 7,200 and says
  when the frame is shown is unclear

#### Scenario: A decoding time one tick past one frame later

- **WHEN** that frame's decoding time is 10,801 instead
- **THEN** decoding ends at that frame with the same error

#### Scenario: A repeat of a time the frame before does not store

- **WHEN** after the frames at 0 and 3,600 a frame has no timestamp of its own and gets 7,200 from
  FFmpeg, and the next frame stores 7,200 with a decoding time of 7,201
- **THEN** decoding ends at that frame with an error that gives the times 7,200 and 7,200

#### Scenario: A time that steps back with a decoding time one tick short of one frame later

- **WHEN** after the same first three frames a frame stores 3,600, with a decoding time of 10,799
- **THEN** decoding ends at that frame with an error that gives the times 7,200 and 3,600

#### Scenario: The frame after a placed one

- **WHEN** the frame after a frame placed at 10,800 stores 14,401
- **THEN** decoding ends at that frame with an error that gives the times 10,800 and 14,401

#### Scenario: The frame after a placed one has no timestamp

- **WHEN** the frame after a frame placed at 10,800 has no timestamp of its own
- **THEN** decoding ends at that frame with an error that gives the time 10,800 and says the frame
  has no timestamp to confirm it

### Requirement: Frames placed by their decoding time are counted

The decoder SHALL count the frames it places one frame after the frame before by their decoding
times and give the times of the first and the last of them.

#### Scenario: Two placed frames

- **WHEN** an MP4 file at 25 frames per second in ticks of 1/90,000 s has two frames after key
  frames that step back, at 10,800 and 43,200 by their decoding times
- **THEN** the decoder counts 2 placed frames, between 10,800 and 43,200

#### Scenario: A step back and a repeated time

- **WHEN** an MP4 file at 25 frames per second in ticks of 1/90,000 s has a frame that steps back
  with a decoding time of 10,800, and a frame that repeats the stored time 25,200 of the frame
  before with a decoding time of 25,201, followed by a frame at 32,400
- **THEN** the decoder counts 2 placed frames, between 10,800 and 28,800

#### Scenario: A repeated time and the frame after it

- **WHEN** an MP4 file at 25 frames per second in ticks of 1/90,000 s has a frame that repeats the
  stored time 25,200 of the frame before with a decoding time of 25,201, then a frame that stores
  28,800 with a decoding time of 32,400, then a frame at 36,000
- **THEN** the decoder counts 2 placed frames, between 28,800 and 32,400

#### Scenario: No placed frame

- **WHEN** an MP4 file at 25 frames per second stores 28,800 and then 64,800
- **THEN** the decoder counts no placed frame

### Requirement: Animated PNG delays at their stored fraction

The decoder SHALL give the frames of an APNG file the times its delays state, as FFmpeg takes
each delay, in a time base that holds every delay exactly. It SHALL end decoding with an error
when FFmpeg's rounded time for a frame is not the one the stated delays round to. This is settled
in `docs/adr/0170-animated-png-delays-reach-the-analysis-at-their-stored-fraction.md`.

#### Scenario: Delays of 1/30 s

- **WHEN** an APNG file of 31 frames with a delay of 1/30 s each is decoded once
- **THEN** the frames are in a time base of 1/30 s at 0, 1 ... 30 ticks, and the last ends at 31

#### Scenario: Delays FFmpeg reads exactly

- **WHEN** an APNG file of three frames with a delay of 1/10 s each is decoded
- **THEN** the frames keep FFmpeg's time base of 1/100,000 s

#### Scenario: A zero delay

- **WHEN** a frame states a delay of 0 s
- **THEN** it lasts 1/15 s, as FFmpeg reads it

#### Scenario: Delays of 1/46,337 s and 1/46,327 s

- **WHEN** the frames state delays of 1/46,337 s and 1/46,327 s, whose least common multiple is
  just below 2^31
- **THEN** they get the exact times in a time base of 1/2,146,654,199 s

### Requirement: Animated PNG delays no 32-bit time base holds

When no time base that fits 32 bits holds every delay of an APNG file, the decoder SHALL keep
FFmpeg's times and count the frames whose delay FFmpeg rounded.

#### Scenario: Delays of 1/65,521 s and 1/65,519 s

- **WHEN** the frames state delays of 1/65,521 s and 1/65,519 s
- **THEN** they keep FFmpeg's rounded times, and 2 rounded delays are counted

### Requirement: Zero stuffing after the last slice of an MPEG-1 picture

The decoder SHALL leave out 3 or more zero bytes ending an MPEG-1 video packet whose last start
code is a slice's, keeping the first when the byte before ends in a set bit, only where the group's
temporal references are 0 to n - 1 in display order, the next group's time code is n pictures
later and the next packet starts with a picture or sequence header; otherwise FFmpeg SHALL read the
packet whole. Why:
`docs/adr/0172-zero-stuffing-after-the-last-slice-of-an-mpeg-1-picture-is-left-out.md`.

#### Scenario: Stuffing that the next group confirms

- **WHEN** an MPEG-1 video stream holds 324 zero bytes after the last picture of its first group
  of 3 pictures, or after the second picture of its second group, and each next group's time
  code counts the group's pictures
- **THEN** its 9 frames are yielded with the pixels and times of the stream without them

#### Scenario: Two and three zero bytes after a slice

- **WHEN** a packet ends in a slice and 2 zero bytes, or in a slice and 3 zero bytes
- **THEN** the first keeps its length and the second is read without the 3 bytes

#### Scenario: A next group one picture off

- **WHEN** a group of 3 pictures with stuffing is followed by a group whose time code is 2 or 4
  pictures later
- **THEN** the packet keeps its zero bytes

#### Scenario: A group header after the zero bytes

- **WHEN** the zero bytes after the last picture of a group are followed by a bare group header
- **THEN** the packet keeps its zero bytes

#### Scenario: A sequence header after the zero bytes

- **WHEN** the zero bytes after the last picture of a group are followed by a sequence header
  and then the group header, and the groups count every picture
- **THEN** the packet is read without them

#### Scenario: A group of 1,024 and of 1,025 packets

- **WHEN** a group with stuffing has 1,024 packets, or 1,025
- **THEN** the first can still be shown complete and the second keeps its zero bytes

#### Scenario: Pictures or a sequence header overwritten with zeros

- **WHEN** a picture in the middle of a group, the first or last picture of a group, the last
  picture of the stream, a whole group, two pictures, or the sequence header before a group are
  overwritten with zeros
- **THEN** decoding ends with an error that quotes the end mismatch

#### Scenario: Stuffing in the last group

- **WHEN** the zero bytes follow a picture of the last group of the stream
- **THEN** decoding ends with an error that quotes the end mismatch

#### Scenario: Set bits after the last slice

- **WHEN** the 324 bytes after the first group all have every bit set, or only their first bit
- **THEN** decoding ends with an error that quotes the end mismatch

### Requirement: A sequence end code after the last slice of an MPEG picture

The decoder SHALL leave out a sequence end code that ends an MPEG-1 or MPEG-2 video packet after a
slice when nothing follows it, or when a new sequence follows that repeats the last sequence
header and sequence extensions set before the code, starts with an I picture of a whole frame
and has no B picture right after that frame.
It SHALL refuse the file, saying why, for any other such code. Why:
`docs/adr/0174-a-sequence-end-code-after-the-last-slice-of-a-picture-is-left-out.md`.

#### Scenario: A stream that ends with the code

- **WHEN** an MPEG-1 or an MPEG-2 stream of 9 pictures ends with a sequence end code
- **THEN** its 9 frames are yielded with the pixels and times of the stream without it

#### Scenario: The code between two joined sequences

- **WHEN** two MPEG-1 or two MPEG-2 sequences with the same parameters are joined with a sequence
  end code between them, and the second starts with an I picture and a P picture
- **THEN** the frames are yielded with the pixels and times of the join without the code

#### Scenario: A new sequence with other parameters

- **WHEN** the sequence after the code sets `low_delay` and the one before does not, or the
  other way round, has interlaced instead of progressive frames, is MPEG-1 after MPEG-2, or
  leaves out a sequence display extension set before the code
- **THEN** decoding ends with an error that says the sequence after the code has other
  parameters

#### Scenario: A B picture after the first I picture

- **WHEN** the code comes before a sequence whose picture after its first I picture is a B
  picture, in an open or a closed group
- **THEN** decoding ends with an error that names the B picture

#### Scenario: No B picture after the first I picture

- **WHEN** the code comes before a sequence whose picture after its first I picture is an I or a
  P picture, or which has no other picture
- **THEN** the packet is read without the code

#### Scenario: A first I picture coded as fields

- **WHEN** the code comes before a sequence whose first I picture codes one field of a frame
- **THEN** decoding ends with an error that names the I picture coded as fields

#### Scenario: A new sequence that does not start with an I picture

- **WHEN** the first picture after the code is a P or a B picture, in an open or a closed group
- **THEN** decoding ends with an error that names the missing I picture

#### Scenario: Something other than a sequence after the code

- **WHEN** the rest of a slice, a group header or zero bytes follow the code
- **THEN** decoding ends with an error that says the packet after the code does not start with
  a sequence header

#### Scenario: Damage around the code

- **WHEN** a set bit lies between the last slice and the code, the last slice is cut short
  before the code, the code is written into a slice, or the slice of the last row is missing
  before the code
- **THEN** decoding ends with an error

### Requirement: A sequence end code FFmpeg reads past, and a sequence header that changes

The decoder SHALL refuse an MPEG-1 or MPEG-2 video file, saying why, where FFmpeg may decode it
to other pictures than it holds: a code it reads past, a sequence that changes, a cut between
packets, more than one frame in a packet, a picture in the decoder configuration, or the mark
of an encoder FFmpeg works around. Why:
`docs/adr/0185-every-mpeg-sequence-end-code-is-checked-and-a-sequence-header-keeps-its-values.md`.

#### Scenario: A code after user data before a new sequence

- **WHEN** user data or a sequence error code ends a picture, then the code, then an MPEG-1
  sequence follows an MPEG-2 one
- **THEN** decoding ends with an error that says FFmpeg reads past such a code

#### Scenario: A code at the start of a Matroska packet or alone in one

- **WHEN** a Matroska file stores the code at the start of the packet of the next sequence, or
  as a packet of its own
- **THEN** decoding ends with an error that says FFmpeg reads past such a code

#### Scenario: A code FFmpeg reads past at the end of the stream

- **WHEN** an MPEG-2 stream ends in user data and the code
- **THEN** its frames are yielded with the pixels and times of the stream without them

#### Scenario: A picture or a start code cut between two packets

- **WHEN** a packet after the first does not start with a start code, or holds a slice or an
  extension of a picture before its first picture header, or a packet ends right after a
  sequence header or in a start code prefix
- **THEN** decoding ends with an error that says FFmpeg reads each packet on its own and misses
  what is cut

#### Scenario: A decoder configuration with a picture

- **WHEN** the decoder configuration a container stores holds a picture after its sequence header
- **THEN** decoding ends with an error that says a picture in it would be a frame the stream does
  not hold

#### Scenario: More than one frame in a packet

- **WHEN** a Matroska packet holds a picture header after a frame picture, or two field
  pictures that are not a top and a bottom field
- **THEN** decoding ends with an error that says FFmpeg decodes the first and may drop the rest

#### Scenario: The mark of the TMPGEnc encoder

- **WHEN** user data in a packet or in the decoder configuration holds `\0TMPGEXS\0`
- **THEN** decoding ends with an error that says FFmpeg decodes every picture with a workaround
  for that encoder

#### Scenario: A decoder configuration with another sequence

- **WHEN** a Matroska track of an MPEG-1 stream stores an MPEG-2 sequence header and sequence
  extension as its decoder configuration
- **THEN** decoding ends with an error that says FFmpeg reads the header as a repeat

#### Scenario: A sequence header with other values and no code

- **WHEN** an MPEG-1 sequence follows an MPEG-2 one, or a sequence that sets `low_delay` follows
  one that does not, or the size, chroma format or colour description changes, with no code
  between them
- **THEN** decoding ends with an error that says FFmpeg reads the header as a repeat

#### Scenario: Other quantiser matrices

- **WHEN** a repeated sequence header loads other quantiser matrices
- **THEN** every frame is yielded

### Requirement: The frame after a placed repeat takes its decoding time too

When the frame before was placed one frame on because it stores the same timestamp as the frame
before it, the decoder SHALL place a frame that stores that place or an earlier time one frame
after it, if its decoding time is exactly there. The stored time after these two frames SHALL be
one frame later, or decoding SHALL end with an error. A third frame in a row SHALL NOT be placed.
Interpretation:
`docs/adr/0168-the-frame-after-a-placed-repeated-time-may-take-its-decoding-time-too.md`.

#### Scenario: A frame after a placed repeat that stores the repeat's place

- **WHEN** an MP4 file at 25 frames per second in ticks of 1/90,000 s stores 0, 3,600 and 7,200
  for its first frames, then 7,200 again with a decoding time of 7,201, then 10,800 with a
  decoding time of 14,400, then 18,000
- **THEN** the repeat has the time 10,800 and the frame after it the time 14,400

#### Scenario: A frame after a placed repeat with a decoding time one tick past one frame later

- **WHEN** the frame after the repeat has a decoding time of 14,401 instead
- **THEN** decoding ends at that frame with an error that gives the times 10,800 and 10,800

#### Scenario: A frame after a placed repeat with a decoding time one tick short of one frame later

- **WHEN** the frame after the repeat has a decoding time of 14,399 instead
- **THEN** decoding ends at that frame with the same error

#### Scenario: A frame after a placed repeat that stores one tick after the repeat's place

- **WHEN** the frame after the repeat stores 10,801 instead, with the same decoding time
- **THEN** decoding ends at that frame with an error that gives the times 10,800 and 10,801

#### Scenario: A third frame in a row

- **WHEN** the frame after the two placed frames stores 14,400, with a decoding time of 18,000
- **THEN** decoding ends at that frame with an error that gives the times 14,400 and 14,400

#### Scenario: A frame after a placed step back

- **WHEN** after the same first three frames a frame stores 0, with a decoding time of 10,800, and
  the frame after it stores 10,800, with a decoding time of 14,400
- **THEN** decoding ends at the frame after it with an error that gives the times 10,800 and
  10,800
