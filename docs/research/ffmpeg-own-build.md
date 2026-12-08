# Needing no FFmpeg build of our own

Research for [issue 528](https://github.com/martinfrancois/seizurecheck/issues/528): what it takes
for seizurecheck to link FFmpeg without building it in
[ffmpeg-decode-static](https://github.com/martinfrancois/ffmpeg-decode-static), the helper
repository, and then to retire that repository. Gathered on 2026-12-07 from FFmpeg 9.0.3, FFmpeg's
master at 8f9c584491dd, FFmpeg's web pages and mailing list archives, the helper at a2219d6, and
the publishers of FFmpeg builds listed below. Each statement is marked as checked (read or
measured, with its source) or as a judgement. Nobody at FFmpeg was contacted.

## Result

| Way | Reachable | What it takes |
| --- | --- | --- |
| The helper builds unchanged FFmpeg, with no patches | Yes | Each of the six problems the patches solve goes to FFmpeg first. Where FFmpeg declines, a fallback needs no patch: configure switches for problem 6, FFmpeg's exported quantisers for problem 3, frame dropping in seizurecheck for part of problem 5, and one reader of the MPEG-1/2 macroblock layer in Rust for the rest |
| The helper goes completely | Not today | None of the publishers found offers static LGPL FFmpeg libraries for musl Linux, MSVC Windows with the static C runtime and macOS, pinned, with source, and without GPL code on ARM ([publishers](#who-publishes-ffmpeg-builds)) |
| Shared libraries beside the program, or the user's `ffmpeg` | Not recommended | Both reopen martinfrancois's choice of 2026-12-07 to keep FFmpeg inside the one program ([ADR 0025](../adr/0025-lgpl-obligations-for-the-built-in-ffmpeg.md)), and neither retires the helper cleanly: no shared LGPL build found covers musl Linux and macOS together, and the user's `ffmpeg` gives up identical verdicts and strict refusal (judgement) |

The realistic end state (judgement): the helper builds unchanged FFmpeg with its configure flags,
and seizurecheck carries in its own code whatever FFmpeg declined. That removes the patches, the
patch archive and the patch tests. The version bumps, releases, checksums and licence notices
stay; [ADR 0330](../adr/0330-an-ffmpeg-point-release-with-a-memory-fix-skips-the-wait-and-renovate-opens-it-at-once.md)
already turned them into Renovate pull requests with a manual check.

## The six problems

The helper applies six patches to FFmpeg 9.0.3. Each has an issue that tracks its way upstream.

| Problem | Issue | What unpatched FFmpeg 9.0.3 gives (checked in the source) | Deciding test in `crates/seizurecheck-decode/tests/decode/` |
| --- | --- | --- | --- |
| 1 Invalid MPEG motion codes | [376](https://github.com/martinfrancois/seizurecheck/issues/376) | `mpeg_decode_motion` returns `0xffff` and its ten callers use it; no log, flag or error | `motion_codes.rs` |
| 2 Coefficient arithmetic: (a) forbidden escape forms, (b) saturation, (c) simple-IDCT sums that overflow | [377](https://github.com/martinfrancois/seizurecheck/issues/377) | Coefficients are narrowed to 16 bits when stored, so no caller sees the wide value; `debug=dct_coeff` prints only six blocks per macroblock, after narrowing | `coefficients.rs`, plus `every_fixture_decodes_to_its_pinned_digest` on x86_64 and aarch64 for (c) |
| 3 Zero macroblock quantiser | [378](https://github.com/martinfrancois/seizurecheck/issues/378) | No check in the three macroblock paths; the slice header is checked. `export_side_data=venc_params` exports the quantiser of every macroblock | `quantisers.rs` |
| 4 Forbidden macroblock syntax (five cases) | [379](https://github.com/martinfrancois/seizurecheck/issues/379) | No log or flag for any of the five; exported motion vectors carry no prediction type | `macroblock_syntax.rs` |
| 5 Field pictures under `explode`: (1) whole fields decode and damaged ones are refused, (2) a P field that reads a made-up or earlier frame is refused, (3) open-group B pictures after a made-up reference are left out | [380](https://github.com/martinfrancois/seizurecheck/issues/380) | Error concealment does not run for field pictures, so no flag or log reports missing macroblocks there; with `explode` every whole field pair is refused | `field_pictures.rs` |
| 6 GPL code in LGPL builds for AArch64 | [499](https://github.com/martinfrancois/seizurecheck/issues/499) | Three files under `libavcodec/aarch64/` and `libavutil/aarch64/` carry the GPL and build without `--enable-gpl`; `LICENSE.md` does not list them | the helper's notices check and the `nm`/`ar t` check of its ADR 0012 |

### Upstream state on 2026-12-07 (checked)

- 1, 3, 4: nothing found on master, in open pull requests or in the list archives read. Pull
  request 26631 (skipped B macroblocks with MPEG-1 full-pel vectors) is near 4 but covers none of
  its five cases.
- 2: pull request 26333 is open. It saturates coefficients in every MPEG-1/2 mode, which gives
  part (b). It clips the forbidden escape forms like any value instead of refusing them (a), and
  does not touch the IDCT overflow (c).
- 5: pull request 26123 covers part (1) but, run on 15 damaged streams made for the drafts, still
  lets 3 of them through on one thread and 6 with slice threads; its author has not answered the
  review since 2026-11-29. Parts (2) and (3): nothing; a patch for (3) sent to ffmpeg-devel on
  2025-02-15 never got a reply.
- 6: nothing found upstream; FFmpeg's `LICENSE.md` does not list the three files among its GPL
  parts.

## FFmpeg's rules for contributions

Read on 2026-12-07 (checked). trac.ffmpeg.org and lists.ffmpeg.org refuse automated readers, so the
list was read through its pipermail archive up to August 2025 and the mail-archive.com mirror up to
2026-12-05. A vote or report posted only there could be missing.

- Pull requests go to code.ffmpeg.org (Forgejo) or by `git send-email` to ffmpeg-devel. GitHub
  pull requests are ignored. Forgejo runs FATE and needs one approval.
- Commit message `area: short description`, then what and why; `tools/check_commit_msg.sh` enforces
  the form. One logical change per patch.
- A bug fix needs an analysis of the bug and a sample that reproduces it; a FATE test of the usual
  form where possible, not a test program of its own (a reviewer refused one on pull request
  26123).
- "Give us a few days to react", then a reminder by email.
- No written procedure for a licence defect inside FFmpeg's own tree.
- AI help: the one written ban is on the security page, "LLM-generated patches are not accepted",
  in the list of what a security report must contain. The developer docs offer an LLM reviewer of
  FFmpeg's own. Of 3,249 commits on master from 2026-09-01 to 2026-12-07, 454 carry an `Assisted-by:` or
  `Co-authored-by:` trailer that names an AI tool. RFCs on a policy in July 2025 and November 2026
  ended without a vote. So an ordinary pull request with an `Assisted-by:` trailer, from a person
  who has read every line and answers review, breaks no written rule (judgement).

## Ways around each requirement for an outside build

[ADR 0024](../adr/0024-ffmpeg-built-in-behind-a-small-interface.md) and
[ADR 0025](../adr/0025-lgpl-obligations-for-the-built-in-ffmpeg.md) ask for four things of the
FFmpeg that seizurecheck links. The five release programs need it as static libraries for musl
Linux (x86_64, aarch64), macOS (x86_64, aarch64) and MSVC Windows with `/MT` (x86_64).

| Requirement | Needed? | Way around it |
| --- | --- | --- |
| Static, inside the program | Yes, martinfrancois chose it on 2026-12-07 ([issue 401](https://github.com/martinfrancois/seizurecheck/issues/401)) | Shared libraries beside the program, the system's FFmpeg, or the user's `ffmpeg` through a pipe. Shared libraries keep identical verdicts only for the files as shipped, since a user can swap them. The system's FFmpeg and the user's `ffmpeg` differ by machine, so verdicts can too; the user's `ffmpeg` also loses the patches and the frame flags and side data that [ADR 0080](../adr/0080-an-error-in-ffmpegs-log-ends-the-decoding.md) reads. Not recommended |
| LGPL only | Yes, the code is Apache-2.0 ([ADR 0020](../adr/0020-apache-2-0-licence.md)) | Without patch 6, FFmpeg 9.0.3 configured with `--disable-armv8 --disable-arm-crc --disable-pmull --disable-eor3 --disable-decoder=ac3,ac3_fixed,eac3` reports LGPL 2.1 or later, and its AArch64 `libavutil.a` holds only the C CRC object (measured with zig cc in an Alpine container). All four CPU switches are needed: `--disable-armv8` alone leaves `HAVE_ARM_CRC` on, so the CRC header still calls the assembly and the link fails; the other three alone leave an empty object assembled from the GPL file. Costs: no AC-3 audio decoder (seizurecheck decodes no audio, but probing a file with AC-3 sound has to be measured), slower CRC-32 and two speed-only VP9 and prefetch functions on AArch64 |
| Pinned, with checksums and the matching source | Yes ([ADR 0030](../adr/0030-ffmpeg-helper-repo-and-platform-verification.md), [ADR 0341](../adr/0341-a-release-links-the-ffmpeg-source-on-the-release-page-of-its-build.md), LGPL 2.1 section 6) | An outside source that keeps old releases could be pinned by address and digest, with the source mirrored on seizurecheck's release page |
| Decoders only | Weakest of the four: only the helper's ADR 0001 asks for it | A full build adds encoders, muxers, filters and protocols. The linker drops what is never reached, but external decoders such as libvpx are reachable and can change which decoder FFmpeg picks, and so a verdict. Protocols reachable from inside a file can be shut with `protocol_whitelist=file,pipe`. To be measured before any switch |

An LGPL build of FFmpeg 9.0.3 for AArch64 that keeps the AC-3 decoder and the default CPU features
holds the three GPL files of problem 6 (checked in `configure` and the AArch64 makefiles). None of
the publishers that show their configure flags turns AC-3 off. So problem 6 fixed upstream is a
precondition for using anyone else's ARM build (judgement).

## Who publishes FFmpeg builds

Checked on 2026-12-07. FFmpeg 9.1 was tagged on 2026-11-20 and 9.0.3 on 2026-11-28, so most
publishers moved from 9.0.2 to 9.1 and almost none has 9.0.3.

| Source | Static libraries | Licence | What is missing for seizurecheck |
| --- | --- | --- | --- |
| BtbN FFmpeg-Builds | No, programs or shared | LGPL variant | glibc and MinGW only, no macOS, built from branch heads, AC-3 on ARM |
| conda-forge | No | LGPL variant | glibc, `/MD` on Windows, no 9.0.3, AC-3 on ARM |
| vcpkg port | Yes, by triplet | LGPL 2.1+ by default | A recipe, not a download: it still builds in our CI; no 9.0.3; no decoder-only switch; AC-3 on ARM |
| ffmpeg-sys-next and ffmpeg-sys-the-third, feature `build` | Yes, built locally | LGPL 2.1+ | Built in our CI; no checksum on the source |
| goffmpeg-libs | No, shared | LGPL 2.1+ | Not static, patched master |
| ffmpeg-msvc-prebuilt | No, programs only | LGPL and GPL | Windows only |
| gyan.dev, evermeet.cx, martin-riedl.de, johnvansickle.com, yt-dlp builds, Homebrew, MSYS2, Alpine, Debian | Mostly not | GPL (for martin-riedl.de a judgement) | GPL, and each covers one or two platforms |
| ffmpeg-sidecar | No | GPL | Downloads programs at run time |

Of the sources found, none publishes static LGPL libraries for musl Linux, and every prebuilt
static Windows library is MinGW, not MSVC with `/MT`. The vcpkg port comes closest (judgement), and
it and BtbN's builds are worth watching.

## Doing the patches' checks in seizurecheck's own code

Read from the patch text and the unpatched source. Sizes are judgements.

| Patch part | In seizurecheck's code | Way |
| --- | --- | --- |
| 3 zero quantiser | Yes | Read `AV_FRAME_DATA_VIDEO_ENC_PARAMS` with `export_side_data=venc_params`; a 0 can only come from a macroblock, since FFmpeg refuses 0 in a slice header. About 50 lines. Skipped macroblocks and field pictures, which share one table, are not measured yet |
| 5 (3) open-group B pictures after a made-up reference | Yes | Drop the frames from the structure the parser already reads ([ADR 0307](../adr/0307-a-frame-coded-as-two-field-pictures-is-read-when-one-packet-holds-both.md)). About 100 lines |
| 6 GPL on ARM | Not code | The configure switches above |
| 1, 2 (a, b, c), 4 (all five), 5 (1, 2) | Yes, with one shared reader of the macroblock layer | Macroblocks have no byte alignment and no length, so finding one means decoding every code before it. For 5 (1), field pictures are then decoded without `explode`, which today refuses every whole field pair. The parser in `mpeg_video.rs` stops at each slice ([ADR 0186](../adr/0186-mpeg-video-gets-a-verdict-only-inside-a-set-seizurecheck-reads-itself.md)). A Rust reader without pixel reconstruction: about 2,500 to 4,000 lines with tables and tests, from about 1,700 lines of FFmpeg's C. Part 2 (c) has to repeat FFmpeg's own inverse quantisation and IDCT checks, so it ties the reader to FFmpeg's internals |

A search of crates.io and GitHub found no maintained Rust crate that reads the MPEG-1/2 macroblock
layer: none of the four found is a maintained library with 100 or more stars and a release in the last
year, and a full decoder among them would be a second decoder whose pictures nobody compares with
FFmpeg's.

The risk of a reader is a disagreement with FFmpeg about a valid stream, which refuses a file
nobody should refuse. The test for it already has its oracle, the patched build: run both over the
fixtures, FFmpeg's MPEG samples, the real footage and damaged copies made the way
[ADR 0202](../adr/0202-av1-is-decoded-in-strict-mode-and-other-codecs-can-hide-damage.md) made 40 per clip, and
require the same accept or refuse decision. A patch goes only after that agrees everywhere and the
analysis is not measurably slower (ADR 0186).

## Open points

- Whether the configure route of problem 6 keeps every verdict: the configure output and
  `libavutil.a` were checked, the full build and the fixtures on five targets were not.
- Whether `venc_params` gives a 0 for every zero-quantiser stream, above all field pictures and
  skipped macroblocks.
- How fast a Rust macroblock reader would be.
- How much of the helper's policy FFmpeg will want: only its answers can tell.
- A vote on AI contributions, or a report, posted only on lists.ffmpeg.org or trac could be missing
  from this reading.

## Plan

By the goals martinfrancois set in issue 528: least maintenance; genuine bugs fixed in FFmpeg, in
the form that saves its maintainers the most time; a way in seizurecheck's own code only where
FFmpeg declines; keep a build only where nothing else works.

### How an upstream answer is judged

FFmpeg has taken a problem when a release fixes it in any form that passes the deciding test
above, run against unpatched FFmpeg with that fix. Our diff does not matter.

| Answer | What follows |
| --- | --- |
| Our fix or another one merged | The patch goes when seizurecheck pins an FFmpeg release that has it |
| A fix under way that would pass | Offer our sample and test in that thread; send only what it misses |
| Accepted as a bug, not fixed | Offer our patch; keep it meanwhile |
| Declined: not wanted, not supported, or not a bug | One factual reply if they misread the case, then the fallback starts |
| No answer | One reminder after two weeks without a reply from a person (a bot review does not count), stalled six weeks later; stalled starts the fallback, and the offer stays open (the times are a judgement) |

### Contributions, in the recommended order

Drafts are ready for items 1 to 8; the pull requests among them carry a FATE test that fails on
master and passes with the fix, and a sample of a few kilobytes. Whether and when to send each is martinfrancois's decision; each goes
after the one before has a first answer from a person, or after about a week.

| Order | Problem | Route | Why this route |
| --- | --- | --- | --- |
| 1 | 5 (1) whole field pictures | Comment on pull request 26123 with results on 15 damaged streams. If 26123 stalls, send our own patch for it as a pull request | FFmpeg is already fixing it and its reviewer asked for damaged samples |
| 2 | 2 (b) saturation, and the MPEG-1 intra DC above 255 that patch 2 also refuses | Comment on pull request 26333 with three small streams, optional; the DC point is not drafted yet and goes into the same comment | Already being fixed; a ready test case for its reviewers |
| 3 | 1 motion codes | Pull request: an invalid motion code returns an error | One clear fix, nothing upstream |
| 4 | 6 GPL on ARM | Pull request: build the three files only with `--enable-gpl`, naming relicensing as the better fix | Only FFmpeg can fix it for every LGPL ARM build |
| 5 | 2 (c) IDCT overflow | Issue with three legal streams, patch offered | The fix is a design choice maintainers disagree on (pull request 22447) |
| 6 | 3 zero quantiser | Pull request: the slice header's check in the three macroblock paths | Copies a check FFmpeg already has |
| 7 | 5 (3) open-group B pictures | Pull request: the unanswered patch of 2025-02-15 with its author kept, plus a FATE test | The fix exists and lacked only a test and a review |
| 8 | 4 macroblock syntax and 2 (a) forbidden escapes | Pull request, one commit per check | Conflicts with 26333; send after it merges or closes, or on 2027-01-31 with a note |
| 9 | 5 (2) P field prediction | Pull request, not drafted | Its code depends on 26123 |

Upstream, the checks are gated on `err_detect` `bitstream` or `compliant`, as FFmpeg's other
standard checks are, not on `explode`, and they drop the helper's VCR2 exception. seizurecheck sets
`compliant` and `explode` for MPEG video and clears `bitstream`, so a check gated on `compliant`
still fires and the deciding tests should still pass; the test run settles it.

### Fallbacks, cheapest first, each started only by a decline or a stall

1. Problem 6: the configure switches. Switch when every fixture keeps its digest and exit code on
   all five release targets and the fixtures with AC-3 sound keep their verdicts; record the PNG
   and FFV1 decode time on aarch64.
2. Problem 5 (3): drop the frames in seizurecheck. Switch when `field_pictures.rs` passes with the
   patch removed.
3. Problem 3: the `venc_params` check. Switch when `quantisers.rs` passes with the patch removed and
   no other fixture changes.
4. Problems 1, 2, 4, 5 (1) and 5 (2): the shared macroblock reader, built when the first of them is
   declined or stalled, and each patch removed only after the differential test.

Each removed patch: drop it from the helper's series, release the helper, pin it with the three
tests of [ADR 0321](../adr/0321-a-release-of-the-own-ffmpeg-build-skips-the-wait-when-the-pinning-pull-request-tests-it.md).

### When the helper can go

Not before the first release ([issue 43](https://github.com/martinfrancois/seizurecheck/issues/43)).
While no outside source fits, the helper stays as a build of unchanged FFmpeg. When one fits, a
decision record narrows [ADR 0030](../adr/0030-ffmpeg-helper-repo-and-platform-verification.md),
`crates/seizurecheck-decode/ffmpeg-pin.toml` moves to that source, and the helper is archived
read-only, so the release pages that earlier releases link for the FFmpeg source stay reachable
([ADR 0341](../adr/0341-a-release-links-the-ffmpeg-source-on-the-release-page-of-its-build.md)).
