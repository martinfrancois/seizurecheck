# The README

Rules for `README.md`, the page most visitors read first and often the only one. Read this page
before you change the README, the demo under `docs/demo/`, an option, an exit code, a rule set or
a limit that the README names. [ADR 0350](../adr/0350-the-readme-serves-six-goals-for-the-person-with-a-video.md)
records the owner's request and the survey of 22 READMEs behind these rules.

## Who reads it

The main reader has a video and wants to know whether it could trigger seizures, and is deciding
which tool to use. The owner, on 7 December 2026 (copyedited): "someone has a video and is curious
whether it could trigger epilepsy or seizures (which is the main audience we are focusing on) and
tries to decide which tool to use for this purpose." A standards engineer and a contributor read
it too, further down. Check every section's wording against the main reader first: plain words,
the standard's name where it matters, the clause in the linked docs.

## The sections, in order, and what each must achieve

The owner listed goals 1 to 5 in order of importance and added goal 6. The README keeps this
order:

1. **Opening, demo and three things to know** (goal 1, the stranger). Within the first screen, about
   40 lines of the rendered page: one or two sentences on what seizurecheck is, for whom and why,
   in plain words; the demo; the one command that checks a file; and the three facts a reader must
   know before relying on a result, which are that motion counts as flashing, that a pass is no
   promise that a video is harmless to everyone, and that no release exists yet. The first screen
   serves the two readers who come most: a creator who exported a video and wants to know before
   posting it, and a web or game developer checking an animation. A broadcaster, who likely needs a
   certificate from a listed device, finds that in the comparison.
2. **Why seizurecheck, and when another tool fits better** (goal 6, the person choosing). It
   comes before getting started because, with no release, getting started means building from
   source, and the reader should be able to decide first. Among the surveyed READMEs that compare
   themselves, a one-line comparison in the opening is common (6 of 12) and the full one sits near
   the end, around install or right after the demo; ripgrep, the one that says when the other
   tool is better, puts it before install.
3. **Get started** (goal 2, the interested reader). The shortest true path from landing on the
   page to a first verdict, as numbered commands that were run in a clean container, with the
   measured time and the date. The first verdict is on `docs/demo/intro.mp4`, then come the files
   people have, in this order: a video they made or exported (MP4 or MOV from a phone, an editor
   or a screen recording), then a GIF or other animation for the web. Other formats get one
   sentence. Every command shown works as written, apart from the name of the reader's own file,
   which the text says to put in.
4. **Usage, options, rule sets, exit codes, what to pay attention to** (goal 3, the user who
   looks something up). Every option, every rule set identifier, the exit codes, the outputs, and
   the conditions that change a result: screen size, memory for large frames, damaged files,
   interlaced video, HDR, time ranges. Each item is a sentence or two and a link; the long
   explanation stays in `docs/reading-the-output.md`.
5. **What it checks and what it does not, how it was tested, decisions worth knowing, status**
   (goal 4, the reader who weighs a result). What a pass means and does not mean, the documented
   limits, the evidence with its numbers, and the decisions a user would want to know, each with
   its record.
6. **Contributing** (goal 5). A short section that points to `CONTRIBUTING.md`,
   `AI_CONTRIBUTION_POLICY.md` and `SECURITY.md`, in the manner of the owner's symphony-trello
   README, and names where the working rules are.
7. **Licence.**

The line of links under the three facts is the table of contents. GitHub's outline button lists
every heading as well, so keep the line short and update it when a section's heading changes.

## What must stay true

- Every command shown was run, and the output shown is real. A command that cannot be run yet,
  such as `git clone` of a repository that does not exist yet, is named as such in the pull
  request.
- The README states only what the code does on the day. It promises nothing that does not exist,
  such as a release, an install method or a run mode, and it gives no date for one.
- It describes, never praises. No "best", "only", "fastest" or adjective that does the work of
  evidence. A number has its source and date.
- It never calls a video safe. It uses the settled wording for a pass: the video meets that
  standard's limits as seizurecheck measures them, and a pass does not mean the video is harmless
  to everyone who watches it.
