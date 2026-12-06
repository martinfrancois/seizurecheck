# Design

## Approach

- `asf::held_frames` reads the whole data packets of an ASF file whose packets all have
  one size. In each it reads the payload headers the packet states and counts the payloads of
  the video stream that end a media object, and each object in a payload of compressed objects.
  A packet it cannot follow gives the file no count.
- The FFmpeg reader takes the count when it opens the file, for the stream number FFmpeg gives
  the video stream. After the last packet, and after the check of ADR 0222, it ends with "seizurecheck
  does not read" where it handed on fewer packets of the video than the count.
- H.264, HEVC, MPEG-4 Part 2 and MPEG-2 video get no count: FFmpeg's ASF reader parses them, or
  drops MPEG-2 objects of zeros, and its packets are no count of the media objects.
- The packets of a file written as it was sent or to a pipe run to the end of the file. A frame
  cut off with the file ends in no whole packet and does not count.

## Why not take `asf_o`

FFmpeg's second ASF reader read no frame of any file of the trial, FFmpeg's own included. ADR
0230 has the trial.
