# Tasks

## 1. Tests first

- [x] 1.1 The command refuses a GIF of 8000 by 8000 pixels under `--memory-mb 1000`, for all six
      rule sets and for WCAG alone, with the figures worked out by hand
- [x] 1.2 A small flashing video under `--memory-mb 1000` keeps its verdict, and `--memory-mb`
      refuses values that are not whole megabytes from 1 to 18446744073709
- [x] 1.3 Unit tests of the estimate, of the limit at exactly the memory allowed and one byte
      below, and of the message
- [x] 1.4 A small flashing video under `--memory-mb 400`, between the two estimates, keeps its
      verdict and gets the warning; unit tests of the second estimate and of the warning

## 2. Implementation

- [x] 2.1 `memory::needed`, `memory::needed_at_most`, `memory::available` and `memory::fit`
- [x] 2.2 `--memory-mb` in `arguments.rs` and the check in `run.rs` after the file opens

## 3. Records

- [x] 3.1 ADR 0337 and its entry in `docs/README.md`; the memory figures in the docs
- [x] 3.2 `sysinfo` in `Cargo.lock`, `deny.toml` and `release/THIRD-PARTY.txt`

## Workflow follow-up

The change is archived in the same pull request.
