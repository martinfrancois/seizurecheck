# The README

Rules for `README.md`, the page most visitors read first and often the only one. Read this page
before you change the README, the demo under `docs/demo/`, an option, an exit code, a rule set or
a limit that the README names. [ADR 0350](../adr/0350-the-readme-serves-six-goals-for-the-person-with-a-video.md)
records martinfrancois's request and the survey of 22 READMEs behind these rules.

## Who reads it

The main reader has a video and wants to know whether it could trigger seizures, and is deciding
which tool to use. martinfrancois, on 7 December 2026 (copyedited): "someone has a video and is
curious whether it could trigger epilepsy or seizures (which is the main audience we are focusing
on) and tries to decide which tool to use for this purpose." A standards engineer and a contributor
read it too, further down. Check every section's wording against the main reader first: plain words,
the standard's name where it matters, the clause in the linked docs.

## Form before words

martinfrancois, on 7 December 2026: "remember audience's time is precious and they shouldn't read
things that they don't care about". Every rule below follows from it, and a change to the README
is measured by it: shorter, not only reshaped.

martinfrancois, on 7 December 2026 (copyedited), about the README as it was then: "it makes such
heavy use of prose that just makes it hard to read instead of thinking about at every part how to
structure or visualize it in the most appropriate way where people instantly understand things
without needing to read a novel. And then sometimes there's a table followed by one or two
sentences that most people probably will miss and things like that. It doesn't seem polished."
[ADR 0360](../adr/0360-each-part-of-the-readme-takes-the-form-that-fits-it.md) records the change
that followed.

- Pick the form of each part before writing it: a table where readers compare rows, a short list
  for two or three items or for steps, numbered steps for a procedure, a code block for commands,
  a Mermaid diagram where boxes and arrows say it faster than words, a link where the reader needs
  the detail rarely. Prose only where a sentence is clearly the best form, and then short: one or
  two sentences a paragraph.
