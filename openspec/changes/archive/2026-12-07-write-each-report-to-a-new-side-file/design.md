## Context

`write_everything` in `run.rs` wrote each report with `std::fs::write` to
`.<name>.seizurecheck-partial` beside the destination, renamed every one into place, wrote
standard output, and on any failure removed the side files and the reports already placed. Two
report paths that differ only in case shared one side file on a file system that ignores case, so
the second rename failed and the run ended with exit code 2.

## Goals / Non-Goals

**Goals:** the side file is always one this run created; a leftover side file does not stop a
run; reports keep their permissions; the clean-up on failure stays; two paths for one file still
end with exit code 2.

**Non-Goals:** the destination itself. A link at the report's own name is replaced by the
rename, as before, and the run already refuses a report path that names the file to check. A
process that can write to the directory can also replace the side file between the write and
the rename, or the report after it; that needs no link to follow.

## Decisions

- `written_beside` creates the side file with `tempfile::Builder` in the destination's
  directory, the current one for a bare name, with the prefix `.` and the suffix
  `.seizurecheck-partial`, and writes the report into it. The name does not contain the
  report's, so a report name of 255 bytes still fits.
- On Unix the builder asks for mode 0666; tempfile's default is 0600.
- `NamedTempFile::persist` renames each file into place. A side file that is not renamed is
  removed when it is dropped, so the clean-up after a failure only removes the reports already
  placed. Errors of that clean-up are ignored, as before.
- Before it renames the second report, `names_a_placed_report` checks that its path does not
  name the report already placed. With random names, two paths that differ only in case get two
  side files, and both renames would succeed on a file system that ignores case. Before the
  first rename neither path names a file, so the check before reading cannot see it. A link at
  the path is not followed, since the rename replaces such a link. On Unix it compares the device
  and inode of the placed report's open file with those of the path, which holds for any file
  system that ignores case and for a bind mount of the directory. Standard Rust gives no file
  identity on Windows, so there it compares the canonical paths, which hold the stored name. An
  error other than a missing path ends the run with 2 rather than placing the report unchecked.
  The test reaches one file through a link to the directory; no file system that ignores case was
  at hand, and Windows was not run.
- `directory_of` gives the directory of a path, shared with `resolved`.
- tempfile is used without its default feature, so it takes its names from `fastrand` and adds
  no `getrandom`.

## Risks / Trade-offs

Six more crates in `Cargo.lock` besides tempfile, of which a build uses those of its platform.
