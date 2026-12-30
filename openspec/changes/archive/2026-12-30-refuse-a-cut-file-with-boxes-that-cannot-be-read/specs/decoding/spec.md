# decoding Specification Delta

## ADDED Requirements

### Requirement: A cut file with boxes that cannot be read

Where the container shows that a file is cut and the decoder cannot read the edit list, the sample table, the sample
descriptions or the colours in its boxes, opening SHALL fail with a damage error that names what cannot be read and
the cut. A cut file whose boxes can be read SHALL yield the frames before the cut with the times of its edit list. Why:
`docs/adr/0735-a-cut-file-with-boxes-seizurecheck-cannot-read-does-not-open.md`.

#### Scenario: An edit list that cannot be read

- **WHEN** an MP4 file, with fragments or without, is cut in the sound after its last picture, and its edit list box
  states 2 edits and holds 1
- **THEN** opening fails with a damage error that names the edit list box and the media data box that does not fit

#### Scenario: A time range before the cut

- **WHEN** the command checks only a range of such a file that ends before the cut
- **THEN** it gives no verdict

#### Scenario: An edit list that can be read

- **WHEN** the edit list box of such a file is whole and its edit starts 1 s into the media
- **THEN** the frame at 1 s is yielded at 0, and the later frames follow it until decoding ends with a damage error

### Requirement: Fragments behind a box that does not fit

In a fragmented file with an edit list, the decoder SHALL also search the fragments behind the start of a top-level box
that does not fit for a negative composition offset. Opening SHALL fail where one has such an offset or cannot be
read. Why: `docs/adr/0735-a-cut-file-with-boxes-seizurecheck-cannot-read-does-not-open.md`.

#### Scenario: A cut inside a fragment's header

- **WHEN** a fragmented file with an edit list is cut in the Movie Fragment Box of a later fragment, before
  what that box holds on the video track
- **THEN** opening fails with a damage error that names that box

### Requirement: A track outside the movie box

Opening SHALL fail where the movie box of an MP4 or MOV file does not hold the track the video is read from, unless the
video is the picture of a still image that no track holds. Why:
`docs/adr/0735-a-cut-file-with-boxes-seizurecheck-cannot-read-does-not-open.md`.

#### Scenario: A movie box that ends before its track

- **WHEN** the movie box of a video with an edit list states a size of 8 bytes, in a whole file or in one cut in the
  sound after its last picture
- **THEN** opening fails with an error that names the track, before any frame
