# Decision review

## Does this change make a lasting decision?

Yes. It decides how the FFmpeg build reaches a machine, what the decoding interface is, and how
the decoder reads everything a file leaves open or states in a way the analysis cannot use:
pixel formats, colour tags, transparency, frame times, looping, damage, containers, geometry and
streams. It also accepts a licence the dependency rules did not list.

## Decision records of this change

- Added docs/adr/0072-the-ffmpeg-archive-is-fetched-by-an-xtask-from-one-pin-file.md: one TOML
  file pins the release and a SHA3-256 digest per platform, and `cargo xtask fetch-ffmpeg`
  downloads, checks and unpacks.
- Added docs/adr/0073-decoding-is-an-iterator-of-frames-behind-one-type.md: `VideoFile` opens a
  file, reports its facts and is an iterator of frames or errors.
- Added docs/adr/0074-pixel-formats-are-read-through-ffmpegs-own-description.md: one reader for
  every layout, driven by FFmpeg's description of the format.
- Added docs/adr/0075-colour-tags-are-taken-as-stated-or-refused-by-name.md: stated tags are kept,
  unknown ones refused, missing ones filled in by a fixed rule.
- Added docs/adr/0076-transparent-pictures-are-put-on-a-white-backdrop.md: opacity is mixed with
  white, or black on request, in code values.
- Added docs/adr/0077-frame-times-are-exact-also-when-the-container-rounds-them.md: stored times,
  moved onto the frame grid when the time base cannot hold it.
- Added docs/adr/0078-animated-images-are-analysed-as-loops.md: frames repeat until 5 s after
  the first pass.
- Added docs/adr/0079-only-listed-containers-are-opened.md: a list of demuxers and the file
  protocol only.
- Added docs/adr/0080-an-error-in-ffmpegs-log-ends-the-decoding.md: an error-level log message is
  damage, next to return codes and flags.
- Added docs/adr/0081-rotation-and-pixel-shape-are-reported-not-applied.md: the stored
  picture is handed out as it is.
- Added docs/adr/0082-the-video-stream-is-the-one-ffmpeg-picks.md: FFmpeg's choice, or the stream
  the caller names, never an attached picture.
- Added docs/adr/0083-decoders-run-bit-exact-with-frame-threads.md: bit-exact options and frame
  threads, with the measured speed.
- Added docs/adr/0084-the-wtfpl-of-the-ffmpeg-bindings-is-accepted.md: an exception for the two
  binding crates, and ISC in the allowed list.
- Added docs/adr/0085-a-frame-missing-from-an-h264-stream-is-found-by-its-frame-numbers.md: the
  decoder reads the frame numbers of an H.264 stream itself and ends at a number that skips a
  frame.

## Records in force that this change relies on

- docs/adr/0005-dependency-updates-wait-seven-days-and-arrive-in-weekly-bundles.md
- docs/adr/0018-cpu-only-and-a-benchmark-instead-of-a-speed-target.md
- docs/adr/0024-ffmpeg-built-in-behind-a-small-interface.md
- docs/adr/0025-lgpl-obligations-for-the-built-in-ffmpeg.md
- docs/adr/0026-version-1-scope-files-in-verdicts-out.md
- docs/adr/0027-command-defaults-exit-codes-and-report.md
- docs/adr/0030-ffmpeg-helper-repo-and-platform-verification.md
- docs/adr/0036-analyse-the-whole-frame.md
- docs/adr/0042-photometric-model-per-standard-and-content-type.md
- docs/adr/0058-convert-ycbcr-to-rgb-code-values-of-the-same-depth-and-range.md
- docs/adr/0059-frames-own-their-samples-as-16-bit-values-and-are-checked-once.md
