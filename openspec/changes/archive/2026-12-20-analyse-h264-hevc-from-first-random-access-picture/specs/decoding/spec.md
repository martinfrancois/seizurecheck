## ADDED Requirements

### Requirement: An H.264 or HEVC recording that starts inside a stream

When the first picture of an H.264 or HEVC stream is not a random access picture whose parameter
sets the decoder holds, the decoder SHALL leave out and count every packet from that picture up to
the packet of the first random access picture, decode from that packet, and count the pictures
FFmpeg leaves out after it because they are shown before it. Why:
`docs/adr/0443-an-h264-or-hevc-recording-that-starts-inside-a-stream-is-analysed-from-its-first-random-access-picture.md`.

#### Scenario: An H.264 stream with open groups cut inside a group

- **WHEN** an H.264 transport stream of 24 frames in groups of 12, whose picture at frame 12 is an
  I picture after a recovery point message, starts at its second picture
- **THEN** frames 12 to 23 of the whole stream are yielded, and the notes count 8 packets and 3
  leading pictures left out

#### Scenario: An HEVC stream with open groups cut inside a group

- **WHEN** the same frames coded as HEVC, with a clean random access picture at frame 12, start at
  their second picture
- **THEN** frames 12 to 23 are yielded, and the notes count 8 packets and 3 leading pictures left
  out

#### Scenario: Closed groups

- **WHEN** H.264 and HEVC streams with closed groups and an IDR picture at frame 12 start at their
  second picture
- **THEN** frames 12 to 23 are yielded, the notes count 11 packets left out and no leading picture

#### Scenario: A stream that starts at its random access picture

- **WHEN** the H.264 stream with open groups starts at the packet of frame 12
- **THEN** frames 12 to 23 are yielded, no packet is left out, and 3 leading pictures are

#### Scenario: A stream without a random access picture

- **WHEN** an H.264 stream that starts inside a longer stream holds no IDR picture and no picture
  of I slices alone after a recovery point message with a recovery frame count of 0 and the exact
  match flag
- **THEN** decoding ends with an error that says the stream holds no picture that decoding can
  start at, and the file is not read

#### Scenario: A frame missing after the start

- **WHEN** the H.264 stream with open groups that starts inside a group lacks the packet of the P
  picture at frame 16
- **THEN** decoding ends with an error that says at least one frame is missing

#### Scenario: A whole stream

- **WHEN** a stream starts with an IDR picture
- **THEN** every packet is decoded and the notes count nothing left out

#### Scenario: The count before the first frame is read

- **WHEN** the H.264 stream with open groups that starts inside a group is opened
- **THEN** the notes count the 8 packets left out before any frame is read

### Requirement: The length of the start that was left out

When the decoder left out the start of a video of any codec, the notes SHALL give the time from
the earliest picture time of the packets read up to the first frame, to that frame. They SHALL give
none when the packets state no earlier time or an edit list says where the video starts.

#### Scenario: A transport stream cut inside a group

- **WHEN** the H.264 stream with open groups starts at its second picture, frame 4, and the picture
  of frame 1 follows it
- **THEN** the length is that of 11 frames, from frame 1 to frame 12

#### Scenario: An edit list

- **WHEN** the H.264 stream with open groups that starts at the packet of frame 12 is in an MP4
  file whose edit list starts at the time of frame 12
- **THEN** the notes give no length

### Requirement: The parameter sets of an H.264 or HEVC recording that starts inside a stream

In a stream that starts inside a longer stream, a parameter set SHALL count as not held while only
a configuration with start codes carried it, a packet left out carried another form of it, or the
decoder took it with another form of the set it names. A picture after the start that names such a
set SHALL end decoding with an error that says so. Why:
`docs/adr/0443-an-h264-or-hevc-recording-that-starts-inside-a-stream-is-analysed-from-its-first-random-access-picture.md`.

#### Scenario: A parameter set that a packet left out changed

- **WHEN** a stream that starts inside a longer stream has a packet left out that carries picture
  parameter set 1 in another form than the decoder holds, and a picture after the start names
  picture parameter set 1 before any packet sent carries it again
- **THEN** decoding ends at that picture with an error that says the decoder may hold another form
  of the set than the stream means at that picture

#### Scenario: A sequence parameter set that changed after its picture set

- **WHEN** an H.264 stream that starts inside a longer stream carries another form of sequence
  parameter set 0 without picture parameter set 0 after it, and the decoder took picture parameter
  set 0 with the first form
- **THEN** a picture that names picture parameter set 0 is no random access picture, and after the
  start it ends decoding with that error

#### Scenario: Sets that only a configuration with start codes carried

