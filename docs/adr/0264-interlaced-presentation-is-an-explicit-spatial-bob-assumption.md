---
status: accepted
date: 2026-11-18
decision-makers: [martinfrancois]
consulted: []
informed: [Future maintainers]
---

# Interlaced presentation is an explicit spatial-bob assumption

Narrowed by [ADR 0364](0364-an-interlaced-file-is-measured-as-frames-and-as-fields.md): the
command measures the fields of every interlaced file the model admits, next to the stored
pictures, and `--presentation` is gone. Narrowed by
[ADR 0368](0368-the-field-model-reads-the-clock-of-mxf-mp4-and-mov-files.md): the model also
admits MXF, MP4 and MOV files, and takes the field order there from the decoder's flag on each
picture. Narrowed by [ADR 0425](0425-h264-transport-streams-need-a-time-for-each-frame.md) for H.264 frame pictures
in a transport stream. Narrowed by [ADR 0426](0426-mpeg-program-streams-time-pictures-in-display-order.md) to read the field clock
of a program stream when its sequence and packet times agree.
Narrowed by
[ADR 0414](0414-the-field-model-admits-mpeg-2-field-pictures.md): the model also admits MPEG-2
frames coded as pairs of field pictures in timed containers, taking the field order from the first
coded field picture and checking both field pictures' picture display extensions.
Narrowed by [ADR 0622](0622-the-fields-of-a-picture-of-another-size-are-enlarged-each-on-its-own.md):
the size, the shape and the colours of the pictures may change within the video.
Narrowed by [ADR 0623](0623-the-fields-of-motion-jpeg-are-its-pictures-in-order.md): the model also admits Motion
JPEG in AVI, MP4 and MOV, and takes the field coded first as the first in time. Narrowed by
[ADR 0624](0624-the-fields-of-uncompressed-avid-video-are-measured-in-the-order-they-are-stored.md): the same holds for
uncompressed Avid video. Narrowed by [ADR 0626](0626-a-picture-that-says-it-holds-two-fields-is-interlaced.md): for Canopus
HQ, HQA and HQX the order comes from the pictures, because the decoder flags none.

## Context and Problem Statement

