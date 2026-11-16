# Testing

What a test in this project must cover, and what may be used as test input.

## Test first

Write the test before the code. Run it and read the failure: it must fail because the behaviour is
missing, not because of a typo or a missing import. Then write the code that makes it pass. A test
written after the code has never been seen to fail, so nobody knows that it can.

Test through the interface a user or caller has. The command is tested by running the built
binary and reading its exit code and output, as `crates/psecheck-cli/tests/cli.rs` does. A library
rule is tested through the library's public functions.

## Command tests

The tests of `psecheck-cli` write their inputs as animated PNG files with
`crates/psecheck-cli/tests/support/mod.rs`, which gives each frame a delay of exactly one frame,
and use the decoder's fixtures for damaged files and for what the decoder decides. Why:
[ADR 0109](../adr/0109-command-tests-write-animated-png-inputs.md) and
[ADR 0170](../adr/0170-animated-png-delays-reach-the-analysis-at-their-stored-fraction.md).

- A new exit-code case gets a test that asserts the code, an empty standard output and the
  reason on standard error. `assert_no_verdict` does all three for code 2.
- A new field in the core's result fails `every_field_of_the_core_s_result_is_mapped_or_left_out`
  in `crates/psecheck-cli/src/mapping.rs`. Map the field, or list it there with the reason it is
  left out.
- `support::psecheck` passes `--threads` with this test's share of the processors: the
  processors divided by the tests that run at once, one per processor unless `RUST_TEST_THREADS`
  says otherwise, and at least 1. Without it every command of a file would start one thread per
  processor while the other tests run theirs
  ([ADR 0128](../adr/0128-commands-that-run-side-by-side-share-the-processors-equally.md)).
  `cargo test -- --test-threads N` is not read, so the commands then take fewer threads than they
  could. `support::psecheck_as_given` passes the arguments as they are, for a test that needs its
  exact arguments or a command that runs alone.
- `tests/trace.rs` runs a sample of Trace's videos at 1920 by 1080 through the binary, one at a
  time, about 600 MB each. Keep it to one test function so that the videos never run in
  parallel; its command runs alone and takes every processor.

## Every rule is tested at its threshold

A rule the tool checks has tests on both sides of each limit: the largest input that still passes
and the smallest input that fails. A limit of "more than three flashes in any one second" needs a
test with exactly three and a test with four. A rule that says "20 cd/m2 or more" and a rule that
says "more than 0.2" differ at the boundary value, so test the boundary value itself.

