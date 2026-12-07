# Tasks

## 1. Tests first

- [x] 1.1 `the_readme_of_an_archive_names_its_tag_and_the_ffmpeg_sources`,
      `refuses_a_readme_without_either_placeholder`,
      `refuses_an_ffmpeg_build_without_patches_or_licences` and the archive test in
      `xtask/src/dist.rs`
- [x] 1.2 `names_the_sources_page_of_the_pinned_release` and
      `refuses_a_sources_page_that_is_not_https_or_not_of_one_release` in `xtask/src/ffmpeg.rs`
- [x] 1.3 `the_release_notes_link_the_ffmpeg_licence_and_the_pinned_sources` in
      `xtask/src/release.rs`, and `release_notes_writes_the_ffmpeg_paragraph_of_the_pin` in
      `xtask/tests/release_notes.rs`, through the built command

## 2. Implementation

- [x] 2.1 `sources` in the pin, `Pin::read`, the patches and the filled `README.txt` in `dist`
- [x] 2.2 `cargo xtask release-notes` and the two steps in `.github/workflows/release.yml`

## 3. Records

- [x] 3.1 ADR 0341, `docs/README.md`, "Build with a changed FFmpeg" in `docs/releasing.md`, the
      rule in `docs/agents/dependencies.md`, `README.md` and `release/README.txt`
- [x] 3.2 Steps 3 and 4 followed on Linux with a changed FFmpeg build

## Workflow follow-up

The change is archived in the same pull request.