- Decision records fix some of its content; keep each:
  - the title line with the tagline and "photosensitive epilepsy (PSE)" in the first sentence
    ([ADR 0328](../adr/0328-the-name-is-seizurecheck.md));
  - one verdict per standard and never "safe"
    ([ADR 0007](../adr/0007-definite-verdict-per-standard-and-version.md));
  - the "not yet" list of what seizurecheck does not do
    ([ADR 0026](../adr/0026-version-1-scope-files-in-verdicts-out.md));
  - in Status, that no release exists and that macOS and Windows verdicts are not yet compared
    natively ([ADR 0297](../adr/0297-the-native-platform-comparison-runs-after-the-repository-is-public-and-before-the-first-release.md));
  - the broadcast evidence in the terms of
    [ADR 0347](../adr/0347-the-recordings-the-owner-holds-complete-the-broadcast-gate-for-the-first-release.md)
    and [ADR 0345](../adr/0345-the-platform-comparison-covers-the-files-every-runner-can-fetch.md):
    two recordings, Linux x86-64, the Ofcom fail, and the three limits;
  - motion counts as flashing, at the top, as the owner decided for the first release in
    [issue 37](https://github.com/martinfrancois/seizurecheck/issues/37#issuecomment-7365871318).
- A default, assumption, fixed number or behaviour a reader may ask why about has its reason in a
  few words from its decision record and a link to the record, or the link alone where the
  sentence would get long.
  A longer reason goes in `docs/reading-the-output.md`, and the README links there.
- Long material lives in the docs and is linked. A fact stated in two places is stated in one and
  linked from the other, apart from the short extracts this page names.

## The comparison with other tools

The comparison is there to save the reader the work of comparing, not to rank tools.

- Each cell about another tool is a fact from that tool's own page, repository or manual, never a
  judgement of its quality. The facts and their sources live in
  [What a user gets from each tool](../research/existing-tools.md#what-a-user-gets-from-each-tool),
  with the date they were checked. The README's table is a short extract of that section: change
  both in the same pull request, and give both the same date.
- A pull request that changes the table checks every cell about another tool again at its source
  and moves the date.
- Name each tool and link it. Say when another tool fits better, in facts, such as a delivery
  specification that asks for a certificate from a listed device. Name a commercial analyser or a
  paid service only as a fact about what exists; the README never tells the reader to buy, rent or
  borrow one.
- Keep the wording of [What makes seizurecheck different](../what-makes-seizurecheck-different.md)
  for seizurecheck's own side, and link that page for the detail.
- Keep the invitation to report a wrong cell.
- Tools are rows and facts are columns, one fact per column, a few words per cell, so the table
  fits GitHub's page width on a desktop and scrolls sideways on a phone with the tool names first.
- A yes or no cell is "✅&nbsp;Yes" or "❌&nbsp;No", a symbol with its word. "?" means "not
  stated on the tool's own page", said once in the legend under the table with the date. Use
  "N/A" only where a column cannot apply to that tool, never for something unknown.

## The demo

`docs/demo/` holds the demo: `session.sh` is the terminal session, `record.sh` records it with
asciinema and draws it with agg, both pinned in `mise.toml`. Record it again with:

```sh
ci/run docs/demo/record.sh
```

It writes `demo.cast`, `demo.txt`, an animated GIF for GitHub's light and dark themes and a still
of the last frame of each, which the README shows to readers who ask for less motion. The README's
"Text of the recording" block must equal `demo.txt`; copy it in after a recording.

`docs/demo/intro.mp4` and `teaser.mp4` are the same picture as the session's clips, as H.264 in
MP4, the kind of file most people have. `docs/demo/clips.sh` writes them, and the test
`the_demo_clips_keep_their_verdicts` checks that intro passes and teaser fails with the same
kinds of failure. Why they are stored and made this way
([ADR 0358](../adr/0358-the-demo-clips-are-stored-as-h264-mp4-encoded-once-in-a-pinned-container.md)):

- Chosen: encode them once with a full FFmpeg in a pinned Alpine container, as the decoder
  fixtures are, and store them, so the tests and the recording need no encoder.
- Not chosen: Debian's ffmpeg in the CI image, 207 more packages and 427 MB, at a version that
  moves with each image build.
- Not chosen: the openh264 crate in xtask, which needs an MP4 writer too, and none of the three
  MP4 writer crates checked met the rule for dependencies on 2026-12-07.

`teaser.mp4` flashes. Nothing in the README links it as something to open; `docs/demo/README.md`
opens with the warning.

Nothing in the README may itself be a seizure risk:

- The demo shows the terminal only, never a video, and keeps a contrast of at least 7:1 between
  text and background in both themes (about 16:1 with the colours in `record.sh`).
- agg draws no blinking cursor, and the session prints its output in whole lines, with pauses of
  seconds between commands.
- `record.sh` makes the window as tall as the last command's output, so the last frame, which is
  also the still, shows that whole result, and refuses more than 48 rows.
- `record.sh` runs seizurecheck on each animated GIF and fails unless every rule set passes. Say
  in the pull request that it passed, with the command and the verdicts.
- Keep the alt text a description of what happens, and the text block for screen readers and
  search.

## What a change elsewhere must update

- An option added, renamed or removed: the option table. The test
  `the_option_table_names_every_option_of_the_help_and_no_other` in
  `crates/seizurecheck-cli/tests/readme.rs` fails until it matches `seizurecheck --help`.
- A rule set added or renamed: the rule set table, held to `--help` by
  `the_rule_set_table_names_every_identifier_of_the_help_and_no_other`, and the comparison table's
  seizurecheck row.
- A change to the summary's wording, or to a verdict on the demo clips: record the demo again.
  A change to the clips' picture in `xtask/src/smoke.rs`: run `docs/demo/clips.sh` too.
  `docs/demo/record.sh check`, a step of `ci/check.sh`, fails while `demo.txt` differs from what
  the program prints.
- An exit code: the exit code table, and `docs/reading-the-output.md`.
- A limit found or fixed: the list in "What it checks and what it does not" when it is one a user
  would want to know, and always `docs/what-a-pass-does-not-cover.md`, as
  [Documentation and writing](documentation-and-writing.md#keep-the-docs-true) says.
- A change of the build steps or their tools: run the Get started commands again in a clean
  container and update the time and the date.
- The first release: [Releasing](../releasing.md#the-readme-at-the-first-release) lists the
  lines that change.
