# psecheck: PSE check for video files

psecheck is being built to take a video file and report a pass or fail against each published
photosensitive epilepsy (PSE) standard, with where, when and why. It is a command-line program
with a reusable library inside, written in Rust.

It gives one verdict per standard and no overall verdict. It never says a video is "safe". A pass
means the video meets that standard's limits as psecheck measures them, and nothing more.

## Status

Pre-release. The `psecheck` command does not analyse anything yet. It answers `--version` and
exits with code 2 and the message "analysis is not implemented yet" for every other call.

What exists today is the project setup, with the Rust workspace, the checks, the specification
workflow and the decision records, and the first part of the analysis in the `psecheck-core`
library. It takes decoded frames and gives a pass or a fail for luminance flashes and red flashes
on SDR content against ITU-R BT.1702-3, Ofcom's Guidance Notes Section 2 Annex 1, WCAG Success
Criterion 2.3.1, the Trace Center 2024 proposal and, provisionally, ISO 9241-391, with the kind,
the frames, the area and the place of every failure. WCAG and the proposal limit flashes to a
quarter of a 10 degree field of view, so their verdicts assume a viewing condition: by default
the video fills a display of 1920 by 1080 CSS pixels, and a caller can state the screen size and
the viewing distance instead. Regular patterns are not checked yet, so a pass is not yet a pass
against a whole standard. The NHK/JBA guideline has no rule set yet, HDR content (PQ and HLG) is
refused, and the command does not read a video file yet. The `psecheck-testgen` crate renders the
Trace Center's 346 test videos to frames in memory, with the expected verdict of each. Of the 334
videos for these five rule sets, the analysis gives the listed verdict on 325. The tests name the
other nine and why: their definitions or lists can't produce their listed verdict.
The `psecheck-report` crate writes the JSON report from a result the caller fills in, with a
published schema in `crates/psecheck-report/schema/report.schema.json`, and the HTML report as
one file that never animates; `crates/psecheck-report/tests/data/example-report.html` shows one.
The command does not write reports yet.
The `psecheck-decode` crate reads a video file or an animated image through a decode-only FFmpeg
build and hands out its frames with exact timestamps and the colour description. It refuses a
damaged file, and a file it cannot read correctly, with the reason and the place. Its tests pass
on Linux. On macOS and Windows they passed on an earlier state of the crate, and
[docs/agents/local-ci.md](docs/agents/local-ci.md) says what is unverified there. The command
does not use the crate yet.

## Standards it will check

| Standard | Edition | Note |
| --- | --- | --- |
| ITU-R BT.1702 | BT.1702-3 (11/2023) | |
| Ofcom Guidance Notes, Section 2, Annex 1 | Issue of 18 July 2017 | |
| WCAG Success Criterion 2.3.1 | One check for WCAG 2.0, 2.1 and 2.2 | The binding text is the same in all three |
| ISO 9241-391 | Provisional | Built from the 2014 draft and secondary sources, because the published 2016 text has not been read |
| Trace Center guidelines | 2024 proposal | A proposal, not a standard |
| NHK/JBA guideline | Revision of 1 April 2020 | |

The input will be any video file FFmpeg can decode, and animated images (GIF, animated WebP,
APNG). The output will be a JSON result and a self-contained HTML report.

## What it is not, for now

psecheck does not fix videos. It does not check live sources such as screen capture, streams or
cameras, and it does not test games or apps. It has no graphical front end. It ignores audio and
does not check still images.

## Build and check

You need [rustup](https://rustup.rs), which installs the Rust version that `rust-toolchain.toml`
names, a C compiler for linking, and libclang, `curl` and `tar` for the FFmpeg libraries. On a
machine without them, use `ci/run` below.

```sh
cargo xtask fetch-ffmpeg   # once: downloads and checks the pinned FFmpeg libraries
cargo build
cargo run -p psecheck-cli -- --version
```

`ci/run` runs every check CI runs, inside a container, and needs only `podman` or `docker`:

```sh
ci/run
```

To run the same checks without a container, install the pinned tools with
[mise](https://mise.jdx.dev) and call the script directly:

```sh
mise trust && mise install
ci/check.sh
```

[docs/agents/local-ci.md](docs/agents/local-ci.md) has the details.

## How the project is run

- [CONTEXT.md](CONTEXT.md) is the glossary.
- [docs/adr/](docs/adr/) holds the decisions and the reasons behind them.
- [docs/README.md](docs/README.md) indexes the decision records, the analysis model, the standards
  digests, the research notes and the trace of the design interview.
- [openspec/](openspec/) holds the specifications and the changes to them.
- [AGENTS.md](AGENTS.md) and [docs/agents/](docs/agents/) are the working rules, for people and
  coding agents alike.

## Licence

Apache-2.0, see [LICENSE](LICENSE) and [NOTICE](NOTICE).
