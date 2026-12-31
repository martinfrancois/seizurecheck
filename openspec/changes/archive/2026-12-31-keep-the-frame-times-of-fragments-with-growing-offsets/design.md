# Design

## Context

FFmpeg adds its shift when it returns a packet, so the shift of a packet depends on which fragments were read before it.

## Goals / Non-Goals

Every frame has the time the file states, or the file gets no verdict. How FFmpeg reads fragments does not change.

## Decisions

- When the file opens, read the offsets of the track from its boxes and find out whether FFmpeg can move its pictures by
  different amounts. If not, change nothing, also where a box is damaged that only the correction would need.
- Look up the composition time of each packet by the byte where the file holds it, and take out of the packet's time
  what FFmpeg moved it by more than the least it moves a picture of the track.
- End with an error where the boxes hold no such picture or the amount is not one FFmpeg can have used.

ADR 0736 has the options and the reasons.

## Risks / Trade-offs

A second reader of the fragment boxes has to follow FFmpeg's rules. The check of each packet turns a difference into an
error instead of a wrong time.
