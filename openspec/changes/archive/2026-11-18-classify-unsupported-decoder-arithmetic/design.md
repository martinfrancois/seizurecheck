# Design

At `ffi::Source::failed`, classify `ffmpeg::Error::PatchWelcome` as the existing `NotRead`
error. Keep the position and the existing diagnostic selection: the file's FFmpeg log, or
its error-code text when no log exists. Other errors retain their present classification.
Malformed escapes still return `InvalidData` and become `Damaged`.

Public decoder and CLI tests use four deterministic slice replacements in the canonical
MPEG-2 fixture. They cover saturation, IDCT arithmetic, an invalid escape and a supported
boundary. The command must return no verdict and write neither JSON nor HTML on refusal.
The current release pin is unchanged; the coefficient checks require a helper that returns
the typed errors. Tests are validated with the full helper candidate, separately from
publication. No analysis version or analysis-result digest changes.
