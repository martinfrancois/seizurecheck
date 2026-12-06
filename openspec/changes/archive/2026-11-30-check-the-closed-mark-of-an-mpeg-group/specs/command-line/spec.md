# Spec Delta

## REMOVED Requirements

### Requirement: B pictures decoded on the word of a closed group are listed

**Reason**: The decoder now checks the closed mark against the motion vectors of those B
pictures (ADR 0299). A stream whose mark is false for one of them gets no verdict, so no verdict
rests on the mark any more.

**Migration**: A script that looked for the interpretation `closed-gop-flag-taken-at-its-word`
finds it in no report. Such a stream now either gets its verdict with no interpretation about
the mark, or exits with code 2 and says on standard error either that the file is damaged or
that seizurecheck does not read it.
