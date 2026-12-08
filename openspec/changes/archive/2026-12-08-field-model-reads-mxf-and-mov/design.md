## Context

See proposal.md for why. The field model needs, for every picture, its time and duration, its
field order, a known top row and which chroma rows belong to which field
(`PictureMetadata` in `seizurecheck-core`). `Source::presentation_proof` gave these for AVI and
MPEG-2 transport streams, and `None` with no reason for every other file.

## Goals / Non-Goals

**Goals:**

- Admit the containers of broadcast deliveries where the file states the timing.
- Carry the reason of every refusal to the user.

**Non-Goals:**

- MPEG program streams and H.264 in a transport stream (issues 613 and 614).
- Files whose pictures last for different times.

## Decisions

- **`ContainerClock`, read once at opening.** For MXF the check is FFmpeg's frame rate times its
  time base, one picture per edit unit; FFmpeg's time base is the inverse of the edit rate. For
  MP4 and MOV `mp4::sample_durations` reads the track's `stts` box, as `mp4.rs` already reads
  other boxes, so the clock is what the file states rather than FFmpeg's guess. Each picture's
  duration, after seizurecheck applies the edit list, must equal the one delta: an edit that
  shows part of a picture changes it. The `stts` box must be version 0 without flags and time as
  many samples as the `stsz` or `stz2` box holds; `sample_durations_of` reads the boxes of
  every MP4 and MOV file at opening and refuses a file that breaks this (ADR 0317), and the
  field model takes the durations from that reading.
- **MPEG-2 headers as in a transport stream.** Each MPEG-2 packet sent to the decoder in an MXF
  or MOV file must carry the `MpegPresentation` the transport stream path asks for, with the
  container's period. A packet without it refuses every picture output after it is sent, so
  the fields of the pictures already output stay measured.
- **FFmpeg keeps its default timing for MXF and MOV.** Turning off its fill-in left FFmpeg's MXF
  reader without times for DNxHD and durations for MPEG-2; the container clock checks the times
  FFmpeg gives instead.
- **The decoder's field order.** FFmpeg's MOV writer stated the opposite order in the `fiel`
  atom of the ProRes and MPEG-2 files written for this change, so the container's order would
  refuse or misorder them. The decoders of the four
  codecs set the flag from the coded picture.
- **`Unproved { condition, found }`.** `presentation_proof` and `source_metadata` return a
  `Result`, and `PresentationDecodeError::UnprovedSource` holds the reason. The CLI shows it as
  the condition, then what showed it in brackets.
- **`fields_not_measured` is skipped when absent,** so a progressive report keeps every byte.

## Risks / Trade-offs

- A container that states the other field order than the stream gets its fields measured in
  the stream's order only, which can count fewer changes between fields than a player that
  follows the container shows (issue 618).

- A decoder that flags a progressive picture interlaced gets its fields measured. Both fields
  then come from one moment, so motion adds no flash, though still detail one row high can fail
  in the fields as in ADR 0364, and the frames are still measured.
