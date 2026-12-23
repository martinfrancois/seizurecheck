# Design

## Context

FFmpeg's decoder reads the JP2 header of a packet and hands on the one of a MOV or MP4 track without
reading it. The reading of MXF already asks the decoder for Y'CbCr where the track says so.

## Goals / Non-Goals

No verdict on guessed colours. The matrix and the range of Y'CbCr stay as they are read today.

## Decisions

Read the number of the colour space from both headers, ask the decoder for Y'CbCr where the track names
it, and compare each decoded picture with what its file says.

## Risks / Trade-offs

R'G'B' as bare code streams in MOV, MP4 or AVI loses its verdict, and so does a file that FFmpeg wrote
from pictures with a palette.