- **WHEN** a transport stream that starts inside a longer stream has a recovery point picture whose
  sets came only in the configuration FFmpeg made while it opened the file
- **THEN** that picture is no random access picture, and packets are left out up to one whose sets
  a packet carried

### Requirement: What FFmpeg logs before the first random access picture

When an H.264 or HEVC stream starts inside a longer one, the decoder SHALL NOT end the decoding
for the errors FFmpeg's own video decoders and its parser log, while they read ahead, that a
packet names a picture parameter set they do not hold by a number a stream may have, that it gave no
picture, or that an H.264 picture names a reference picture they do not hold. Every other error they
log while they read ahead SHALL end the decoding.

#### Scenario: Another error while the file opens

- **WHEN** the HEVC stream with open groups, as a bare stream that starts at its second picture,
  ends with an access unit delimiter and no picture, which FFmpeg's parser logs as an error while
  the file opens
- **THEN** decoding ends with that error as damage, and no frame is yielded

### Requirement: What FFmpeg logs about H.264 reference pictures from before the start

After an H.264 recovery point, on one thread, the decoder SHALL NOT end the decoding for FFmpeg's
messages that a reference picture from before the start is unused or discarded, or that a slice
lists a reference the decoder has no picture for. It SHALL forgive none once the encoder can hold no
picture from before the start, at a gap in the frame numbers, or for a frame with one field missing.
Every other error SHALL end the decoding.

#### Scenario: A reference picture from before the start

- **WHEN** the H.264 stream with open groups starts at the I picture of frame 12, and the picture
  after it marks a picture from before frame 12 as unused, which FFmpeg logs as an error
- **THEN** frames 12 to 23 are yielded and no error

#### Scenario: A list of references longer than the pictures since the start

- **WHEN** an H.264 stream with open groups starts at the I picture of frame 36, whose frame number
  is so low that FFmpeg sees no gap before it, and a picture after it lists more references than
  were decoded since
- **THEN** the frames from frame 36 on are yielded and no error

#### Scenario: Field pictures from a recovery point on

- **WHEN** an H.264 stream of field pictures starts at a recovery point, and its first pictures list
  more references than were decoded since
- **THEN** every frame is yielded with the levels it was coded with, and the notes count no leading
  picture

#### Scenario: A field lost after the start

- **WHEN** the top or the bottom field of a later frame is missing from such a stream, which leaves
  no gap in the frame numbers, and FFmpeg logs that a later reference list lacks a picture
- **THEN** decoding ends with FFmpeg's message about the missing reference as damage, both where the
  stream can still hold pictures from before the start and where it cannot, also where the field left
  alone comes right before an IDR field or carries the operation that marks every picture unused

### Requirement: The container of an H.264 or HEVC recording that starts inside a stream

When an H.264 or HEVC stream starts inside a longer one, the decoder SHALL check each packet it
leaves out against an AVI index as it checks a packet it decodes, SHALL end with an error that it
does not read the video when an MP4 edit list shows media from before the time of the first random
access picture, and SHALL NOT wait in the field model for a picture after that picture whose PES
time is earlier.

#### Scenario: AVI

- **WHEN** the H.264 stream with open groups that starts at its second picture is in an AVI file
  whose index lists every packet
- **THEN** frames 12 to 23 are yielded, and the notes count 8 packets left out

#### Scenario: An edit list from the first random access picture

- **WHEN** the H.264 stream with open groups that starts at the packet of frame 12 is in an MP4
  file whose edit list starts at the time of frame 12
- **THEN** frames 12 to 23 are yielded

#### Scenario: An edit list from before the first random access picture

- **WHEN** the H.264 stream with open groups that starts at its second picture is in an MP4 file
  whose edit list starts at the time of that picture
- **THEN** decoding ends with an error that the edit list shows the video track from before the
  first picture that decoding can start at, and the file is not read

#### Scenario: The fields of an interlaced recording

- **WHEN** the H.264 stream with open groups, coded as interlaced frames with the top field first
  in a transport stream, starts at its second picture, and the field model shows its fields
- **THEN** the 24 fields of frames 12 to 23 are shown, from the PES time of frame 12 on

## MODIFIED Requirements

### Requirement: Damage is an error

The decoder SHALL end with an error, and SHALL never end as if the video were complete, when a
packet or a frame is marked as corrupt, when the index places a frame beyond the end of the file,
when a call into the decoding library fails, or when that library logs an error that no other
requirement excepts. The error SHALL name the frame at which it surfaced, counted from 1, and,
when known, the byte offset of the last packet read, which is the damaged packet or one shortly
after it.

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

#### Scenario: Damage in the first frame

- **WHEN** the first frame of a file cannot be decoded
- **THEN** the error names frame 1
