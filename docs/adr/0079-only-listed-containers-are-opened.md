---
status: accepted
date: 2026-11-14
decision-makers: ["implementing coding agent, under martinfrancois's autonomy rule of 2026-11-13"]
consulted: []
informed: [martinfrancois, Future maintainers and coding agents working on this repository]
---

# Only listed containers are opened

## Context and Problem Statement

seizurecheck reads files from people it does not know. FFmpeg finds the reader for a file by looking
at its content, and the pinned build has every demuxer switched on. Some of them read a text file
that names other files and open those: playlists, the concatenation script, numbered picture
sequences, subtitle and metadata scripts. A file handed to seizurecheck could make it open another
file on the machine and report on it. Which files does the decoder let FFmpeg open?

## Decision Drivers

* A file must never make seizurecheck open a file nobody named.
* The error for a file that is not accepted must say so plainly.
* The containers video and animated images really come in must work.

## Considered Options

* Allow a list of containers and only the file protocol
* Block a list of dangerous demuxers
* Allow every demuxer the build has

## Decision Outcome

Chosen option: "Allow a list of containers and only the file protocol", because a list of what
is allowed stays correct when a new FFmpeg version adds a demuxer, and a list of what is blocked
does not.

* The decoder passes FFmpeg a list of demuxers: MP4 and QuickTime, Matroska and WebM, AVI, MPEG
  transport and program streams, bare MPEG video, H.264, HEVC and AV1 streams, IVF, NUT, FLV, ASF,
  MXF, Ogg, GIF, APNG, animated WebP, and single WebP, PNG and JPEG pictures.
* A single picture is on the list although seizurecheck analyses no still images
  ([ADR 0026](0026-version-1-scope-files-in-verdicts-out.md)). The decoder hands it out as one
  frame, so its caller can tell a still image from a file in an unknown container and say
  which of the two it met.
* A name comes onto the list together with a fixture that the decoder reads through it and a
  row for that fixture in the test named under Confirmation. `seizurecheck_decode::containers()`
  gives the list to a caller, for a message or for the documentation.
* The only protocol is `file`, and the path is passed with that prefix, so a path can never be
  read as an address or as another protocol. The pinned build has no network protocol in any
  case.
* A path that is not valid UTF-8 is refused, because FFmpeg takes its file name as UTF-8.

### Consequences

* Good, because a playlist or a concatenation script is refused as a file that is no video.
* Good, because the demuxers seizurecheck runs on untrusted input are a known set, and the fixtures
  hold a file for each.
* Bad, because a real video in a container outside the list is refused: RealMedia, raw DV, GXF,
  AV1 in its Annex B form, for which the FFmpeg that makes the fixtures has no writer, and
  others. An addition is a name in the constant, a fixture and a test row, after a look at
  whether the demuxer opens other files.
* Bad, because file names in a legacy encoding cannot be opened on Linux.

### Confirmation

`a_list_of_other_files_is_not_opened` and `a_file_that_is_no_video_does_not_open` in
`crates/seizurecheck-decode/tests/decode/refusals.rs`, and `every_container_on_the_list_is_read` in
`tests/decode/facts.rs`, which decodes one file per reader and fails when a name of the list
has no row. The list is the constant `CONTAINERS` in `crates/seizurecheck-decode/src/ffi/mod.rs`.

## Pros and Cons of the Options

### Allow a list of containers and only the file protocol

FFmpeg's `format_whitelist` and `protocol_whitelist` options name what may be used.

* Good, because FFmpeg enforces both lists itself, also for a file that one demuxer hands to
  another.
* Bad, because the list needs care with every container users ask for.

### Block a list of dangerous demuxers

Every demuxer would be allowed except the ones known to open other files.

* Good, because more files would open.
* Bad, because the list would have to be checked against every new FFmpeg version, and one
  missed demuxer is a hole.

### Allow every demuxer the build has

The decoder would open whatever FFmpeg recognises.

* Good, because it needs no list.
* Bad, because the concatenation script alone lets a text file name any path on the machine.
