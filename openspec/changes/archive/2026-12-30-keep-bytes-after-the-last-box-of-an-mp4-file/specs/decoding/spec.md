# decoding Specification Delta

## ADDED Requirements

### Requirement: Bytes after the last box of an MP4 file without fragments

Where the movie box of an MP4 or MOV file holds no Movie Extends Box and no Movie Fragment Box follows it, bytes after
the last box that form no box SHALL change neither the frames nor their times, with an edit list or without one. A file
with a Movie Fragment Box after its movie box SHALL count as fragmented. Why:
`docs/adr/0734-bytes-after-the-last-box-of-an-mp4-file-are-left-alone.md`.

#### Scenario: Zero bytes or text after the last box

- **WHEN** 4 zero bytes or a line of text follow the last box of a video of 18 frames without fragments whose edit
  list starts halfway through its first frame
- **THEN** the 18 frames and their times are those of the file without these bytes

#### Scenario: Text after the last box of a fragmented file

- **WHEN** a line of text follows the last box of a fragmented video of 18 frames with an edit list
- **THEN** decoding ends with a damage error that names the byte where the text starts

### Requirement: A cut inside the media data of an MP4 file without fragments

Decoding SHALL end with a damage error where a media data box after the movie box of an MP4 or MOV file without
fragments does not fit in the file, also when the file holds every picture. Why:
`docs/adr/0734-bytes-after-the-last-box-of-an-mp4-file-are-left-alone.md`.

#### Scenario: A cut in the sound after the last picture

- **WHEN** a video of 9 frames with sound and its movie box first is cut in the sound after its last picture, with an
  edit list or without one
- **THEN** decoding ends with a damage error that names the media data box, its size and the bytes that are left

#### Scenario: A cut at or in the last picture

- **WHEN** such a file is cut before its last picture or in it, with an edit list or without one
- **THEN** opening fails with an error that says the index places a frame beyond the end of the file
