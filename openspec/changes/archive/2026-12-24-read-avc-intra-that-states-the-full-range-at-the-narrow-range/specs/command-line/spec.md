# Spec Delta

## ADDED Requirements

### Requirement: The full range of AVC-Intra is listed as not followed

When the decoder does not follow the full range that an AVC-Intra stream states in its own set, each
verdict SHALL list that as the interpretation `avc-intra-full-range-not-followed`, and
`colour-without-a-tag` SHALL not name the range. Why:
`docs/adr/0506-the-full-range-an-avc-intra-stream-states-is-not-followed.md`.

#### Scenario: AVC-Intra that states the full range

- **WHEN** a user checks an AVC-Intra file whose own set states the full range and no other colours
- **THEN** every verdict lists `avc-intra-full-range-not-followed`, and `colour-without-a-tag` for the
  primaries, the transfer function and the matrix alone
