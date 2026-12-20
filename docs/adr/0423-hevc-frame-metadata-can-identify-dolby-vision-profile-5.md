---
status: accepted
date: 2026-12-19
decision-makers: [implementing coding agent]
consulted: []
informed: [martinfrancois, Future maintainers and coding agents working on this repository]
---

# HEVC frame metadata can identify Dolby Vision profile 5

## Context and Problem Statement

[Issue 502](https://github.com/martinfrancois/seizurecheck/issues/502) describes two copies of
a Dolby Vision profile 5 video. A bare HEVC stream and an MP4 copy both lost the configuration
that [ADR 0342](0342-a-dolby-vision-video-whose-base-layer-is-compatible-with-nothing-gets-no-verdict.md)
checks when the file opens. The metadata on the frames survived. Without the reshaping it
describes, a profile 5 picture is unsuitable for display. How should the decoder distinguish
those pictures from a base layer a player can show?

## Decision Drivers

* A verdict must describe pictures a viewer can see.
* Profile 8 can carry frame metadata too. Its HDR10, HLG or SDR base layer still needs a verdict.
* The first frame need not carry the metadata.

## Considered Options

* Use FFmpeg's profile 5 test on each HEVC frame without a stream configuration
* Refuse every such stream with Dolby Vision frame metadata
* Keep checking only the configuration

## Decision Outcome

Chosen option: "Use FFmpeg's profile 5 test on each HEVC frame without a stream configuration",
because it distinguishes the profile that needs reshaping while keeping the verdict on a
compatible base layer. This narrows ADR 0342 for HEVC without a configuration.

FFmpeg 9.0.3 uses `ff_dovi_guess_profile_hevc` in `libavcodec/dovi_rpu.c` when its HEVC decoder
has no stated profile. The pair `vdr_rpu_profile` 0 and `bl_video_full_range_flag` 1 indicates
profile 5. Both fields belong to the metadata header. The colour range of the video itself
does not tell the profile.

Read the header of `AV_FRAME_DATA_DOVI_METADATA` at the offset FFmpeg supplies in
`AVDOVIMetadata`. The bindings omit the header type. Its prefix follows the C layout in
`libavutil/dovi_meta.h`. A header outside the supplied data gives no verdict. On a match,
refuse that frame before returning it. Earlier pictures remain available to library callers.

### Consequences

* Good, because extracting HEVC from a profile 5 video no longer hides its need for reshaping
  when FFmpeg still supplies the metadata.
* Good, because a compatible base layer retains its colours and samples.
* Bad, because the check depends on FFmpeg decoding the metadata. A frame with no decoded
  metadata supplies no evidence of profile 5.
* Neutral, because this changes which files get a verdict. It changes no pass to a fail or
  fail to a pass, so the analysis versions stay the same.

### Confirmation

Run `cargo test --locked -p seizurecheck-decode dolby_vision` and
`cargo test --locked -p seizurecheck-cli --test reports dolby_vision`. The two bare streams
carry metadata only on the third picture. The profile 5 run ends there with no verdict.
The HDR10 run gives a verdict for each rule set.

## Pros and Cons of the Options

### Use FFmpeg's profile 5 test on each HEVC frame without a stream configuration

Read the two fields of each decoded metadata header before handing out the frame.

* Good, because FFmpeg parses the bitstream and seizurecheck checks only the fields it needs.
* Bad, because a change to FFmpeg's header layout needs a matching change in the decoder.

### Refuse every such stream with Dolby Vision frame metadata

Stop on the first frame that carries this metadata, regardless of its header.

* Good, because this needs no knowledge of the header layout.
* Bad, because it also refuses the HDR10 test stream whose pictures need no reshaping.

### Keep checking only the configuration

Leave the entire decision at the point where the decoder chooses the stream.

* Good, because no per-frame check is needed.
* Bad, because the configuration disappears in the two HEVC copies while profile 5
  still needs reshaping.
