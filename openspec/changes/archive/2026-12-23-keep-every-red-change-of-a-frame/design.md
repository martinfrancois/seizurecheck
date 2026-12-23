# Design

## Context

Under Ofcom Annex 1 and ISO 9241-391 the count of red changes between turning points is put off
([ADR 0403](../../../../docs/adr/0403-lazy-red-share-certification-for-whole-frame-cohorts.md)).
A cheaper check first proves for each frame that the count cannot be higher there. The proof counts
the changes of the pixels in a mask alone, so the mask has to hold every pixel that changes between
the frame and an earlier one of the last second.

## Goals / Non-Goals

Make the mask hold every such pixel. Leave the count, the area limit and the other steps of the
check as they are.

## Decisions

The scan compares the frame with all earlier frames at once, 64 pixels at a time. As soon as enough
pixels differ from an earlier frame, the scan stops comparing with it, and all pixels that can
differ from it go into the mask unchecked. That step started from a word that held only the pixels
that can differ from a frame still compared. A pixel that can differ only from a frame that is done
was lost when another pixel of its word was still compared. The step now starts from the whole word.

The issue proposed to keep every left-over pixel of the word. Starting from the whole word keeps
the ones that can differ from a frame that is done and leaves out the rest, which no frame needs.
The pixels that are compared stay the same.

## Risks / Trade-offs

The mask holds more pixels in such videos, so the proof takes longer there and fails more often.
Frames where it fails get the exact count.
