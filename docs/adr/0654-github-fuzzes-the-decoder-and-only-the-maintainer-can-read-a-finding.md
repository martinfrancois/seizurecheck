---
status: accepted
date: 2026-12-29
decision-makers: ["martinfrancois, for continuous fuzzing on GitHub, the encryption and one setup in all his repositories that fuzz", "implementing coding agent, for AddressSanitizer on the stable toolchain, the corpus and Renovate"]
consulted: []
informed: [Future maintainers and coding agents working on this repository]
---

# GitHub fuzzes the decoder and only the maintainer can read a finding

## Context and Problem Statement

The fuzz target of the decoder was only built by the checks and run by hand
([ADR 0225](0225-the-decoder-is-fuzzed-on-stable-without-a-sanitizer-and-run-by-hand.md)). Coding
agents decided that. They did not consider a workflow apart from the checks, and martinfrancois
never confirmed it. The record lists one run, of two hours.

On 2026-12-29 martinfrancois decided to fuzz continuously, as his repository
[symphony-trello](https://github.com/martin-francois/symphony-trello) does. It runs on GitHub,
because the fuzzing should not depend on a private machine that has to run all the time. This
repository is public, and so are the logs, artifacts and caches of its workflows. A crash can be a
vulnerability that nobody has fixed yet, in seizurecheck or in FFmpeg. How does the decoder get
fuzzed without showing everyone how to crash it?

## Decision Drivers

* Nobody but the maintainer can read what a crash looks like: not the input, not the stack trace.
* No pull request waits for the fuzzer or fails because of it.
* A run goes on from what the runs before it found.
* The setup is the same in every public repository of martinfrancois that fuzzes.
* The toolchain stays the one `rust-toolchain.toml` pins.
* It costs nothing and needs no secret on GitHub.

## Considered Options

* ClusterFuzzLite on GitHub, with every finding encrypted
* ClusterFuzzLite on GitHub, as Google's actions report a finding
* Fuzzing on a machine of martinfrancois
* Runs by hand, as before

## Decision Outcome

Chosen option: "ClusterFuzzLite on GitHub, with every finding encrypted", because it is the only one
that runs all the time, uses no machine of martinfrancois and keeps a crash private.

* **Workflow.** `.github/workflows/continuous-fuzzing.yml` runs on `main` only. A run fuzzes for five
  hours and then starts the next one. A push to `main` and a schedule every six hours start it again
  after a run that failed. At most one run is active.
* **Findings.** `scripts/fuzz-findings/run-clusterfuzzlite` writes everything the fuzzer prints into
  a file. `encrypt` packs that file, the input and its minimized version, and encrypts them for
  `certificate.pem`. Only martinfrancois has the private key. The run fails, and a job of its own opens
  an issue that names the fuzz target and nothing else, unless one is open already.
* **The same files elsewhere.** `scripts/fuzz-findings/` is identical in martinfrancois's
  repositories that fuzz, so a change to it belongs in all of them.
* **AddressSanitizer.** The target is built with it, in ClusterFuzzLite's image for Rust and with the
  toolchain of `rust-toolchain.toml`. `RUSTC_BOOTSTRAP=1` lets the stable compiler take the unstable
  flag. This finds a read or write past a buffer in seizurecheck's own code.
* **Corpus.** The Actions cache carries it from one run to the next. Each run adds the current
  fixtures. Everyone can read the cache, so it holds no input that crashes or takes 10 seconds or
  more: libFuzzer's merge leaves those out, and also the inputs that add no coverage. The merge has
  a limit of 6 seconds, because libFuzzer looks at the time only every half of the limit plus one
  second. With a limit of 10 seconds, an input of 11 seconds stayed in. After a finding the run
  saves nothing, because the inputs before a crash resemble the one that crashed.
* **Renovate.** Two custom datasources give it the build times of the two OSS-Fuzz images, because
  `gcr.io` does not. OSS-Fuzz builds them daily, so Renovate proposes both together once a week.
  This narrows [ADR 0296](0296-renovate-opens-one-pull-request-per-update-on-the-public-repository.md).

* **Work per input.** The target stops after the frame with which it reaches 8,388,608 pixels.
  ClusterFuzzLite ends a run at an input that reaches its limit of 25 seconds, and a small file can
  hold a large picture that repeats many times.

This supersedes ADR 0225. The rest of its fuzz crate and its build in `ci/check.sh` stay as they are.

### Consequences

* Good, because the decoder is fuzzed most of the day, on the current `main`.
* Good, because the checks stay as fast as they were.
* Bad, because everyone can see that a finding exists, and when. The issue also draws attention to it.
* Bad, because a lost private key makes the findings from before unreadable. A new run can find the
  same crash again, but nobody can promise that.
* Bad, because the encrypted file shows roughly how large its content is.
* Bad, because one of the 20 jobs that GitHub runs at once for the account is almost always taken.
* Bad, because a run stops at its first finding, and the runs after it often find the same one. New
  findings wait until the first one is fixed.
* Bad, because AddressSanitizer does not look inside FFmpeg, and libFuzzer cannot steer by the code
  it reaches there. [Issue 226](https://github.com/martinfrancois/seizurecheck/issues/226) is about that.
* Neutral, because an update of the two images merges without having fuzzed. If it is broken, the next
  run on `main` fails, and nothing else depends on it.

### Confirmation

`.github/workflows/continuous-fuzzing.yml` has no `pull_request` trigger, and its only job with
`issues: write` runs no fuzzer. After a finding its log shows an exit code and no output of the fuzz
target.
[The testing guide](../agents/testing.md#fuzzing-the-decoder) has the command that decrypts a finding.

## Pros and Cons of the Options

### ClusterFuzzLite on GitHub, with every finding encrypted

Google's build action and runner image, started by a script that keeps their output in a file. A
finding leaves the runner only encrypted.

* Good, because GitHub's runners cost a public repository nothing.
* Good, because the workflow holds only a certificate, which is public anyway.
* Bad, because it needs own scripts around the runner image, where Google's action would be one step.

### ClusterFuzzLite on GitHub, as Google's actions report a finding

`run_fuzzers` as its documentation shows it.

* Good, because it is one step in a workflow.
* Bad, because it prints the stack trace and the input to the public log and uploads the input as an
  artifact that everyone can download.

### Fuzzing on a machine of martinfrancois

A service there runs `cargo fuzz` and keeps the findings.

* Good, because a finding never leaves the machine.
* Bad, because the fuzzing would depend on a private machine that has to run all the time.
  martinfrancois ruled it out.

### Runs by hand, as before

ADR 0225 unchanged.

* Good, because it needs nothing new.
* Bad, because nobody starts the runs.

## More Information

**Why not the nightly toolchain of the image.** ClusterFuzzLite's image for Rust brings
nightly-2025-09-05, Rust 1.91. `seizurecheck-core` does not compile with it: 16 errors, because it uses
library features that became stable later. The image installs the toolchain of `rust-toolchain.toml`
instead, 1.100.1 at the time. An AddressSanitizer build in the image of `ci/run` fails too, because
Debian's clang lacks `libclang_rt.asan`, which the build script of `ffmpeg-sys-next` needs.

**Measured on 2026-12-29**, with 24 threads, in the two pinned images:

| What | Result |
| --- | --- |
| Build of the target | about 6 minutes, with up to 5 GB of memory for `rustc` |
| Slowest fixture | 3.9 s, with three at a time |
| 15 minutes from 1,708 inputs | 240,869 inputs run, 264 a second, no finding, 4,897 inputs of 54 MB afterwards |
| Those inputs reduced | 2,765 inputs of 28 MB |

Faults were planted in a copy and found by the scripts as the workflow calls them. The private key gave
back the exact input every time, and that input failed again. Nothing about it was in the output:

| Fault | Input | Minimized |
| --- | --- | --- |
| Panic | 1,317 bytes | 64 bytes |
| Read past a buffer in Rust | 753 bytes | 64 bytes |
| Out of memory | 86 bytes | 64 bytes |
| Endless loop | 536 bytes | not in the 4 minutes that ClusterFuzzLite gives it |
| Panic after 8 s | 1,154 bytes | 64 bytes, although those 4 minutes ran out |

**When to look at this again.** When a run spends its time on inputs that are already known, when the
corpus no longer fits the 10 GB that GitHub gives all caches of a repository, or when issue 226 brings
an FFmpeg built with the sanitizer.
