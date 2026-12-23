---
status: accepted
date: 2026-12-23
decision-makers: [implementing coding agent]
consulted: []
informed: [martinfrancois, Future maintainers and coding agents working on this repository]
---

# The memory limit is stated in MB or GB

## Context and Problem Statement

`--memory-mb 4000` stated the most memory an analysis may take
([ADR 0337](0337-the-command-refuses-an-analysis-that-needs-more-memory-than-is-available.md)).
Its unit was in the name of the option, while `--screen` and `--distance` take the unit in the value
([ADR 0369](0369-a-screen-and-a-distance-are-stated-with-their-units.md)). The messages about memory
speak of gigabytes, so a user had to multiply by 1000 to act on them
([issue 581](https://github.com/martinfrancois/seizurecheck/issues/581)). How is the limit written,
and which units does it take? This record narrows ADR 0337 and
[ADR 0572](0572-the-memory-estimates-are-for-one-pass-and-spare-memory-buys-speed.md), whose
estimates the limit is compared with, in the name and the value of the option.

## Decision Drivers

* A user copies the number of the message into the option.
* A wrong unit must not go unnoticed: 4 MB in place of 4 GB refuses every video, and 4 GiB is 7%
  more than 4 GB.
* Every option whose value has a unit follows the same form and refuses with the same words.
* What version 1.0.0 accepts must stay. What it refuses can be accepted later.

## Considered Options

* `--memory SIZE` with `MB` or `GB`
* The same, with the binary units `MiB` and `GiB` as well
* The units of container tools, where `4g` means 4 GiB
* `--memory-mb` as before

## Decision Outcome

Chosen option: "`--memory SIZE` with `MB` or `GB`", because these are the units of the messages, and
each has one meaning.

* `MB` is 1,000,000 bytes and `GB` 1,000,000,000 bytes, the powers of 1000 that the messages use.
* The value is one number, with decimals allowed, and the unit right after it: `4GB`, `1.5GB`,
  `1500MB`. The parser of ADR 0369 reads it, so the refusals read alike. A part of a byte is left
  out, so the limit is never larger than stated.
* The unit is required. A bare `4000` could be megabytes, and a bare `4` gigabytes.
* The units are written as shown, in capitals, as the units of length are written in lower case.
* A message that asks for more memory gives a value that is enough, such as `--memory 10GB`, in
  whole gigabytes, rounded up. It takes the higher of the two estimates of ADR 0572, so that the
  next run neither refuses nor warns.
* A comma is refused with an example of each form, `1500MB` and `1.5GB`. In `4,000MB` it groups
  thousands, and the correction the lengths get, a point in its place, would mean 4 MB.

### Consequences

* Good, because the number and the unit of a message can be typed as they stand.
* Good, because an option that takes a size of memory later can use the same parser.
* Bad, because `4gb`, `4G` and `4GiB` are refused, each with a message that shows `4GB`. They can be
  accepted later without breaking anything.
* Bad, because a container limited with `4g` has 4.29 GB. A user who types `4GB` for it states a
  little less than there is, which is the safe side.

### Confirmation

`a_size_of_memory_takes_megabytes_and_gigabytes_with_decimals` and
`a_size_of_memory_without_a_known_unit_is_refused_with_an_example` in
`crates/seizurecheck-cli/src/quantity.rs`, and `the_memory_allowed_is_a_size_with_its_unit` in
`crates/seizurecheck-cli/tests/cli.rs`.

## Pros and Cons of the Options

### `--memory SIZE` with `MB` or `GB`

The unit follows the number, and both units count by 1000.

* Good, because there are two units to learn, and the messages use one of them.
* Bad, because a user who thinks in GiB has to convert.

### The same, with the binary units `MiB` and `GiB` as well

Four units, two that count by 1000 and two by 1024.

* Good, because a limit in GiB can be stated exactly.
* Bad, because the messages would still speak of GB, so `--memory 4GiB` would be answered with
  "allows 4.2 GB".

### The units of container tools, where `4g` means 4 GiB

`docker run --memory 4g` takes `b`, `k`, `m` and `g`
([its documentation](https://docs.docker.com/engine/containers/resource_constraints/)).

* Good, because people who limit a container know the form.
* Bad, because `m` is a metre in `--distance 2m` and would be a megabyte here.
* Bad, because the letter does not say whether it counts by 1000 or by 1024.

### `--memory-mb` as before

The option takes a bare number of megabytes.

* Good, because nothing breaks.
* Bad, because it is the only option with its unit in the name.
