# Design

## Context

The checked-in schema is what the program writes: `checked_in_schema_matches_the_types` compares
the two.

## Goals / Non-Goals

A fixed address for the schema of each release. Printing the schema with the program is not a goal.

## Decisions

The job that writes `checksums.txt` copies the checked-in file beside the other files first. ADR
0662 has the options that lost.

## Risks / Trade-offs

The releases before 1.0.0 stay without the file.
