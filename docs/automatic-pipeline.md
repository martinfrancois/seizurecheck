# Use seizurecheck in an automatic pipeline

For a service that checks every uploaded video without a person reading each report. To check a
folder of files by hand, use [the folder scripts](reading-the-output.md#check-a-folder-of-files).

Exit code 0 alone is not enough to publish a video. A pass with warnings exits with 0 too, and only
the JSON report says what the pass leaves out. This page helps you choose between
[all rule sets and named ones](#all-rule-sets-or-named-ones), says
[what to read](#what-to-read-in-this-order), has [an example that does it](#a-worked-example), and
lists [what to store](#what-to-store), [what your service decides](#what-your-service-decides) and
[how to run a check on a file you don't trust](#run-each-check-with-limits).

## All rule sets or named ones

| | All rule sets, the default | Named ones, with `--rule-set` |
| --- | --- | --- |
| Who it is for | You want the best protection for your viewers | You have to meet certain standards, for example because a law or a customer asks for them |
| When an update adds a rule set | It applies at once, so a video that passed before can fail | It is not checked until you name it |
| When a standard gets a new edition | Only the newest edition is checked | You keep the edition you named, at least until a new major version of seizurecheck |

Name the rule sets if you are held to a certain edition of a standard: each name includes its edition.

**Neither way freezes the results.** A fix in an update can change a verdict under a rule set you named. If you need
the same results, stay on one version of seizurecheck too. When you do update, compare the
[analysis versions](#what-to-store): a verdict can only have changed where the number went up. An update can also
refuse a file it used to read, without a higher number.

## What to read, in this order

### 1. The exit code

| Code | Verdict | What to do |
| --- | --- | --- |
| `0` | Every rule set you selected passes | Read the report: the pass can carry warnings or leave something out |
| `1` | At least one fails | Read the report for which one, when and why |
| `2` | None: the file is refused | Ask for another copy or export. The same check gives the same answer on every machine |
| `3` | None: the run could not finish. Treat any other code like this one, such as 137 when the system ended the program | Tell whoever runs the service, or try again. It says nothing about the file |

No verdict is never a pass. [Exit codes](reading-the-output.md#exit-codes) lists every cause of
codes 2 and 3, and standard error has the reason in words.

### 2. The JSON report

Ask for it on standard output, with `--json -`. After code 2 or 3 standard output holds no complete
report, and there is no file from an earlier run to pick up by mistake.

| Field | What it tells you |
| --- | --- |
| `schema_version` | The version of the report, `MAJOR.MINOR`. Stop at a major number your program was not written for: the meaning of a field can differ |
| `rule_sets[].id`, `rule_sets[].verdict` | One verdict for each rule set. There is no combined one. If you name rule sets, check that each is there |
| `rule_sets[].failures` | Each failure with its time span and the limit it broke |
| `rule_sets[].warnings` | [What a person should look at](reading-the-output.md#failures-limits-and-warnings). A warning changes no verdict and no exit code |
| `rule_sets[].pattern_rule` | `false` when the rule set has no limit on regular patterns, such as stripes. Its verdict then says nothing about them, and no other field does |
| `not_covered` | Everything in this file that a pass says nothing about, such as a start that was left out or frames that may be missing. Each entry has an `id` and a `text` for people. Every report has at least one entry today, so decide once which ids your service accepts, and look at a pass with any other. A later release can add an id or stop listing one |
| `video` | The numbers behind some entries, such as `video.dropped_pictures.count`. [The ids](what-a-pass-does-not-cover.md#what-the-report-says-about-your-file) say which field has them |

[The schema](../crates/seizurecheck-report/schema/report.schema.json) describes every field. To
check a stored report, take the schema of the release that wrote it, from 1.0.0 on at
`https://github.com/martinfrancois/seizurecheck/releases/download/v<tool_version>/report.schema.json`.
[What a pass does not cover](what-a-pass-does-not-cover.md) lists the known cases a pass can miss.

## A worked example

This program for [Node.js](https://nodejs.org) checks one file and sorts it into one of four
outcomes: `pass`, `pass that needs attention`, `fail` or `no verdict`. It needs no package. Save it
as `check-upload.mjs` and run `node check-upload.mjs video.mp4`. It expects `seizurecheck` on the
PATH.

```js
import { spawnSync } from 'node:child_process'
import { resolve } from 'node:path'

// The rule sets your service has to meet. With an empty list, [], the program checks every one
// that runs by default, also one that an update of seizurecheck adds.
const RULE_SETS = ['wcag-2-2-sc-2-3-1', 'trace-2024']
const NAMED = RULE_SETS.length > 0
const OPTIONS = [...(NAMED ? ['--rule-set', RULE_SETS.join(',')] : []), '--memory', '5GB']
const TIME_LIMIT_MS = 60 * 60 * 1000
// The number before the dot of the schema_version this program was written for.
const REPORT_VERSION = '5'
// The ids in not_covered that your service accepts in a pass. Any other needs attention, also one
// that an update of seizurecheck adds.
const ACCEPTED_IDS = ['moving-flashes']

function check(video) {
  // A full path never starts with a dash, so a file name can't be taken for an option.
  const run = spawnSync('seizurecheck', [...OPTIONS, '--json', '-', resolve(video)], {
    encoding: 'utf8',
    timeout: TIME_LIMIT_MS,
    killSignal: 'SIGKILL',
    maxBuffer: 256 * 1024 * 1024
  })
  if (run.error || (run.status !== 0 && run.status !== 1)) {
    const ending = `seizurecheck ended with ${run.status ?? run.signal}`
    return noVerdict(run.error?.message || run.stderr.trim() || ending, run.status === 2)
  }
  try {
    return judge(run.status, JSON.parse(run.stdout))
  } catch (error) {
    return noVerdict(`the report can't be used: ${error.message}`, false)
  }
}

// refused: true asks for another copy of the video, false for a look at the service.
function noVerdict(reason, refused) {
  return { outcome: 'no verdict', refused, reasons: [reason] }
}

function judge(code, report) {
  if (report.schema_version.split('.')[0] !== REPORT_VERSION) {
    throw new Error(`its schema_version is ${report.schema_version}`)
  }
  const checked = report.rule_sets.map(({ id }) => id)
  const complete = checked.length === RULE_SETS.length && RULE_SETS.every((id) => checked.includes(id))
  if (NAMED ? !complete : checked.length === 0) {
    throw new Error(`it covers ${checked.join(', ')}`)
  }
  const failing = report.rule_sets.filter(({ verdict }) => verdict !== 'pass')
  if ((code === 0) !== (failing.length === 0)) {
    throw new Error(`its verdicts contradict the exit code ${code}`)
  }

  const record = {
    sha3_256: report.input.sha3_256,
    tool_version: report.tool_version,
    schema_version: report.schema_version,
    rule_sets: report.rule_sets.map(({ id, analysis_version, verdict }) => {
      return { id, analysis_version, verdict }
    }),
    viewing_condition: report.viewing_condition,
    options: OPTIONS
  }
  if (failing.length > 0) {
    return { outcome: 'fail', reasons: failing.map(({ id }) => `fails ${id}`), record }
  }

  const reasons = report.rule_sets.flatMap(({ id, warnings }) =>
    warnings.map(({ kind, start }) => `${id}: warning ${kind} at ${start.seconds} s`)
  )
  for (const { id, text } of report.not_covered) {
    if (!ACCEPTED_IDS.includes(id)) reasons.push(`not covered: ${id}: ${text}`)
  }
  return {
    outcome: reasons.length > 0 ? 'pass that needs attention' : 'pass',
    message: 'no violations found under the selected rule sets',
    reasons,
    record
  }
}

const result = check(process.argv[2])
console.log(JSON.stringify(result, null, 2))
process.exitCode = result.outcome === 'pass' ? 0 : 1
```

It ends with code 0 for `pass` only, so `node check-upload.mjs video.mp4 && publish` holds back
every other outcome. Nothing may change the file between the two steps: publish the bytes whose
SHA3-256 is in the `record`. Before you use the program, set these to what your service needs:

- `RULE_SETS`: the [rule sets](../README.md#rule-sets) that laws or customers ask you to meet, or `[]`
  for every one that runs by default ([which way fits you](#all-rule-sets-or-named-ones)). The two in
  the example are WCAG 2.2 SC 2.3.1 and the Trace Center 2024 proposal, which is a proposal and not a standard.
  Neither has a limit on regular patterns, so a video full of stripes can get `pass`. To
  check for them, add `itu-r-bt1702-3`, `ofcom-2017`, `iso-9241-391-2016` or `nhk-jba-2020`.
- `--memory`: what one check may take ([how much a check needs](reading-the-output.md#how-much-memory-the-analysis-takes)).
- `TIME_LIMIT_MS`: seizurecheck has no time limit of its own. Measure your longest video on the
  machine that checks it ([how long a film takes](../README.md#how-long-a-film-takes)).
- `ACCEPTED_IDS`: read [what each id means](what-a-pass-does-not-cover.md#what-the-report-says-about-your-file)
  before you accept it. When an update adds one, every pass that has it needs attention until you have read it.

## What to store

Store the whole JSON report with the video, or at least these fields and the options you gave. The
`record` of the example holds them:

| Field | Why |
| --- | --- |
| `input.sha3_256` | Says which bytes were checked. Compare it before you publish: another file has no result |
| `tool_version` | The release that gave the verdicts, whose changelog and pages explain them |
| `schema_version` | How to read the stored report later |
| `rule_sets[].id`, `rule_sets[].analysis_version`, `rule_sets[].verdict` | The rule set, the version of its analysis and the result |
| `viewing_condition` | The screen and the distance the verdicts assume, which your options can change |

**When to check a video again.** When a check gives a verdict, the same file, options and analysis
version give the same one. A rule set's `analysis_version` goes up with every change that could alter
a verdict under it. So after an update, compare the versions in a new report with the stored ones,
and check a stored video again only for the rule sets whose number went up. If you check all rule
sets, also check it for each one the stored report doesn't have.

The number is about verdicts alone. Without raising it, an update can refuse a file it used to read,
or add a kind of warning or an entry of `not_covered`. So also check again when the
[changelog](../CHANGELOG.md) names

- a new refusal that can apply to your videos;
- a new warning or entry, if your service holds back a pass for those.

To see what an update did to the reference videos first, open `reference-results.json` of
[the release](https://github.com/martinfrancois/seizurecheck/releases): `changes` lists the rule sets
with a new analysis version, and `video_verdict_changes` lists each reference video that went from
pass to fail or back.

## What your service decides

- **A pass with a warning or something left out.** Hold it for a person, or publish it and look
  later. The HTML report shows the place: add `--html` with a path to get one beside the JSON.
- **A fail.** Refuse the video, ask for a changed one or have a person look.
  [Camera motion can fail a rule set](reading-the-output.md#when-a-failure-may-come-from-motion)
  without a flash. [Fixing a failure](fixing-a-failure.md) says what to change.
- **No verdict.** Ask for another file on code 2, and look at the service otherwise. Never publish
  because a check did not finish.
- **Which file to check.** Check each rendition your viewers receive, after transcoding, scaling or
  cropping. A check of the upload says nothing about them.
- **What is outside the file.** Overlays, advertisements and effects of the player are not in it, so
  no verdict covers them.
- **What to tell people.** Say "no violations found under the selected rule sets" and name the rule
  sets. A pass does not mean the video is harmless to everyone:
  [what a verdict means](reading-the-output.md#what-a-verdict-means).

## Run each check with limits

A video from a stranger can be made to attack the program that decodes it. seizurecheck does not
isolate itself, so give each check a process with:

- a user without rights to anything else;
- no network, which seizurecheck never needs;
- the video read-only, and saved under a name of your own, since the name goes into the report;
- limits on time, memory, processes and disk.

On Linux, a container gives all of these except the time limit. For a program and a video in the
current folder, with Podman or Docker:

```sh
podman run --rm --network none --read-only --user 65534:65534 \
  --cap-drop all --security-opt no-new-privileges \
  --memory 6g --memory-swap 6g --pids-limit 256 \
  --volume "$PWD/seizurecheck:/seizurecheck:ro" --volume "$PWD/video.mp4:/video:ro" \
  docker.io/library/debian:trixie-slim \
  /seizurecheck --rule-set wcag-2-2-sc-2-3-1,trace-2024 --memory 5GB --json - /video
```

The user in the container has to be allowed to read the video. If not, the run ends with exit code 3.
Give the container more memory than `--memory` of seizurecheck, which refuses a check by an estimate
and does not cap what it takes.

The time limit of the example ends only the command it starts, and the container can run on without
it. With Podman, add `--timeout 3600` to end the container itself after an hour. With Docker, give
the container a `--name` and run `docker kill` with that name when the time is up.
