---
status: accepted
date: 2026-11-13
decision-makers: [martinfrancois]
consulted: [implementing coding agent]
informed: [Future maintainers and coding agents working on this repository]
---

# Apache-2.0 for seizurecheck's code

## Context and Problem Statement

The repository starts private, but the licence decides who can use and contribute to it once it is
public, and changing it after outside contributions arrive needs every contributor's consent. The
people who most need this tool work at broadcasters, studios, streaming services and game companies.
IRIS is BSD-3-Clause and requires a contributor agreement; Trace's test video generator is
BSD-3-Clause. Which licence does seizurecheck use?

## Decision Drivers

* Companies with legal departments must be able to build the tool into their pipelines.
* Contributions should come in under a clear licence without a separate agreement.
* Code from Trace's generator and from IRIS should be reusable with notices kept.
* The licence should be fixed before any outside contribution.

## Considered Options

* Apache-2.0
* MIT
* BSD-3-Clause
* GPL-3.0 or AGPL-3.0

## Decision Outcome

Chosen option: "Apache-2.0", because it is permissive, includes an explicit patent grant from every
contributor, and states that contributions come in under the same licence, which gives a clean legal
basis without the contributor agreement IRIS requires.

Origin: interview decision by martinfrancois, Q10, 2026-11-13. His answer
([copyedited](../design-interview-2026-11-13.md#how-this-page-was-made), 18:40:04 UTC):

> 1

This was the agent's recommendation.

### Consequences

* Good, because BSD-3-Clause and MIT code, such as Trace's generator, can be included with their
  notices kept.
* Good, because there is no contributor agreement.
* Bad, because it is longer than MIT, and modified files must carry a notice that they were changed.
* Neutral, because FFmpeg is under its own licence. A decode-only build stays LGPL 2.1 or later and
  does not change seizurecheck's licence; the obligations it brings are in
  [ADR 0025](0025-lgpl-obligations-for-the-built-in-ffmpeg.md).

### Confirmation

`LICENSE` holds the Apache-2.0 text, `NOTICE` exists, and `[workspace.package]` in the root
`Cargo.toml` sets `license = "Apache-2.0"` for every crate. `cargo deny check` in local CI rejects
dependencies whose licences are not on the allowed list in `deny.toml`.

## Pros and Cons of the Options

### Apache-2.0

Permissive, with a patent grant and a contribution clause. martinfrancois already uses it on two
other public repositories.

* Good, because legal departments look for the patent grant and contribution clause.
* Bad, because it is longer and has notice requirements.

### MIT

martinfrancois's usual choice, on 25 of his 32 licensed public repositories, and what Apple's flash
reduction code uses.

* Good, because it is short and just as permissive.
* Bad, because it has no patent grant and says nothing about contributions.

### BSD-3-Clause

What IRIS and the Trace test videos use; in practice MIT plus a clause against using the project's
name to endorse products.

* Good, because it matches the projects seizurecheck builds on.
* Bad, because it shares MIT's gaps.

### GPL-3.0 or AGPL-3.0

Anyone who ships a modified version must publish their changes.

* Good, because improvements stay public.
* Bad, because many companies will not build copyleft code into a product, which works against wide
  use in production pipelines.

## More Information

Interview trace: [design interview](../design-interview-2026-11-13.md), Q10.
