# Testing

What a test in this project must cover, and what may be used as test input.

## Test first

Write the test before the code. Run it and read the failure: it must fail because the behaviour is
missing, not because of a typo or a missing import. Then write the code that makes it pass. A test
written after the code has never been seen to fail, so nobody knows that it can.

Test through the interface a user or caller has. The command is tested by running the built
binary and reading its exit code and output, as `crates/seizurecheck-cli/tests/cli.rs` does. A library
rule is tested through the library's public functions.

## Command tests

The tests of `seizurecheck-cli` write their inputs as animated PNG files with
`crates/seizurecheck-cli/tests/support/mod.rs`, which gives each frame a delay of exactly one frame
unless a test sets another with `Apng::push_for`,
and use the decoder's fixtures for damaged files and for what the decoder decides. Why:
[ADR 0109](../adr/0109-command-tests-write-animated-png-inputs.md) and
[ADR 0170](../adr/0170-animated-png-delays-reach-the-analysis-at-their-stored-fraction.md).

- A new exit-code case gets a test that asserts the code, an empty standard output and the
  reason on standard error. `assert_refused` does all three for code 2, a refused file, and
  `assert_unfinished` for code 3, an unfinished run.
- A new field in the core's result fails `every_field_of_the_core_s_result_is_mapped_or_left_out`
  in `crates/seizurecheck-cli/src/mapping.rs`. Map the field, or list it there with the reason it is
  left out.
- `support::seizurecheck` passes `--threads` with this test's share of the processors: the
  processors divided by the tests that run at once, one per processor unless `RUST_TEST_THREADS`
  says otherwise, and at least 1. Without it every command of a file would start one thread per
  processor while the other tests run theirs
  ([ADR 0128](../adr/0128-commands-that-run-side-by-side-share-the-processors-equally.md)).
  `cargo test -- --test-threads N` is not read, so the commands then take fewer threads than they
  could. `support::seizurecheck_as_given` passes the arguments as they are, for a test that needs its
  exact arguments or a command that runs alone.
- `tests/trace.rs` runs a sample of Trace's videos at 1920 by 1080 through the binary, one at a
  time, about 600 MB each. Keep it to one test function so that the videos never run in
  parallel; its command runs alone and takes every processor.

`tests/full_disk.rs` runs the command on a disk that is full, and
`pictures_without_room_in_memory_are_given_up_only_when_no_place_takes_the_report` in
`src/command.rs` writes its reports there. Both need a small file system of their own, whose folder
`SEIZURECHECK_SMALL_DISK` names. `ci/run` provides one of 16 MiB in memory. Without the variable, as
on macOS and Windows, these tests check nothing. Those in `tests/full_disk.rs` take turns through
`small_disk`, as they fill the same disk.

## Every rule is tested at its threshold

A rule the tool checks has tests on both sides of each limit: the largest input that still passes
and the smallest input that fails. A limit of "more than three flashes in any one second" needs a
test with exactly three and a test with four. A rule that says "20 cd/m2 or more" and a rule that
says "more than 0.2" differ at the boundary value, so test the boundary value itself.

