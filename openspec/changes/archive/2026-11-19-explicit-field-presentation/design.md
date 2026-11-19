## Public boundary

Keep raw `VideoFile` iteration unchanged. Add source-picture iteration that retains each
picture's field flags, repeated-field count, original timestamps and duration, resolved
timestamp and its provenance. The first cached picture retains the same metadata.
The core owns the sole presentation adapter; the decoder supplies independently established
source metadata. The CLI and still replay use that adapter rather than implementing bob again.

The adapter accepts source pictures and emits a distinct presentation-sample type. The checked
fixed-state descriptor maps sample indices to source picture and field without retaining an
entry per picture. Top-first and bottom-first sources produce two samples per picture;
progressive sources produce one. Changes of state or order are refused in the initial domain.

## Exact time

Each picture needs a positive duration established independently of timestamp interpolation.
AVI stream-header scale/rate and MPEG-2 sequence frame rate are the initial candidates. The
decoder retains the origin, and the adapter checks exact consecutive timestamps and duration.
The last picture uses the same verified source cadence; it does not extrapolate the last gap.
All half-duration calculations use checked integer arithmetic and rational timebase refinement.
An unrepresentable time is an unsupported-presentation result.

## Field samples and chroma

For RGB and 4:4:4, retain selected rows and repeat the preceding selected row at missing rows,
except that the top boundary repeats the following selected row. Full height and aspect ratio
remain unchanged. SDR is the first supported photometric domain.

MPEG-2 4:2:0 requires a separate proof before admission. H.262 (2000), sections 6.1.1.3 and
6.1.1.8, assigns alternating rows of each component to the two fields. Reconstruction therefore
selects chroma from the same field before conversion; progressive 2-by-2 expansion is not valid
for this operation. Require the applicable picture-coding flags and known crop parity, and
test chroma with distinct literal values in each field. Field-coded MPEG-2 pictures remain
outside the decoder's existing supported syntax. Repeated fields and changing cadence remain
outside this presentation model.

## Reports and versions

Reports name `spatial-bob-repeat`, source and analysis formats, duration provenance and both
picture and sample counts. Failure and still locations include source picture and field as well
as presentation index and exact time. Default reports retain their existing meanings.
Additive optional fields raise the schema minor version under ADR0060. If integration requires
changing an existing field's meaning, raise the major version instead; do not relabel a source
picture index as a presentation index.

The new model changes verdicts under all six rule sets. Raise all six analysis versions under
ADR0032, while retaining default-result evidence. Both flash and pattern checks measure the
prepared sequence once. Time-range gating follows preparation, and still replay verifies the
same identity and time.

## Verification order

Start with the public core TFF/BFF discriminator, then literal reconstruction and refusal
controls. Prove generated FFV1 v3/AVI metadata and CLI/replay behavior. Add common MPEG-2
frame-coded fixtures only after duration, field flags and chroma provenance are established.
Retain the raw-picture pass and explicit-model fail as separate assertions. Archive the spec,
run native review and complete local CI on the final commit.
