# decoding Specification Delta

## ADDED Requirements

### Requirement: Fragments with negative composition offsets of different sizes

In a fragmented MP4 or MOV file, the frames SHALL be as far apart as their composition times in the boxes of the file,
and an edit list SHALL apply to these times, however the largest negative composition offset grows within the video.
Where the boxes do not tell by how much FFmpeg moved a frame, the decoder SHALL end with an error that names the cause.
Why: `docs/adr/0736-the-shift-ffmpeg-adds-to-a-part-of-the-frame-times-is-taken-out.md`.

#### Scenario: Offsets that grow in a file with an index

- **WHEN** a video of 150 frames at 25 frames per second has an index of all its fragments, and the largest negative
  offset is no frame in the first fragment and two in the second, or grows by one frame twice, or from one frame to two
- **THEN** frame n starts 40 n ms after the first, the last ends at 6 s and no slot is empty

#### Scenario: An index before each fragment

- **WHEN** such a video has an index of its own before each fragment
- **THEN** its frames have the same times

#### Scenario: Pictures in the sample table

- **WHEN** the movie box of such a video holds its first pictures, and they or those of the fragments have negative
  offsets
- **THEN** its frames have the same times, with an index and without one

#### Scenario: Pictures in the sample table and an edit list

- **WHEN** the movie box of such a video holds its first pictures with negative offsets, and its edit list shows the whole
  video, shows it after an empty edit, starts inside a frame, or leaves out frames in the middle
- **THEN** its frames have the times that the edit list gives the same pictures without fragments, and no slot is empty

#### Scenario: A time range across the place where the offsets grow

- **WHEN** the command checks such a video from 0.04 s to 1 s, or only to 1.04 s
- **THEN** its report gives the verdicts and times of the same pictures without fragments

#### Scenario: Equal offsets

- **WHEN** all fragments have the same largest negative offset, or the file has no index and no pictures in its sample
  table
- **THEN** the frame times are those FFmpeg gives

#### Scenario: Damage the correction does not need

- **WHEN** a fragment after pictures in the sample table states no decoding time, and no picture of the
  video has a negative offset
- **THEN** the video opens and the frame times are those FFmpeg gives

#### Scenario: Pictures FFmpeg leaves out

- **WHEN** FFmpeg marks pictures of a video with growing offsets to be left out, because it takes the times of the
  fragments from the `mfra` box after a mark of the Anevia packager and they then overlap
- **THEN** there is no verdict and the message says that fragments overlap

#### Scenario: A damaged fragment header in a file with an index

- **WHEN** the header of a `moof` box in a file with an index of all its fragments states a size of 4 bytes, and the
  command checks the file whole or with `--to`
- **THEN** there is no verdict and the message names the box

#### Scenario: Boxes that contradict each other

- **WHEN** two runs of the video track in an indexed file with growing offsets place their pictures at the same bytes
- **THEN** opening fails with an error that names them
