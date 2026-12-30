# Repeat-bob controls and the BWDIF counterexample

[Issue 264](https://github.com/martinfrancois/seizurecheck/issues/264) requires controls for the
explicit presentation introduced by [ADR0264](../../adr/0264-interlaced-presentation-is-an-explicit-spatial-bob-assumption.md).
These are luminance-only measurements through the public `SpatialBobRepeat` and `Analyzer`
interfaces. The tests disable the pattern rule on a copy of ITU-R BT.1702-3, as the flash tests
do. A luminance pass here says nothing about the separate pattern verdict.

## Public controls

`crates/seizurecheck-core/tests/presentation.rs` constructs 25 identical 100-by-64, 8-bit sRGB
RGB pictures at exact 1/25-second intervals. It checks both TFF and BFF. Repeat bob produces
50 full-height progressive samples at exact 1/50-second intervals.

| Input | Stored-picture luminance | Repeat-bob luminance | Test-local linear-bob luminance |
| --- | --- | --- | --- |
| Columns 30 through 69 white on even rows, black elsewhere | Pass | Fail | Fail |
| Same pixels marked progressive | Pass | Pass, unchanged | Pass, unchanged |
| Columns 30 through 69 white on every row | Pass | Pass | Pass |
| Columns 30 through 49 white on even rows | Pass | Pass | Pass |
| Vertical ramp with value `4*y` | Pass | Pass | Pass |
| Horizontal step, white from row 32 | Pass | Pass | Pass |
| Slanted edge, white where `x > y` | Pass | Pass | Pass |

The field-flash test checks every output pixel and timestamp of both reconstructions against
its independent phase oracle and requires a 2560-pixel luminance failure. The ramp test compares
every output row with literal top/bottom row tables for each reconstruction, including boundaries.
The original pass controls and the field-flash control check that presenting their progressive
output again preserves the full
frames, including count, pixels, format and timestamps.

The first row also describes static single-line fine detail. Its stored samples and metadata
are identical to the temporal example. The model does not distinguish those origins or claim
that an unknown display uses repeat bob. This ambiguity is not removed by adjusting thresholds.
Only repeat bob is the production model; the original experimental linear interpolation does
not become another supported mode through these tests.

Run the ordinary public controls with the repository's pinned tools:

```sh
CARGO_BUILD_JOBS=2 SEIZURECHECK_TEST_MEMORY_MB=512 ci/run \
  cargo test -p seizurecheck-core --test presentation -- --test-threads=1
```

## Pinned optional BWDIF comparison

The standalone [C probe](bwdif.c) constructs the same luma patch as full-range YUV444P, with
both chroma planes fixed at 128. It sets field flags on every input picture and uses one filter
thread with `bwdif=mode=send_field:parity=auto:deint=interlaced`. No video file or collected
media is needed. The probe checks the output count, raster, progressive flags and exact clock.
It also checks every interior output byte against the original woven luma.

The tool is the GNU x86-64 archive from
[ffmpeg-decode-static v9.0.2-2](https://github.com/martinfrancois/ffmpeg-decode-static/releases/tag/v9.0.2-2),
build revision `33c4bb04419860f43d7465df248ba98bc693447d`. Its `BUILD-INFO` records FFmpeg
9.0.2, GCC 14.2.1, the configuration and the original source/patch hashes. The upstream
FFmpeg source SHA-256 is `8c3850283eb25fa026482078a04051e0be17347b09ef81a0849bec15a96e002e`.
The archive includes the BWDIF filter. This comparison neither changes seizurecheck's FFmpeg pin
nor links libavfilter into the Rust tests or CLI.

On Linux x86-64 with glibc 2.28 or newer, a C11 compiler, and `curl`, `tar` and `sha256sum`,
run from the repository root. An already-downloaded archive with the same checksum can be
used instead of downloading it again.

```sh
BWDIF_WORK=$(mktemp -d /var/tmp/seizurecheck-bwdif.XXXXXX)
export BWDIF_WORK
curl --fail --location --output "$BWDIF_WORK/ffmpeg.tar.xz" \
  https://github.com/martinfrancois/ffmpeg-decode-static/releases/download/v9.0.2-2/ffmpeg-decode-static-x86_64-unknown-linux-gnu.tar.xz
printf '%s  %s\n' \
  2ddf6e4f0230ec3e90a4098e663682ff25c464206e2643c5d2d97c3ceacfbe96 \
  "$BWDIF_WORK/ffmpeg.tar.xz" | sha256sum --check
mkdir "$BWDIF_WORK/ffmpeg"
tar -xf "$BWDIF_WORK/ffmpeg.tar.xz" -C "$BWDIF_WORK/ffmpeg"
cc -std=c11 -O1 -Wall -Wextra -Werror \
  -I"$BWDIF_WORK/ffmpeg/include" docs/research/interlaced-presentation/bwdif.c \
  -L"$BWDIF_WORK/ffmpeg/lib" -lavfilter -lavformat -lavcodec -lavutil \
  -lm -lpthread -ldl -o "$BWDIF_WORK/bwdif"
"$BWDIF_WORK/bwdif" "$BWDIF_WORK/bwdif-tff.raw" tff > "$BWDIF_WORK/bwdif-tff.log"
"$BWDIF_WORK/bwdif" "$BWDIF_WORK/bwdif-bff.raw" bff > "$BWDIF_WORK/bwdif-bff.log"
```

Each raw output is exactly 320,000 luma bytes. Its 50 metadata lines have the form
`frame=N pts=N tb=1/50 interlaced=0` for `N` from 0 through 49. Outputs 1 through 48
are byte-for-byte identical to the input comb. The complete-output SHA-256 values are:

Run `sha256sum "$BWDIF_WORK/bwdif-tff.raw" "$BWDIF_WORK/bwdif-bff.raw"` and compare with:

```text
6e20b6fbe1bc28c29e235fd5de0847355247bdae36ef7846c28af28a3560ea1b  bwdif-tff.raw
cf3427d4f45f6b0b965cc367d26cd92c8897b9e4ae7571f37b7046f0ae5a03ec  bwdif-bff.raw
```

To check those outputs through the public analyzer, with the repository's pinned tools:

```sh
SEIZURECHECK_BWDIF_OUTPUT="$BWDIF_WORK" ci/run cargo test -p seizurecheck-core --test presentation \
  pinned_bwdif -- --ignored --test-threads=1
```

`ci/run` mounts that directory read-only at `/bwdif-output` and forwards its container path.
That optional test requires the outputs above, so the ordinary suite marks it ignored.
It checks the exact metadata and every interior luma sample, constructs progressive RGB
frames with equal channels, and requires a luminance Pass for both orders. In contrast, the
repeat-bob public oracle requires Fail. Doubling the output count alone does not establish
field-flash coverage. The comparison is evidence against substituting this filter for the
chosen model, not a claim about every use of BWDIF or every display.

For a source rebuild, use the helper repository at the pinned revision and its documented
`scripts/build-linux.sh x86_64-unknown-linux-gnu` command. The released archive's `BUILD-INFO`
also supplies all source hashes and build commands. No helper rebuild is required to run the
probe against the verified archive.

## Fields beside frames

[ADR 0364](../../adr/0364-an-interlaced-file-is-measured-as-frames-and-as-fields.md) compares the
two measurements. The files in [fields-beside-frames](fields-beside-frames/) rebuild its numbers.

All commands run from the repository root; `$D` stands for
`docs/research/interlaced-presentation/fields-beside-frames`.

For the flash tests and tally of point 2, first run `git switch --detach a181ebfa` in a clean
checkout. That commit contains both the patch and the test files it applies to.

| Step | Command |
| --- | --- |
| Generated files of point 1 | `FONT=<a font file> $D/make-media.sh <directory>` |
| Both measurements of each file, with a command built from `bed6da1f` | `$D/compare.sh <command> <report directory> <files>` |
| Flash tests of point 2 | `cp $D/exp_hook.rs crates/seizurecheck-core/tests/`, `git apply $D/flash-tests.patch`, then `ci/run bash -c 'SEIZURECHECK_EXP_OUT=/work/flash.tsv cargo test -p seizurecheck-core --test flash -- --skip trace'`; `ci/run` passes on only the variables it names, so the command sets this one inside the container, and `/work` is the repository root |
| Tally of point 2 | `python3 $D/tally.py flash.tsv`, variant A |

The hook passes each analysis's frames to the analyzer unchanged and, flagged top field first, to
spatial-bob-repeat, and writes both verdicts with their failure kinds. Variant B weaves pairs of
frames into one and was not used in the ADR.