A limit that counts frames or measures time is tested at every rate of
`seizurecheck_testgen::FRAME_RATES` and once at variable frame times, and on every kind of content
of the flash tests' `CONTENTS` where the content can change the result. Loop over those tables
rather than copying a test per rate. A limit that the frame rate cannot move gets one test at
another rate, with a comment that says why. The
[reference set](../reference-set/README.md#synthetic-threshold-tests) lists the limits against
the rates and kinds of content.

The expected value in a test is written out as a literal. Never compute it with the code under
test or a copy of that code.

The one exception is a rule set's analysis version. `crates/seizurecheck-core/tests/rule_set.rs`
writes each one out as a literal, and the result digests are pinned together with it
([ADR 0032](../adr/0032-tool-version-and-analysis-version-per-standard.md)). Any other test that
checks the version a result names compares it with the rule set's constant, so that raising a
version does not add one more number to change. The specs leave the number to that test too:
they state the rule of ADR 0032.

## Tests give the same result everywhere

Verdicts must be identical on Linux, macOS and Windows and on x86-64 and ARM64, and the tests are
how that is shown. A test must not depend on the clock, the time zone, the locale, the network,
the order of a directory listing, the number of processor cores, or a random value without a fixed
seed. A test that fails on one platform only is a finding about the code. Find the cause; never
mark it as flaky and rerun it.

The number of threads is the one exception that may depend on the cores, because it changes no
result. An analysis in the flash and pattern tests of the core takes the share of the processors
that it holds of its binary's memory limit, at least one thread
([ADR 0129](../adr/0129-a-test-analysis-takes-its-memory-s-share-of-the-processors.md)), and the
thread tests compare 2, 3 and 16 threads against one. The Trace tests of the flash program start
their own workers, four per 1.8 GB of the limit, at least one
([ADR 0190](../adr/0190-the-trace-tests-start-workers-in-proportion-to-the-test-memory-limit.md)).

Those memory limits are 1.8 GB unless `SEIZURECHECK_TEST_MEMORY_MB` sets another, both from
`crates/seizurecheck-core/tests/memory_limit/mod.rs`. The value is a whole number of megabytes of
1,000,000 bytes, such as `SEIZURECHECK_TEST_MEMORY_MB=5400 ci/run`; `ci/run` passes it into the
container. A larger limit lets more analyses run at once, each on fewer threads, and changes no
result. A value the tests cannot read, such as `5.4` or `5400MB`, fails every test that analyses
through the limit.
[ADR 0187](../adr/0187-the-memory-limit-of-the-test-analyses-can-be-raised-from-the-environment.md)
has the time and peak memory of both programs at several limits.

The complete check sets the variable itself when nobody did. `ci/check.sh` asks
`cargo xtask test-memory`, which allows 900 MB for each processor the check may run on, at most
half of the memory that is free, at most the share of that memory the check has of the machine's
processors, at most 7,200 MB and never less than 1.8 GB, and the log of the check shows the
value with the processors and the memory it came from. On eight of 24 processors with 21.6 GB or
more free that is 7,200 MB, under which the two programs held up to 6.1 GB; with 19 GB free it
is 6,333 MB. Checks that share their
processors and start at the same moment each count the same free memory, so whoever starts
several on the same processors sets the variable for them. Otherwise set it only to check under
another limit. A single `cargo test` command keeps 1.8 GB.
[ADR 0305](../adr/0305-the-complete-check-takes-the-test-memory-limit-from-the-machine.md)
has the measurements.

The flash integration binary shares the analyses of the seven pinned generated videos between
the report digest and coverage assertions. It also shares the analyses of the original Trace
videos between tests. A test that changes a video, rule set, or thread count runs that analysis
separately. Each invocation of the test binary starts with an empty cache. When a change
needs the complete local check before a push, run it with `ci/run`.
[Local CI and platforms](local-ci.md) lists the hosted checks.

## Random clips against every way of analysing them

The analysis has fast paths that must not change a result: batches, runs that rule sets share, bit
slices, tables. Two kinds of test hold them against something slower, on random clips that
`tests/agreement/scenes.rs` of the core crate makes from a seed. Each clip is made of scenes, such
as grey openings, still pictures, flashes, ramps, held reds, cuts, fades and gaps in time.

- `tests/agreement.rs` compares the complete result of each rule set across the ways: alone or with
  the others, one frame at a time, in batches, and as the command does it. It does so on the scenes
  and on more sets of clips. `tests/agreement/varied.rs` changes the scenes: frames shown again,
  grey frames between coloured ones, codes outside the nominal range, dark halves, flat rows beside
  mixed ones, very wide pictures, full range and R'G'B' input. It also makes flashes that cross the
  picture, quick red flashes, without which a failing frame is seldom part of a batch of Ofcom
  alone, and flashes just around a limit, of which about half fail. `tests/agreement/stripes.rs`
  makes still, moving, bright and dark stripes, stripes that pulse while they move, wide stripes that
  pulse while they stand still, and stripes that rest for a long time and then move again after an
  earlier pattern that still waits for its second reading. This is the only check here that reaches
  the patterns. `tests/agreement/first_batch.rs` makes clips that start in grey, black or white, with
  a fade or with flashes, and mostly change above 160 cd/m². There the first batch takes over from
  frames analysed one at a time.
- `src/analysis/plain.rs` holds the analyzer against a plain analysis that follows each pixel by
  itself, after every frame, and at every frame of a batch. It covers the detection of luminance
  and red changes, the start of each gradual red change, the fine-pattern test, the synchrony gate,
  the runs, the windows and the largest count, also above the limit. It doesn't cover patterns, scene
  changes, flashes that move, the relaxed tier of NHK/JBA, the place and area of a finding, or content
  with a second red test. For ISO 9241-391 and for WCAG's small bursts it checks a bound and not the
  exact count. In a batch it also leaves out the gradual red changes of Ofcom and ISO 9241-391, which
  are counted later, and the counters that another one stands in for. `tests/agreement.rs` covers these.

Comparing the ways with each other is not enough, because they share code. Analysing one frame at
a time uses the fast detection too.

For a change to how frames are detected or counted, run many more clips, with seeds nobody used
before, in debug and in release:

```console
SEIZURECHECK_SEEDS=20000..30000 ci/run cargo test --release -p seizurecheck-core -- --ignored many_random_scenes
```

Do the same with `many_varied_scenes`, `many_moving_flashes`, `many_quick_flashes`,
`many_flashes_around_a_limit` and `many_late_first_batches`. For a change to how patterns are
measured, use `many_stripes`, `many_pulsing_stripes` and `many_wide_stripes_that_pulse`.

A fault in code that every way uses shows in neither test, unless the plain analysis covers it. For
a large rewrite, print a digest of each result for the same seeds with the code before it and with
the code after it, and compare the two.

A loop that runs only under some conditions needs a test that counts how many clips take it, as
`random_quick_flashes_take_the_loop_on_compact_bits` in `src/analysis/batch.rs` does. The count
shows that the loop runs, not that a failing frame goes through it. For that, put a fault in.

A new fast path needs a check that a fault in it fails one of these tests. Put the fault in, see
the test fail, and change the scenes when it doesn't. When the scenes still miss it, or show it in
fewer than one of a hundred clips, add a fixed clip next to the code, as in
`src/analysis/batch_all6.rs`.

`crates/seizurecheck-decode/tests/footage_agreement.rs` compares the ways on the files in the
directories that `SEIZURECHECK_FOOTAGE` and `SEIZURECHECK_BROADCASTS` name.

## Reference disagreements

When an actual result differs from a reference expectation, preserve the original expected data
and record the exact video, rule set, kind and actual result. Apply
[ADR 0256](../adr/0256-evidence-backed-reference-acceptance.md): a source-conflict resolution
requires pinned inputs, reproducible evidence and a regression protecting the demonstrated
result. Keep accepted conflicts in literal disagreement totals. Keep uncertain interpretations
open until a source-backed decision with distinguishing tests or a correction resolves them;
a named interpretation or an exception entry alone is not acceptance evidence. A no-verdict
result or incomplete analysis is not a complete pass.

For Trace, maintain the exact overall and kind ledgers in `tests/flash/trace.rs` and the
[case dispositions](../reference-set/trace-disagreements.md). Existing tests reject missing and
stale entries. Use those behavioral checks, rather than tests that assert documentation strings.

## The reference set

The reference set has four parts, and each is stored differently.

- **Synthetic threshold tests** are generated when the tests run. The repository holds the
  generator and the definitions, plus a checksum for each generated video, so every platform is
  shown to test the same frames.

  The Trace Center's definitions are vendored in `crates/seizurecheck-testgen/vendor/`, and
  `seizurecheck_testgen::TraceMedia` reads them. Take a Trace test's expected verdict from
  `TraceTest::verdict`, which reads the set's list, never from the definition's own
  `expected_result`: the two disagree in 31 definitions, which `TraceMedia::contradictions`
  lists. The checksum of each Trace video is in `crates/seizurecheck-testgen/tests/data/`.

  The regular-pattern tests are `docs/research/data/pattern-synthetic-set.json`, whose format
  `docs/research/pattern-prototype.md` defines, and `seizurecheck_testgen::pattern::PatternSet`
  reads and draws them. The file is the one place their definitions and expected verdicts live:
  a test of the pattern check takes each test's definition and expected verdicts from it and
  never copies them. The checksum of each of its videos is in
  `crates/seizurecheck-testgen/tests/data/pattern-video-digests.csv`.
- **Harmless real footage**, such as pans, grain, credits and distant fireworks, comes only from
  openly licensed sources. The files live in a separate public media repository with the source,
  the licence and a checksum for each clip. `cargo xtask real-footage` downloads them by checksum
  into the directory `SEIZURECHECK_FOOTAGE` names, runs the built command on each, and compares the
  verdicts, and for a whole file the report digest, with
  `docs/reference-set/real-footage-results.toml`. Openly licensed footage that
  flashes is fetched the same way from its original source and never stored in a repository.
  A harmless clip that does not pass is a finding: write it down in
  `docs/reference-set/real-footage.toml`, never change the expectation to match seizurecheck.
  [Real footage](../reference-set/real-footage.md) has the procedure.
- **Published test clips**, whose makers say what verdict they expect, are fetched by digest from
  where they were published and checked by the same command. The expectation stays as published.
  Where seizurecheck differs, a `[[finding]]` in `docs/reference-set/real-footage.toml` says why.
- **Real broadcasts with a documented outcome**, most of them failures, are copyrighted. This
  repository holds only a list, `docs/reference-set/broadcasts.toml`: what the clip is, where its
  outcome was documented, the time range and the expected verdict. The files stay on the
  maintainer's storage, and so does the `pins.toml` beside them that holds each file's digest
  ([ADR 0286](../adr/0286-privately-held-recordings-are-pinned-beside-the-files.md)).
  `crates/seizurecheck-decode/tests/broadcasts.rs` checks them where `SEIZURECHECK_BROADCASTS` names their
  directory, which the maintainer does before each release. Everywhere else they are skipped, and
  the skip is printed so nobody reads it as a pass. `docs/reference-set/README.md` has the
  procedure.

  Where a finding states a flash rate and a duration, `seizurecheck_testgen::documented` holds a
  rebuild of it, checked in `crates/seizurecheck-core/tests/documented_cases.rs`. A value the finding
  does not state is the weakest the finding allows for an expected fail and the strongest for an
  expected pass, and it says so in its `Basis`
  ([ADR 0103](../adr/0103-rebuilds-of-documented-broadcasts-take-the-weakest-stimulus-the-finding-allows.md)).
  A rebuild that does not get the finding's verdict is a finding about the engine or the
  description: write down the numbers, never tune the rebuild until it passes.

## Decoder fixtures

The files that `seizurecheck-decode` is tested with are generated, never collected:
`crates/seizurecheck-decode/tests/fixtures/generate.sh` renders the workspace's own test picture,
encodes it with a fixed FFmpeg, two files with a fixed GStreamer and the VVC streams with a second
fixed FFmpeg, in containers, and damages copies. Where a test needs motion the test picture lacks,
such as B pictures or a scene change between chosen pictures, the script uses that FFmpeg's
`testsrc2` source instead. The README beside it says how to regenerate and what the licence is.

- A new decoder behaviour gets a fixture from that script, a line in `digests.txt`, and a test
  that states a literal expected value.
- A lossless fixture is compared sample for sample with rendered frames. The pinned SHA3-256
  digests cover every fixture and are how a platform that decodes differently is found.
- seizurecheck analyses files as real tools write them. It refuses, with the message of FFmpeg or of
  its check and where in the file it happened: damage from real faults (a cut or truncated file,
  lost frames, zeroed or flipped bytes) where it detects it, every message of FFmpeg that ADR 0080
  and the records that narrow it count as damage, and structure no tool writes where a simple
  check finds it (a few lines, no new parser). Do not add a reading that gives a verdict on what
  is left of a damaged file; the readings `main` has stay until a separate decision. Crafting that only a new parser could detect goes on the limits page
  ([ADR 0317](../adr/0317-a-damaged-file-or-one-no-tool-writes-is-refused-with-its-reason.md)).
  A file that a common tool wrote and finished without trouble must get a verdict.
- A new test of a damaged file asserts the kind of error, its message and the frames handed
  out before it. The decoder runs on one thread, so all three are the same in every run
  ([ADR 0200](../adr/0200-the-decoder-runs-on-one-thread.md)).
- MPEG-1 and MPEG-2 video gets a verdict only inside the set of streams that `Syntax` in
  `crates/seizurecheck-decode/src/mpeg_video.rs` reads; every other stream is refused as not read or
  as damaged
  ([ADR 0186](../adr/0186-mpeg-video-gets-a-verdict-only-inside-a-set-seizurecheck-reads-itself.md)).
  To admit a new layout, add it to that set with a unit test for its row in `mpeg_video.rs` and
  a fixture from `generate.sh`, and give the reason in a record that narrows ADR 0186, as that
  record gives one for each row of its tables.

## Fuzzing the decoder

`crates/seizurecheck-decode/fuzz` holds a `cargo fuzz` target, `decode`. It writes any bytes to a file, opens
that file as a user's file is opened, reads its frames, up to about 8 million pixels, and then
`VideoFile::notes`. The decoder takes no picture of more than 4096 by 4096 pixels, as the command limits it by
the memory there is ([ADR
0737](../adr/0737-a-picture-too-large-for-the-memory-is-refused-before-ffmpeg-decodes-it.md)). An error from the
decoder is an answer. A panic, an abort, a crash, a hang or running out of memory fails the target. The fuzz
crate is a workspace of its own, so `cargo build` and `cargo test` in the root never build libFuzzer, and
`ci/check.sh` checks only that it is formatted, that its lockfile is current and that it builds.

### On GitHub

`.github/workflows/continuous-fuzzing.yml` fuzzes `main` all the time. ClusterFuzzLite builds the
target with AddressSanitizer from `.clusterfuzzlite/`. A run takes about five hours and starts the
next one. No pull request runs it. A crash can be a vulnerability that nobody has fixed yet, so the
workflow only shows that it found one. The reasons are in
[ADR 0654](../adr/0654-github-fuzzes-the-decoder-and-only-the-maintainer-can-read-a-finding.md).

A run that finds something fails, uploads the artifact `fuzz-finding-decode` and opens an issue, unless
one with the title "Fuzzing failed: decode" is still open. Only martinfrancois can decrypt the
artifact:

```sh
gh run download <run id> --repo martinfrancois/seizurecheck --name fuzz-finding-decode
openssl cms -decrypt -binary -inform DER -in finding.cms -inkey <private key> | tar -xz
```

- `home/runner/work/_temp/output.log` holds all the fuzzer printed.
- `out/artifacts/decode/address/` holds the input that crashed, and beside it the same input made
  smaller, with a name that ends in `-minimized`, when that worked.
- `home/runner/work/_temp/merge/` is there when the run got as far as reducing the corpus. It holds a
  log of its own and the inputs that crashed or took too long there.

When there is no input, the logs say what failed.

When a run fails, the push of the fix starts the next one, and the schedule does every six hours. To
start one yourself: `gh workflow run continuous-fuzzing.yml`.

### On your machine

The fixtures seed a run, and the inputs it finds go to `corpus/decode`, which git ignores, so a
later run on the same checkout starts from those as well:

```sh
ci/run bash -c 'cd crates/seizurecheck-decode/fuzz && mkdir -p corpus/decode \
  && nice -n 10 cargo fuzz run -s none decode corpus/decode ../tests/fixtures/media -- \
  -max_total_time=7200 -timeout=30 -fork=4 -ignore_crashes=1 -ignore_timeouts=1 \
  -ignore_ooms=1 -print_final_stats=1'
```

`-fork` sets how many processes run at once; on a machine that others share, keep it at 4 or
below. With the three `-ignore_` flags a run goes on after a finding and keeps each failing
input in `artifacts/decode`. To run one input again, name the file in the place of the two
directories and leave out everything after `--`.

`-s none` builds without a sanitizer, because the image of `ci/run` lacks the library that
AddressSanitizer needs. So a read or write past a buffer in the unsafe code of
`crates/seizurecheck-decode/src/ffi/` that does not crash goes unseen here. The runs on GitHub see it.

To run a finding again with AddressSanitizer, build the target as GitHub does and give it the input:

```sh
mkdir -p target/fuzz-asan
podman build --tag seizurecheck-fuzz --file .clusterfuzzlite/Dockerfile .
podman run --rm --env FUZZING_ENGINE=libfuzzer --env SANITIZER=address --env ARCHITECTURE=x86_64 \
  --env FUZZING_LANGUAGE=rust --env OUT=/out --volume "$PWD/target/fuzz-asan:/out" \
  seizurecheck-fuzz compile
target/fuzz-asan/decode <input>
```

### What stays out of reach

- A read or write past a buffer in FFmpeg's C code that does not crash: the libraries that
  `cargo xtask fetch-ffmpeg` fetches are built without a sanitizer. Finding it takes a second
  build of FFmpeg with `-fsanitize=address`.
- Coverage inside FFmpeg. libFuzzer steers by the code it instruments, which is the Rust code of
  the build and not FFmpeg's C code, so it reaches new code in a demuxer or a decoder only by
  chance and through the seeds. That needs the second FFmpeg build with `-fsanitize-coverage`.

[Issue 226](https://github.com/martinfrancois/seizurecheck/issues/226) is about closing these gaps.

### After a finding

A finding in seizurecheck's own code gets a fix, a fixture made by `generate.sh` that triggers it,
and a test, as any other decoder behaviour does. A finding whose fix needs a decision, such as a
change of what a verdict covers, gets an issue that holds the failing input instead, but only when
the input cannot harm anybody who opens it. A crash
inside FFmpeg can be a security fault in FFmpeg: report it privately, as
[FFmpeg's security page](https://ffmpeg.org/security.html) asks, and never in a public issue.

## Pinned outputs of the report crate

Three files of `seizurecheck-report` are compared byte for byte with what the code writes: the JSON
schema `schema/report.schema.json`, and the example reports `tests/data/example-report.json`
and `tests/data/example-report.html`. When a change to the report is meant to change one, set
the variable its test names and run that test, which then writes the file again:

```sh
SEIZURECHECK_WRITE_SCHEMA=1 ci/run cargo test -p seizurecheck-report --test schema
SEIZURECHECK_WRITE_EXAMPLE_JSON=1 ci/run cargo test -p seizurecheck-report --test json
SEIZURECHECK_WRITE_EXAMPLE_HTML=1 ci/run cargo test -p seizurecheck-report --test html
```

`ci/run` passes the three variables into the container. Read the diff of the file before you
commit it, and open the HTML example in a browser to see what the change does to the page. A
change to the schema sets the schema version as ADR 0060 and ADR 0329 say: it stays 1.0 until the
first release.

## Media in the repository

Commit no video, image or audio file unless its licence is open and stated next to it. Copyrighted
footage and footage of unknown origin never enter the repository, however short the clip. Prefer a
generator and a definition over a stored file.
[What must never be committed](never-commit.md) has the full list.
