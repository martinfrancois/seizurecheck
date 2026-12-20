---
status: accepted
date: 2026-12-23
decision-makers: [implementing coding agent]
consulted: []
informed: [martinfrancois]
---

# x265 encodes the fixtures without a worker pool

## Context and Problem Statement

The [weekly fixture check](0420-regenerate-the-decoder-fixtures-every-week.md) failed on its first
hosted runs. [Run 50981765565](https://github.com/martinfrancois/seizurecheck/actions/runs/50981765565)
changed eight HEVC files, and
[issue 822](https://github.com/martinfrancois/seizurecheck/issues/822) reported the first two. The
encoder was the same x265 4.1 on both sides. Why do the bytes differ, and which settings make them
the same everywhere?

FFmpeg's `-threads 1` gives x265 one frame thread but leaves its worker pool on. With a pool and
the B-picture planning of the `medium` preset, x265 estimates the cost of pictures in batches, and
the result can place B pictures differently than without a pool. x265 sizes the pool from the
processors that libnuma reports. Docker's default seccomp profile refuses `get_mempolicy` without
`CAP_SYS_NICE`, so libnuma reports itself unavailable, x265 counts no processor and starts no
pool. Podman allows the call. The committed files came from Podman and the hosted check uses
Docker.

## Decision Drivers

* The same script gives the same bytes under Podman and Docker, on any number of processors.
* Files that already were reproducible keep their bytes.

## Considered Options

* Turn the worker pool off
* Give the pool a fixed size
* Give the container the capability Docker asks for

## Decision Outcome

Chosen option: "Turn the worker pool off", because it takes the processors and the container
engine out of the encode altogether, and it is what the hosted runner did already.

`x265_run` in `generate.sh` holds the settings, and every x265 encode starts from it. The ASF
files keep their pool of one worker, `pools=1`, a size x265 follows whatever libnuma reports.

### Consequences

* Good, because a new HEVC fixture that starts from `x265_run` cannot depend on the machine.
* Neutral, because `hevc-b-pictures.hevc`, its cut and the six `hevc-bursts-at-` files changed
  once. The six are lossless and kept their digests.
* Bad, because an x265 encode written without `x265_run` still depends on the container engine.
  The weekly check finds it.

### Confirmation

Run the [Decoder fixtures workflow](../../.github/workflows/decoder-fixtures.yml), which uses
Docker. Locally, run `generate.sh` with Podman and check that Git shows no change.

## Pros and Cons of the Options

### Turn the worker pool off

`pools=none`, with one frame thread and no lookahead slices.

* Good, because x265 then plans every picture on one thread.
* Neutral, because these files are too small for the pool to save time.

### Give the pool a fixed size

`pools=4`, for example, asks for four workers whatever the machine has.

* Good, because the files made under Podman on four or more processors keep their bytes.
* Bad, because x265 changes its planning by the number of workers. In `hevc-bursts-at-100` one to
  three workers gave another stream than four to 24.

### Give the container the capability Docker asks for

`generate.sh` would start the container with `--cap-add SYS_NICE`.

* Good, because no encoder setting changes.
* Bad, because the result still depends on the number of processors.

## More Information

Measured on 2026-12-23 with Alpine's FFmpeg 8.1.4-r0 and x265 4.1, three encodes per setting.
Under Podman the default settings gave the committed streams. With a seccomp profile that refuses
`get_mempolicy`, `set_mempolicy` and `mbind`, the same command gave exactly the streams of
`pools=none`. The first difference in `hevc-b-pictures.hevc` is byte 92, in its first slice. The
processor features x265 may use, from none to AVX2, changed nothing. The batches and their limits
are in `Lookahead` in
[x265's slicetype.cpp](https://bitbucket.org/multicoreware/x265_git/src/Release_4.1/source/encoder/slicetype.cpp),
and the processor count is in
[threadpool.cpp](https://bitbucket.org/multicoreware/x265_git/src/Release_4.1/source/common/threadpool.cpp).
