---
status: accepted
date: 2026-12-07
decision-makers: [implementing coding agent]
consulted: []
informed: [martinfrancois, Future maintainers and coding agents working on this repository]
---

# The report is written to a new temporary file beside its destination

Narrowed by [ADR 0521](0521-a-refused-file-and-an-unfinished-run-have-exit-codes-of-their-own.md):
two report paths that name one file end the run with code 3.

## Context and Problem Statement

The command writes each report beside its destination first and moves it into place once every
report is complete, so a run without a verdict leaves no report
([ADR 0107](0107-a-run-that-does-not-finish-its-check-exits-with-2-and-writes-no-report.md)).
The side file had the fixed name `.<name>.seizurecheck-partial`, and `std::fs::write` opened it.
That call creates the file or truncates the one that is there, and it follows a symbolic link. A
link at that name, which anyone who can write to the directory can make, sent the report into the
file the link points to, and the move then put the link at the report's name. On Linux,
`fs.protected_symlinks`, when it is on, stops a process from following a link in a sticky
directory that everyone can write, such as `/tmp`, unless the link belongs to the process's user
or to the directory's owner. It does not cover a directory without the sticky bit that a group
shares.

How should the command create the side file? This record narrows ADR 0107 in that point.

## Decision Drivers

* The side file is always a file this run created; nothing already in the directory is written
  through or truncated.
* A side file that an earlier run left behind, for example after the process was killed, does
  not stop the next run.
* The report keeps the permissions any new file gets under the user's umask, as before.
* Two report paths that name one file still end the run with exit code 2, as ADR 0107 says for
  two spellings that differ only in case on a file system that ignores case.
* A report name as long as the file system allows still fits.
* Established solutions before own ones ([dependencies](../agents/dependencies.md)).

## Considered Options

* The `tempfile` crate's `Builder`, with a random part in the name, then `persist`
* `OpenOptions::create_new` under the fixed name
* `OpenOptions::create_new` under a name with a random part, written here
* Remove a file at the fixed name first, then write

## Decision Outcome

Chosen option: "The `tempfile` crate's `Builder`, with a random part in the name, then
`persist`", because it creates the file with `O_CREAT | O_EXCL` (`CreateFileW` with `CREATE_NEW`
on Windows), tries another name when one is taken, removes the file when it is dropped unplaced,
and is the established crate for this.

The side file is named `.`, six random characters and `.seizurecheck-partial`. The name does
not contain the report's, so a report name of 255 bytes still fits. On Unix the builder asks for
mode 0666, which the umask reduces, because tempfile's default of 0600 would make the report
unreadable to others where it was readable before. `persist` renames the file onto the
destination; on Windows, tempfile 3.27.0 clears the side file's temporary attribute first and
then calls `MoveFileExW` with `MOVEFILE_REPLACE_EXISTING`, with the source and destination
paths as given. Unlike `std::fs::rename`, it adds no `\\?\` verbatim prefix and makes no path
absolute, so a destination over 260 UTF-16 code units would fail there, where the rename used
before this change worked. On Windows the command therefore gives `persist` verbatim absolute
paths: the side file is created in the destination's verbatim directory, and the destination is
the verbatim form of the report's path, as `std` makes it for its own file operations.

With a side file of its own for each report, two report paths that differ only in case no longer
collide at the side file, and both renames would succeed on a file system that ignores case. So
before it renames the second report, the run checks that its path does not name the report it
already placed, and gives no verdict when it does. Before the first rename neither path names a
file, so the check before reading cannot see this case. A link at the path is not followed, since
the rename replaces it as before. On Unix the check compares the device and inode of the placed
report with those of the path. Standard Rust gives no file identity on Windows, so there it
compares the canonical paths, which hold the name as stored; that was not run on Windows.

tempfile 3.27.0 is used without its default `getrandom` feature, so its names come from
`fastrand`. The names need not be unpredictable: `O_EXCL` protects the write, and a taken name
only means another try. Its repository had 1,478 stars on GitHub on 2026-12-07 and a commit on
2026-12-04. It adds six crates to `Cargo.lock`, of which a build uses those of its platform. The
dates are those crates.io gives, all before 2026-11-30, seven days before this change:

| Crate | Version | Released | Licence | Used on |
| --- | --- | --- | --- | --- |
| tempfile | 3.27.0 | 2026-03-11 | MIT OR Apache-2.0 | all |
| fastrand | 2.5.0 | 2026-07-19 | Apache-2.0 OR MIT | all |
| once_cell | 1.21.4 | 2026-03-12 | MIT OR Apache-2.0 | all |
| rustix | 1.1.6 | 2026-10-27 | Apache-2.0 WITH LLVM-exception OR Apache-2.0 OR MIT | Unix |
| linux-raw-sys | 0.12.1 | 2025-12-23 | Apache-2.0 WITH LLVM-exception OR Apache-2.0 OR MIT | Linux |
| errno | 0.3.15 | 2026-11-12 | MIT OR Apache-2.0 | Unix but Linux |
| windows-sys | 0.61.2 | 2025-10-06 | MIT OR Apache-2.0 | Windows |

`cargo deny check` passes.

### Consequences

* Good, because a link or a file at any name in the directory is never written through.
* Good, because a side file left by a killed run is not in the way.
* Bad, because the program depends on six more crates, `rustix` among them.

### Confirmation

The tests `a_report_is_written_to_a_new_file_and_never_through_a_link`,
`a_report_gets_the_permissions_of_any_new_file`, `a_report_with_the_longest_name_is_written`,
`a_link_at_a_report_path_is_replaced_by_the_report` and, on Windows,
`a_report_beyond_the_windows_path_limit_is_written` in `crates/seizurecheck-cli/tests/cli.rs`,
`a_report_already_in_place_is_removed_when_a_later_one_fails` for the clean-up, and
`a_report_whose_path_names_one_already_placed_gives_no_verdict` in
`crates/seizurecheck-cli/src/command.rs` for the check before the second rename.

## Pros and Cons of the Options

### The `tempfile` crate's `Builder`, with a random part in the name, then `persist`

`tempfile::Builder::new().prefix(".").suffix(".seizurecheck-partial").tempfile_in(dir)`, then
`NamedTempFile::persist(destination)`.

* Good, because it creates the file new, retries on a taken name and removes an unplaced file on
  drop.
* Good, because it is maintained and widely used, and passes `cargo deny`.
* Bad, because its default mode is 0600 and has to be set back to 0666 on Unix.

### `OpenOptions::create_new` under the fixed name

The same name as before, opened with `create_new(true)`, which fails on any existing entry,
links included.

* Good, because it needs no new crate.
* Bad, because a side file left by a killed run, or one that anyone places there, stops every
  later run with "File exists".

### `OpenOptions::create_new` under a name with a random part, written here

The same as the chosen option, written in seizurecheck: a random part, `create_new`, a loop on
`AlreadyExists`, and removal on failure.

* Good, because it needs no new crate.
* Bad, because it repeats what tempfile does, against the rule to use the established solution,
  and seizurecheck would carry the edge cases (retry bound, clean-up, Windows attributes) itself.

### Remove a file at the fixed name first, then write

`std::fs::remove_file` on the fixed name, then `std::fs::write`.

* Bad, because another process can place a link between the two calls.
