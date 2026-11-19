## Why

Stored-picture measurement misses field-rate flashes under a declared interlaced presentation.
Issue 264 provides exact TFF/BFF oracles and demonstrates that temporal BWDIF does not preserve
the counterexample. An explicit same-field spatial model is justified without replacing the default.

## What Changes

- Add an opt-in spatial-bob-repeat model and one reusable presentation adapter.
- Preserve raw VideoFile iteration and add per-picture source/timing/field metadata.
- Report the reconstruction assumption, source picture and field, and separate sample counts.
- Use the same preparation for library analysis, CLI clipping and still replay.
- Prove FFV1 v3/AVI first, and extend MPEG-2 frame-coded inputs where sequence timing and chroma are established.
- Refuse unsupported opt-in cases precisely; keep default stored-picture behaviour and its limitations.

## Capabilities

### New Capabilities

- `field-presentation`: deterministic explicit field reconstruction and supported-domain checks.

### Modified Capabilities

- `decoding`: retain per-picture source metadata with explicit provenance.
- `command-line`: select the model and replay the same presentation samples.
- `report`: name the model and source identity without conflating pictures and samples.
- `flash-analysis`: record the chosen presentation and analysis-version policy.

## Impact

Core presentation types, decoder metadata, CLI pipeline/replay and additive report fields.
ADR0264 records the declared reconstruction and source limits. No FFmpeg filter, new dependency,
default preprocessing, threshold adjustment or claim of universal interlace coverage is introduced.
