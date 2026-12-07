---
status: accepted
date: 2026-12-07
decision-makers: [implementing coding agent]
consulted: []
informed: [martinfrancois, Future maintainers and coding agents working on this repository]
---

# A release links the FFmpeg source on the release page of its build

## Context and Problem Statement

The release programs link a patched FFmpeg statically
([ADR 0025](0025-lgpl-obligations-for-the-built-in-ffmpeg.md)). The LGPL 2.1, section 6, then asks
that whoever receives a program can get the source of that FFmpeg, changes included, and rebuild
the program with a changed FFmpeg. FFmpeg's [licence checklist](https://ffmpeg.org/legal.html)
also asks for a line on each download page that names the LGPL and links to the source.

The archives held `ffmpeg/BUILD-INFO`, which names the upstream source archives and the patch
archive by digest, but not the place that holds the patch archive, and not the patches
themselves, as [the issue about the FFmpeg source of a release](https://github.com/martinfrancois/seizurecheck/issues/400)
found. Every release of
[ffmpeg-decode-static](https://github.com/martinfrancois/ffmpeg-decode-static) already holds the
source archives of FFmpeg, dav1d and zlib that the build used, unchanged from upstream, and its
patch archive.

Where does a seizurecheck release offer the source of its FFmpeg?

## Decision Drivers

* The source reaches whoever has the program, from the archive alone.
* The source offered is the one the program was built from, with the patches.
* One copy of the source archives, kept in one place.

## Considered Options

* Link the release page of the pinned build, and copy its patches into each archive
* Attach the source archives and the patch archive to each seizurecheck release as well
* Put the source archives into each program archive

## Decision Outcome

Chosen option: "Link the release page of the pinned build, and copy its patches into each
archive", because that page already holds the exact source the program was built from, and the
pin names it, so a release needs no second copy.

`sources` in `crates/seizurecheck-decode/ffmpeg-pin.toml` names the release page of the pinned
build. `cargo xtask dist` copies the build's `patches/` into `ffmpeg/patches/` and writes the
release page and the tag into `README.txt`, which links the steps of "Build with a changed FFmpeg"
in `docs/releasing.md` at that tag. `cargo xtask release-notes` writes the checklist's line with
that page, and the release workflow adds it to the end of the release notes.
`docs/agents/dependencies.md` says that a release of the build that a seizurecheck release links
is never deleted, and its files are never replaced.

### Consequences

* Good, because each archive names the exact source, and holds the patches, which are the part
  that is not upstream.
* Good, because a move to another FFmpeg build changes the link in the same pull request that
  changes the pin.
* Bad, because the source lives in another repository. If its releases are deleted, the
  seizurecheck releases that link them lose their source. A written rule, not a check, keeps them.
* Bad, because the source is offered from another address than the program. The LGPL allows
  equal access "from the same place"; whether a release page on the same site counts is a
  maintainer's reading, not legal advice.

### Confirmation

The tests `the_readme_of_an_archive_names_its_tag_and_the_ffmpeg_sources`,
`the_pinned_ffmpeg_sources_page_is_the_release_page_of_the_pin` and
`the_release_notes_link_the_ffmpeg_licence_and_the_pinned_sources` in `xtask`, and the requirements
of the `release-archive` spec. On 7 December 2026, step 2 of "Build with a changed FFmpeg" was
followed in a copy of ffmpeg-decode-static, and steps 3 and 4 on Linux for
`x86_64-unknown-linux-musl`, with `ci/run`. The changed build was ffmpeg-decode-static's FFmpeg
9.0.3 with the patches of its next release, which add a sixth patch to the five of v9.0.3-1, and
one more patch that set FFmpeg's version to `9.0.3-changed`. The program built against it printed
"Decoding uses FFmpeg 9.0.3-changed" in `--help`, and `every_fixture_decodes_to_its_pinned_digest`
passed.

## Pros and Cons of the Options

### Link the release page of the pinned build, and copy its patches into each archive

`README.txt` and the release notes link the build's release page; the archive holds the patches.

* Good, because the source archives stay in one place, and the pin is the one place that names
  the build.
* Bad, because it depends on the other repository keeping its releases.

### Attach the source archives and the patch archive to each seizurecheck release as well

Each release would carry 14.5 MB of source archives beside the programs (FFmpeg 9.0.3, dav1d
1.5.4, zlib 1.4 and the patch archive).

* Good, because the source would sit beside the programs on the same page.
* Bad, because every release repeats the same files, and the release workflow has to download and
  check them.

### Put the source archives into each program archive

Each program archive would hold the source archives of FFmpeg, dav1d and zlib and the patch
archive beside the program.

* Good, because the source would travel with every copy of the program.
* Bad, because each download would grow from 11 MB (the Linux x86-64 archive) to about 25 MB, for
  files that running the program does not need.
