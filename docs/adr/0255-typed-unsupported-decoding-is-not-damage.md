---
status: accepted
date: 2026-11-18
decision-makers: [implementing coding agent]
consulted: []
informed: [martinfrancois, Future maintainers and coding agents working on this repository]
---

# Typed unsupported decoding is not damage

## Context and Problem Statement

[Issue 145](https://github.com/martinfrancois/seizurecheck/issues/145) describes legal MPEG
coefficients that FFmpeg's selected integer reconstruction does not handle correctly.
The helper candidate returns `AVERROR_PATCHWELCOME` for unsupported coefficient saturation
or IDCT arithmetic, and `AVERROR_INVALIDDATA` for malformed coefficient escapes.
`ffi::Source::failed` currently turns both into `Damaged`. How should that distinction
reach callers without depending on diagnostic wording?

## Decision Drivers

* A legal stream outside the decoder's supported arithmetic is not a damaged file.
* Refused decoding gives no verdict or report.
* Preserve FFmpeg's diagnostic and the byte/frame position.
* Keep the existing public error variants and deterministic integer decoding contract.

## Considered Options

* Map the typed unsupported error to `NotRead`
* Keep every FFmpeg failure as `Damaged`
* Infer unsupported arithmetic from FFmpeg's log text

## Decision Outcome

Chosen option: "Map the typed unsupported error to `NotRead`", because FFmpeg already
provides a stable error value for an unimplemented operation. The Rust binding names it
`ffmpeg::Error::PatchWelcome`. Its numeric value is -1163346256; no numeric constant is
copied into the mapping. `InvalidData` keeps the damaged-file path.

The existing diagnostic selection is unchanged: retain the file's logged message when
present, otherwise use the error's text. No new diagnostic is invented, translated or
matched. `NotRead` also covers unsupported reconstruction arithmetic, not just syntax
layouts. A future decoder can add that support without changing this error contract.

The helper's refusal does not implement normative saturation or a different transform.
The error mapping changes no analysis version. The consumer pin now includes the
helper's coefficient and transform checks. The release archives were verified
separately; this record's initial mapping tests do not substitute for that
verification or the final consumer checks.

### Consequences

* Good, because callers distinguish unsupported legal input from malformed input.
* Good, because the command's existing no-verdict/report handling applies unchanged.
* Bad, because the selected decoder still refuses some legal MPEG streams.

### Confirmation

`tests/decode/coefficients.rs` checks both typed outcomes and a supported coefficient
boundary. The command test checks exit 2, empty standard output, the error kind and
absence of JSON/HTML reports. The fixtures replace only the first slice of the canonical
64x32 MPEG-2 stream; their generator and encoded values are documented beside them.
Validation used the full GNU helper archive built from commit
`5fc8fd79a5135d592b0b957e6b8506219afc3faa`, with patch archive SHA-256
`25ceb9ba786cd44599a47fc06b91f2c722b05ae08ee1365d0368f37f7470591d`.
The public API and command regressions failed before the mapping change and passed after it;
all 426 existing decoded-fixture digests stayed unchanged. These checks need that
coefficient-checking helper. The pinned release holds it now, so they run on the pinned build.

## Pros and Cons of the Options

### Map the typed unsupported error to `NotRead`

Preserve the helper's error category through the existing API.

* Good, because the decision does not depend on log formatting.
* Neutral, because error positions and diagnostics keep their existing behavior.

### Keep every FFmpeg failure as `Damaged`

Keep the old mapping unchanged.

* Bad, because a legal stream is described as damaged solely because the selected transform
  cannot decode it correctly.

### Infer unsupported arithmetic from FFmpeg's log text

Recognize an arithmetic diagnostic and change the error category.

* Bad, because a log is not the typed API contract and its wording can change independently.
