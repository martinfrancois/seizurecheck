# Design

## Context

The reader of H.264 parameter sets already knows the six sets FFmpeg makes up and which slice uses one.
FFmpeg gives the frames the tags of the made-up set, and the container's own tags are read before FFmpeg
looks into the stream.

## Goals / Non-Goals

Measure a stream without parameter sets by what its file states. A stream whose own set states the full
range is out of scope.

## Decisions

The reader keeps whether the first slice uses a made-up set. Only the first slice counts, because with
several decoder threads later packets are read before the first frame comes out. The first frame is then
described by the container's tags in place of the frame's. Later frames are still compared with the tags
FFmpeg gave the first one, so a change of the tags is found as before.

## Risks / Trade-offs

A recording made at the full range on purpose, without sets and without a range in its container, is
measured wrong. ADR 0505 holds the evidence and the other options.
