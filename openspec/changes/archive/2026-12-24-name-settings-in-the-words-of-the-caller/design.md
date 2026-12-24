# Design

## Context

The library builds the sentences about the memory and the time range, and the command prints them.

## Goals / Non-Goals

One sentence for both, in the words of who shows it. Reasons that name no setting stay as they are.

## Decisions

- `CheckOptions` holds the names of the settings, hidden in the documentation. Without them a sentence uses the plain
  words. The command sets them to its options.
- `NoVerdict` no longer starts with `seizurecheck: `. The command writes it.

ADR 0632 records the options and the reasons.

## Risks / Trade-offs

The library holds two forms of a few sentences.
