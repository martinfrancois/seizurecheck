## RENAMED Requirements

- FROM: `### Requirement: The index of an AVI file with MPEG-1 video`
- TO: `### Requirement: The index of the video of an AVI file`

## MODIFIED Requirements

### Requirement: The index of the video of an AVI file

Where an AVI file has an index, a packet of the video that is not the next entry of the index as
FFmpeg read it before it read a packet, at the same decoding time and chunk, and an index with
entries left after the last packet, SHALL end the decoding unread, whatever the codec. Settled in
`docs/adr/0213-mpeg-1-video-in-an-avi-file-shows-each-frame-one-frame-period-after-the-one-before.md`
and `docs/adr/0221-an-avi-file-gets-a-verdict-only-where-its-indexes-agree-with-ffmpeg.md`.

#### Scenario: A file whose packets would leave its index

- **WHEN** an AVI file whose packets would leave its index is decoded
- **THEN** the order its chunks are stored in already refuses it when it opens, under "The two
  indexes of an AVI file", as in the scenarios below

#### Scenario: MPEG-1 video in AVI whose index leaves a chunk out

- **WHEN** an AVI file of MPEG-1 video is decoded whose index lists its fifth chunk as one of a
  stream the file does not have
- **THEN** the decoding ends before the first frame with an error that seizurecheck does not read
  the layout of the video

#### Scenario: Raw video in AVI whose index leaves a chunk out

- **WHEN** an AVI file of 9 frames of raw video is decoded whose only index, `idx1`, lists its
  fifth chunk as one of a stream the file does not have
- **THEN** the decoding ends before the first frame with an error that seizurecheck does not read
  the layout of the video

#### Scenario: MPEG-1 video in AVI whose index lists a chunk twice

- **WHEN** an AVI file of MPEG-1 video is decoded whose last index entry gives the seventh chunk,
  with the length of the last one
- **THEN** the decoding ends before the first frame with an error that seizurecheck does not read
  the layout of the video

#### Scenario: MPEG-1 video in AVI whose index lists a chunk it does not store

- **WHEN** an AVI file of MPEG-1 video is decoded whose last stored chunk is tagged as junk while
  its index lists it
- **THEN** the decoding ends before the first frame with an error that seizurecheck does not read
  the layout of the video

#### Scenario: MPEG-1 video in AVI without an index

- **WHEN** an AVI file of 9 frames of MPEG-1 video at 25 frames per second without an index is
  decoded
- **THEN** the frames are one tick apart, starting at 0

## ADDED Requirements

### Requirement: The two indexes of an AVI file

The decoder SHALL read both indexes of an AVI file's video as VLC does and SHALL refuse the file
before the first frame where VLC leaves out a stream before the video, the indexes list other
chunks in the first `RIFF` chunk, or the one VLC goes by gives a chunk another length, lists
other chunks than FFmpeg's index or than stored, in another order or none of the video, or ends
before a video chunk. Settled in
`docs/adr/0221-an-avi-file-gets-a-verdict-only-where-its-indexes-agree-with-ffmpeg.md`.

#### Scenario: Two indexes that list the same chunks

- **WHEN** an AVI file of 9 frames of raw video is decoded whose `idx1` and OpenDML index list
  the same chunks
- **THEN** the 9 frames are those of the source

#### Scenario: An idx1 that lists other chunks than the OpenDML index

- **WHEN** an AVI file of raw video is decoded whose OpenDML index lists every chunk and whose
  `idx1` gives its fifth entry the seventh chunk, or marks it as one of a stream the file does
  not have
- **THEN** the decoding ends before the first frame with an error that seizurecheck does not read
  the layout of the video

#### Scenario: An index that gives a chunk another length than it stores

- **WHEN** an AVI file of raw video is decoded whose `idx1` gives its fifth chunk the length of
  two chunks and a header
- **THEN** the decoding ends before the first frame with an error that seizurecheck does not read
  the layout of the video

#### Scenario: An index that lists a chunk twice in a row

- **WHEN** an AVI file of raw video is decoded whose `idx1` gives its fifth entry the start of
  the fourth chunk, which VLC then reads twice and FFmpeg once
- **THEN** the decoding ends before the first frame with an error that seizurecheck does not read
  the layout of the video

#### Scenario: A chunk stored after the last one the index lists

- **WHEN** an AVI file of raw video that sets `AVIF_MUSTUSEINDEX` is decoded whose `idx1` lists
  every chunk and which stores a copy of its first chunk after `idx1`, which FFmpeg does not read
  and VLC shows
- **THEN** the decoding ends before the first frame with an error that seizurecheck does not read
  the layout of the video

#### Scenario: Two chunks stored in another order than the index lists them

- **WHEN** an AVI file of raw video that FFmpeg reads by its index is decoded whose `idx1` lists
  the fifth chunk before the fourth
- **THEN** the decoding ends before the first frame with an error that seizurecheck does not read
  the layout of the video

#### Scenario: A stored chunk of a name no reader knows

- **WHEN** an AVI file of raw video is decoded whose last stored chunk has the name `ABCD`, or
  `99dc` in a file of one stream
- **THEN** the decoding ends before the first frame with an error that seizurecheck does not read
  the layout of the video

#### Scenario: A stream before the video that VLC leaves out

- **WHEN** an AVI file of raw video after PCM audio is decoded whose audio has a scale greater
  than its rate, so that VLC leaves the audio out and takes the video for its first stream
- **THEN** the decoding ends before the first frame with an error that seizurecheck does not read
  the layout of the video

#### Scenario: An index that lists the audio alone

- **WHEN** an AVI file of raw video after PCM audio is decoded whose `idx1` marks every chunk of
  the video as one of a stream the file does not have
- **THEN** the decoding ends before the first frame with an error that seizurecheck does not read
  the layout of the video

#### Scenario: Video after audio

- **WHEN** an AVI file of 9 frames of raw video after PCM audio is decoded
- **THEN** the 9 frames are those of the source

#### Scenario: Offsets of idx1 that FFmpeg counts from another start than VLC

- **WHEN** an AVI file of raw video that sets `AVIF_MUSTUSEINDEX` is decoded whose `idx1` lists
  the chunks from the second on, with offsets from the tag `movi`
- **THEN** the decoding ends before the first frame with an error that seizurecheck does not read
  the layout of the video

#### Scenario: Offsets of idx1 that FFmpeg and VLC count from the start of the file

- **WHEN** an AVI file of 9 frames of raw video is decoded whose `idx1` counts its offsets from
  the start of the file
- **THEN** the 9 frames are those of the source

#### Scenario: A file FFmpeg reads in the order of its index

- **WHEN** an AVI file of 9 frames of raw video that sets `AVIF_MUSTUSEINDEX` is decoded whose
  `idx1` lists every chunk
- **THEN** the 9 frames are those of the source
