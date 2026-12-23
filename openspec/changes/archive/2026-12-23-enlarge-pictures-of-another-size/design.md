# Design

## Context

The analysis needs one frame format for the whole video. The decoder took the size of the first picture
and refused any other.

## Goals / Non-Goals

Give a verdict where only the size changes. The shape, the colour tags or a pixel format that change, and
interlaced video, stay refused.

## Decisions

- `Orientation::show_square` enlarges a picture and makes its pixels square in one step.
- The decoder does not look ahead for the largest picture on its own. It stops with `LargerPicture`. The
  command then finds the largest size with `largest_picture` and starts again once.

ADR 0563 has the options and the reasons.

## Risks / Trade-offs

A browser recording of a resized window still gets no verdict. Issue 924 is about it.
