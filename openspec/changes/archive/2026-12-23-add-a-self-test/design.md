# Design

## Context

The check of a file prints its summary and places its reports as its last step. The reference
videos are definitions that `seizurecheck-testgen`, a crate of the tests, renders.

## Goals / Non-Goals

Show that an installed copy gives the reference verdicts on the machine it runs on, without a
network. It does not measure speed, and it covers neither HDR, nor interlaced video, nor every codec.

## Decisions

The clips are encoded files, and the program checks each by starting itself with `--json -`. ADR 0551
records the options that lost, the choice of the clips and the exit codes.

## Risks / Trade-offs

The self-test needs a place for temporary files and as much memory as a check of a video of 1920 by
1080. Without them it ends with code 3 and says why.
