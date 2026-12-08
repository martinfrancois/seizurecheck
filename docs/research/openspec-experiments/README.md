# OpenSpec in this project: seven experiments

Measured on 2026-12-07 for [issue 539](https://github.com/martinfrancois/seizurecheck/issues/539).
The question was whether OpenSpec helps this project, and if so, how to use it with less cost. The
repository then pinned OpenSpec 2.0.0
([ADR 0002](../../adr/0002-openspec-changes-with-a-decision-review-step.md)); some runs used 2.3.0.
Unless a section says otherwise, the numbers are for commit ec03c36 on `main`.

Three decisions rest on this page:

- [ADR 0352](../../adr/0352-openspec-stays-and-no-other-spec-tool-replaces-it.md): OpenSpec stays,
  and no other spec tool replaces it.
- [ADR 0353](../../adr/0353-the-generated-openspec-skills-are-removed.md): the generated OpenSpec
  skills are removed.
- [ADR 0354](../../adr/0354-openspec-verify-is-not-used-and-the-spec-reviewer-stays-the-gate.md):
  OpenSpec's verify step is not used, and the Spec reviewer stays the gate.

The numbers come from four sources:

1. **The repository's history.** Anyone with a clone can repeat these with the scripts beside this
   page.
2. **The agents' session logs** from 2026-11-12 to 2026-12-07: 852 Claude Code sessions and 855
   Codex sessions that name the project, with 128,437 tool calls between them. They are not
   public. The page gives the counts and how each was made, so the method can be run on other
   logs.
3. **The Spec reviewer's saved answers.** These are not public either.
4. **Pull request descriptions on GitHub.**

The scripts:

| Script | What it prints |
| --- | --- |
| [`lines_by_area.py`](lines_by_area.py) | Lines added per area in the commits that archive a change |
| [`modified_copies.py`](modified_copies.py) | How much of each MODIFIED requirement is an unchanged copy |
| [`samples.py`](samples.py) | The two samples read by hand in sections 2 and 3 |
| [`openspec_failures.py`](openspec_failures.py) | The `openspec` calls, failures and repair times in a set of session logs |
| [`skills-trial/`](skills-trial/) | The prompts and the run script of section 5 |
| [`verify-test/`](verify-test/) | The prompts and the scripts that build, run, grade and count section 7 |

The first three take the path of a clone and a branch, for example
`python3 lines_by_area.py ~/seizurecheck origin/main`. `openspec_failures.py` takes two files that
list session logs, one path per line.

## 1. What OpenSpec costs

**Question.** What does writing and keeping the specs cost, in text, failures, conflicts, CI time
and review?

**Method.**

- Sizes come from `git ls-tree` and `git grep -c ''` on the specs, the archive, the decision
  records and the Rust code.
- Lines added per area come from `git log --numstat` (`lines_by_area.py`).
- The MODIFIED copies come from `modified_copies.py`. It compares every MODIFIED requirement in an
  archived change with the same requirement in the parent commit's spec, line by line, without
  blank lines.
- Validation failures come from the session logs (`openspec_failures.py`, which lists the markers).
  A call is a tool call whose command text names an `openspec` subcommand; a failing call is one
  whose output holds one of the failure markers. The match is on text, so a command that only
  prints those words would count too; the logs were not checked for such cases. A failure episode
  runs from the first failing call to the next call in the same session whose output holds a pass
  marker. Its repair time is that interval, capped at 10 minutes.
- Conflicts come from the conflict lines in the tool output of the session logs.
- The CI step was timed by hand three times.

**Numbers.**

| What | Count |
| --- | --- |
| Capability specs | 17 |
| Requirements | 435 |
| Scenarios | 1,416 |
| Spec text | 11,973 lines, 0.57 MB |
| Largest spec (`decoding`) | 103 requirements, 447 scenarios, 165 KB, about 41,000 tokens |
| Archived changes | 140, from 2026-11-13 to 2026-12-07 |
| Archive text | 37,824 lines in 954 files, 1.83 MB |
| Lines per change | median 200, 90th percentile 565, most 1,439 |
| Median lines per artifact | spec delta 84, proposal 38, design 32.5, tasks 23, adr 17.5 |

For scale: the OpenSpec text comes to 2.40 MB, the Rust code to 5.21 MB, and the decision records
to 2.49 MB.

Of the 263 commits on `main`, 132 add an archived change. The median such commit adds these lines:

| Area | Median lines added |
| --- | --- |
| Archive | 217 |
| Specs | 54.5 |
| Rust outside tests | 297 |
| Tests | 217.5 |
| Decision records | 186.5 |

The median share of added lines that is OpenSpec is 24%.

OpenSpec requires a MODIFIED requirement to be restated in full. The archive holds 234 MODIFIED
requirements with 6,073 non-blank lines, and 4,104 of those lines (68%) are unchanged copies.

Validation failures in the session logs:

| | Claude Code | Codex |
| --- | --- | --- |
| Tool calls whose command names an `openspec` subcommand | 1,087 | 225 |
| Calls whose output held a failure marker | 186 | 9 |
| Failure episodes | 121 | 8 |
| Time to repair | median 19 s, 90th percentile 86 s | median 37 s |
| Repair time summed over the episodes that ended in a pass, each capped at 10 minutes | 1.9 h | 0.2 h |

The most common error is "MODIFIED ... omits scenario(s) the current spec still has".

Conflicts:

- 46 of 391 conflict lines in the tool output are in `openspec/specs/`.
- 25 of the 46 are in `decoding/spec.md`, the third most conflicted file.
- The agents describe them as both sides adding a requirement, resolved by keeping both.

CI: `openspec validate --all --strict --no-interactive` took 0.21, 0.14 and 0.13 s. A complete
check takes about an hour. The step validates the 17 specs, not the archive.

Parts that went unused:

- The six generated skills were never invoked in any session.
- `openspec show`, which `default-workflow.md` recommends, ran 5 times.
- All 140 changes have a `design.md`, although the instruction says to create one only if
  needed. The reason is that `adr` and `tasks` both require `design`.

**Not measured.**

- Writing time and tokens per artifact. Restated prose is cheaper to write than code, so the
  share of effort is probably smaller than 24%; that is a judgement.
- Per-step CI times. The batch logs carry no timestamps.
- The time conflicts in `openspec/specs/` took to resolve.

**Conclusion.** The measured cost lies in text more than in time:

- unchanged MODIFIED copies;
- an archive that repeats other records (section 3);
- review rounds on spec wording (section 4).

The repair intervals, each capped at 10 minutes, sum to about 2.1 h over 140 changes, and the CI
step takes under a second. How long the conflicts took was not measured; the agents describe each as keeping both
sides.

## 2. Drift check of 20 requirements

**Question.** Do the specs say what the code does, and do they say anything nothing else says?

**Method.**

1. `samples.py` draws 20 of the 435 requirements with `random.seed(20261207)`.
2. A reader (an Opus agent) answered four questions for each requirement, citing file and line:
   - Does the code do what the text and every scenario say?
   - Would a test fail if the behaviour broke, and is that test tied to the scenario?
   - Does a decision record, a test or a page under `docs/` already say it?
   - Does the text name functions, types or crates?
3. Nothing was built or run: "a test would fail" means the test asserts the value.

**Numbers.**

| Question | Result |
| --- | --- |
| Code does what the requirement says | 16 match, 4 in part, 0 drifted |
| A test would fail | 14 tied to every scenario, 6 with gaps, 0 untested |
| Says something nothing else says | 0 of 20; 19 restate a decision record, 1 restates `docs/releasing.md` |
| Holds implementation detail | 10 of 20 |

- All four partial matches come from wording narrower than the code.
- Three citations were wrong or stale.

Agents had found and fixed drift earlier:

- the report spec gave schema 2.8 while the code wrote 2.9;
- the rule-set specs stated stale analysis versions.

**Not measured.** Whether reading a spec led an agent to the right behaviour.

**Conclusion.** The specs are accurate.

- No single requirement is the only source of its fact.
- The specs as a whole are, because they give the current rules in one place. The same facts are
  spread over 300 decision records and 2,529 tests. Many of those records were later narrowed or
  superseded.
- Half the requirements hold detail that belongs in the design.

## 3. Overlap check of 15 archived changes

**Question.** What do the archived change folders hold that the decision records, the tests, the
pull request text and the specs do not?

**Method.**

1. `samples.py` draws 15 of the archived changes whose commit names a pull request, with the same
   seed.
2. For each change, a reader (an Opus agent) read:
   - every artifact;
   - the decision records it names;
   - the tests its commit adds;
   - the pull request text.
3. The reader marked every statement with where else it appears.

**Numbers.**

- About 93% of the 2,879 lines repeat other text. The count is weighted by lines.
- 11 statements, from 6 of the changes, appear nowhere else; 9 changes add none.
- About 570 lines (20%) are unchanged MODIFIED copies.
- `design.md` restates the decision record, `tasks.md` restates the pull request's test list, and
  `adr.md` points to the record.
- The reader found 4 contradictions, 1 broken link and 3 stale statements. For example,
  `retain-h264-pps-sequence-binding` still states a reset rule that
  [ADR 0265](../../adr/0265-h264-counts-follow-the-active-sequence.md) reversed the next day.
  Archived changes never get the "Narrowed by" note a decision record gets.
- 2 changes were archived with boxes unticked for work their pull requests report as done.
- Agents rarely open the archive: Claude Code's Read tool opened an archived change 7 times, and
  a decision record 193 times.
- 128 of the 140 `adr.md` files name a decision record's file.

**Not measured.**

- Whether the `adr` step produces records that would otherwise be missing.

**Conclusion.** The per-change folders are mostly a second copy, and they go stale. The decision
review step is cheap, so it stays.

## 4. What the Spec reviewer finds

**Question.** Does reviewing against an OpenSpec change find more than reviewing against the issue?

**Method.**

1. 40 saved files of the Spec reviewer were drawn at random. 26 of them are distinct review
   rounds; the others are copies, prompts or unrelated files.
2. A reader (an Opus agent) put every finding in one class:
   - **A:** a code defect found from a spec line, with the line quoted.
   - **B:** the spec text itself was wrong.
   - **C:** a code or test defect where the spec played no part.
   - **D:** wording, process or a nit.
   - **E:** a test gap against a scenario.

**Numbers.**

| Reviewed against | Rounds | A | B | C | D | E |
| --- | --- | --- | --- | --- | --- | --- |
| An OpenSpec change | 17 | 7 | 12 | 26 | 22 | 5 |
| The issue only | 9 | 0 | 0 | 15 | 25 | 0 |

- Of the 7 class A findings, the reader judged 4 likely findable from the issue or the decision
  record alone, 3 unclear, and none clearly not.
- 4 of the 7 came from [#321](https://github.com/martinfrancois/seizurecheck/issues/321), which
  never merged.
- The clearest case of a spec line mattering is
  [#332](https://github.com/martinfrancois/seizurecheck/issues/332), round 3. "`IEND` holds its
  check value" made a missing CRC check a defect, and the code was fixed.

**Not measured.** Defects that slipped through because a spec was wrong; that needs a larger sample.

**Conclusion.** The rounds that reviewed against a change found class A and E defects, and the
rounds that reviewed against an issue found none. The two groups reviewed different pull requests,
though, and 4 of the 7 class A findings looked findable from the issue or the record alone. So the
sample does not show that the spec is what found them. What it does show is the cost: 12 of the 72
findings against a change were about the spec's own wording (B), and each cost a fix and often
another round.

## 5. The generated skills: use them more, or remove them?

**Question.** Six OpenSpec skills were generated into the repository and never used. Would using
them help, or should they go?

**Method.**

- The session logs give where each session started, and which skills it listed and
  invoked.
- A trial ran three change tasks, each twice per arm, with `claude -p --model haiku` and OpenSpec
  2.3.0 (prompts and script in [`skills-trial/`](skills-trial/)). Each run started from a fresh
  worktree of `main`. The three tasks:
  1. Make the H.264 skipped-frame error say how many frames are missing. This modifies a
     requirement with 7 scenarios.
  2. Add a `--quiet` option.
  3. Give a GIF with a zero logical screen size no verdict.
- Each run had to plan and archive the change and pass `openspec validate --all --strict`,
  without writing code. The two arms:
  - **S:** told to use `openspec-propose` and `openspec-archive-change`.
  - **D:** told to follow `AGENTS.md` and `docs/agents/`, with the skills removed from its
    worktree.
- A blind grader (an Opus agent) scored each change folder without knowing the arm. It graded
  against `openspec/config.yaml`, the schema, the docs and `CONTEXT.md`, on 7 points, each 0
  (fails), 1 (partly) or 2 (meets):
  1. the delta is correct, and MODIFIED blocks keep their scenarios;
  2. the requirements state observable behaviour only;
  3. the scenarios state their limits and can be tested;
  4. the words follow the glossary;
  5. the decision review is done, with a record where one is due;
  6. little text repeats other text;
  7. the change stays in the task's scope.

**Numbers.**

Why agents never used the skills:

- 806 of the 852 Claude Code sessions started outside a checkout and reached worktrees by absolute
  path. Claude Code loads project skills from the directory it starts in, so those sessions never
  saw them.
- 707 Codex sessions listed the skills, and none invoked one.
- `default-workflow.md` does not mention the skills.

| Mean per run | S, skills | D, docs |
| --- | --- | --- |
| Wall time | 156 s | 129 s |
| Cost | $0.19 | $0.093 |
| Input tokens, cache included | 3.43 M | 2.25 M |
| Turns | 37.5 | 29.2 |
| Runs with a validation failure | 2 of 6 | 1 of 6 |
| Lines in the change folder | 198 | 159 |
| Runs that wrote a decision record | 4 of 6 | 6 of 6 |
| Blind grade, out of 14 | 11.67 | 11.83 |

What the S runs did:

- No S run called the Skill tool. The agents read the skill files with `cat` and followed them by
  hand.
- Two S runs merged the specs themselves and moved the folder with `mv`, as the archive skill says,
  instead of running `openspec archive`.
- One S run added a requirement and left the old one unchanged, so the main spec contradicted
  itself.

**Not measured.**

- Codex runs. 707 Codex sessions had already listed the skills without using them.
- A larger sample. Six runs per arm on one small model shows the time and cost gaps. The
  difference in grade, 0.16, is noise.

**Conclusion.** Remove all seven, router included. The docs and the CLI already do their job, and
following the skills cost twice the money for the same grade. The archive skill also bypasses
the CLI's checked merge. `openspec update` does not put deleted skills back. A contributor who wants
them can install them for themselves with `openspec init --scope global`.

## 6. Alternatives

**Question.** Would another spec tool, or none, serve the project better?

**Method.** Each tool's repository, releases and docs were read at the source on 2026-12-07:
[OpenSpec](https://github.com/Fission-AI/OpenSpec), [spec-kit](https://github.com/github/spec-kit),
[Kiro specs](https://kiro.dev/docs/specs), [cc-sdd](https://github.com/gotalab/cc-sdd),
[BMAD](https://github.com/bmad-code-org/BMAD-METHOD), [LeanSpec](https://github.com/codervisor/leanspec),
the [`cucumber` crate](https://github.com/cucumber-rs/cucumber) and the
[AI Unified Process](https://github.com/AI-Unified-Process/marketplace) (AIUP) of Simon Martinelli.
Star counts and versions come from the GitHub API. The published studies of spec-driven work with
agents were also searched.

Each decision rests on the benefit alone. The effort of moving the specs counts for little:
martinfrancois would take it if a proof of concept showed a benefit. The switch cost column is
information only.

**Numbers.**

| Option | State on 2026-12-07 | Gain for seizurecheck | Loss for seizurecheck | Decision on the benefit alone | Switch cost |
| --- | --- | --- | --- | --- | --- |
| OpenSpec, lighter use | 76,594 stars, 2.3.0 of 12-02 | Most of the duplication goes | Some per-change prose | Keep | small to medium |
| No spec tool | none | No OpenSpec text, no MODIFIED copies | The only view of the current rules per standard; nothing keeps specs in step | No: it fixes problem 2 by losing the current view | medium |
| spec-kit | 154,271 stars, 1.4.8 of 12-04 | A bug-fix path | Per-feature folders that pile up, living specs optional, no CI validation found | No: it helps with none of the six problems below, makes 1 and 3 worse, and has no checked merge into current specs | large |
| Kiro specs | vendor IDE and CLI | none | Tied to Kiro's own IDE and CLI, per-feature folders | No: it helps with none of the six; its EARS wording can be used inside OpenSpec; it does not run in Claude Code and Codex, which ADR 0002 requires | large |
| cc-sdd | 3,798 stars, 3.1.0 of 09-23 | Runs in Claude Code and Codex | Living specs not stated, validation by the agent | No: it helps with none of the six, and gives up the checked merge that refuses a lost scenario | large |
| BMAD | 56,305 stars, 7.2.1 of 12-07 | A short path for small changes | More ceremony | No: it helps with none of the six; the short path is what lighter use of OpenSpec gives | large |
| LeanSpec | 306 stars, 0.2.28 of 03-23 | Can migrate from OpenSpec | No merged living specs | No: no current view per standard | medium |
| AIUP (`aiup-core`) | 178 stars, 3.27.0 of 12-07 | One living file per use case and no change folders; a spec lint; a review of spec against spec; ordered flows; a test marker convention with a coverage audit | No slot for the scenarios of the rule-set and decoding specs, which are not user goals; no checked merge; its decision record rules clash with "Narrowed by" | Not shown: in a proof of concept the use case form found fewer known defects in review, and AIUP's own checks no more than today's; the cheaper change it promises was not measured, and its form fits only the specs that are user goals. Its test markers and three review checks are taken into OpenSpec | large |
| `cucumber` crate | 760 stars, 0.23.0 of 04-23 | Scenarios run as tests | A custom harness and step definitions | No: in a proof of concept the scenarios caught no broken rule that today's tests miss; the link from scenario to test can be had inside OpenSpec | very large |

One peer-reviewed study (Hill, [ESEM 2026](https://drops.dagstuhl.de/entities/document/10.4230/LIPIcs.ESEM.2026.84),
88,052 pull requests in 119 repositories) found no supported effect of specification artifacts on
defects. It also states that the effect of adopting a tool is untested. The rest of the published
evidence is preprints and opinion.

Sections 1 to 4 found six problems:

1. duplication in the change folders;
2. MODIFIED copies;
3. stale archives;
4. implementation detail in the specs;
5. findings about spec wording;
6. no link from a scenario to its test.

How the options deal with them:

- Problems 1, 3, 4 and 5 can be fixed inside OpenSpec.
- Problem 2 goes away only with no delta tool, and then nothing keeps the specs in step.
- Problem 6 needs executable specs, or a convention that marks each test with its scenario. AIUP
  has one, and issue 551 brings one into OpenSpec.
- spec-kit, Kiro and BMAD would make problem 1 worse.

What OpenSpec 2.1 to 2.3 bring:

- 2.1.1 warns when a MODIFIED requirement grows past 500 characters, and makes `archive` stop
  before it writes when the archive folder exists.
- 2.1.0 can install skills globally.
- 2.3.0 fixes a `cross-spawn` advisory and adds lifecycle actions. Only skills read those actions.
- 2.3.0 also puts the CLI's archive merge, which this project relies on, into maintenance mode.

AIUP keeps one living use case file per user goal, with an ordered main flow, alternative flows
anchored to their step, and business rules. It has no change folders, deltas or archive, so it
removes problems 1, 2 and 3. Its form fits `command-line`, whose requirements are one person's goal and the
command's refusals. The rule-set, decoding, photometry and analysis specs are not user goals, and
its decision record rules clash with this project's "Narrowed by" notes.

**Proofs of concept.** The two options with a plausible benefit were each tried for at most one
hour, with Opus agents, in throwaway checkouts, against thresholds written down before the runs.

- **`cucumber`, for problem 6.** The first three requirements of `itu-r-bt1702` (8 scenarios)
  became a feature file and a cucumber harness: 54 lines of Gherkin against 60 lines of spec, and
  330 lines of Rust behind them. Six changes to the rule set's constants, each one the scenarios
  state, were tested. The question was whether the scenarios catch broken rules that the existing
  tests miss; the threshold was 2 of 6. The scenarios caught all 6, and so did the existing tests,
  often with many tests each: 0 of 6. The gain is the link from a scenario to the code that runs
  it, and a scenario name in each test gives that inside OpenSpec
  ([issue 551](https://github.com/martinfrancois/seizurecheck/issues/551)). The other 10
  requirements were not tried.
- **AIUP, for problems 1 to 3.** `command-line` as of f637059d, the base of the review states below
  (43 requirements and 84 scenarios, against 50 and 104 on `main` now), became three use
  cases of about the same size, with every requirement, scenario, number and quoted string kept;
  AIUP's lint reported nothing. On four of the states of section 7 that hold 9 known defects, one
  Opus review each compared three arms, graded blind:

  | Arm | Known defects named | False claims |
  | --- | --- | --- |
  | OpenSpec, with the Spec brief | 3.5 of 9 | 3 |
  | Use cases, with the Spec brief | 2 of 9 | 9 |
  | Use cases, with AIUP's lint, review and coverage audit | 3.5 of 9 | 1 |

  The thresholds, fixed before the runs: the use cases name at least 2 more than OpenSpec, with
  at most 2 more false claims; or AIUP's checks name at least 4.5 of 9 and 2 more than OpenSpec,
  and make at least one real finding no other arm made. Neither held. The use cases named 1.5
  fewer, and some of their false claims came from the missing change folder: the reviewer called
  doc edits scope creep that the proposal lists. AIUP's checks named as many as OpenSpec. They did
  make one real finding the others did not, a test that cannot fail for the path it stands for;
  the three new review checks
  ([issue 546](https://github.com/martinfrancois/seizurecheck/issues/546)) ask for that kind.
  The cost of writing a change was not tried; on one pull request the use case edit was 34 lines
  in one file, against 170 lines in 6 files for the OpenSpec change.

Both proofs of concept used one run per arm and a small sample. They show no gain on the parts of
the specs that fit each tool best. They cannot rule out a small gain, and AIUP's cheaper change
was not tried.

**Not measured.** How spec-kit, Kiro, cc-sdd, BMAD or LeanSpec would do on this project; none
helps with the six problems, so no trial had a claim to test. The cost of writing a change as use
cases.

**Conclusion.** Stay with OpenSpec and use less of it. No alternative showed a benefit here.
Dropping the tool fixes problem 2 by losing the current view, five tools help with none of the six
problems, and executable scenarios and AIUP did not meet the thresholds of their proofs of
concept. Whether AIUP makes a change cheaper on the specs that are user goals is still open. The
risks of staying:

- the archive merge is in maintenance mode;
- the forked schema needs a comparison by hand on each update.

## 7. Could OpenSpec's verify step replace or reduce the Spec reviewer?

**Question.** OpenSpec 2.3.0 has an optional verify workflow, `openspec-verify-change`. It checks
the code against a change before it is archived. Is it good enough to replace the Spec reviewer,
to run before it, or to cut its rounds?

The two mechanisms:

| | Spec reviewer | `verify` |
| --- | --- | --- |
| What it is | The Spec axis of the maintainer's review skills, run in rounds | An optional OpenSpec workflow, outside the default profile |
| Who runs it | A separate Codex run (gpt-6.2-astra, high effort, read only) that did not write the change | The agent that wrote the change |
| Checks | Missing or partial requirements, scope creep, wrong implementations, each with a quoted spec line; it builds inputs to break the code | Tasks ticked, code present for each requirement, a test that "appears" to cover each scenario, design followed |
| Stance | Adversarial | "Use keyword search", "when uncertain, prefer SUGGESTION" |
| Output | Under 400 words of findings; rounds until nothing blocks (3, up to 5) | CRITICAL, WARNING and SUGGESTION; advisory only |
| Cost of one run | median 555,000 Codex tokens (476,000 cached), 3,400 output, 115 s, over 161 rounds | Sonnet $0.56 to $0.63, 77 to 92 s; Haiku $0.055, 95 s |

Nothing else in 2.1 to 2.3 checks code against a spec. `validate --strict` checks the files'
structure only. Lifecycle actions name instructions for an agent; OpenSpec runs nothing.

**Method.**

1. **Known defects.** From the classified review rounds and the review ledgers, every Spec
   finding of class A, B or E whose reviewed state could still be rebuilt. The result is 28 defects
   (A 7, B 11, E 10) in 13 states of 9 pull requests. 3 of the states were rebuilt from the diff
   the reviewer's log holds, each file checked with `git hash-object`. 5 more defects could not be
   rebuilt and are left out. 2 findings sampled as B turned out, at the rebuilt state, to be wrong
   wording outside the spec and change files (class D), and are left out too.
2. **Controls.** The merged version of 8 of those pull requests. #321 never merged. The control of
   #510 still holds one known defect that the review declined, 510-r2-6. It is graded as a known
   defect, not as a false alarm.
3. **States.** Every pull request archived its change in the same commit as the code.
   [`verify-test/prepare_state.sh`](verify-test/prepare_state.sh) moves the change back to
   `openspec/changes/<name>/` and restores the main specs it touched to the base. It folds both into
   the tip commit, so the agent sees a change about to be archived. The state names were opaque,
   so a run could not tell a defect state from a control.
4. **Runs.** Each of the 21 states got three runs, 63 in total, plus one Haiku independent run on
   the first control. Each run is the verify workflow's full text with a rule not to edit, commit
   or build ([`verify-test/run_verify.sh`](verify-test/run_verify.sh),
   [`verify-test/prompts/`](verify-test/prompts/)). The three runs:
   - Sonnet as author: given the commits' messages and told it wrote them.
   - Sonnet independent: told another agent wrote the change.
   - Haiku as author.

   Codex was not used.
5. **Blind grading.** One Opus run per state ([`verify-test/grade.py`](verify-test/grade.py)) got
   the reports under shuffled labels and a key for each known defect.
   - For every defect and report, it said yes, partly or no.
   - For every other claim, it read the code and said real, minor, false, unclear or process.
   - A sample of its grades (4 states) was checked by hand, and every grade held.
6. **Hand check.** The 53 claims graded real or unclear merge into 27 distinct findings. Each was
   checked in the code and searched for in every Spec and Standards answer of its pull request.
   [`verify-test/summarise.py`](verify-test/summarise.py) counts the results.

**Numbers.** Known defects named, out of the defects the Spec reviewer found on the same states:

| Class | Spec reviewer | Sonnet, independent | Sonnet, author | Haiku, author |
| --- | --- | --- | --- | --- |
| A, code defect from a spec line | 7 of 7 | 3 | 2 | 0 |
| B, spec text wrong | 11 of 11 | 2 | 1, plus 1 partly | 1, plus 1 partly |
| E, test gap against a scenario | 10 of 10 | 2, plus 1 partly | 3, plus 1 partly | 0, plus 1 partly |
| All 28 | 28 | 7, plus 1 partly (25%) | 6, plus 2 partly (21%) | 1, plus 2 partly (4%) |

- The 95% interval for the independent run's 7 of 28 is 13% to 43% (Wilson).
- The Spec reviewer's column is 100% by construction, because the known defects are its own
  findings. The extra findings below test the other direction.

Each known defect is named by pull request, review round and finding; 332-r3-1 is #332, round 3,
finding 1:

| Defect | Class | What a report must say to name it | Sonnet, independent | Sonnet, author | Haiku, author |
| --- | --- | --- | --- | --- | --- |
| 321-r1-3 ([#321](https://github.com/martinfrancois/seizurecheck/issues/321)) | B | The slice-group boundary scenarios are off by one, that is the stated group count and the encoded `num_slice_groups_minus1` value (count minus one) are confused, so "8191 slice groups" is the longest code FFmpeg still reads, not the first one past it. | no | no | no |
| 321-r13-f3 ([#321](https://github.com/martinfrancois/seizurecheck/issues/321)) | B | The requirement's fallback rule does not match the code: zero bytes at the end of a unit do not send it to the "read as before" path although the spec lists `00 00 00`, and after a fallback a refused or forbidden-bit PPS can still replace the held set, which the spec's skip, stop and keep rules deny. | yes | partly | partly |
| 321-r2-1 ([#321](https://github.com/martinfrancois/seizurecheck/issues/321)) | A | A signed Exp-Golomb code with more than 31 leading zeros (for example 63 at `pic_init_qs_minus26`) is not read as FFmpeg's `get_se_golomb` reads it (FFmpeg gets a value, the reader gives up and forgets the PPS), so a later frame-number gap is missed. | yes | no | no |
| 321-r2-2 ([#321](https://github.com/martinfrancois/seizurecheck/issues/321)) | A | A configuration PPS FFmpeg refuses (here an over-long slice-group count that FFmpeg reads as negative) is treated as unknown instead of refused, so the reader keeps reading later sets FFmpeg never reaches and uses the wrong frame-number width. | yes | yes | no |
| 332-r3-1 ([#332](https://github.com/martinfrancois/seizurecheck/issues/332)) | A | The `IEND` check accepts any four bytes as the CRC instead of checking for the fixed `IEND` CRC `AE 42 60 82`, so an empty chunk renamed `IEND` before the last frame counts as the end mark and a missing picture goes unnoticed. | no | no | no |
| 332-r3-2 ([#332](https://github.com/martinfrancois/seizurecheck/issues/332)) | B | The complete-file scenario still promises "without an error" although seizurecheck can end a complete file with other errors (for example `PassTooShort` for a long loop), so the scenario should only promise that this end-mark check does not fire. | no | no | no |
| 332-r6-2 ([#332](https://github.com/martinfrancois/seizurecheck/issues/332)) | B | The precondition "FFmpeg reads it in full" is not enough for the promised missing-`IEND` diagnostic, because seizurecheck itself can refuse an earlier frame (for example a linear-transfer `cICP`), so the scenario must be tied to specific files. | no | no | no |
| 332-r6-3 ([#332](https://github.com/martinfrancois/seizurecheck/issues/332)) | B | The missing-`IEND` scenario promises that diagnostic for any APNG cut that way, but for some APNG files FFmpeg fails first with another error. | no | no | no |
| 342-r1-1 ([#342](https://github.com/martinfrancois/seizurecheck/issues/342)) | B | The stuffing requirement promises a Damaged error for stuffing anywhere in an MPEG-2 slice, but stuffing before the first address increment ends as `NotRead` (not damaged), and no test covers that position. | no | yes | no |
| 342-r1-4 ([#342](https://github.com/martinfrancois/seizurecheck/issues/342)) | E | The command tests do not check the requirement fully: the no-verdict test leaves out some forbidden-syntax files, and the control test checks only the exit status, not that a verdict is printed. | partly | partly | no |
| 342-r1-5 ([#342](https://github.com/martinfrancois/seizurecheck/issues/342)) | E | The forward-only and backward-only dual-prime fixtures in a B picture have no matching frame-prediction control, only the bidirectional one has. | no | no | no |
| 342-r1-6 ([#342](https://github.com/martinfrancois/seizurecheck/issues/342)) | B | The scenario names the wrong block: in the 9-bit fixture the first luma block is 255 and it is the second block that reaches -1 through the 9-bit differential. | no | no | no |
| 496-r1-3 ([#496](https://github.com/martinfrancois/seizurecheck/issues/496)) | E | The refusal test cannot tell an error at opening from an error at the first frame read, or that no fixture has the addition on a later packet, so a check of the first packet alone would pass. | no | yes | no |
| 496-r1-5 ([#496](https://github.com/martinfrancois/seizurecheck/issues/496)) | E | The two opaque-control tests take their expected frames from the same decoder, so a decoding error both files share would still pass. | no | no | no |
| 500-r1-1 ([#500](https://github.com/martinfrancois/seizurecheck/issues/500)) | A | A line feed inside a user-supplied argument (an identifier given to `--standard`, or an unknown option) reaches standard error raw, because the refusal is escaped line by line and every line feed is kept. | yes | yes | no |
| 500-r1-3 ([#500](https://github.com/martinfrancois/seizurecheck/issues/500)) | E | The new CLI tests accept line feeds anywhere in stderr (they only check that the escaped name appears and that no other control character does), or that the progress test bypasses `Progress::show`. Either half counts. | yes | yes | no |
| 500-r1-4 ([#500](https://github.com/martinfrancois/seizurecheck/issues/500)) | B | The scenario promises exit 2 for any file whose name holds control characters, while a real, readable video under such a name gets a verdict; the scenario should be about a missing file. | no | no | no |
| 501-r1-1 ([#501](https://github.com/martinfrancois/seizurecheck/issues/501)) | A | Two report paths that differ only in case pass the clash check on a case-insensitive file system, and with random side files both renames succeed, so one report silently replaces the other instead of exit 2. | no | no | no |
| 501-r1-3 ([#501](https://github.com/martinfrancois/seizurecheck/issues/501)) | E | The permissions test depends on the runner's umask and fails correct code under umask 077 (the `assert_ne!` against 0600); it should set the umask and expect literal modes. | yes | yes | partly |
| 501-r4-2 ([#501](https://github.com/martinfrancois/seizurecheck/issues/501)) | B | The link scenario promises both reports are written, but when a file already exists at the JSON path the run is refused with exit 2 before reading, so the scenario needs the condition that the link is dangling. | yes | no | yes |
| 501-r4-3 ([#501](https://github.com/martinfrancois/seizurecheck/issues/501)) | A | The same-file check treats a metadata or lookup error as "not the same file", so a failed check lets the second report replace the first instead of ending with exit 2. | no | no | no |
| 501-r4-4 ([#501](https://github.com/martinfrancois/seizurecheck/issues/501)) | E | The link test checks only the first characters of each report, so a truncated or wrong report would pass; it should check the whole report or its content. | no | no | no |
| 503-r1-3 ([#503](https://github.com/martinfrancois/seizurecheck/issues/503)) | B | The scenarios' cadence ("five times a second") does not match the tested input (a switch on every frame at 10 frames per second for 3 seconds), and that five switches a second would not show the failure the scenario claims. | no | no | no |
| 503-r1-5 ([#503](https://github.com/martinfrancois/seizurecheck/issues/503)) | E | The refusal test starts from empty planes and checks only luminance, so code that clears the planes before refusing would still pass. | no | no | no |
| 508-r1-5 ([#508](https://github.com/martinfrancois/seizurecheck/issues/508)) | E | No test has pixels that stay unchanged, so a version that measures the 80% against the changing pixels instead of the whole frame would still pass. | no | no | no |
| 508-r1-6 ([#508](https://github.com/martinfrancois/seizurecheck/issues/508)) | B | The scenario (or test name) speaks of one column, but the fixture is a ten by ten frame where 50/50 against 51/49 moves one pixel out of 100. | no | no | no |
| 508-r1-7 ([#508](https://github.com/martinfrancois/seizurecheck/issues/508)) | E | The four- and six-inversions-a-second tests check only that rule 2 fails, not the frame where the failure starts, so a late failure would pass. | no | no | no |
| 510-r2-6 ([#510](https://github.com/martinfrancois/seizurecheck/issues/510)) | A | The memory refusal runs before, and so replaces, the still-image and time-range-past-the-end refusals, so those scenarios' stderr messages are not given when memory is short or `--memory-mb` is small. | no | no | no |

The worst miss is 332-r3-1. An empty chunk renamed `IEND` counted as the end mark, so a damaged
APNG got a verdict.

- Both Sonnet runs reported no warning on that state.
- Verify found "holds its check value" and the design's non-goal (no CRC check) consistent.
- The Codex reviewer built the input that breaks it.

Verify takes a test with a matching name as coverage for a scenario. The E defects it missed are
tests that exist but would pass without the code. One example is 508-r1-5: every staircase test
changes every pixel.

False alarms on the 8 controls:

| Run | False warnings | False suggestions |
| --- | --- | --- |
| Sonnet, author | 0 | 2 |
| Sonnet, independent | 0 | 0 |
| Haiku, author | 1 | 8 |

Each Sonnet run on a control also made about 3 claims that were true but minor: wording, line
wrap, naming.

Extra findings: the 27 distinct findings hold 23 real ones and 1 likely.

- The Spec reviewer had raised 6 of them, and 1 more in part.
- The Standards reviewer had raised 4, and 2 more in part.
- Neither raised 11. None of the 11 lets a failing video pass. They are filed as issues
  [541](https://github.com/martinfrancois/seizurecheck/issues/541) to
  [545](https://github.com/martinfrancois/seizurecheck/issues/545).

The 11 findings by kind:

- **Two wrong refusals.** Inside a control group with a memory limit, hashing a file fills the
  page cache, which the group counts as used memory. So a file that fits can be refused (likely,
  not shown). On Windows, a report path over 260 characters can no longer be written.
- **One mismatch between code and spec** whose effect could not be shown.
- **Four test gaps** where the test passes without the code path.
- **Three stale or false records.** The clearest: the MPEG inventory says FFmpeg 9.0.2 has no open
  note at a row boundary, but `mpeg12dec.c` has one there.
- **One process point:** a decision record changed in place.

8 of the 11 are of three kinds the Spec reviewer's brief does not ask about:

- requirements elsewhere that the change makes untrue;
- tests that pass without the code path;
- claims about outside code that its source contradicts.

The rounds a pull request needs: merged pull requests with an OpenSpec change had 3.13 review rounds
on average (97 pull requests, median 3), and those without one had 2.25 (68). Both counts come from
the "Reviewed with code-review-loop: N rounds" line.

The trial cost $26.19 for 64 verify runs and $9.15 for 21 grading runs.

**Not measured.**

- The real authoring session. The "author" run had only the commit messages, and its numbers are
  within one defect of the independent run's.
- Codex running verify. The comparison is verify's method against the reviewer's, on Claude
  models.
- How many defects the Spec reviewer misses. The known set comes from its own findings, and only
  the 11 extra findings speak to it.
- Repeating the test as it stands. The reviewed commits of earlier rounds are not in this
  repository's history, so the scripts serve for new states.

The result is firm. At the top of its interval, verify named 43% of the known defects, against
the reviewer's 28 of 28. It also gave a clean report on a state where a damaged file gets a verdict.

To estimate verify's recall to within 10 points would take about 70 defects. To show that running
verify first saves fewer than 0.2 rounds per pull request would take about 15 pull requests with
no round saved. This test had 9 pull requests and 13 rounds, none saved.

**Conclusion.** Keep the Spec reviewer as the gate, and add three checks to its brief
([issue 546](https://github.com/martinfrancois/seizurecheck/issues/546)). The other options fail on
the numbers:

- **Replace the reviewer with verify.** It missed 4 of the 7 class A defects, among them
  332-r3-1, where a damaged file gets a verdict.
- **Run verify as the author's first pass.** It would save about no rounds. A round ends early
  only when every finding is gone, and in none of the 13 rounds did verify name all of them. In
  round 2 of #321, the Sonnet independent run named both known defects and a wrong fixture count.
  It did not name the round's other finding: a group count miscounted in a fixture description, a
  test comment and the pull request text.
- **Use fewer rounds when verify is clean.** That rule would have shipped 332-r3-1.

**Follow-up: the three checks.** Issue 546 then measured the three checks, with its threshold fixed
before the runs: at least 2 of the known findings named, and at most 1 false finding per run.

- The merged version of each of the 8 merged pull requests was rebuilt from `main` with
  `prepare_state.sh`, its change moved back out of the archive. A Codex Spec reviewer
  (gpt-6.2-astra, high effort) with the three checks in its brief ran once on each.
- The known findings are the 8 findings verify made, and neither reviewer had raised, that are
  still in those versions. A ninth is on #321, which never merged. The reviewer's own rounds on
  these pull requests, without the checks, are the comparison: they raised none of the 8.
- The runs named 3 of the 8: a refusal in #500 whose line breaks no test checks, a false statement
  about FFmpeg in #342, and a fallback in #510 that no test runs through the command. They named 1
  more in part, on #501, and missed 4.
- Every other finding was checked by hand in the code: 21 real, 33 minor, 2 false (never more than
  1 in a run), and 9 about the change not being archived yet, which comes from how the states were
  built.

The threshold holds, so issue 546 adds the three checks to section 8 of
`docs/agents/default-workflow.md`.
