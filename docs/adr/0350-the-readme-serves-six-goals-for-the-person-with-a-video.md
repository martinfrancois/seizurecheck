---
status: accepted
date: 2026-12-07
decision-makers: [martinfrancois]
consulted: [implementing coding agent]
informed: [Future maintainers and coding agents working on this repository]
---

# The README serves six goals for the person with a video, with a recorded demo that passes every rule set

Narrowed by [ADR 0360](0360-each-part-of-the-readme-takes-the-form-that-fits-it.md): each part of the README takes the form that fits it, in the reader's order, for users of the program only, and the README's last section is Contributing.

Narrowed by [ADR 0363](0363-the-demo-is-two-recordings-that-play-once.md): the demo is two recordings, of a clip that passes and of one that fails, that play once and stop on their last frame.

## Context and Problem Statement

Before the repository went public, the README opened with what seizurecheck measures and then
listed its status, the coming release archives, usage and the standards. It had no demo, no
comparison with other tools, no option reference, and an install section about archives that did
not exist yet. martinfrancois asked on 7 December 2026 (copyedited):

> The last thing I think could be improved would be the README. I feel like it doesn't achieve
> the goals of a good README of an open source project like this. Check some other OSS projects
> with CLI tools with many stars and well-known ones (that don't have the docs on a website), try
> to deduce best practices from that, and distill that into AGENTS.md so the changes are lasting,
> and improve the README.md with those goals in mind:
>
> 1. Get people excited to use it and show why people need it and what it does, also visually
>    (use asciinema or similar), very quickly (most people will probably not spend that much time
>    if they stumble across a project).
> 2. Show people that are interested as quickly as possible how to get started in the simplest
>    and quickest way possible (if there would be technical ways to make this even easier or
>    quicker, please feel free to also create issues for that).
> 3. Show people that are already using it how and what kind of configuration options there are
>    and what they might need to pay attention to; provide a reference for those people so they
>    could look this information up there.
> 4. Show people the limitations of this project and some qualifications; tell them what it does,
>    what it doesn't do, why, why not, the decisions that we made and why, that people would be
>    interested in knowing.
> 5. Address developers interested in contributing and refer them to the contributing docs
>    (similar to what we have in symphony-trello).

Later the same day he added a sixth goal and named the main audience (copyedited):

> It should also show people why they should use seizurecheck and not one of the alternatives,
> but do it in a tasteful way and ensure it's clear. This is not about bragging but about removing
> the burden on the user to have to do the comparison themselves if someone has a video and is
> curious whether it could trigger epilepsy or seizures (which is the main audience we are
> focusing on) and tries to decide which tool to use for this purpose. I'm sure other READMEs of
> other CLI tools have something similar; also get inspired by that.

How should the README be built so that it meets these goals, and stays that way?

## Decision Drivers

* martinfrancois's six goals, in his order, and his main reader: a person with a video who is
  choosing a tool.
* What well-known command-line tools whose documentation lives in the repository do, counted.
* Nothing in the README may itself be a seizure risk.
* The README states only what exists on the day; before the first release that is a build from
  source.
* A reference that cannot go stale, and facts kept in one place.
* Established tools before own ones ([Dependencies](../agents/dependencies.md#established-solutions-before-own-ones)).

## Considered Options

* A README in the order of the goals, with rules for agents, a demo recorded by asciinema and drawn
  by agg from a committed script, and tests that hold it to the program
* The same README with a demo recorded by VHS
* The same README with a static screenshot instead of a recording
* Keep the README as it was and add the missing parts at its end

## Decision Outcome

Chosen option: "A README in the order of the goals, with rules for agents, a demo recorded by
asciinema and drawn by agg from a committed script, and tests that hold it to the program",
because it serves each goal at the place its reader needs it, both tools run inside the
repository's container from `mise.toml`, and the demo, the option table and the rule set table
fail a check when they drift from the program.

The rules are in [The README](../agents/readme.md), with one pointer in `AGENTS.md`. They name the
main reader in martinfrancois's words, the sections in order with what each must achieve, what must
stay true, the rules for the comparison with other tools, how the demo is recorded and checked,
and what a change elsewhere must update. [Releasing](../releasing.md#the-readme-at-the-first-release)
lists what changes in the README at the first release.

The comparison with other tools sits right after the demo, before getting started: with no
release, getting started means a build from source, and the person choosing should be able to
decide first. Its facts and their sources live in
[What a user gets from each tool](../research/existing-tools.md#what-a-user-gets-from-each-tool);
the README's table is a short extract with the same date.

### Consequences

* Good, because a stranger sees what seizurecheck does, for whom, and a real run within the first
  screen.
* Good, because a reader choosing a tool sees for each alternative whether it is free, open
  source and keeps the video local, whether it needs an install, where it runs, its rule sets and
  whether it gives a pass certificate, with a source and a date, and when another tool fits
  better.
* Good, because `seizurecheck --help` and the README's option and rule set tables cannot drift
  apart, and the demo's text is checked against what the program prints.
* Bad, because the CI container gains asciinema, agg and the DejaVu fonts, about 27 MB (16 MB agg,
  7.7 MB asciinema, 3.3 MB fonts), which only the demo uses.
* Bad, because the comparison goes out of date as the other tools change; the rules ask for a
  check at the sources whenever the table changes, and the README invites readers to report a
  wrong cell.

### Confirmation

`crates/seizurecheck-cli/tests/readme.rs` holds the option table and the rule set table to
`--help` and the README's text of the recording to `docs/demo/demo.txt`. `ci/check.sh` runs
`docs/demo/record.sh check`, which fails when `demo.txt` differs from what the program prints.
`docs/demo/record.sh` fails when an animated GIF of the demo does not pass every rule set.

## Pros and Cons of the Options

### A README in the order of the goals, with rules for agents, a demo recorded by asciinema and drawn by agg from a committed script, and tests that hold it to the program

`docs/demo/session.sh` types the commands, asciinema 3.2.1 records the terminal, and agg 1.9.0
draws a GIF for GitHub's light theme and one for its dark theme, with a still of the last frame
for readers who ask for less motion.

* Good, because both are single programs that mise installs from their GitHub releases, so the
  container needs no browser.
* Good, because agg writes GIF, which GitHub renders in a README and pauses for readers who turned
  off "Autoplay animated images".
* Good, because the colours are set in the script: about 16:1 contrast in both themes.
* Neutral, because each GIF is about 220 kB.
* Bad, because a GIF of text is larger than the same recording as SVG.

### The same README with a demo recorded by VHS

charmbracelet's VHS records a `.tape` script. Version 2.0.0, published on 2026-12-04, draws the
terminal itself; earlier versions need ttyd and a headless Chrome.

* Good, because the tape is one readable file, and VHS is widely used.
* Bad, because 2.0.0 was three days old, inside the seven-day wait for new releases
  ([Dependencies](../agents/dependencies.md#new-releases-wait-seven-days)), and the version before
  it needs a browser in the container.

### The same README with a static screenshot instead of a recording

A picture of the terminal after the session.

* Good, because nothing moves.
* Bad, because martinfrancois asked for a recording, and 7 of the 22 surveyed READMEs show an
  animation; the still is kept for readers who ask for less motion.

### Keep the README as it was and add the missing parts at its end

The old order stays, and the demo, the comparison and the reference are appended.

* Good, because martinfrancois's wording stays where it was.
* Bad, because a stranger meets the analysis details first and the demo and comparison last.

## More Information

The survey read 22 READMEs on 2026-12-07: ripgrep, fd, bat, fzf, hyperfine, zoxide, eza, yt-dlp,
tokei, dust, shellcheck, hadolint, age, mkcert, gum, vhs, typos, lychee, pa11y, markdownlint-cli2,
EA IRIS and Netflix's vmaf. All 22 say in a sentence near the top what the tool does, 20 within
25 lines; 16 show output within 40 lines and 7 an animated demo; 4 keep the demo reproducible from
a script or tape in the repository, and none of them in light and dark variants. 12 compare
themselves with other tools: all 12 name them, 10 link them, 1 says in words when the other tool is
the better choice, and none claims to be the best or the fastest. 10 have a contributing section,
6 of them one line. GitHub's [accessibility
settings](https://docs.github.com/en/account-and-profile/how-tos/account-settings/managing-accessibility-settings)
let a reader stop animated GIFs from playing, synced by default with the system's reduced-motion
preference.

The demo's GIFs pass every rule set: `seizurecheck docs/demo/demo-light.gif` and
`seizurecheck docs/demo/demo-dark.gif` exit with code 0 and print a pass under each of the six.
