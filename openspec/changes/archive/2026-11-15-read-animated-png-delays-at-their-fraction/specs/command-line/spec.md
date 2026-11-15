## ADDED Requirements

### Requirement: Rounded animated image delays are listed

When the decoder keeps FFmpeg's rounded frame delays of an animated image, each verdict SHALL
list that as an interpretation, with the number of frame delays rounded to 1/100,000 s.

#### Scenario: Animated image delays no time base holds

- **WHEN** a user checks an APNG file whose two frame delays are 65,520/65,521 s and
  65,518/65,519 s
- **THEN** every verdict lists the interpretation that 2 frame delays were rounded to 1/100,000 s
