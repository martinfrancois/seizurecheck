## Context

`check` in `crates/seizurecheck-cli/src/run.rs` opens the file, which decodes its first frame, and
then builds the `Analyzer` from the frame's format. The analysis allocates its planes on the
first frames and holds them to the end, so its memory is known from the picture size, the rule
sets and the frame rate before it starts. In the one pair of lengths measured, the length did
not move it.

## Goals / Non-Goals

**Goals:** a run whose analysis needs more memory than the process can get ends with exit code 2
before the analysis starts, with a message that says why; the four real clips measured keep
their verdict on a machine with 9% to 23% more memory than their peak.

**Non-Goals:** using less memory, which issues 395 and 54 cover; a limit on what the decoder
holds for the first frame, which happens before the check.

## Decisions

- `memory::needed` adds 160 MB, and per pixel 50 bytes, each selected rule set's figure up to 950
  bytes, and 4 bytes for each frame per second above 60 that the file states. The figures are the
  peaks of real clips, 10% higher.
- `memory::available` reads `sysinfo`: the available memory, or the free memory of the process's
  control group when that is less, plus what the process holds already, since the estimate counts
  the whole process. `None` when the system reports nothing, which `sysinfo` gives as 0, and then
  the analysis starts.
- `memory::needed_at_most` counts the figures of video that flashes over the whole frame, at
  most 1,415 bytes per pixel at up to 60 frames per second and 4 more for each frame above. `memory::fit` refuses when `needed` does not fit, and returns a
  warning when only `needed_at_most` does not; `run.rs` prints it to standard error, through
  `terminal::line`, and starts the analysis.
- `--memory-mb` replaces what the system reports. The message says which of the two it compared
  with.
- The check comes right after the container crop is checked and before the first frame goes to
  the analysis, so the refusal comes before the analysis starts, after the file is opened and its
  digest is computed.

## Risks / Trade-offs

Video that flashes over the whole frame holds 35% to 55% more than the real clips the figures come
from, so such a file can still end in the system's kill; when the memory lies between the two
estimates, the warning says so before the analysis starts. Refusing on the second estimate would
refuse an ordinary 4K clip on a machine that analyses it today. An ordinary clip of 3840 by 2160 at
up to 60 frames per second under all six rule sets gets the warning with from 8,039,680,000 up to
11,896,575,999 bytes available.
The second estimate is no bound either: a file can need more. ADR 0337 has the measurements.
