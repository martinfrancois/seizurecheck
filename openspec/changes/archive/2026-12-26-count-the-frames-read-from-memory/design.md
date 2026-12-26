# Design

## Context

The command chooses this way of reading from the threads and the memory it is given. The hosted
runners have three or four processors, and a report never says which way was taken.

## Goals / Non-Goals

A test in every pull request that fails with the code of version 0.7.0, and fails when the command no longer
reads from memory. Footage on many threads is not a goal, as it hardly reaches this way of reading.

## Decisions

The analysis counts, the command prints the count on request, and the test demands it. The clip is
drawn, and the test states 12 threads and the memory. ADR 0501 has the options that lost.

## Risks / Trade-offs

The 12 threads share the few processors of a runner, so an order of threads that only a larger
machine gives stays unlikely.
