## Decision review

[ADR 0313](../../../../docs/adr/0313-an-animated-png-longer-than-ffmpeg-s-probe-before-its-first-frame-is-read-as-an-animation.md)
records why seizurecheck repeats FFmpeg's APNG probe on the whole file and forces the APNG reader,
rather than raising the probe size or refusing the file, with the measurements on FFmpeg 9.0.2.
