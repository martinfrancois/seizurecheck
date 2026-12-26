---
status: accepted
date: 2026-12-26
decision-makers: ["implementing coding agent"]
consulted: []
informed: [martinfrancois, Future maintainers and coding agents working on this repository]
---

# The Linux ARM64 program computes SHA3-256 without the SHA-3 instructions

## Context and Problem Statement

Every check reads the whole file for its SHA3-256 fingerprint before the analysis, and again at the end.
The `keccak` crate uses the SHA-3 instructions of an ARM64 processor whenever it has them. On a Neoverse N2
that takes 3.4 seconds for each GB, and the crate's plain code 1.9
([issue 1064](https://github.com/martinfrancois/seizurecheck/issues/1064)). Which of the two should
the released program use?

## Decision Drivers

* The fingerprint stays the same.
* The program runs on every ARM64 processor.
* It is fast on the machines that people check long files on.
* No new dependency.

## Considered Options

* The plain code in the Linux release
* Leave the choice to the crate
* Choose by the processor's model at run time
* The plain code on macOS too

## Decision Outcome

Chosen option: "The plain code in the Linux release", because it is almost twice as fast on the server
processor measured, a Neoverse N2, and takes one build setting.

`cargo xtask dist` builds `aarch64-unknown-linux-musl` with `--cfg keccak_backend="soft"`. The other targets
stay as they are. A program somebody builds with Cargo keeps the crate's choice.

What it does on other processors is reasoned, not measured. The basis is
[where OpenSSL uses the instructions for SHA-3](https://github.com/openssl/openssl/blob/7c7d4fdd966d4b73fb65ca769f433797120854b3/crypto/armcap.c#L323-L485),
with code of its own:

| Processor | OpenSSL | Expected here |
| --- | --- | --- |
| Neoverse N2 | plain code | almost twice as fast, measured |
| Neoverse V1 and V2 | plain code | faster |
| Neoverse N1, which has no such instructions | plain code | no change, as the crate used its plain code already |
| Neoverse N3 and V3, Snapdragon X, Nvidia Olympus and Rigel | the instructions | slower |
| Apple M1 to M5 | the instructions, on macOS | slower in a Linux container |

### Consequences

* Good, because on a Neoverse N2 the two fingerprints take little more than half the time.
* Bad, because this program probably gets slower in a Linux container on a Mac with an M processor. That is
  not measured. The macOS program keeps the instructions.
* Bad, because the manual build in [the release guide](../releasing.md) has to name the setting too. A test
  checks that both recipes there do.
* Neutral, because another version of the crate can rename the setting or change either way of
  computing, and no test would notice. This is `keccak` 0.2.4. When it is updated, check that it still
  reads `keccak_backend`, and measure again.

### Confirmation

`release_command_retains_caller_flags_before_release_settings` in `xtask/src/dist.rs` holds the setting to
this one target.

On a hosted runner with a Neoverse N2, `seizurecheck` was given a file of 4 GB that is no video, so it
computed the two fingerprints and little else. Version 0.7.0 took 27.9 seconds and the program that
`cargo xtask dist` built with this setting 15.8 to 15.9, three times each in turn
([run 51903028805](https://github.com/martinfrancois/seizurecheck/actions/runs/51903028805)).
The new program also gives the pinned report of the smoke test, which holds the fingerprint of its video.

## Pros and Cons of the Options

### The plain code in the Linux release

The build setting described above.

* Good, because the crate documents it.
* Bad, because it is one choice for every processor.

### Leave the choice to the crate

The program as it was, up to version 0.7.0.

* Good, because processors with fast instructions use them.
* Bad, because a Neoverse N2 takes almost twice the time.

### Choose by the processor's model at run time

The program reads the model and takes the faster way, as OpenSSL does.

* Good, because every processor would get its faster way.
* Bad, because the crate offers no such choice, so it needs a fork or another library, and a list of
  models to maintain.

### The plain code on macOS too

The same setting for `aarch64-apple-darwin`.

* Bad, because OpenSSL uses the instructions on Apple M1 to M5.

## More Information

[ADR 0027](0027-command-defaults-exit-codes-and-report.md) has the choice of SHA3-256.
[Issue 1009](https://github.com/martinfrancois/seizurecheck/issues/1009) is about the wait before the
analysis itself.
