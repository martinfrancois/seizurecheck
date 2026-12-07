---
status: accepted
date: 2026-11-13
decision-makers: [martinfrancois, "implementing coding agent, which made the choice on 2026-11-13 under martinfrancois's autonomy rule before he chose the same on 2026-12-07"]
consulted: []
informed: [martinfrancois, Future maintainers and coding agents working on this repository]
---

# A decode-only LGPL FFmpeg, built in, with the LGPL obligations met in each release

## Context and Problem Statement

seizurecheck is Apache-2.0 ([ADR 0020](0020-apache-2-0-licence.md)) and builds FFmpeg into its binary
([ADR 0024](0024-ffmpeg-built-in-behind-a-small-interface.md)). FFmpeg is LGPL 2.1 or later, or GPL when built
with certain components. The language research found that a decode-only build stays under the LGPL
and covers every format seizurecheck needs (18:43:17 UTC). FFmpeg's own licence checklist recommends
linking it as separate library files. The LGPL also allows building it in, provided users can
rebuild the program with a changed FFmpeg.

When the agent explained this with Q13 it offered (18:47:10 UTC): "If you'd prefer to follow the
checklist to the letter, the same option works with FFmpeg's libraries shipped as separate files in
the download, at the cost of a folder where there'd be a single file." martinfrancois's "1" at
18:47:21 UTC answered Q13. He did not separately choose between building FFmpeg in and shipping
separate library files.

How does seizurecheck meet FFmpeg's licence?

## Decision Drivers

* seizurecheck's own code stays Apache-2.0.
* One download that works.
* Users must be able to rebuild with a changed FFmpeg.

## Considered Options

* Built in, with public source and build scripts
* Separate FFmpeg library files in the download, as FFmpeg's checklist recommends
* A GPL FFmpeg build

## Decision Outcome

Chosen option: "Built in, with public source and build scripts", because it keeps the single file
from Q13 and the LGPL allows it when users can rebuild with a changed FFmpeg, which public source
and build scripts give them.

Each release must:

- use a decode-only FFmpeg configured without GPL or non-free components;
- ship FFmpeg's licence text;
- state the exact FFmpeg source reference and the configure flags used.

Origin: agent reading, not legal advice, which martinfrancois did not contest. The agent first
recorded it as an agent choice under martinfrancois's autonomy rule
([ADR 0038](0038-agent-choices-under-the-owners-autonomy-rule.md)), because it judged the choice
easy to change. [Issue 401](https://github.com/martinfrancois/seizurecheck/issues/401) later put
a switch to separate library files at several days of work on all five release targets.

martinfrancois chose the packaging himself on 2026-12-07
([issue 401: how the release programs carry FFmpeg](https://github.com/martinfrancois/seizurecheck/issues/401)).
On 2026-12-03, asked to confirm the choice, he asked whether it was tied to the repository being
private. It is not. The private phase only explains why a separate public repository builds
FFmpeg ([ADR 0030](0030-ffmpeg-helper-repo-and-platform-verification.md)). Asked again
whether the downloads should carry FFmpeg inside the program or as separate library files next to
it, he chose "Inside the program". The licence duties that remain are tracked in
[issue 399: the licence notices in the release archives](https://github.com/martinfrancois/seizurecheck/issues/399)
and [issue 400: FFmpeg's source with its patches and the rebuild steps](https://github.com/martinfrancois/seizurecheck/issues/400).

### Consequences

* Good, because users download one file.
* Good, because Apache-2.0 for seizurecheck's code holds.
* Bad, because the reading departs from FFmpeg's own recommendation. If a lawyer or the FFmpeg
  project objects, releases switch to separate library files.
* Bad, because rebuilding with a changed FFmpeg is only possible once the source is public; while
  the repository is private there are no public releases, so no one receives a binary that needs it.

### Confirmation

The release pipeline, when it is built, fails if the FFmpeg configure flags enable GPL or non-free
parts, and it adds FFmpeg's licence text, the source reference and the flags to every release. Until
then the FFmpeg helper repository publishes its configure flags next to each build.

## Pros and Cons of the Options

### Built in, with public source and build scripts

FFmpeg linked into the single binary; seizurecheck's public source and build scripts let anyone rebuild
it with a changed FFmpeg.

* Good, because of one file and a clean licence position under the agent's reading.
* Bad, because it is not what FFmpeg's checklist recommends.

### Separate FFmpeg library files in the download, as FFmpeg's checklist recommends

The download holds the `seizurecheck` binary next to FFmpeg's library files, which it loads at start.

* Good, because it follows the checklist to the letter.
* Bad, because the download becomes a folder instead of one file.

### A GPL FFmpeg build

FFmpeg configured with its GPL components enabled.

* Good, because more FFmpeg components are available.
* Bad, because the combined program would be under the GPL, which conflicts with
  [ADR 0020](0020-apache-2-0-licence.md), and decode-only needs none of the GPL parts.

## More Information

FFmpeg's licensing facts: [language and decoding stack](../research/language-and-decoding-stack.md).
