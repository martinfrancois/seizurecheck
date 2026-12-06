---
status: accepted
date: 2026-11-16
decision-makers: ["implementing coding agent, under the owner's autonomy rule of 2026-11-13; the owner has yet to confirm it"]
consulted: []
informed: [martinfrancois, Future maintainers and coding agents working on this repository]
---

# An error about a stream seizurecheck does not analyse does not end the decoding

## Context and Problem Statement

[ADR 0080](0080-an-error-in-ffmpegs-log-ends-the-decoding.md) ends the decoding at any message
FFmpeg logs at error level, whichever stream it is about. While a file opens,
`avformat_find_stream_info` in FFmpeg's `libavformat/demux.c` opens a decoder of its own for each
stream and decodes packets of each (`try_decode_frame`) until it knows what the container does not
state. It always decodes at least the first packet of an audio stream whose decoder sets the
channel layout itself (`AV_CODEC_CAP_CHANNEL_CONF`), as the MPEG audio decoders do. A recording
cut out of a longer stream usually starts its audio in the middle of an audio frame. The MPEG
audio decoder then logs "Header missing" at error level, and seizurecheck refused the whole file as
damaged although every picture decodes
([issue 134](https://github.com/martinfrancois/seizurecheck/issues/134)). Two samples of FFmpeg's test
suite, `mpeg2/t.mpg` and `probe-format/roundup997`, were refused that way too.

seizurecheck analyses pictures alone ([ADR 0160](0160-a-verdict-judges-the-pictures-and-viewer-warnings-stay-out-of-the-report.md)).
Can it leave the other streams alone without losing any sign of damage to the pictures, and
without changing what FFmpeg finds out about the video?

## Decision Drivers

* No message about the pictures may be lost: damage must end the decoding
  ([ADR 0080](0080-an-error-in-ffmpegs-log-ends-the-decoding.md)).
* A message that cannot be tied to a stream for certain must end the decoding.
* The stream FFmpeg picks, the frames, their times and every verdict on files that got one
  before must stay the same
  ([ADR 0082](0082-the-video-stream-is-the-one-ffmpeg-picks.md)). seizurecheck's clock takes the
  frame rate FFmpeg estimates while it looks at the file, so what FFmpeg reads then matters.
* What seizurecheck does not analyse should not be read or decoded, where that changes nothing else.

## Considered Options

* Drop the messages of FFmpeg's own decoders for audio, subtitle and attached streams, and leave
  out the packets of every other stream once the video is picked
* Also leave out the packets of audio, subtitle and attached streams before FFmpeg looks at the
  file
* Forbid the audio and subtitle decoders with FFmpeg's `codec_whitelist`
* Keep refusing such files

## Decision Outcome

Chosen option: "Drop the messages of FFmpeg's own decoders for audio, subtitle and attached
streams, and leave out the packets of every other stream once the video is picked", because it is
the only option that gives these files a verdict and leaves FFmpeg's view of every other file as
it was. Leaving the streams out before FFmpeg looks at the file changed the frame rate, the frame
times or the outcome of 8 of 223 files, see More Information. This narrows
[ADR 0080](0080-an-error-in-ffmpegs-log-ends-the-decoding.md): its rule now covers every message
but those of FFmpeg's own decoders for audio, subtitle and attached streams.

* FFmpeg looks at the file as before, and decodes the first packets of every stream.
* A message whose context is one of FFmpeg's own decoder contexts (`opaque` not set by seizurecheck)
  for an audio, a subtitle or an attached stream (`codec_type`) is dropped. Such a context
  decodes that stream and nothing else, and the parser of the stream logs through it too.
* Every other message ends the decoding as before: seizurecheck's own decoder, the decoder contexts
  FFmpeg opens for video and data streams, the demuxer, bitstream filters, and any message that
  names no context. A demuxer's message about an audio stream is among them, because a format
  context does not say which stream a message is about.
* Once the video stream is picked, every other stream is marked `AVDISCARD_ALL`, other video
  streams included, and so is a stream the container adds later, at its first packet. Most
  demuxers then skip those packets, and FFmpeg parses none of them.

### Analysis versions

No version moves, as in [ADR 0185](0185-every-mpeg-sequence-end-code-is-checked-and-a-sequence-header-keeps-its-values.md).
Every file this change affects had no verdict before, and the pinned results of the fixtures,
the reference set and the real footage stay the same.

### Consequences

* Good, because a recording whose audio starts inside a frame gets a verdict, and so does one
  with damaged audio or subtitles and undamaged pictures.
* Good, because damage that hits the video too ends the decoding, from the video decoder or the
  demuxer: `damaged-audio-and-video.ts` is refused with `mpeg2video: end mismatch`.
* Good, because the frame rate, the frame times and the stream FFmpeg picks are the ones it found
  before, for every file.
* Bad, because FFmpeg still decodes the first packets of each audio stream while it looks at the
  file. Keeping it from that changed what it found about the video.
* Bad, because an error of a second video stream that FFmpeg decodes while it looks at the file
  refuses the file: FFmpeg's decoder contexts for video name no stream, and the stream to read is
  picked only after FFmpeg looked at all of them. That refuses an undamaged picture, never passes
  a damaged one.
* Neutral, because a damaged audio or subtitle stream is not mentioned in the report: a verdict
  judges the pictures.

### Confirmation

`crates/seizurecheck-decode/tests/decode/other_streams.rs`:
`audio_that_starts_inside_a_frame_leaves_the_video_alone` decodes the audio fault in a transport
and in a program stream, and `damage_that_hits_the_video_too_ends_the_decoding` refuses the same
fault with damaged video. The unit tests in `crates/seizurecheck-decode/src/ffi/log.rs` list which
decoder contexts' messages are dropped. `damaged_container_structure_is_reported` in
`tests/decode/refusals.rs` refuses damage that only the demuxer reports, in messages that name no
stream. `every_fixture_decodes_to_its_pinned_digest` pins the frames and times of every fixture.

## Pros and Cons of the Options

### Drop the messages of FFmpeg's own decoders for audio, subtitle and attached streams, and leave out the packets of every other stream once the video is picked

The log callback drops what FFmpeg's own decoders for these streams report, and the decoder marks
the other streams after the pick.

* Good, because FFmpeg looks at the file as before.
* Good, because the messages it drops come from a decoder that decodes one stream, and that
  stream is never the video.
* Good, because the demuxer reads only the video's packets once the decoding starts, where it
  honours the mark.
* Bad, because FFmpeg decodes the start of every audio stream while it looks at the file.

### Also leave out the packets of audio, subtitle and attached streams before FFmpeg looks at the file

The decoder would open the container with `avformat_open_input`, mark the audio, subtitle and
attached streams it lists, and only then call `avformat_find_stream_info`.

* Good, because FFmpeg reads and decodes none of those packets where the container lists its
  streams up front. It still opens decoders for them.
* Bad, because FFmpeg never finds the parameters of the marked streams and reads on to its
  limits, and without the packets of these streams it found other facts about the video. Of 223
  files, it lost the frame rate and the frame times of `mss1/screen_codec.wmv`, moved the last
  frame of `g2m/g2m3.asf` from 20,039 ms to 20,060 ms, found a frame rate for
  `mxf/Meridian-Apple_ProResProxy-HDR10.mxf` where it found none before, and refused five files
  that decoded before, because the index placed a frame beyond the end of the file or the file
  ended early.
* Bad, because a program stream lists no stream before FFmpeg reads its packets, so the messages
  would have to be dropped anyway.

### Forbid the audio and subtitle decoders with FFmpeg's `codec_whitelist`

`avformat_find_stream_info` takes options for each stream it knows, and a `codec_whitelist`
without the stream's decoder would keep FFmpeg from opening one for it.

* Good, because no audio would be decoded where the container lists its streams up front.
* Bad, because FFmpeg could not find the parameters of those streams either, as in the option
  above, where that made it read on and find other facts. This option was not measured itself.
* Bad, because a stream FFmpeg finds while it looks at the file gets no options, and
  `avcodec_open2` logs every decoder it refuses at error level, so the messages would have to be
  dropped anyway.

### Keep refusing such files

Every error message ends the decoding, as ADR 0080 decided.

* Good, because nothing changes.
* Bad, because a broadcast recording, the files seizurecheck is for, gets no verdict for a fault in a
  stream that cannot change one.

## More Information

FFmpeg 9.0.2. Files whose audio starts inside a frame: `audio-starts-inside-a-frame.ts` and
`audio-starts-inside-a-frame.mpg` from `generate.sh`, MPEG-2 video and MPEG-1 Layer II audio.
Before this decision both were refused with "Header missing" from `mp3float` or `mp2`.

The 223 files of the comparison are the 209 samples of FFmpeg's test suite that hold a video
stream and an audio, subtitle or data stream, by `ffprobe`, and 14 files made with FFmpeg 8.1.3
from its `testsrc2` and `sine` sources. Those are MPEG-2 and H.264 video at 23.976 to 50 frames a
second with MP2, AAC, AC-3 and Vorbis audio in transport and program streams, FLV, MP4 and
Matroska. Among them are audio that starts 2 s before the video, a mux delay of 3 s, frame times
that change pace, and 30 s of video. For each file the stream picked, the frame rate, the time
base, the number of frames, the time of the last frame and a digest of all frames were compared
with `main` at e06bed5. With the chosen option they are the same for every file. One sample,
refused by both builds, words its damage differently from run to run.

The fixtures, the 29 files of the real footage list and the verdicts of
`cargo xtask real-footage` on its 49 clips are the same too.

Files made with FFmpeg 8.1.3 to test the rule, MPEG-2 video of 64 by 32 pixels, and what the
decoder does with them:

| File | Result |
| --- | --- |
| Video and MPEG audio in a transport stream, one video packet left out | refused at frame 23: the container marks the packet as corrupt |
| The same, one audio packet left out instead | all frames decoded |
| Video and SubRip subtitles in Matroska, and the text replaced by bytes that are not UTF-8 | all frames decoded, both files |
| Video and `mov_text` subtitles in MP4, and the length of the text broken | all frames decoded, both files |
| Video and a time code track, a stream of data, in QuickTime | all frames decoded |
| Two video streams in a transport stream | all frames of stream 0 decoded |
| The same, the first packet of the first video stream overwritten with 0x55 bytes | refused: the stream starts in the middle of a picture |
| The same, the first packet of the second video stream overwritten with 0x55 bytes | refused as damaged: `mpeg2video: Invalid frame dimensions 0x0.`, from FFmpeg's decoder for the second stream |
