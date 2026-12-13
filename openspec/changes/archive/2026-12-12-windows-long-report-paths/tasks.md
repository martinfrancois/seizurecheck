# Tasks

## 1. Tests first

- [x] 1.1 `a_report_beyond_the_windows_path_limit_is_written` in `tests/cli.rs`, on Windows, with a
      report path over 260 UTF-16 code units
- [x] 1.2 The verbatim-prefix cases for a drive path, a UNC path, a device path and a path already
      verbatim in `run.rs`, run on every platform

## 2. Implementation

- [x] 2.1 `persist` and `verbatim` in `run.rs`: on Windows the side file is created in the verbatim
      directory and moved onto the verbatim destination; elsewhere the paths are unchanged

## 3. Records

- [x] 3.1 The sentence in ADR 0336 on what `persist` does on Windows, and its confirmation list

## Workflow follow-up

The change is archived in the same pull request.
