# Design

## Context

FFmpeg's GIF, APNG and WebP demuxers read the count but keep it in their private context. GIF
counts the plays after the first, APNG and WebP count every play, and all three take 0 for ever.
See proposal.md.

## Goals / Non-Goals

- Goal: the report says how often the file states that it plays, counted as browsers count it.
- Non-goal: a shorter analysis for an image that plays once. ADR 0205 keeps the loop, because a
  reload plays the image again.
- Non-goal: the repetition of an AVIF sequence.

## Decisions

- `plays.rs` reads the count of the last `NETSCAPE2.0` or `ANIMEXTS1.0` extension of a GIF that
  holds one, walking its blocks to the trailer, and the `ANIM` chunk of a WebP. `apng.rs` reads
  `num_plays` of the `acTL` chunk in the pass that reads the delays.
- `VideoInfo::play_count` is `PlayCount::Forever` or `PlayCount::Times(n)` with the first
  play counted; the count a GIF stores is raised by one, and a GIF without the extension plays
  once.
- The CLI writes the count into the title of `animated-image-repeated-as-a-loop`, whose record
  is then ADR 0205.

## Risks / Trade-offs

- A file read a second time: the readers skip all data but the blocks and chunks they need.
- A GIF read by FFmpeg as playing one time fewer than browsers show it: seizurecheck never lets
  FFmpeg repeat the packets, so only the report uses the count.
