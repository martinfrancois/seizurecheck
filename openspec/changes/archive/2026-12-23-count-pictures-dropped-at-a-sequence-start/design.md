# Design

## Context

FFmpeg's HEVC decoder skips leading pictures and discards waiting ones at the start of a sequence, and
logs neither. seizurecheck counted skipped leading pictures at the first random access picture only.

## Goals / Non-Goals

Name every shown picture FFmpeg drops, with its number and place. Decoding the dropped pictures is out
of scope, and so are other codecs.

## Decisions

Give each packet a number that FFmpeg copies to its frame, and look at the first frame after the start
of a sequence for the pictures that did not come back.

## Risks / Trade-offs

The count rests on FFmpeg copying the number. A test over all fixtures would show it if it did not.
