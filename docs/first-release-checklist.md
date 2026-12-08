# First-release checklist

What must hold before the first release, 0.1.0, and where each requirement stands. This is the
only checklist for it. [Releasing](releasing.md) has the steps of a release, and the decision
records have the reasons.

[ADR 0019](adr/0019-go-public-bar.md) set a bar of four parts.
[ADR 0256](adr/0256-evidence-backed-reference-acceptance.md) replaced it with four gates that
must hold on the release candidate, and later records narrowed single gates. ADR 0019 asked
for its four parts before the repository becomes public. Under [ADR 0297](adr/0297-the-native-platform-comparison-runs-after-the-repository-is-public-and-before-the-first-release.md)
the switch comes after gates 1 to 3, and gate 4 holds the first release. The first table takes each part of ADR 0019 to the gate in force and
gives it one or more of three states:

- **Evidence.** A result at the commit that its row of [the evidence](#the-evidence) names.
- **Blocker.** Open work, with its issue.
- **Proposed change.** A change of the requirement that is not in force yet, with its record
  or pull request. Until it is, the requirement in force is the one in the accepted records on
  `main`.

## Rules for the evidence

- A result counts for the commit it ran on. The release candidate is the head of the release
  pull request, and every row of the evidence table is run again there.
- A green `ci/run` is evidence for gates 1 and 2 on the one machine it ran on. For gate 3 it
  counts only with the maintainer's recordings mounted, and only for the entries the broadcast test
  prints as "checked", because the test also passes when it skips every entry. It is no
  evidence for gate 4, and it never means by itself that the release may go ahead.
- "Checked" and "skipped" are counted apart. A skipped file is no evidence.
- An agreement total counts literal agreement with the published lists. A disagreement with an
  accepted decision record stays a disagreement in the total.
- A rebuild of a finding is not a broadcast. It supports the threshold tests of gate 2.
- The counts and the platform results of this page are in the evidence table and nowhere else
  on it, so a refresh changes one table.

## The four gates

| Gate | ADR 0019 asked for | In force | State |
| --- | --- | --- | --- |
| 1. Reference expectations | The expected result on every Trace video, for the rule sets its list covers | Gate 1 of ADR 0256: each expectation agrees, or its disagreement has an accepted decision record for that case. [ADR 0266](adr/0266-resolve-six-trace-timing-disagreements-from-source-evidence.md), [ADR 0268](adr/0268-resolve-two-trace-kind-disagreements-with-endpoint-controls.md) and [ADR 0287](adr/0287-the-eight-broadcast-trace-videos-keep-their-measured-failures.md) narrow it | **Evidence** at `e0aa08fb`, rows T1 to T6. Every disagreement has an accepted record, see [gate 1](#gate-1-the-trace-disagreements). Run again on the candidate |
| 2. Own numeric thresholds | Generated tests just above and just below each threshold, for regular patterns, HDR, the NHK/JBA guideline and frame rates other than 30 | Gate 2 of ADR 0256, as ADR 0019 had it | **Evidence** at `e0aa08fb`, rows T5 and G1 to G3, for the limits of the [threshold matrix](reference-set/README.md#synthetic-threshold-tests). Run again on the candidate |
| 3. Documented broadcasts | The expected verdict on a small set of real broadcasts with a documented outcome, whose files stay outside the repository | Gate 3 of ADR 0256, with the identity of each recording kept beside it ([ADR 0286](adr/0286-privately-held-recordings-are-pinned-beside-the-files.md)). [ADR 0347](adr/0347-the-recordings-the-owner-holds-complete-the-broadcast-gate-for-the-first-release.md), which martinfrancois decided on 2026-12-07, narrows it: the recordings he holds complete the gate when the broadcast test passes and prints "checked" for each of them and for at least two, with their limits stated beside the result | **Evidence** at `ec03c36d`, see row B2 and [gate 3](#gate-3-the-broadcast-evidence). Run again on the head of `main` before the switch, as [the last steps](#the-last-steps-in-order) say, and on the candidate, on the maintainer's machine |
| 4. Identical platforms | Linux, macOS and Windows green, with identical verdicts on the whole reference set | Gate 4 of ADR 0256, with the candidate revision, the analysis versions and matching result digests kept with the runs. [ADR 0345](adr/0345-the-platform-comparison-covers-the-files-every-runner-can-fetch.md), which martinfrancois decided on 2026-12-07, narrows it: the comparison covers the files every runner can fetch, and the privately held recordings count on Linux x86-64 only. [ADR 0297](adr/0297-the-native-platform-comparison-runs-after-the-repository-is-public-and-before-the-first-release.md), an order martinfrancois chose on 2026-12-01, narrows it too: the run comes after the repository is public and before the first release | **Blocker**: [issue 23](https://github.com/martinfrancois/seizurecheck/issues/23), with the runs so far in rows P1 to P3, see [gate 4](#gate-4-the-platform-evidence) |

ADR 0019 and ADR 0256 keep a comparison with PEAT or the Harding FPA optional. It is not part
of this checklist.

## The evidence

Each row counts for the commit in its "Commit" column and for no other. No row is for the
release candidate. Every row is run once more on the release commit.

The rows at `e0aa08fb563d405ed50b6132f4c260aa67eb6159`, the head of `main` on 2026-12-08, come
from one complete check of the tree of that commit, on one Linux x86-64 machine in the CI
container (command 8). That check runs the tests of commands 1 to 4, and of command 5 without the
recordings, inside one `cargo test`. Its last line was "All checks passed." B1 is read from the
file it names and V1 from the source of the same commit.

Rows B2, R1 and F1 are older, because they need the maintainer's recordings or a release archive:

- B2 ran on `ec03c36db4bb560ffe7a4e419b92574d240efc03` on 2026-12-07, in a complete check with
  the maintainer's recordings mounted.
- R1 and F1 ran on `f90ac67fb3c9ec615aea728ff446e71f8edeed0f` on 2026-12-07, in a checkout that
  differs from that commit only in `README.md` and in pages under `docs/` that commands 6 and 7
  do not read. The report digests pinned at `e0aa08fb` differ from those of `f90ac67f`, so F1
  does not show that an archive of a later commit gives them.

| Row | What | Result | Commit | Where it comes from |
| --- | --- | --- | --- | --- |
| T1 | Trace videos whose lists state a flash verdict | 334 videos in 17 sets | `e0aa08fb` | `the_seventeen_sets_hold_334_tests` in `crates/seizurecheck-core/tests/flash/trace.rs` |
| T2 | Agreement with the listed flash verdict, per rule set | ITU-R BT.1702-3 131 of 138, Ofcom 131 of 138, ISO 9241-391 131 of 138, WCAG 2.3.1 48 of 52, Trace Center 2024 proposal 166 of 176 | `e0aa08fb` | `agreement_per_set` in the same file, summed over the sets |
| T3 | The same over all five rule sets | 607 of 642 expectations agree. The other 35 are on 21 videos | `e0aa08fb` | The sum of T2, and the entries of `NOT_MET` |
| T4 | Videos whose verdict agrees and whose red flash result differs from the list | 4 | `e0aa08fb` | The entries of `RED_NOT_AS_LISTED` that are not in `NOT_MET` |
| T5 | The flash tests, which hold T1 to T4, T6 and the flash limits of the threshold matrix | 600 passed, 0 failed, 1 ignored. The ignored one writes the pinned Trace results | `e0aa08fb` | Command 1 |
| T6 | Videos whose lists pass them under ITU-R, Ofcom and ISO, whose flash verdict agrees, and that fail overall for a regular pattern | 2. Each fails for a pattern under those three rule sets and under NHK/JBA, which the lists do not cover | `e0aa08fb` | The failures: `crates/seizurecheck-core/tests/flash/trace-reference-results.tsv`, which `the_pinned_verdicts_match_the_results_on_the_trace_media` compares with the analysis. The listed verdicts: [the dispositions page](reference-set/trace-disagreements.md#pattern-failures-on-videos-the-lists-pass) |
| G1 | The pattern tests | 169 passed, 0 failed | `e0aa08fb` | Command 2 |
| G2 | The tests of the rebuilds | 23 passed, 0 failed | `e0aa08fb` | Command 3 |
| G3 | The report tests of the command, which hold the two decoded files of the threshold matrix | 70 passed, 0 failed | `e0aa08fb` | Command 4 |
| B1 | Broadcasts listed | 26 | `e0aa08fb` | [broadcasts.toml](reference-set/broadcasts.toml) |
| B2 | Broadcast test with the maintainer's recordings | 2 checked, 24 skipped. Both checked recordings get the verdict their entries expect, and the test passes | `ec03c36d` | Command 5 |
| B3 | Broadcast test without recordings, as on every other machine | 0 checked, 26 skipped. The test passes | `e0aa08fb` | Command 5 without the variable |
| R1 | Linux x86-64 archive | `seizurecheck-0.0.0-x86_64-unknown-linux-musl.tar.gz` has the SHA3-256 `3006156d0020f174af7d811adc7fb1fec870e1380d01ba3a0b3861a582805e3e`. Its program gives the pinned report of the smoke test. `SOURCE_DATE_EPOCH` was 1796618864, the commit time of that commit | `f90ac67f` | Command 6 |
| V1 | Analysis versions | 1 for each of the six rule sets, the value before the first release ([ADR 0329](adr/0329-the-version-numbers-restart-at-the-first-release.md)) | `e0aa08fb` | `analysis_version` in each rule set under `crates/seizurecheck-core/src/rule_set/` |
| F1 | Real footage with the program of the archive of R1 | 55 results, 0 skipped, 0 errors: the 29 whole files and the 26 time ranges. Every verdict and analysis version equals the pinned one, and so does the report digest of each whole file | `f90ac67f` | Command 7 |
| F2 | The 24 harmless real-footage files, with the program the complete check builds | 24 results, 0 skipped, 0 errors. Every verdict, analysis version and report digest equals the pinned one | `e0aa08fb` | Command 8 |
| P1 | Linux x86-64 | Rows T1 to F2, on one machine, at the commits they name. No hosted run | As in each row | The commands below |
| P2 | macOS | No run | None | None |
| P3 | Windows | No run | None | None |

T1 to T4 are constants that the flash tests assert, or sums of them. When a fix moves one, the
tests fail until the constants change, so the new numbers are in that pull request's change of
`trace.rs`.

### Run the rows again

Run these on the commit to be judged and replace the commits, the dates and the results above.
Rows T5, T6, G1 to G3, R1, V1, F1 and F2 can change with a pull request that changes a verdict,
a report or a test, so run them after the last such pull request has merged. A plain `ci/run`
runs the test targets of commands 1 to 5 inside `cargo test --locked --workspace`, and the
broadcast test prints its "checked" and "skipped" lines there too.

```sh
# 1: rows T1 to T6
ci/run cargo test --locked -p seizurecheck-core --test flash
# 2: row G1
ci/run cargo test --locked -p seizurecheck-core --test pattern
# 3: row G2
ci/run cargo test --locked -p seizurecheck-core --test documented_cases
# 4: row G3
ci/run cargo test --locked -p seizurecheck-cli --test reports
# 5: rows B2 and B3. The maintainer's machine only: the directory holds the recordings and pins.toml
SEIZURECHECK_BROADCASTS=/path/to/recordings ci/run cargo test --locked -p seizurecheck-decode --test broadcasts -- --nocapture
# 6: row R1. Its reference-results.json names the analysis versions of row V1 too
SOURCE_DATE_EPOCH=$(git log -1 --format=%ct) ci/run cargo xtask dist --target x86_64-unknown-linux-musl
ci/run cargo xtask smoke-test --archive dist/seizurecheck-<version>-x86_64-unknown-linux-musl.tar.gz
ci/run cargo xtask reference-results dist/reference-results.json
# 7: row F1, with the program unpacked from the archive of command 6
SEIZURECHECK_FOOTAGE=/path/to/footage ci/run cargo xtask real-footage --program <unpacked>/seizurecheck
# 8: the complete check, with row F2 and commands 1 to 5 without the recordings
env -u SEIZURECHECK_BROADCASTS SEIZURECHECK_FOOTAGE=/path/to/footage ci/run ci/check.sh
# Rows P1 to P3, on the public repository: the hosted run on the three platforms
gh workflow run ci.yml --ref <candidate> -f footage=all
```

A commit that changes this table changes the head it would describe. So the table in the
repository names, row by row, the commit of `main` each row was run on, and the last run, on the
head of the release pull request, is recorded as a comment on that pull request: the same rows,
the commit, and the link of the hosted run for P1 to P3.

## Gate 1: the Trace disagreements

[Trace dispositions](reference-set/trace-disagreements.md) lists every video whose verdict or
kind of flash differs from its list: the rule sets, the listed and the measured verdict, the
source evidence and the disposition. Each group has an accepted record:

| Group | Record | Who decided |
| --- | --- | --- |
| Videos whose list contradicts its own source, D1 to D4 | ADR 0256 | martinfrancois, 2026-11-18 |
| Timing videos of the Trace Center 2024 proposal | ADR 0266 | martinfrancois, 2026-11-19 |
| Kind-only videos of the proposal | ADR 0268 | martinfrancois, 2026-11-19 |
| Timing and kind-only videos of the broadcast rule sets | ADR 0287 | The implementing agent under martinfrancois's delegation, 2026-11-29. He accepted them on 2026-12-01 |
| Videos that pass their list, which tests flashes only, and fail overall for a regular pattern | [ADR 0339](adr/0339-the-default-pattern-band-reaches-from-3-2-to-9-picture-heights.md) | The implementing agent, 2026-12-07, under martinfrancois's rule of 2026-12-03 that evidence decides whether content fails |

Rows T2 to T4 compare flash verdicts, as the lists do, so the last group does not move them.
Row T6 counts it, and
[its section of the dispositions page](reference-set/trace-disagreements.md#pattern-failures-on-videos-the-lists-pass)
names the videos.

The gate holds on a candidate when command 1 passes there. A new difference in a flash verdict
fails `every_trace_expectation_is_met_or_listed_as_not_met`, and a new difference in the kind
of flash in the two combined sets fails `the_combined_sets_fail_for_the_kinds_their_lists_name`. The pinned results
hold the overall outcome of every video, pattern failures included, and a change of one fails
`the_pinned_verdicts_match_the_results_on_the_trace_media`. Each new difference needs its own
accepted record before the gate holds again. Adding it to `NOT_MET` or `RED_NOT_AS_LISTED`, or
recording the pinned results again, is not enough.

## Gate 3: the broadcast evidence

| Kind of evidence | What exists | What it establishes |
| --- | --- | --- |
| A broadcaster's own file, or a recording matched to the finding in time | None | Nothing yet |
| Privately held recordings of listed broadcasts | Row B2. Their findings are Ofcom's [bulletin 178](https://www.ofcom.org.uk/siteassets/resources/documents/about-ofcom/bulletins/broadcast-bulletins/archive/obb178/obb178.pdf?v=332668) and [bulletin 287](https://www.ofcom.org.uk/__data/assets/pdf_file/0020/51662/issue_287.pdf) | Each whole file gets the Ofcom fail its finding expects, on Linux x86-64. Both are failures under one rule set, so no real broadcast checks a pass. The result does not show that a recording is the transmitted version, or that the failure lies where the finding places it |
| Rebuilds of findings | Row G2 | That frames built from a finding's numbers get the verdict the finding supports. They are not broadcasts and do not count for this gate |

ADR 0347 lets the privately held recordings complete the gate with those limits stated. The
gate holds on a candidate when command 5 passes there with the maintainer's directory and prints
"checked" for every recording the maintainer has pinned, and for at least two.

Entries without a recording are skipped and are no evidence. The follow-up is
[issue 525](https://github.com/martinfrancois/seizurecheck/issues/525), which asks for a check of the other 24 listed broadcasts. It does not hold back
the first release. The digests of the recordings and what links each to its broadcast stay
beside the files (ADR 0286).

## Gate 4: the platform evidence

Rows P1 to P3 name the platforms that ran the commits of the evidence table. Under ADR 0345 the
comparison is every test of the workspace and the whole real footage on the three platforms. The privately
held recordings are outside it and count for gate 3 on Linux x86-64. While the repository was
private, the account's Actions budget stopped every hosted job before its first step, and
issue 23 has the record of that.

Results from earlier commits don't count for this one. The decoder's tests passed on macOS and
Windows on an early state of the crate, see
[the decoder on macOS and Windows](agents/local-ci.md#the-decoder-on-macos-and-windows).
Issue 23 also records emulated Linux ARM64 and Windows runs of an older commit.

## Required work, accepted limits and later work

**Required before the first release.** The four gates, and every open issue with the label
`release blocker`, whose description is "Must be done before the first release":

```sh
gh issue list --label "release blocker" --state open
```

**Accepted limits.** The release goes out with these. They are no reason to hold it.

- [What a pass does not cover](what-a-pass-does-not-cover.md) lists what the analysis does not
  look for, where it reads a rule leniently, and the open defects.
- Open issues with the label `documented limit`. Its description says that the limits page or
  the report tells users already and that a test pins the behaviour.
- Motion counts as flashing, so harmless pans and scrolling credits can fail
  ([ADR 0140](adr/0140-motion-stays-in-the-flash-count.md)). martinfrancois decided on 2026-12-03
  that the release goes ahead with it, in
  [issue 37](https://github.com/martinfrancois/seizurecheck/issues/37#issuecomment-7482122284).
  The README says so at its top.

An issue that has the label `release blocker` is required work, whatever else it has. A row
on the limits page or the label `documented limit` does not make it an accepted limit.

An earlier comment on
[issue 245](https://github.com/martinfrancois/seizurecheck/issues/245) named three issues as
critical for the release. Two are closed as completed:
[issue 166](https://github.com/martinfrancois/seizurecheck/issues/166), about damaged MPEG
video, and [issue 181](https://github.com/martinfrancois/seizurecheck/issues/181), about slow
changes. The third is issue 37 above.

**Later work.** Not needed for the first release:

- the comparison with PEAT or the Harding FPA;
- [issue 396](https://github.com/martinfrancois/seizurecheck/issues/396) and
  [issue 397](https://github.com/martinfrancois/seizurecheck/issues/397), a note and a better
  method for harmless motion;
- [issue 525](https://github.com/martinfrancois/seizurecheck/issues/525), the check of the other 24 listed broadcasts, which needs recordings of them;
- [issue 310](https://github.com/martinfrancois/seizurecheck/issues/310), a Homebrew tap;
- CI jobs for macOS x86-64 and Linux ARM64, which have a pinned FFmpeg archive and a release
  archive and no job in `ci.yml`.

## The last steps in order

1. The required work is merged, and `gh issue list --label "release blocker" --state open`
   shows only issue 23 and issue 245, which asked for this checklist.
2. The evidence table is refreshed on the head of `main`.
3. The maintainer reads gates 1 to 3 on that table.
4. The maintainer reads the emulated platform runs that issue 23 records and makes the repository
   public. The platform run comes after it
   ([ADR 0297](adr/0297-the-native-platform-comparison-runs-after-the-repository-is-public-and-before-the-first-release.md)).
5. The release pull request is open, and the rows are run a last time on its head, with the
   hosted run of issue 23 green on the three platforms. The result goes into a comment on the
   release pull request.
6. The release of [issue 43](https://github.com/martinfrancois/seizurecheck/issues/43), as
   [Releasing](releasing.md#cut-a-release) describes. Issue 43 asks for a dry run of the
   release build first and lists what both must confirm.
7. The README changes from building from source to installing a release, as
   [Releasing](releasing.md#the-readme-at-the-first-release) lists.
