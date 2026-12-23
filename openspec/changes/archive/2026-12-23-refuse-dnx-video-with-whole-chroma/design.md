# Design

## Context

FFmpeg returns such a frame with the wrong colour format and says nothing that can be relied on.

## Goals / Non-Goals

Give no verdict on wrong colours. Reading these files is out of scope and needs another FFmpeg build
([issue 896](https://github.com/martinfrancois/seizurecheck/issues/896)).

## Decisions

Read the bit for the sampling from the header of each packet, where the decoder refuses other video it
cannot read, before FFmpeg's decoder gets the packet. FFmpeg decodes the first picture while it opens
the file and can log an error for it, which this refusal replaces.

## Risks / Trade-offs

Files that FFmpeg's own encoder wrote from Y'CbCr are refused too.
