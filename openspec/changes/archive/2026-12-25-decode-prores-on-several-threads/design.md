# Design

## Context

`open_decoder` gives several threads to the four codecs of ADR 0395. The command opens the file before
it knows the codec, and estimates the memory once it does.

## Goals / Non-Goals

A faster decoder for ProRes. The analysis of video above 8 bits, which takes the larger part of the
processor time, is not part of this change.

## Decisions

`check_using` compares the second estimate and the pictures of the busiest stage with the memory it may
take, and starts again on one decoder thread when they do not fit. ADR 0603 has the options that lost.

## Risks / Trade-offs

A run near the limit is slower than one with a little more memory, and no message says so.