A limit that counts frames or measures time is tested at every rate of
`psecheck_testgen::FRAME_RATES` and once at variable frame times, and on every kind of content
of the flash tests' `CONTENTS` where the content can change the result. Loop over those tables
rather than copying a test per rate. A limit that the frame rate cannot move gets one test at
another rate, with a comment that says why. The
[reference set](../reference-set/README.md#synthetic-threshold-tests) lists the limits against
the rates and kinds of content.

The expected value in a test is written out as a literal. Never compute it with the code under
test or a copy of that code.

The one exception is a rule set's analysis version. `crates/psecheck-core/tests/rule_set.rs`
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

Those memory limits are 1.8 GB unless `PSECHECK_TEST_MEMORY_MB` sets another, both from
`crates/psecheck-core/tests/memory_limit/mod.rs`. The value is a whole number of megabytes of
1,000,000 bytes, such as `PSECHECK_TEST_MEMORY_MB=5400 ci/run`; `ci/run` passes it into the
container. A larger limit lets more analyses run at once, each on fewer threads, and changes no
result. A value the tests cannot read, such as `5.4` or `5400MB`, fails every test that analyses
through the limit. Leave it unset on a machine with little memory and on hosted CI.
[ADR 0187](../adr/0187-the-memory-limit-of-the-test-analyses-can-be-raised-from-the-environment.md)
has the time and peak memory of both programs at several limits, and the value it chose for a
machine with 24 processors and 30 GB.

## The reference set

The reference set has three parts, and each is stored differently.

- **Synthetic threshold tests** are generated when the tests run. The repository holds the
  generator and the definitions, plus a checksum for each generated video, so every platform is
  shown to test the same frames.

  The Trace Center's definitions are vendored in `crates/psecheck-testgen/vendor/`, and
  `psecheck_testgen::TraceMedia` reads them. Take a Trace test's expected verdict from
  `TraceTest::verdict`, which reads the set's list, never from the definition's own
  `expected_result`: the two disagree in 31 definitions, which `TraceMedia::contradictions`
  lists. The checksum of each Trace video is in `crates/psecheck-testgen/tests/data/`.

  The regular-pattern tests are `docs/research/data/pattern-synthetic-set.json`, whose format
  `docs/research/pattern-prototype.md` defines, and `psecheck_testgen::pattern::PatternSet`
  reads and draws them. The file is the one place their definitions and expected verdicts live:
  a test of the pattern check takes each test's definition and expected verdicts from it and
  never copies them. The checksum of each of its videos is in
  `crates/psecheck-testgen/tests/data/pattern-video-digests.csv`.
- **Harmless real footage**, such as pans, grain, credits and distant fireworks, comes only from
  openly licensed sources. The files live in a separate public media repository with the source,
  the licence and a checksum for each clip. `cargo xtask real-footage` downloads them by checksum
  into the directory `PSECHECK_FOOTAGE` names, runs the built command on each, and compares the
  verdicts with `docs/reference-set/real-footage-results.toml`. Openly licensed footage that
  flashes is fetched the same way from its original source and never stored in a repository.
  A harmless clip that does not pass is a finding: write it down in
  `docs/reference-set/real-footage.toml`, never change the expectation to match psecheck.
  [Real footage](../reference-set/real-footage.md) has the procedure.
- **Real broadcasts with a documented outcome**, most of them failures, are copyrighted. This
  repository holds only a list, `docs/reference-set/broadcasts.toml`: what the clip is, where its
  outcome was documented, the time range, a checksum and the expected verdict. The files stay on
  the owner's storage.
  `crates/psecheck-decode/tests/broadcasts.rs` checks them where `PSECHECK_BROADCASTS` names their
  directory, which the owner does before each release. Everywhere else they are skipped, and the
  skip is printed so nobody reads it as a pass. `docs/reference-set/README.md` has the procedure.

  Where a finding states a flash rate and a duration, `psecheck_testgen::documented` holds a
  rebuild of it, checked in `crates/psecheck-core/tests/documented_cases.rs`. A value the finding
  does not state is the weakest the finding allows for an expected fail and the strongest for an
  expected pass, and it says so in its `Basis`
  ([ADR 0103](../adr/0103-rebuilds-of-documented-broadcasts-take-the-weakest-stimulus-the-finding-allows.md)).
  A rebuild that does not get the finding's verdict is a finding about the engine or the
  description: write down the numbers, never tune the rebuild until it passes.

## Decoder fixtures

The files that `psecheck-decode` is tested with are generated, never collected:
`crates/psecheck-decode/tests/fixtures/generate.sh` renders the workspace's own test picture,
encodes it with a fixed FFmpeg in a container and damages copies. The README beside it says how
to regenerate and what the licence is.

- A new decoder behaviour gets a fixture from that script, a line in `digests.txt`, and a test
  that states a literal expected value.
- A lossless fixture is compared sample for sample with rendered frames. The pinned SHA3-256
  digests cover every fixture and are how a platform that decodes differently is found.
- A test of a damaged file asserts the kind of error and its message, and the frame count only
  where the cause is found before decoding starts. The decoder works on several frames at once,
  so the number of frames handed out before the error varies from run to run.
- MPEG-1 and MPEG-2 video gets a verdict only inside the set of streams that `Syntax` in
  `crates/psecheck-decode/src/mpeg_video.rs` reads; every other stream is refused as not read or
  as damaged
  ([ADR 0186](../adr/0186-mpeg-video-gets-a-verdict-only-inside-a-set-psecheck-reads-itself.md)).
  To admit a new layout, add it to that set with a unit test for its row in `mpeg_video.rs` and
  a fixture from `generate.sh`, and give the reason in a record that narrows ADR 0186, as that
  record gives one for each row of its tables.

## Pinned outputs of the report crate

Three files of `psecheck-report` are compared byte for byte with what the code writes: the JSON
schema `schema/report.schema.json`, and the example reports `tests/data/example-report.json`
and `tests/data/example-report.html`. When a change to the report is meant to change one, set
the variable its test names and run that test, which then writes the file again:

```sh
PSECHECK_WRITE_SCHEMA=1 ci/run cargo test -p psecheck-report --test schema
PSECHECK_WRITE_EXAMPLE_JSON=1 ci/run cargo test -p psecheck-report --test json
PSECHECK_WRITE_EXAMPLE_HTML=1 ci/run cargo test -p psecheck-report --test html
```

`ci/run` passes the three variables into the container. Read the diff of the file before you
commit it, and open the HTML example in a browser to see what the change does to the page. A
change to the schema also raises the schema version, as the schema test's message says.

## Media in the repository

Commit no video, image or audio file unless its licence is open and stated next to it. Copyrighted
footage and footage of unknown origin never enter the repository, however short the clip. Prefer a
generator and a definition over a stored file.
[What must never be committed](never-commit.md) has the full list.
