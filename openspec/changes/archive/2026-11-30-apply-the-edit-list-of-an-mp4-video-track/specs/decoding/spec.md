## ADDED Requirements

### Requirement: A frame that an MP4 edit list shows in part

The decoder SHALL time the frames of an MP4 or MOV video track by the track's edit list, which it
reads itself. A frame SHALL be yielded from the later of its own start and its edit's start, as
ISO/IEC 14496-12:2015, 8.6.6 notes for a sample an edit enters, and not past the edit's end. Why:
`docs/adr/0308-seizurecheck-applies-the-edit-list-of-an-mp4-video-track-itself.md`.

#### Scenario: The first edit starts inside a frame

- **WHEN** a video of 18 frames at 25 frames per second has one edit that starts halfway through
  its first frame and lasts 690 ms
- **THEN** the first frame is yielded at 0 for 20 ms, the second at 20 ms, every later frame 40 ms
  after the one before, and the last frame ends at 690 ms

#### Scenario: Edits on frame boundaries

- **WHEN** every edit of a track starts on the composition time of a frame
- **THEN** the frames and their times are those FFmpeg gives when it applies the edit list

### Requirement: Empty edits and edits of no length

Empty edits before the first edit that shows media SHALL delay the frames, and a last edit of no
length SHALL run to the end of the media, also in a fragmented file. Why:
`docs/adr/0308-seizurecheck-applies-the-edit-list-of-an-mp4-video-track-itself.md`.

#### Scenario: A fragmented file with an edit list

- **WHEN** the video of 18 frames is in fragments and its edit list holds one edit of no length
  from halfway through the first frame
- **THEN** the first frame is yielded at 0 for 20 ms, the second at 20 ms, every later frame 40 ms
  after the one before, and the last frame ends at 700 ms

### Requirement: A later edit that starts inside a frame

The decoder SHALL end with a not-read error where an edit after the first starts inside the time
a frame is shown for. Why:
`docs/adr/0308-seizurecheck-applies-the-edit-list-of-an-mp4-video-track-itself.md`.

#### Scenario: A second edit that starts inside a frame

- **WHEN** a video's first edit shows its first two frames and its second edit starts halfway
  through its sixth frame
- **THEN** the two frames are yielded and decoding ends with a not-read error that names a later
  edit starting inside a frame

### Requirement: Edit lists that players read in different ways

The decoder SHALL end with a not-read error, naming the form, where an empty edit follows an edit
that shows media, an edit plays at another rate than 1, an edit's media starts before the end of
the edit before, an edit before the last has no length, or the list repeats outside an AVIF image
sequence. Why:
`docs/adr/0308-seizurecheck-applies-the-edit-list-of-an-mp4-video-track-itself.md`.

#### Scenario: A dwell

- **WHEN** a video's only edit has the rate 0
- **THEN** opening ends with a not-read error that names the dwell, before any frame

### Requirement: Frame times the edit list cannot be laid over

The decoder SHALL end with a not-read error, naming the cause, where the fragments of a fragmented
file give a sample of the video track a negative composition offset, by which FFmpeg moves the
frame times, and where FFmpeg returns frames out of the order of their times at the border of an
edit. Why:
`docs/adr/0308-seizurecheck-applies-the-edit-list-of-an-mp4-video-track-itself.md`.

#### Scenario: Fragments with negative composition offsets

- **WHEN** the video of 18 frames is in fragments with negative composition offsets and has an
  edit list
- **THEN** opening ends with a not-read error that names the negative composition offset, before
  any frame

## MODIFIED Requirements

### Requirement: B pictures before the second reference picture of a stream

The decoder SHALL check the vectors of each B picture it decodes before the second I or P picture
of an MPEG-1 or MPEG-2 stream in a group marked closed, shown or not. It SHALL end with damage when
one predicts from the picture before the group, refuse them when it cannot read their vectors, else
yield them, and only an edit list leaves them out (ADR 0299, 0308). It SHALL leave such B pictures
of an open group out and count them, an interpretation of ADR 0186 and 0198.

#### Scenario: An open group at the start

- **WHEN** a stream of 6 pictures starts with an open group that stores the pictures I1 B0 P3 B2
- **THEN** 5 frames of its 6 pictures are yielded, and 1 B picture is counted as left out

#### Scenario: A group marked closed at the start

- **WHEN** the same stream has `closed_gop` set in its first group of pictures header, and B0
  has macroblocks that predict from the picture before the group, which the file does not hold
- **THEN** no frame is yielded, and the decoder ends with damage at the first frame, at the
  packet of B0, saying that a B picture at the start of the stream predicts from a picture before
  its group of pictures, which was not decoded, although the group is marked closed

#### Scenario: A closed group whose B pictures predict backward

- **WHEN** an MPEG-1 or an MPEG-2 elementary stream of 8 pictures starts with the pictures
  I6 B4 B5 in a group marked closed, and B4 and B5 predict from I6 only
- **THEN** all 8 frames of the stream are yielded, and no B picture is counted as left out
- **AND** with a macroblock of B4 that predicts from the picture before the group, the decoder
  ends with the same damage at the packet of B4
- **AND** with B4 predicting from I6 only and a macroblock of B5 that predicts from the picture
  before the group, B4 is yielded and the decoder ends with that damage at the packet of B5

#### Scenario: A closed group whose first B picture has no motion vectors

- **WHEN** a stream starts with a group marked closed, and the decoding library gives no motion
  vectors for its first B picture before the second I or P picture in decoding order, as it
  does for a picture of intra macroblocks only
- **THEN** no frame is yielded, and the decoder says at the first frame that it does not read
  the video, because nothing shows that the picture does not predict from a picture before its
  group

#### Scenario: An edit list that starts after the first picture

- **WHEN** an MP4 file without fragments stores the pictures I0 P3 B1 B2 and more, its edit list
  starts at B1 and holds 11 pictures, and B1 predicts from I0, which the decoding library decodes
  and the edit list leaves out
- **THEN** all 11 frames the edit list holds are yielded, and no B picture is counted as left
  out
- **AND** when another such file stores I6 B4 B5 and more in a group marked closed, its edit list
  starts at I6 and holds 6 pictures, I6 is the first picture the decoding library decodes, and B4
  and B5 predict from I6 only, all 6 frames are yielded
- **AND** when B4 predicts from the picture before the group instead, the decoder ends with
  damage at the packet of B4, although the edit list leaves B4 and B5 out

#### Scenario: B pictures later in the stream

- **WHEN** B pictures follow the second I or P picture of a stream
- **THEN** no B picture is counted as left out, and none is checked against the mark
