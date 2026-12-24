# Design

## Context

The reader of H.264 slice headers stops at the order count. The operation that starts the count again
comes after the lists of references and their weights. FFmpeg names it in a trace, which has the order of
the pictures only with one decoder thread.

## Goals / Non-Goals

Right words about the start of a recording. What is decoded and analysed stays the same.

## Decisions

Read the header up to the operations, only while the pictures shown before the first are counted.

## Risks / Trade-offs

A stream with several slice groups states no number of pictures left out, because its picture parameter
set is not read that far.