[Issue 264](https://github.com/martinfrancois/seizurecheck/issues/264) records a field-rate
discriminator: 25 identical interlaced pictures at 25 pictures per second hold opposite fields
over 40% of the image. Stored-picture luminance analysis passes. Separating the fields gives
50 alternating full-height samples at 50 samples per second and a luminance failure. The file
does not identify the reconstruction used by every player. How should callers measure an
explicit field presentation without silently replacing stored-picture analysis?

## Decision Drivers

* Preserve raw decoder iteration and the default measurement.
* Keep each field's samples separate and preserve full image area.
* Establish exact durations, including the final picture, from source evidence.
* Use one reconstruction for library analysis, CLI clipping and still replay.
* Report the chosen assumption and the source identity of each reported sample.

## Considered Options

* Explicit spatial-bob-repeat with bounded source admission
* Default temporal deinterlacing
* Continue to measure stored pictures only

## Decision Outcome

Chosen option: "Explicit spatial-bob-repeat with bounded source admission", because it exposes
the field-rate discriminator without claiming that an unknown player uses that reconstruction.

Each field retains its own rows. Missing rows repeat the preceding row from that field, except
at the top boundary, where they repeat the following row. No opposite-field blend is allowed.
Full width, height and sample aspect ratio are retained. A top-first picture emits top then
bottom; bottom-first emits bottom then top. A progressive picture is emitted once. Reconstructed
frames are progressive and have a distinct prepared-sample type.

The first domain requires fixed field order and progressive/interlaced state, unchanged format,
no repeated fields, known row parity and exact consecutive source intervals. Unknown or repaired
timing is not a cadence proof. AVI stream scale/rate and MPEG-2 sequence frame rate are source
durations only when the decoded sequence corroborates that cadence exactly. Neither nominal
FFmpeg frame rate nor its last positive frame duration alone proves the final interval.

MPEG-2 frame pictures need field-aware chroma reconstruction. H.262 (2000), sections 6.1.1.3
and 6.1.1.8, assigns alternating rows of each component to the fields. Subsampled chroma must
be selected from the same field before conversion. Unknown crop parity or chroma assignment
is refused by the opt-in model. The existing refusal of MPEG-2 field pictures remains in force.
Generated transport-stream fixtures cover both field orders and reordered B pictures.
Their neutral chroma does not establish colored chroma row assignment; literal core tests
check non-neutral chroma independently.

This narrows [ADR0159](0159-the-report-names-moving-flashes-and-interlaced-fields-as-not-checked.md):
a successfully measured explicit field model omits the unchecked-field-flash notice, while
retaining its unknown-player limitation. Stored-picture reports keep that notice.

Per-picture field order is labelled decoder output. The AVI timing and raster proof does not
claim to independently parse FFV1 slice picture structures. A positive interlaced flag is
required for FFV1/AVI; an absent flag alone does not prove progressive origin. MPEG-2
syntax independently establishes progressive or interlaced frame-picture origin.

For transport streams the explicit source path disables generated timestamps, timestamp fill-in
and overflow correction before probing. Each decoded picture must match a unique stored PTS
and its packet-bound syntax. The bounded association retains at most 16 pending pictures.
Missing, duplicate or unmatched PTS, timestamp wrap, repeats and cadence gaps refuse the model.
The ordinary raw decoder retains its existing timestamp handling.

Explicit presentation refuses a partially consumed raw `VideoFile`, because renumbering the
remaining pictures would misidentify the source. Stored-picture iteration remains usable from
the current position. Clipped report counts include only offered samples, excluding a prepared
second field or a prefetched picture that analysis never receives. Failure provenance comes
from final mapped entries, including pattern failures, and uses their actual sample endpoints.
Report construction checks every failure identity, count, field, endpoint and still identity.
Still replay checks the same adapter's source identity and exact timestamp.

The report names the model and duration provenance, separates picture and sample counts, and
identifies source picture and field at reported failure and still locations. Flash and pattern
analysis measure the prepared sequence once. Time-range selection follows preparation.

All six analysis versions rise under [ADR 0032](0032-tool-version-and-analysis-version-per-standard.md)
because callers can select a measurement that changes their verdicts. Default verdicts remain
protected by their existing tests. Optional report additions raise the minor schema version
under [ADR 0060](0060-json-report-is-a-versioned-contract-with-a-generated-schema.md);
existing fields retain their meanings.

### Consequences

* Good, because callers can test a declared field reconstruction with exact source identity.
* Good, because one adapter prevents analysis and still replay from reconstructing differently.
* Bad, because valid files with unproved timing or field chroma remain outside this opt-in domain.
* Bad, because static interlaced stripes also alternate under repeat bob; the model cannot infer
  whether a source was static or a player would suppress that alternation.

### Confirmation

The public `presentation` tests check the TFF/BFF discriminator and literal reconstructed
samples. Decoder fixtures must establish field flags, source duration and chroma assignment.
Command tests must cover model selection, unsupported inputs, clipping and still replay.
The workspace tests check default verdicts and the report schema alongside the selected
presentation.

## Pros and Cons of the Options

### Explicit spatial-bob-repeat with bounded source admission

Callers select a named reconstruction that repeats same-field rows. Admission requires source
facts for timing, field order and chroma; unsupported cases return no verdict.

* Good, because the algorithm copies source values and has literal independent test oracles.
* Good, because it preserves raw iteration and makes the measurement assumption visible.
* Bad, because it is one declared reconstruction, not a universal model of displays.

### Default temporal deinterlacing

Run every decoded interlaced picture through a temporal deinterlacer before measuring it.
The issue's FFmpeg 9.0.2 BWDIF experiment emitted 50 frames but retained the woven comb in
interior outputs 1 through 48, so it did not preserve the exact field discriminator.

* Good, because such filters match a class of player pipelines.
* Bad, because they use information from other fields and do not establish a unique display.
* Bad, because making them the default changes existing measurement without an explicit choice.

### Continue to measure stored pictures only

Keep the current path and its documented interlaced-presentation limitation.

* Good, because the default meaning remains unchanged.
* Bad, because callers cannot measure the demonstrated field-rate sequence through the tool.

## More Information

[ITU-T H.262 (2000)](https://www.itu.int/rec/T-REC-H.262-200002-S/en), sections 3.56, 3.66,
6.1.1.1, 6.1.1.3, 6.1.1.8, 6.3.10 and 7.12, defines frame/field periods and component layout.
This record does not claim that field-coded pictures, telecine, variable frame durations or
unknown-player presentation are covered.
