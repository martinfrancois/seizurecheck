# What must never be committed

Git keeps what it is given. A file that should not be in the repository can't be taken out again
by a later commit, and the repository will be public one day. Check this page before adding any
file you did not write yourself.

## The owner's rule

Nothing that may not be shared goes into the repository, in any form: not as a file, an extract, a
quote or a media file. Whether something may be shared depends on its licence, not on who supplied
it. The owner set this rule on 2026-11-15, after asking in the design interview that the standards
texts stay out ([ADR 0011](../adr/0011-standards-texts-stay-out-of-the-repository.md)). The
sections below apply it to standards, media and private details. Where they are stricter, they
win.

## Standards documents and text taken from them

Never commit a standard as a file: no PDF, no scan, no export, no text extracted from one. This
holds for every standard, and above all for ISO 9241-391, whose text is sold and may not be
shared.

Never copy a passage of ISO 9241-391 into code, a comment, a spec, a decision record, a test, an
issue or a commit message. Restate the rule in your own words and cite the clause number, for
example "ISO 9241-391, 5.2.1". A reader with the standard can then find the rule, and a reader
without it still learns what seizurecheck checks.

Short quotes from freely published texts are fine when the source is named: ITU-R
recommendations, the Ofcom guidance notes, W3C documents and published papers. Keep them short,
and prefer a restatement there too.

`.gitignore` lists `*.pdf` to catch the common accident. The rule covers every format.

## Media

Commit no video, image or audio file unless its licence is open and stated next to it. Broadcast
footage, clips from streaming services and footage of unknown origin never enter the repository,
however short. For copyrighted clips that matter as evidence, the repository holds a description,
and a digest only where the digest may be public. [Testing](testing.md) says where the reference
set lives.

The owner's recordings of documented broadcasts are held privately. Nothing about one of them
enters the repository, an issue or a pull request: not where it came from, no address, name or
date of a source, and no digest, size or measured interval of the file. Its digest goes into
the `pins.toml` beside it, and the evidence that links it to its finding stays in the same
directory ([ADR 0286](../adr/0286-privately-held-recordings-are-pinned-beside-the-files.md)).
Results from those recordings may be reported only as the verdict the finding expects and
whether the recording got it.

## Private details

- No token, key, password or other secret, in any file or commit message.
- No email address of the owner or of any other person, apart from the author field Git writes.
- No path that exists on one machine only, and no wording such as "on this host". Docs, comments
  and scripts must work for a maintainer on a different machine. Name the condition, for example
  "on a machine without a C compiler".
- No private repository's name in anything public, and nothing public that names seizurecheck while it
  is private.

## If it happened anyway

Stop before pushing. If the commit is only local, remove the file from the commit by rewriting
your own branch. If it was pushed, tell the owner before doing anything else: a published secret
must be revoked, and published text may need the history rewritten, which is the owner's call.
