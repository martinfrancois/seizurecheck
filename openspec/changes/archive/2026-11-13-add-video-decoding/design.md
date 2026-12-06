# Design

## Context

`seizurecheck-core` defines `Frame`, `FrameFormat`, `Timestamp` and `ColourDescription`, and its
analyser refuses a frame whose format differs from the first or whose timestamp does not rise. The
decode-only FFmpeg build is a release of a public helper repository, one archive per platform with
a SHA3-256 digest each. The machine the work is done on has no C compiler, so everything that
links runs in the CI container.

## Goals / Non-Goals

**Goals:**

- `VideoFile::open(path)` gives the facts of a file and is an iterator of
  `Result<Frame, DecodeError>`.
- The code values of the file reach the core unchanged: no colour conversion and no scaling by
  FFmpeg.
- The same file gives the same frames and times on Linux, macOS and Windows.
- A file that is damaged, or that seizurecheck cannot read correctly, is an error and never a pass.
- All unsafe code sits in one module.

**Non-Goals:**

- The command line, its options and exit codes.
- The fingerprint of the input file.
- De-interlacing: interlaced frames are handed out as stored, with their field order.
- HDR photometry: PQ and HLG tags are carried, and the core decides what it does with them.
- Any analysis.

## Decisions

- **The archive is fetched by an xtask** that reads `crates/seizurecheck-decode/ffmpeg-pin.toml`,
  downloads with `curl`, checks the SHA3-256 digest and unpacks into the directory `FFMPEG_DIR`
  names. `ci/check.sh` runs it before it compiles. Recorded in
  `docs/adr/0072-the-ffmpeg-archive-is-fetched-by-an-xtask-from-one-pin-file.md`.
- **One type, an iterator of frames.** Opening decodes the first frame, so the frame format is
  known before the analyser is built. Recorded in
  `docs/adr/0073-decoding-is-an-iterator-of-frames-behind-one-type.md`.
- **Modules.** `ffi` holds every call into FFmpeg and hands out pictures as rows of bytes plus
  plain facts. `picture` turns a picture into the core's pixels. `colour` turns tags into a colour
  description. `timing` turns stored times into exact ones. `video_file` ties them together and
  handles looping. `error` and `info` are the public types.
- **Pixel formats are read through FFmpeg's description of them**, so one reader covers all
  layouts. Recorded in
  `docs/adr/0074-pixel-formats-are-read-through-ffmpegs-own-description.md`.
- **Colour tags are taken as stated or refused by name**, and missing ones are filled in by
  content type and height. Recorded in
  `docs/adr/0075-colour-tags-are-taken-as-stated-or-refused-by-name.md`.
- **Transparency is mixed with a backdrop** in code values, white unless the caller asks for
  black. Recorded in `docs/adr/0076-transparent-pictures-are-put-on-a-white-backdrop.md`.
- **Frame times** come from the stored timestamps and move onto the frame grid when the
  container's time base cannot hold the grid. Recorded in
  `docs/adr/0077-frame-times-are-exact-also-when-the-container-rounds-them.md`.
- **Animated images repeat** until 5 s after their first pass, by opening the file again.
  Recorded in `docs/adr/0078-animated-images-are-analysed-as-loops.md`.
- **Only listed containers and the file protocol** are allowed. Recorded in
  `docs/adr/0079-only-listed-containers-are-opened.md`.
- **Damage** is any failed call, corrupt flag, index entry beyond the file, or error-level log
  message. The log callback is process-wide and routes each message to the file it belongs to.
  Recorded in `docs/adr/0080-an-error-in-ffmpegs-log-ends-the-decoding.md`.
- **Rotation, pixel shape and container cropping are not applied.** Recorded in
  `docs/adr/0081-rotation-and-pixel-shape-are-reported-not-applied.md`.
- **The stream is the one FFmpeg picks**, unless the caller names one. Recorded in
  `docs/adr/0082-the-video-stream-is-the-one-ffmpeg-picks.md`.
- **Decoders run bit-exact with frame threads.** Recorded, with the speed measurement, in
  `docs/adr/0083-decoders-run-bit-exact-with-frame-threads.md`.
- **Fixtures are generated**, not collected. `tests/fixtures/generate.sh` renders the test
  pattern with the workspace's own code, encodes it with a pinned FFmpeg in a container and
  damages copies. Each fixture has a pinned SHA3-256 digest of its decoded frames, and each
  lossless fixture is compared sample for sample with the frames `seizurecheck-testgen` renders.

## Risks / Trade-offs

- [Unsafe code reads untrusted files] → it is confined to `src/ffi/`, each block has a safety
  comment, the demuxers are limited to a list, and the review loop gets extra rounds.
- [An error-level log message that is not about damage would refuse an undamaged file] → none
  appears on the fixtures that must decode. A case found later is handled by name, with a test.
- [With frame threads the frame count before an error varies] → tests assert the kind of error
  and its message, not the count, except where the cause is found before decoding.
- [The stray-message rule makes one bad file fail others open in the same process] → accepted:
  refusing an undamaged file is the smaller harm, and the command opens one file.
- [The bindings are under the WTFPL] → accepted for the two crates only, recorded in
  `docs/adr/0084-the-wtfpl-of-the-ffmpeg-bindings-is-accepted.md`.
- [The helper recommends `ffmpeg-next` 9.1.0, which is younger than seven days] → 9.0.0 is used
  and passes on the three platforms. Renovate proposes the newer one after the wait.
