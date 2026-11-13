# Design interview, 2026-11-13

psecheck's design was settled in one interview between the owner, martinfrancois, and a coding agent
on 2026-11-13, from 17:13 to 19:24 UTC. This page traces every question and every other exchange
that shaped a decision, so a maintainer can see who decided what, from which options, and on which
facts. The decision records in `docs/adr/` hold the reasons and consequences; this page links to
them.

How this page was made, and how to read it:

- It was written from the interview transcript. Times are UTC timestamps of the messages.
- Owner answers are quoted verbatim, typos included, and marked as verbatim. The quotes are kept as
  typed so they can be matched to the transcript.
- The agent's questions and recommendations are summarised. Short phrases in quotation marks are the
  agent's exact words.
- Left out: model selection commands, background-task notices and remarks unrelated to psecheck.
- "Recommended" means the agent's recommendation. Where the owner chose something else, the entry
  says so.

## Opening brief

17:13:31. The owner started the interview with this brief (verbatim):

> I want to build an open-source photosensitive epilepsy analysis tool (initially private on github,
> as soon as it works well I'll make it public) where you can provide a video file to it and it will
> tell you if the video can cause seizures in people with photosensitive epilepsy. It should be
> grounded in scientific principles and research, follow established requirements and standards in
> the industry and should work with any kind of content. It should be able to run cross platform
> and should gave a good performance.

He listed as reading material: the Luma paper and product page (archived copies), the Trace Center's
page on an open-source analysis tool, EA's IRIS repository, Harding FPA's site, Trace's PEAT page,
Trace's `pse-test-media` repository and the traceRERC GitHub account. Facts from those sources are
in [existing tools](research/existing-tools.md) and [sources](research/sources.md).

## Questions

### Q1: What the tool claims

- Asked 17:16:54, right after the owner's complaint about IRIS (see the exchanges below).
- Options: (1) a conformance verdict per named standard and version, with the tool's results on
  Trace's videos published per release and only the licence's warranty clause as disclaimer; (2)
  level 1 plus the goal that broadcasters accept the report in place of a Harding certificate, which
  needs an outside body such as the UK DPP to list the tool, and which "pushes the design toward
  matching Harding's verdicts on borderline cases"; (3) a medical claim, "this video is safe to
  watch".
- Recommended: level 1, "built so level 2 stays reachable". Rule out level 3.
- Answer, 17:19:45 (verbatim): "could we go with level 2 but without oing as far as having the tool
  listed - i just want it to be as good as it can reasonably be, kibd of like what th2 goals with
  https://trace.umd.edu/open-source-photosensitive-epilepsy-analysis-tool/ were"
- Outcome: the owner chose a variant of level 2 without the listing. Recorded at 17:23:14, with a
  correction: the Jordan 2025 paper scores no tools. Records:
  [ADR 0007](adr/0007-definite-verdict-per-standard-and-version.md); the Harding caveat was settled later by the agent
  in [ADR 0008](adr/0008-standards-text-decides-over-harding.md).

### Q2: Which standards get verdicts in version 1

- Asked 17:23:14 with six candidates: ITU-R BT.1702-3, Ofcom, WCAG 2.2 SC 2.3.1, ISO 9241-391:2016,
  NHK/JBA 2020 and the Trace 2024 proposal.
- Recommended at 17:23:14: ITU-R, Ofcom and WCAG first, then Trace 2024, then ISO "once someone buys
  the text", then NHK/JBA. Revised at 17:32:33 and 17:40:00: the same three plus ISO, because ISO's
  red-flash definition is what the broadcast standards lack, which "needs you to buy the ISO
  document".
- Answer, 17:41:13 (verbatim): "i would fo all of tgem in version 1, witg iso veing vest effort from
  what we can do grom public resozrces. hat i coud also offer you if it helps is thr 2010 version
  and a 2014 draft"
- Outcome: all six, against the recommendation, with ISO built from public sources and the owner's
  2014 draft, labelled provisional. The "2010 version" turned out to be ISO 9241-210, and no 2010
  edition of Part 391 exists (18:04:20). Record: [ADR 0009](adr/0009-six-rule-sets-in-version-1.md).

### Q3: Regular patterns in version 1

- Asked 17:43:48. Options: (1) flashes only, patterns next release; (2) flashes and patterns; (3)
  patterns as a warning only.
- Recommended: option 1, because no pattern test videos exist.
- Answer, 18:01:23 (verbatim, last sentence of a longer message): "q3 i would aim to be as cpmplete
  as we can"
- Outcome: option 2, against the recommendation. Record: [ADR 0012](adr/0012-regular-patterns-in-version-1.md).

### Q4: Form of version 1

- Asked 18:04:20. Options: (1) command-line program with a reusable library inside; (2) desktop
  application; (3) web page that analyses in the browser.
- Recommended: option 1, because Trace names creators, social platforms and streaming services as
  users, and two of those need batch runs.
- Answer, 18:10:00 (verbatim, end of a longer message): "q4 1"
- Record: [ADR 0013](adr/0013-command-line-program-with-a-library.md).

### Q5: What the tool does where a standard gives no number

- Asked 18:14:55. Options: (1) a named, written-down interpretation per gap; (2) check only what has
  numbers, the rest "not checked"; (3) a third result, "undetermined".
- Recommended: option 1, and bring each interpretation to the owner (replaced by Q14).
- Answer, 18:16:34 (verbatim): "1"
- Record: [ADR 0014](adr/0014-fill-gaps-with-named-interpretations.md).

### Q6: What counts as a red flash under ITU-R, Ofcom and NHK/JBA

- First asked 18:17:31 with three options. The owner asked for research first (18:20:15, see the
  OpenSpec exchange below for the full message): "q6 can you find out what other tools or similar do
  or what is consideref the right approach? what would yku recommend?" (verbatim).
- Asked again 18:40:39 after the research, with four options: (1) the ISO definition for all three;
  (2) ISO for ITU-R and Ofcom, TV Tokyo's in-house definition for NHK/JBA; (3) ISO for ITU-R and
  Ofcom, no red check for NHK/JBA (Trace's reading); (4) the WCAG 2.0 formula for all three.
- Recommended: option 1, with TV Tokyo's definition recorded as the alternative and the report
  stating that the 0.2 threshold has thin evidence.
- Answer, 18:41:04 (verbatim): "1"
- Record: [ADR 0016](adr/0016-iso-red-flash-definition-for-broadcast-standards.md).

### Q7: How decision records attach to OpenSpec

- Asked 18:28:48, after the owner asked about the intent-driven template. Options: (1) an own
  OpenSpec workflow schema with an `adr` step, the template's idea in own wording; (2) adopt the
  template and port it to OpenSpec 2; (3) the default workflow with an `AGENTS.md` rule only.
- Recommended: option 1, at the cost of "one schema file of about 300 lines that we own".
- Answer, 18:30:52 (verbatim): "1"
- Record: [ADR 0002](adr/0002-openspec-changes-with-a-decision-review-step.md), written with the
  repository's first commit, covers this and the OpenSpec exchanges below.

### Q8: What "good performance" means

- Asked 18:34:29. Options: (1) several times faster than real time on a laptop, processor only, with
  a proposed target of 5 times real time for 1080p30 on 4 cores; (2) real time is enough; (3) as
  fast as possible with the graphics card.
- Recommended: option 1, with the 5 times figure marked as an estimate to confirm with a benchmark.
- Answer, 18:37:22 (verbatim): "to me its about choosing the right platform to build it, for exampe
  it hink pythoj and typescript probably arent fast eniugb (right?) i also want the code to be
  written to ve performant where possivke wigout blowing up the complexity and lets keep it cpu only
  witgout gpu gor now to not make it too complex ubless its simple"
- Outcome: no option picked. The agent dropped the number and recorded processor only, a compiled
  language, straightforward fast code and a CI benchmark (18:37:45). Record:
  [ADR 0018](adr/0018-cpu-only-and-a-benchmark-instead-of-a-speed-target.md).

### Q9: The bar for going public

- Asked 18:37:45. Options: (1) all Trace tests, own threshold tests for the gaps, and real
  broadcasts with a documented outcome; (2) Trace tests only; (3) option 1 plus agreement with
  Harding FPA or PEAT on a sample.
- Recommended: option 1.
- Answer, 18:38:46 (verbatim): "1"
- Record: [ADR 0019](adr/0019-go-public-bar.md).

### Q10: Licence

- Asked 18:39:10. Options: (1) Apache-2.0; (2) MIT; (3) BSD-3-Clause; (4) GPL-3.0 or AGPL-3.0.
- Recommended: option 1, for the patent grant and contribution clause.
- Answer, 18:40:04 (verbatim): "1"
- Record: [ADR 0020](adr/0020-apache-2-0-licence.md). The FFmpeg licence point raised with it was answered at 18:43:17
  and 18:47:10: [ADR 0025](adr/0025-lgpl-obligations-for-the-built-in-ffmpeg.md).

### Q11: Which screen WCAG verdicts assume

- Asked 18:41:28. Options: (1) full screen on a 1920 x 1080 reference display with overrides; (2)
  count video pixels directly; (3) a fixed third of the width by a third of the height, as Luma
  does.
- Recommended: option 1.
- Answer, 18:43:39 (verbatim): "coulddnt we provide a reasonable drfaut that corresponds to what
  other tools do gor this or what they/you might recommend but also allow and egen enourage the user
  of our tool to speciry viewijg distance and screen size? maybe show a warning if they dont provide
  it saying we use assunption x?"
- Outcome: the owner's own proposal. The agent compared what other tools do and set the default to
  WCAG's 341 x 256 rectangle on a 1920 x 1080 display (18:44:37). Record:
  [ADR 0021](adr/0021-viewing-condition-default-with-override.md).

### Q12: Programming language

- Asked 18:44:37. Options: (1) Rust; (2) Java or Kotlin; (3) C++. The research had dropped Go,
  Python and Zig.
- Recommended: Rust, with Java as "a sound second choice" if reviewing unfamiliar code weighs more.
- Answer, 18:46:42 (verbatim): "1"
- Record: [ADR 0023](adr/0023-rust-for-the-core.md).

### Q13: How the tool gets frames from FFmpeg

- Asked 18:47:10. Options: (1) a decode-only FFmpeg built in, pinned, through `ffmpeg-next`; (2)
  `ffmpeg` as a separate program read through a pipe.
- Recommended: option 1, with three risk controls. The agent added a licence reading and offered to
  ship FFmpeg as separate library files instead "if you'd prefer to follow the checklist to the
  letter".
- Answer, 18:47:21 (verbatim): "1"
- Records: [ADR 0024](adr/0024-ffmpeg-built-in-behind-a-small-interface.md); the licence point, which the answer did
  not address separately, is [ADR 0025](adr/0025-lgpl-obligations-for-the-built-in-ffmpeg.md).

### Q14: How interpretations get decided

- First asked 18:48:43. Options: (1) a fixed source order, contested cases to the owner; (2) every
  interpretation as its own question; (3) the agent decides all, the owner reviews afterwards.
- The owner rejected the premise, 18:50:38 (verbatim): "would i really be able to judge that? is
  there no way to make thembunambiguois abd fact based as muxh as oossible"
- Asked again 18:51:06 with a four-step procedure. Options: (1) the four steps as written; (2) lean
  lenient in step 3; (3) something else.
- Recommended: option 1.
- Answer, 18:51:14 (verbatim): "1"
- Record: [ADR 0015](adr/0015-four-step-procedure-for-interpretations.md).

### Q15: What version 1 leaves out

- Asked 18:51:30. Options: (1) video files and animated images in, verdicts out; fixing, live
  sources, game testing, front ends, audio and still images "not yet"; (2) plus still images; (3)
  plus stream and screen-capture input.
- Recommended: option 1.
- Answer, 18:52:15 (verbatim): "1"
- Record: [ADR 0026](adr/0026-version-1-scope-files-in-verdicts-out.md).

### Q16: Default checks, exit codes and report

- Asked 18:52:31. Options: (1) check all six by default, `--standard` to narrow, exit codes 0, 1 and
  2; (2) require the user to name the standards; (3) check all six but let the exit code reflect a
  default subset. The agent added a report design "unless you object".
- Recommended: option 1.
- Answer, 18:54:14 (verbatim): "1 but allow the user to also dpecify multiple standards and make ir
  clear in our report which are violated why etc."
- Record: [ADR 0027](adr/0027-command-defaults-exit-codes-and-report.md).

### Q17: Name

- Asked 18:55:07. Options: `psecheck`, `photic`, `threeflash`, `strobecheck`.
- Recommended: `psecheck`.
- The owner asked back, 18:57:39 (verbatim): "psecheck or pse-check?" The agent recommended
  `psecheck` (18:57:48).
- Answer, 18:58:28 (verbatim): "go with tgat"
- Record: [ADR 0029](adr/0029-name-psecheck.md).

### Q18: macOS and Windows verification while private

- Asked 18:58:54. Options: (1) a public FFmpeg helper repository, Linux locally, macOS and Windows
  runs by hand until publication; (2) Linux only until public; (3) public from the start.
- Recommended: option 1, adding "all three platforms green" to the go-public bar.
- Answer, 19:00:02 (verbatim): "1"
- Records: [ADR 0030](adr/0030-ffmpeg-helper-repo-and-platform-verification.md), [ADR 0019](adr/0019-go-public-bar.md), and [ADR
  0004](adr/0004-macos-and-windows-jobs-run-on-demand-while-the-repository-is-private.md) for how
  the jobs are set up.

### Q19: Where the reference set lives

- Asked 19:00:22. Options: (1) split by law and size: synthetic tests generated, harmless footage in
  a public media repository, copyrighted broadcasts on the owner's storage with only a list in the
  repository; (2) everything in the main repository through Git LFS; (3) synthetic tests only.
- Recommended: option 1.
- Answer, 19:05:22 (verbatim): "1"
- Record: [ADR 0031](adr/0031-reference-set-storage.md).

### Q20: Which editions are offered

- Asked 19:05:55. Options: (1) current editions plus WCAG 2.0/2.1 as a seventh choice; (2) current
  editions only; (3) every edition found.
- Recommended: option 1.
- The owner challenged it, 19:06:47 (verbatim): "why would you keep the old wcags around"
- Revised 19:07:09: option 2, with one WCAG choice covering 2.0 to 2.2, and an old edition kept only
  when a revision changes the binding rule.
- Answer, 19:08:35 (verbatim): "y"
- Record: [ADR 0010](adr/0010-current-editions-only-one-wcag-choice.md).

### Q21: How users know whether an upgrade changes verdicts

- Asked 19:08:55, repeated 19:15:19 and 19:15:21. Options: (1) a tool version plus an analysis
  version per standard, enforced by CI; (2) one version number, verdict changes as major releases;
  (3) one version number and a changelog.
- Recommended: option 1.
- Answer, 19:19:17 (verbatim): "q21 1"
- Record: [ADR 0032](adr/0032-tool-version-and-analysis-version-per-standard.md).

### Q22: Shared understanding and the start

- Asked 19:19:45, with a table of all decisions, four assumptions made without asking (below) and a
  six-step build order.
- Answer, 19:24:21 (verbatim): "go ahead and please have the prs regiewed by our adapted sol-loop
  sjill and once good merge them. [...] work autononiusly as kuch as you can and if
  yog need me ask me at tge end or decide and tell me later if its something we could always change
  easily or youre 80%+ sure you kbow wgat id do. continue until youre fone with our goal. also mine
  this conversation for openspec and adrs to make sure everything is focunentef and someobe on a
  different machine than ours would also be able to kaintain this project anf understsnd the intent
  vehinf the decisions and have thijgd be traceabke"
- Records: [ADR 0037](adr/0037-build-order.md), [ADR 0039](adr/0039-review-loop-then-agent-merges.md),
  [ADR 0038](adr/0038-agent-choices-under-the-owners-autonomy-rule.md). This documentation answers the last request.

## Other exchanges

These messages were not answers to numbered questions, but each shaped a decision.

| Time | What happened | Where it led |
| --- | --- | --- |
| 17:16:19 | The owner (verbatim): "the bigg2st problem gor me witg riis is this part: IRIS is not intended to guarantee, certify or otherwise validate visual content's compliance with legal, regulatory or other requirements." | Q1; [ADR 0007](adr/0007-definite-verdict-per-standard-and-version.md) |
| 17:20:44 | The owner (verbatim): "also amke sure were not jsut making an iris remake - tell me whwt woud set our tool apatt from ea's". The agent read IRIS's source and answered at 17:23:14 with two worked examples of its area test and a comparison table. | [Existing tools](research/existing-tools.md), section "How psecheck differs from IRIS" |
| 17:28:05 and 17:39:52 | The owner asked whether the material gave enough context for ISO (verbatim: "foes this already provide ebough context for iso, or also give us more ignrmstion we fifnt consifer before?"), then sent the link he had meant, the 2024 Trace gap analysis on dl.acm.org. The agent had read the same paper's author manuscript and listed four new points: red undefined in ITU-R and Ofcom, Harding's unpublished extended-flash rule, camera motion, slow changes at high frame rates. | Q2 revision; [red flash definitions](research/red-flash-definitions.md), [flash measurement details](research/flash-measurement-details.md) |
| 18:01:23 | The owner set a longevity goal (verbatim): "i want out tool to alsp be able to ganlfe this aspect as well "but it’s breaking in slow motion'. i dont want it to break ib slow motion." In the same message he asked to keep the standards texts out of the GitHub repository, because they may not be shared, and offered to fetch sources the agent could not reach ("let me know if youre not able to get something proivde me with the link and illget it for you", verbatim). The agent read the phrase as PEAT decaying with age, not slow-motion video (18:04:20). | [ADR 0034](adr/0034-longevity-measures.md), [ADR 0011](adr/0011-standards-texts-stay-out-of-the-repository.md) |
| 18:10:00 and 18:10:50 | The owner sent an archive link to the JBA guideline and the Ofcom guidance the agent had asked for, then asked (verbatim): "also check if theres maybe a new version of the japnese stsndard to gollow". The agent found the 2020 revision still current (18:14:55). | [NHK/JBA digest](standards/nhk-jba-2020.md) |
| 18:20:15 | The owner (verbatim, first part of the message that also answered Q6): "please also use openspec with adrs and add agebts.md guidance to ensure its kept up tp date autonatically, similar to my other projects (ive not usef openspec befoee but simialr like the spec.md and adr apprkqches ive hsed)". The agent proposed a setup at 18:21:31: OpenSpec 2.0.0, MADR 4 records in `docs/adr/` with a shape check, hand-written `AGENTS.md` rules, `openspec validate --all --strict` in CI, telemetry off, and the version pinned with the seven-day wait (eligible on 18 November). | [ADR 0001](adr/0001-record-decisions-as-madr-4.md), [ADR 0002](adr/0002-openspec-changes-with-a-decision-review-step.md) |
| 18:22:20 and 18:23:22 | The owner accepted the setup (verbatim: "yes good") and overrode the wait (verbatim: "however go with version 2 already as its eaier tobger started even hough it breaks our 7 day rule"). The agent recorded a one-off exception; later OpenSpec updates follow the normal wait. | [ADR 0002](adr/0002-openspec-changes-with-a-decision-review-step.md), [ADR 0005](adr/0005-dependency-updates-wait-seven-days-and-arrive-in-weekly-bundles.md) |
| 18:28:05 | The owner (verbatim): "alsonpleasebconsidernregarding openspecnwith adr ifnwe shiuld usensmething like https://github.com/intent-driven-dev/intent-driven-template". The agent read the template and asked Q7. | Q7 |
| 18:33:41 | The owner let agents use subagents and choose their model by task complexity. | [ADR 0038](adr/0038-agent-choices-under-the-owners-autonomy-rule.md) |
| 18:57:39 | The name spelling question, under Q17. | [ADR 0029](adr/0029-name-psecheck.md) |
| 19:06:47 | "why would you keep the old wcags around", under Q20. | [ADR 0010](adr/0010-current-editions-only-one-wcag-choice.md) |
| 19:24:21 | The autonomy, review, merge and documentation instructions, under Q22. | [ADR 0038](adr/0038-agent-choices-under-the-owners-autonomy-rule.md), [ADR 0039](adr/0039-review-loop-then-agent-merges.md) |

## Assumptions announced without a question

At 19:19:45 the agent listed four things it had assumed, "Say so if any is wrong". The owner's reply
was the general "go ahead" at 19:24:21; none was confirmed on its own.

| Assumption | Record |
| --- | --- |
| Pattern checks use a viewing condition too, default 3.2 picture heights, same override and warning as Q11 (first raised at 19:14:21) | [ADR 0022](adr/0022-pattern-viewing-distance-default.md) |
| No telemetry in the tool | [ADR 0033](adr/0033-no-telemetry.md) |
| The HTML report follows the owner's UI standards: AAA contrast, light and dark themes | [ADR 0028](adr/0028-html-report-follows-the-owners-ui-standards.md) |
| Contact with the Trace authors only after the repository is public and only when the owner says so | [ADR 0015](adr/0015-four-step-procedure-for-interpretations.md) |

## Agent choices made after the interview

These were never settled by the owner. Each was made under his autonomy rule of 19:24:21 and is
recorded as the agent's choice, for him to confirm or reverse.

| Choice | Record |
| --- | --- |
| Where a standard's text and Harding FPA disagree, the text decides | [ADR 0008](adr/0008-standards-text-decides-over-harding.md) |
| Each rule set keeps its own boundaries, such as "more than 0.2" against "0.2 or greater", and the 416 x 416 window applies to Trace 2024 only | [ADR 0017](adr/0017-each-rule-set-keeps-its-own-boundaries.md) |
| Flashing longer than 5 seconds draws a warning, not a fail, until the four-step procedure is run | [ADR 0035](adr/0035-extended-flashing-is-a-warning.md) |
| The whole frame is analysed, with no overscan border trimmed | [ADR 0036](adr/0036-analyse-the-whole-frame.md) |
| Links in the HTML report look clickable, part of the owner's UI standards not named in the announcement | [ADR 0028](adr/0028-html-report-follows-the-owners-ui-standards.md) |
| Built-in FFmpeg instead of separate library files, under the agent's LGPL reading; offered with Q13, not answered separately | [ADR 0025](adr/0025-lgpl-obligations-for-the-built-in-ffmpeg.md) |
| Extending the PDF ban to every standards text and extract | [ADR 0011](adr/0011-standards-texts-stay-out-of-the-repository.md) |
| The longevity measures beyond those decided in Q13 and Q18 | [ADR 0034](adr/0034-longevity-measures.md) |
| Core analysis work in parallel with decoding, and extra build steps | [ADR 0037](adr/0037-build-order.md) |
| The crate layout | [ADR 0006](adr/0006-start-the-workspace-with-a-core-library-and-a-command-line-crate.md) |

## Owner standing rules not discussed in the interview

These come from the owner's rules for all his repositories and were not discussed in the interview.
The list records where each rule came from. Where `AGENTS.md`, a page under `docs/agents/` or a
decision record states the rule, follow that page.

- Commits carry the owner's identity as author and no AI attribution trailers; pull request bodies
  carry no "generated with" line.
- Conventional Commits, one cohesive commit per change, rebase or squash merges, never merge
  commits.
- Prose: plain words, sentence-case headings, no em dashes, no decorative emoji, active voice; docs
  work for any person or machine, with no machine-specific paths.
- Decision records in MADR 4 under `docs/adr/` with a shape check; `decision-makers` names the owner
  for his choices and the implementing coding agent for its own.
- Owner feedback that applies again is recorded in the repository's docs in the same change.
- Dependency updates run through Renovate, configured for a private repository until publication.
  The seven-day wait for new releases did come up in the interview: the agent cited it at 18:21:31
  and the owner made a one-off exception for OpenSpec at 18:23:22.
- Performance changes are measured, and only measured wins are kept.
- SHA-3 hashes where the choice of hash is psecheck's own.

## Open points

Points the interview left unsettled, and who should settle them:

- "sol-loop" in the last message was read as the owner's `code-review-loop` skill. The owner should
  confirm ([ADR 0039](adr/0039-review-loop-then-agent-merges.md)).
- Whether the owner's ban covers the Ofcom guidance, which arrived later and is a free
  public document. The broader rule makes the answer moot for the repository
  ([ADR 0011](adr/0011-standards-texts-stay-out-of-the-repository.md)).
- Flashing longer than 5 seconds: warning or fail, to be settled by the four-step procedure in the
  change that implements it ([ADR 0035](adr/0035-extended-flashing-is-a-warning.md)).
- ITU-R BT.1702-3's HDR boundary at exactly 160 cd/m2 and exactly 1/17, where the text contradicts
  itself; the change that implements ITU-R HDR settles it ([ITU-R
  digest](standards/itu-r-bt-1702-3.md)).
- Whether to reuse or port Trace's Python test video generator; the change that builds the generator
  decides.
