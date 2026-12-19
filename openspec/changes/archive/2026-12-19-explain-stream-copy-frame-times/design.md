# Design

## Context

A decoder error names the frame and, when available, the packet position. The command
adds the file name and says there is no verdict.

## Goals / Non-Goals

**Goals**

Keep both positions with the reason for stopping. Give the same advice for the two
refusals in issue 616.

**Non-Goals**

Leave frame placement and edit handling unchanged. The file does not say how it was cut.

## Decisions

Share the advice in the decoder. Append it after the position for a timestamp error and
after the reason for an ambiguous edit. Both paths then keep their existing error types.

## Risks / Trade-offs

Other files also have repeated times. Say that stream copy often causes these problems
without claiming the file was cut that way.
