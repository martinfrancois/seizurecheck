---
status: accepted
date: 2026-11-18
decision-makers: [implementing coding agent]
consulted: []
informed: [martinfrancois]
---

# FLV tags must fit and agree with their backward sizes

## Context and Problem Statement

[ADR 0234](0234-a-complete-flv-file-whose-metadata-ffmpeg-cannot-read-gets-a-verdict.md)
allows GStreamer's long metadata string when its AMF0 object reads whole and its file
size matches. [ADR 0222](0222-a-container-that-states-its-length-refuses-a-file-that-falls-short-of-it.md)
checks that size for other FLV files.
[Issue 250](https://github.com/martinfrancois/seizurecheck/issues/250) replaces 236 bytes
starting at byte 3225 of the 3461-byte GStreamer fixture. Its stated size still matches.
FFmpeg 9.0.2 yields two of its three frames without an error; the CLI exits 0.
The same overwrite at byte 1341 of the 1623-byte FFmpeg fixture also decodes without
an error. What independent evidence detects this damage without decoding the video twice?

## Decision Drivers

* The same file length does not establish a whole sequence of tags.
* Complete files of both writers must remain readable.
* Container framing can be checked without parsing codec payloads.

## Considered Options

* Check tag boundaries and backward sizes
* Rely on the metadata file size and FFmpeg's diagnostics

## Decision Outcome

Chosen option: "Check tag boundaries and backward sizes", because both writers record
these bounds and the overwrite contradicts them even when total file size is unchanged.
Read the FLV header offset, the initial zero previous-tag size, each eleven-byte tag
header, its unsigned 24-bit payload length and its following four-byte previous-tag size.
Require each tag and size field to fit and the backward size to equal header plus payload.
[Adobe's Video File Format Specification version 10, Chapter 1, pages 4 and 5](https://veovera.org/docs/legacy/video-file-format-v10-0-spec.pdf)
defines these fields.

Use the existing container-length path to report damage at EOF, after any intact decoded
frames, so the CLI returns no verdict. Keep ADR 0234's exact metadata-diagnostic exception
and its NUT and FFmpeg piped-index refusal decisions. This narrows ADRs 0222 and 0234:
a matching file size is insufficient when the tag chain contradicts it.

### Consequences

* Good, because both same-length overwrites get a damage error and no report.
* Good, because no original duration or frame count is invented.
* Bad, because opening an FLV also walks its tag headers, with work proportional to tag count.
* Neutral, because codec payload validation still belongs to FFmpeg. Damage that leaves a
  coherent tag chain and decodable but incomplete payloads is outside this check.

### Confirmation

`same_length_damage_to_the_last_flv_tag_is_refused` asserts two yielded frames and the
exact structural error for both writers. `same_length_flv_damage_leaves_no_json_report`
asserts CLI exit 2, empty verdict output and no report at a fresh JSON path.
`both_flv_writers_keep_their_three_intact_frames` holds the controls. Existing shortened
FLV and unindexed NUT tests retain their refusals. Regenerate with
`crates/seizurecheck-decode/tests/fixtures/generate.sh` and run the decoder digest test.

## Pros and Cons of the Options

### Check tag boundaries and backward sizes

Walk container framing with fixed-size reads, seeking over payloads, then let FFmpeg read
the video as before.

* Good, because malformed bounds are independent evidence that the file is damaged.
* Good, because memory use does not grow with payload size or tag count.
* Bad, because structurally valid replacement data still needs codec-level validation.

### Rely on the metadata file size and FFmpeg's diagnostics

Keep the existing size comparison and treat a successful FFmpeg EOF as complete decoding.

* Good, because no additional file walk is needed.
* Bad, because the two reproduced files satisfy those checks while losing the final frame.

## More Information

The fixture generator uses FFmpeg 8.1.3 and GStreamer 1.28.3; the decoder links FFmpeg 9.0.2.
The literal synthetic tail reproduces issue 250's damaged GStreamer SHA-256
`3bf5f92f9c39f8f7963db9a67124e29c10bdfef3ec1bdb04d11f5a0a863292d1`.
