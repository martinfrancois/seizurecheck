## ADDED Requirements

### Requirement: An error about a stream that is never the video

The decoder SHALL NOT end with an error for a message the decoding library logs from one of its
own decoders for an audio, a subtitle or an attached stream, as no such stream is analysed. Every
other message SHALL end the decoding as damage, also one that names no stream. Why:
`docs/adr/0191-an-error-about-a-stream-seizurecheck-does-not-analyse-does-not-end-the-decoding.md`.

#### Scenario: Audio that starts inside a frame

- **WHEN** an MPEG transport stream or an MPEG program stream of 9 frames holds MPEG audio whose
  first packet starts inside an audio frame
- **THEN** the 9 frames are yielded and no error

#### Scenario: Damage to the audio and the video

- **WHEN** the same transport stream also has the data of a video packet overwritten
- **THEN** decoding ends with an error that quotes the video decoder

### Requirement: Only the video stream is read

The decoder SHALL let the decoding library look at every stream of a file while the file opens,
and SHALL then tell it to leave out the packets of every stream but the video it decodes, also of
a stream the container adds later. Why:
`docs/adr/0191-an-error-about-a-stream-seizurecheck-does-not-analyse-does-not-end-the-decoding.md`.

#### Scenario: Frames and times stay the same

- **WHEN** a file with audio is decoded
- **THEN** the stream picked, the frame rate, the frames and their times are the ones the
  library gives when it reads every stream
