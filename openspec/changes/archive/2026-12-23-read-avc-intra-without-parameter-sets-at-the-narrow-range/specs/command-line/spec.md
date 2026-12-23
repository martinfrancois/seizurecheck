# Spec Delta

## ADDED Requirements

### Requirement: AVC-Intra without parameter sets is listed

When FFmpeg decodes the first picture of an H.264 stream with a sequence parameter set it made up, each
verdict SHALL list that as the interpretation `avc-intra-without-parameter-sets`, which says that players
that use FFmpeg show the full range and that seizurecheck measured the narrow range. Why:
`docs/adr/0505-avc-intra-without-parameter-sets-is-read-as-a-stream-without-colour-tags.md`.

#### Scenario: A stream without parameter sets

- **WHEN** a user checks an AVC-Intra file whose stream carries no parameter sets
- **THEN** every verdict lists `avc-intra-without-parameter-sets`, and `colour-without-a-tag` for the
  colour properties the container does not state

#### Scenario: A stream with parameter sets of its own

- **WHEN** a user checks an AVC-Intra file whose stream brings its own sets before its first slice
- **THEN** no verdict lists `avc-intra-without-parameter-sets`