- A table's lead-in line above it carries only what holds for the whole table: its legend, its
  scope and, where its facts can go stale, their date. A fact about one row goes in that row,
  repeated in each row it holds for (martinfrancois, 2026-12-08, on the exit codes: "why is this
  sentence not under the option 2 as it's the only one it relates to?"). A table whose title says
  all needs no lead-in.
  Nothing loose follows a table: put the sentence in a cell, in the lead-in or on the linked page.
  Footnotes marked in the cells may follow it. The test
  `no_paragraph_follows_a_table_apart_from_its_footnotes` holds this.
- Name things positively and say them positively: no column named "No install", and no double
  negatives such as "never exits with 0 having checked nothing" (martinfrancois, 2026-12-07:
  "don't use double negation").
- A cell is a clause and a link, about 20 words at most. A reason goes in a cell or a "why" clause,
  never in an extra paragraph.
- Order sections, rows and items by importance to the reader, most important first, and know what
  the order rests on. The sections follow the goals below. Rows and items follow the main reader
  of [Who reads it](#who-reads-it): creators who publish online, then web and app developers, then
  game developers, then broadcasters. Options run from the common (the rule sets, the screen, the
  reports) to the rare. The rule sets run from the web to television, each with who it is for from
  its digest under `docs/standards/` or the sources in `docs/research/`. The comparison lists
  seizurecheck first, then the tools a reader is likeliest to know.
- Link what a reader would want to follow: each rule set's name in the rule sets table to its
  official public page (the digest stays in "Who it is for"), each tool, standard, quoted source
  and named document to its official page or our doc, and each reason to its record. Link the
  words themselves, never "here"; official sources over secondary ones; once per section at the
  first mention, but in every row of a table where each row is read alone. No link to private
  material, and none added by a sentence written only to carry it (martinfrancois, 2026-12-08:
  "wouldn't it make sense for example in rule sets in the readme to link to the standards?" and
  "also check if other things in the readme should have links").
- A table cell states its facts and does not hand them to a link: the comparison's "Reads" cell
  names the formats. Where the full list is too long, the cell names the common items and links
  the list itself. A link lands on exactly what its text promises, the heading or the paragraph
  about that thing, never only near it, such as the top of a page or a section on something else
  (martinfrancois, 2026-12-09). An outside link leads to the source of what its text says as
  directly as the source allows: a section anchor, `#page=N` on a PDF, a line link pinned to a
  commit for code, never a home or downloads page where a deeper link exists. Where none exists,
  the text says where on the page to look. This holds for the README and for every page a reader
  reaches from it (martinfrancois, 2026-12-09).
- One style throughout: sentence-case headings, bullets with `-`, the items of one list all with a
  bold lead-in or all without, "✅&nbsp;Yes" and "❌&nbsp;No" in every yes or no cell.
- Details that do not serve a first visitor move to a page under `docs/` and are linked, rather
  than hidden in a `<details>` block. The demo's text of the recording is the exception.
- Every sentence answers a question the main reader has. Test each one, captions, lead-ins,
  footnotes and status lines included: would a person with a video miss it if it were gone? If
  not, delete it, or move it to `docs/demo/README.md`, `CONTRIBUTING.md` or a page under `docs/`
  when a contributor needs it. martinfrancois, on 7 December 2026, about a caption that said the
  recording passes every rule set and how the clips are made: "why should the typical user of our
  target audience even care about that?"

## For the users of the program only

martinfrancois, on 7 December 2026 (copyedited): "leave the things that only matter to users of
the app in the readme except for the last part that is a reference to contributing and ensure all
things that only concern developers who work on the code/repo itself put that in contributing.md".

- The README holds what a user of seizurecheck needs: what it does, the comparison, how to build
  and run it, the reference, the limits and the evidence that a user weighs.
- Material only for people who work on the code or the repository goes in `CONTRIBUTING.md` or a
  page under `docs/`: how the repository is checked and tested, the test layout, the decision
  record and OpenSpec process, the working rules for agents, the release process, the crates.
- The README's last section is a short one that links `CONTRIBUTING.md` and `SECURITY.md`.

## The sections, in order, and what each must achieve

martinfrancois listed goals 1 to 5 in order of importance and added goal 6. The README keeps this
order:

1. **Opening, demo and "Before you rely on a result"** (goal 1, the stranger). Within the first
   screen, about 40 lines of the rendered page: one sentence on what seizurecheck is, with
   "photosensitive epilepsy (PSE)"; a list of five lines on what it reads, what it gives, how fast
   it checks, where it runs and what it costs; and the start of the demo. Its two recordings together are taller
   than a screen ([The demo](#the-demo)). Right after them: the one command that checks a file,
   and two limits a reader needs to interpret the result. Motion counts as flashing, and some
   people react to video that passes every standard. The first screen serves a creator who exported a
   video and wants to know before posting it, and a web or game developer checking an animation.
   A broadcaster, who likely needs a certificate from a listed device, finds that in the
   comparison.
2. **Choosing a tool** (goal 6, the person choosing): the comparison table, a list of where
   seizurecheck works differently, and a list of the cases where another tool fits better. It
   comes before installation so the reader can decide which tool fits their video. Among the surveyed READMEs that compare
   themselves, a one-line comparison in the opening is common (6 of 12) and the full one sits near
   the end, around install or right after the demo; ripgrep, the one that says when the other
   tool is better, puts it before install.
3. **Get started** (goal 2, the interested reader). The shortest true path from landing on the
   page to a first verdict. Group all install methods under step 1. Give checking the reader's own
   video its own step 2 for readers who have already installed the program. Keep the tip about
   dragging a file into the terminal to enter its path. List package managers first, then
   published installers. Link to the archive instructions on any platform
   without either. Keep timings in verification records and put source builds, checksum commands
   and troubleshooting in [the installation guide](../installation.md). Test published commands
   from a clean installation. Use the same order of install methods in `release/README.txt`.
   Under "What it reads", list the formats in this order: a video they made or exported (MP4 or MOV from a phone, an editor or a
   screen recording), a GIF or other animation for the web, other video files, bare streams. The
   comparison's "Reads" cell links that heading. Every command shown works as written, apart from
   the name of the reader's own file, which the text says to put in.
4. **Usage** (goal 3, the user who looks something up): the examples, what a run writes, what can
   change a result, the options and the exit codes. "What can change a result" is a table of the
   conditions (screen size, viewing distance, memory, HDR, damaged files, time ranges, interlaced
   video), each with what seizurecheck does by default and why, and the option that changes it.
   The long explanation stays in `docs/reading-the-output.md`, or on the page that covers the
   condition, linked from the condition's name.
5. **What it checks** (goal 4, the reader who weighs a result): the rule sets with who each is
   for, its limits, how to tell a failure that comes from motion, how it was tested,
   and the status. Each limit has its record.
6. **Licence.**
7. **Contributing** (goal 5), last: two sentences that link `CONTRIBUTING.md` and `SECURITY.md`.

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
  - in Status, link the latest release and give the scope and results of the native comparison ([ADR 0297](../adr/0297-the-native-platform-comparison-runs-after-the-repository-is-public-and-before-the-first-release.md));
  - the broadcast evidence in the terms of
    [ADR 0347](../adr/0347-the-recordings-the-owner-holds-complete-the-broadcast-gate-for-the-first-release.md)
    and [ADR 0345](../adr/0345-the-platform-comparison-covers-the-files-every-runner-can-fetch.md):
    two recordings and the Ofcom fail, with a link to ADR 0347 for the platform and the three
    limits;
  - motion counts as flashing, at the top, as martinfrancois decided for the first release in
    [issue 37](https://github.com/martinfrancois/seizurecheck/issues/37#issuecomment-7365871318).
- A default, assumption, fixed number or behaviour a reader may ask why about has its reason in a
  few words from its decision record and a link to the record, or the link alone where the
  sentence would get long. The reason goes in a cell or a clause, as [Form before
  words](#form-before-words) says.
  A longer reason goes in `docs/reading-the-output.md`, and the README links there.
- Long material lives in the docs and is linked. A fact stated in two places is stated in one and
  linked from the other, apart from the short extracts this page names.

## The comparison with other tools

The comparison is there to save the reader the work of comparing, not to rank tools.

- Each cell about another tool is a fact from that tool's own page, repository or manual, never a
  judgement of its quality. Where those are silent on whether the source is published, a search
  of GitHub and GitLab settles "Open source", and the lead-in says so. The facts and their sources live in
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
- Phrase every yes or no column so that "Yes" is the better answer for the reader, such as "Free"
  or "Open source"; where that is impossible, use a descriptive column instead, as "Runs on"
  says "Installed", "In the browser, no upload" or "Website (upload)" (martinfrancois, 2026-12-07, on a column
  "No install" and then on "✅ No": both read as double negation). Leave out a column that another
  column already answers: "Website (upload)" says the video leaves the machine, so there is no
  "Video stays local" column (2026-12-07). A yes or no cell is
  "✅&nbsp;Yes" or "❌&nbsp;No", a symbol with its word. Settle each cell from public
  information: a tool whose source is not published under an open licence is not open source, and
  a certificate its pages do not offer is not offered (martinfrancois, 2026-12-07). Use "?" only
  where public information cannot settle the fact, say in the lead-in what it means, and say why
  on the research page. Use "N/A" only where a column cannot apply to that tool.
- A cell shows its value as plainly as the other rows do: the same form in every row of a column,
  such as "Rule sets" as the count followed by the names, with the same short names in every row
  and in the order of the README's rule sets table. Where the tool's own page does not say which
  rule set a name means, keep the page's name, such as "Japan (NAB)".
- Bold marks the best value of each column, whichever tool has it, also where another tool wins,
  such as "Pass certificate". In a yes or no column every "Yes" is bold. In "Runs on", "Reads" and
  "Rule sets" the widest value wins. A column with no clear best has no bold. One short line above
  the table says what bold means (martinfrancois, 2026-12-09, asked whether the best value in each
  column should be bold again: "Bring it back").

## The demo

`docs/demo/` holds the demo: two recordings, `pass` of `seizurecheck intro.mp4` and `fail` of
`seizurecheck teaser.mp4`, one under the other in the README with the labels "Passes" and
"Fails" and no other words
([ADR 0363](../adr/0363-the-demo-is-two-recordings-that-play-once.md)). `session.sh DIR CLIP CODE`
is the terminal session of one clip, and `record.sh` records both with asciinema and draws them
with agg, both pinned in `mise.toml`. Record them again with:

```sh
ci/run docs/demo/record.sh
```

For each recording it writes `NAME.cast`, `NAME.txt`, an animated GIF for GitHub's light and dark
themes and a still of the last frame of each, which the README shows to readers who ask for less
motion. Each animation plays once and stops on its last frame, so a reader has as long as they
need to read the result; agg's `--no-loop` leaves out the GIF's loop extension, and `record.sh`
fails when an animation has it. The two blocks
under "Text of the recordings" in the README must equal `pass.txt` and `fail.txt`; copy them in
after a recording.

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
- agg draws no blinking cursor, each session runs one command and prints its output in whole
  lines, and each animation plays once.
- `record.sh` makes each window as tall as its own command and output, so the last frame, which
  is also the still, shows the whole result, and refuses more than 48 rows.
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
- A container added to or removed from `CONTAINERS` in `crates/seizurecheck-decode/src/ffi/mod.rs`:
  the list under "What it reads", and the comparison's "Reads" cell for a common format. A
  container or codec named under "What it reads" has a row in
  `every_format_and_codec_under_what_it_reads_is_read` or `every_container_on_the_list_is_read` in
  `crates/seizurecheck-decode/tests/decode/facts.rs`.
- A change to the summary's wording, or to a verdict on the demo clips: record the demo again.
  A change to the clips' picture in `xtask/src/smoke.rs`: run `docs/demo/clips.sh` too.
  `docs/demo/record.sh check`, a step of `ci/check.sh`, fails while `pass.txt` or `fail.txt`
  differs from what the program prints.
- An exit code: the exit code table, and `docs/reading-the-output.md`.
- A limit found or fixed: the list in "Limits" when it is one a user
  would want to know, and always `docs/what-a-pass-does-not-cover.md`, as
  [Documentation and writing](documentation-and-writing.md#keep-the-docs-true) says.
- A change of the build steps or their tools: run the installation guide's source-build commands
  in a clean container and record the result in the pull request.
- A new archive name or release target: the archives under
  [Install from a release archive](../installation.md#install-from-a-release-archive). The Status
  section of the README and that guide link the latest release instead of a numbered one, so a new
  release changes neither link. `the_installation_guide_names_an_archive_for_every_release_target`
  in `xtask/src/dist.rs` checks the names and the links.
