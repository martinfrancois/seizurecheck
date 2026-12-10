# Tasks

## 1. Tests first

- [x] 1.1 `fills_every_placeholder_and_refuses_a_template_without_one` and
      `the_scripts_download_from_the_release_of_their_version` in `xtask/src/installers.rs`
- [x] 1.2 `the_install_script_installs_the_checked_archive_of_this_machine` and
      `the_install_script_installs_only_what_gh_confirms_was_built_by_the_repository`, which run
      the script of the platform against a fake release on the loopback interface
- [x] 1.3 `reads_the_arguments_of_each_task` in `xtask/src/release.rs` for `installers`

## 2. Implementation

- [x] 2.1 `release/install.sh` and `release/install.ps1`
- [x] 2.2 `cargo xtask installers` and the step in `.github/workflows/release.yml`

## 3. Records

- [x] 3.1 ADR 0378, `docs/README.md`, `docs/releasing.md`
- [ ] 3.2 The README's install line, after a release that holds the scripts

## Workflow follow-up

The change is archived in the same pull request.
