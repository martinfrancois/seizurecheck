# Design

## Context

Each report is written to a side file created with `tempfile::Builder` beside its destination and
moved onto the destination with `NamedTempFile::persist` once every report is complete
([ADR 0336](../../../../docs/adr/0336-the-report-is-written-to-a-new-temporary-file-beside-its-destination.md)).
In tempfile 3.27.0 on Windows, `persist` clears the side file's temporary attribute with
`SetFileAttributesW` and then calls `MoveFileExW` with `MOVEFILE_REPLACE_EXISTING`, encoding the
source and destination paths as given. It adds no `\\?\` verbatim prefix and makes no path
absolute. `std::fs::rename`, which moved the side file before, gives each path the verbatim form
before the same call. A destination over 260 UTF-16 code units, the Windows `MAX_PATH` limit
including the terminating null, therefore fails in `persist` where the rename worked. The source
path fails the same way when the destination's directory is long, because `persist` names it too.

## Goals / Non-Goals

**Goals:** a report path over the limit is written on Windows, with the side file still created
new and moved into place exactly as ADR 0336 decides, and the file placed still handed back to the
run as before.

**Non-Goals:** every other path the command or its tests touch. The input file's path already goes
through `std`, which adds the prefix itself. No change off Windows, and no change to what a
failure leaves behind.

## Decisions

- On Windows, give `persist` verbatim absolute paths. The side file is created in the verbatim
  form of the destination's directory, and the destination is its verbatim form, made with
  `std::path::absolute` and the prefix `std` uses: `\\?\` for a drive path, `\\?\UNC\` for a UNC
  path, and a path that already has a verbatim prefix unchanged. `persist` then clears the
  temporary attribute and moves the file with both names already past the limit. This keeps the
  move, the attribute clearing and the returned file handle tempfile's, at both call sites
  through one `persist` helper.
- Not a threshold in the code. The verbatim form is given on Windows whatever the length, as the
  paths `std` passes to its own file operations, so a path just under the limit takes the same
  code as one just over it and needs no scenario of its own.

Alternatives considered:

- Fall back to `std::fs::rename` for long paths. Rejected: the rename alone does not clear the
  temporary attribute tempfile's creation set, and `NamedTempFile::keep`, which clears it, calls
  `SetFileAttributesW` with the source path as given, so a long directory fails there first. The
  fallback would also have to give back the file handle the run keeps for a placed report.
- Give `persist` only a verbatim destination. Rejected: with a long directory the side file's own
  path is over the limit, and `persist` fails clearing its attribute before it moves anything.

## Risks / Trade-offs

- A verbatim path takes no `.` or `..` components and no forward slashes. `std::path::absolute`
  removes both before the prefix is added, as `std` does for its own operations, so the report
  still lands at the path the user gave.
- A very long current directory with a bare report name needs the same conversion `std` makes
  for a relative path, so it stands or falls with that.
