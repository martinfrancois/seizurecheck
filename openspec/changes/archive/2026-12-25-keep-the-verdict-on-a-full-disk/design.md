# Design

## Context

The pictures of the report wait in a temporary file in the folder of the report until every report is
written. The room of that file is missing when the reports are written.

## Goals / Non-Goals

A disk on which 0.6.0 wrote the reports takes them again. How long the disk is full for other programs
is not a goal.

## Decisions

A failed write sends the pictures into memory and closes their file. The failed report is written
once more. ADR 0605 has the options that lost.

## Risks / Trade-offs

The way back needs the memory that the file saved. It stays within `--memory` and what the system can
give, and gives the still frames up where that is too little.
