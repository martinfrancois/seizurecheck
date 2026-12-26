---
status: accepted
date: 2026-12-26
decision-makers: ["implementing coding agent, under martinfrancois's instruction to bring the milestones to version 1.0.0; he has yet to confirm it"]
consulted: []
informed: [martinfrancois, Future maintainers and coding agents working on this repository]
---

# x264 encodes the fixtures with the same instructions everywhere

## Context and Problem Statement

The [weekly fixture check](0420-regenerate-the-decoder-fixtures-every-week.md) generates every test video again and
compares the bytes. [Run 51855634311](https://github.com/martinfrancois/seizurecheck/actions/runs/51855634311) changed
two H.264 files that its branch did not touch ([issue 1027](https://github.com/martinfrancois/seizurecheck/issues/1027)).
The log of that run does not name its processor, so the cause is not proved. x264 chooses its functions by the
instructions of the processor, and some of them give other numbers, so the bytes can depend on the runner. A check that
fails by chance hides a real difference. How does the check give the same answer on every runner?

## Decision Drivers

* The check fails only when a video changes for a reason in the repository or in a package.
* The committed files keep their bytes where possible, because tests rely on what is in them.

## Considered Options

* Name the instructions x264 may use, in every encode
* Turn off everything in x264 that depends on the processor, with `cpu-independent=1`
* Compare the decoded frames instead of the bytes
* Accept each file by its checksum only

## Decision Outcome

Chosen option: "Name the instructions x264 may use, in every encode", because x264 then uses the same
functions on every runner, and no committed file changes.

The function `ff` in `generate.sh`, through which every x264 encode runs, adds `-x264opts asm=AVX2` behind each `libx264`.
x264 then uses the instructions up to AVX2 and leaves out the ones it would find beyond them, such as AVX-512. The
workflow prints the processor before it starts.

### Consequences

* Good, because a new H.264 fixture that names `libx264` gets the setting without its author knowing of it.
* Bad, because one of the functions uses the instruction `rcpps`, whose result is an approximation that Intel and AMD
  may round in their own way. x264 uses it to spread the bits of an encode with a quality or a bit rate as the target
  (`mbtree`). An encode with a fixed `-qp` does not use it.
* Bad, because the script needs a processor with AVX2. x264 stops at an illegal instruction on an older one. The
  processors that GitHub's Linux runners for x86-64 use have it.

### Confirmation

Run the [Decoder fixtures workflow](../../.github/workflows/decoder-fixtures.yml) several times. Its log names the
processor of each run.

## Pros and Cons of the Options

### Name the instructions x264 may use, in every encode

Each encode gets `asm=AVX2`, so x264 does not look at the processor to choose its functions.

* Good, because the setting gives the bytes of the committed files.
* Bad, because it depends on x264 giving the same result for the same instructions, which holds for all but `rcpps`.

### Turn off everything in x264 that depends on the processor, with `cpu-independent=1`

x264 then leaves out each function that gives other numbers than its plain C code.

* Good, because the script also runs on processors without AVX2.
* Bad, because it changes the bytes of files whose tests rely on where a picture starts or how it is coded. Each of
  them would have to be checked again for what it was made for.

### Compare the decoded frames instead of the bytes

The workflow would decode the committed file and the new one, and pass where the frames are the same.

* Good, because lossless files could be made by any encoder.
* Bad, because the two files that changed are lossy. Other instructions give them other frames, so this check fails too.
* Bad, because the tests of damaged and cut files rely on the bytes and not on the frames.

### Accept each file by its checksum only

The workflow would compare the committed files with a list of checksums and generate nothing.

* Good, because no processor matters.
* Bad, because the check would no longer find that a package is gone or writes other files, for which ADR 0420 made it.

## More Information

Measured on 2026-12-26 for `h264-four-open-groups.ts`, one of the two files that changed, with Alpine's FFmpeg 8.1.4-r0
on an Intel Core Ultra 9 285, which has no AVX-512. The committed bytes came out without a setting and with `asm` from
`SSSE3` to `AVX2`. `SSE2`, no instructions at all and `cpu-independent=1` gave other bytes, the same for all three.
`SSE2` uses `rcpps` and the other two do not, so this file does not react to it on that processor.

With the setting, the workflow gave every committed file on two processors that both have AVX-512: an Intel Xeon 6975P-C
([run 51887061306](https://github.com/martinfrancois/seizurecheck/actions/runs/51887061306),
[run 51887067887](https://github.com/martinfrancois/seizurecheck/actions/runs/51887067887)) and an AMD
EPYC 9V74 ([run 51887063491](https://github.com/martinfrancois/seizurecheck/actions/runs/51887063491),
[run 51887065608](https://github.com/martinfrancois/seizurecheck/actions/runs/51887065608)). So `rcpps`
changes none of the files between these two.

If the check fails again for a file that did not change, compare the processor in its log with those above. `mbtree=0`
takes `rcpps` out of an encode and can change its bytes.
