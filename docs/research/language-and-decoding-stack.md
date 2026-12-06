# Language and decoding stack

Gathered on 2026-11-13, during the design interview, before the language question (Q12) and the
FFmpeg question (Q13). A research run compared six ways to build the tool against the project's
needs: decode every common video format with exact timestamps and colour metadata, ship one program
per platform, keep FFmpeg's licence compatible with Apache-2.0, give bit-identical verdicts on every
platform, reach the browser later, and keep dependencies updatable by Renovate. Facts were checked
with the GitHub API (`gh api`), crates.io, PyPI, Maven Central and the projects' own documentation.
Anything marked UNVERIFIED was not read on a primary page.

Decisions that rest on this note: [ADR 0023](../adr/0023-rust-for-the-core.md),
[ADR 0024](../adr/0024-ffmpeg-built-in-behind-a-small-interface.md) and [ADR 0025](../adr/0025-lgpl-obligations-for-the-built-in-ffmpeg.md).

Result: Rust ranked first, using `ffmpeg-next` linked against a decode-only LGPL FFmpeg build. A
decode-only LGPL build handles every codec the tool needs, so the GPL question only comes up if a
GPL component is chosen on purpose.

## Comparison

Columns: 1 decoding route, 2 single binary, 3 FFmpeg licence, 4 determinism, 5 WebAssembly (WASM), 6
CI and Renovate, 7 the alternative of piping from the `ffmpeg` command-line program. Star counts and
versions are as of 2026-11-13.

| Stack | 1 Decode route | 2 Single binary | 3 FFmpeg licence | 4 Determinism | 5 WASM | 6 CI / Renovate | 7 CLI pipe |
|---|---|---|---|---|---|---|---|
| A1 Rust + ffmpeg-next | 2025★, v9.1.0 (2026-11-11), FFmpeg 3.4 to 9.x; all needed fields; one maintainer, "maintenance mode" | `static`/`build` features compile FFmpeg in | LGPL default, `build-license-gpl` opt-in | Strict IEEE, no FMA contraction; std `powf` "non-deterministic" | Good (WebCodecs) | cargo-dist; `cargo` | n/a |
| A2 Rust + ffmpeg CLI | ffmpeg-sidecar 548★, v2.7.0 (2026-10-18) | Tool plus separate ffmpeg executable | No linking at all | as A1 | as A1 | as A1 | Nothing lost |
| B C++ libav*/OpenCV | IRIS: OpenCV+ffmpeg via vcpkg | Static via vcpkg triplets | as A1 | FMA on by default (GCC `fast`, Clang `on`) | ffmpeg.wasm, last release 2025-01 | Renovate has no vcpkg manager | n/a |
| C Go + go-astiav | 750★, v0.43.0 (2026-09-23), FFmpeg n9.0 only | cgo makes cross-builds hard | as A1 | Spec allows fusing across statements | Weak | GoReleaser; cgo needs Pro or goreleaser-cross | Common in Go apps |
| D Python + PyAV | 3332★, v19.0.2 (2026-10-21), FFmpeg 9.x | PyInstaller; wheels 17-34 MB | Wheels bundle x264/x265, so GPL | NumPy SIMD dispatch, UNVERIFIED | Pyodide, no PyAV | cibuildwheel; pep621/uv | Possible |
| E Java/Kotlin + bytedeco | javacv 8352★, 1.5.14 (2026-08-10), FFmpeg 8.1.2, full AVFrame API | jlink/jpackage; GraalVM FFM has no macOS x64 | LGPL default, separate `-gpl` jars | Strongest: strict floating point since JDK 17, `StrictMath` | Weak | JReleaser; gradle/maven | Jaffree, last release 2024 |
| F Zig | allyourcodebase/ffmpeg 329★, FFmpeg 8.1.3, no releases | `zig build`, no system dependencies | as A1 | UNVERIFIED | Good | No Renovate manager; Zig pre-1.0 | n/a |

## Notes per stack

**Licence.** [FFmpeg's legal page](https://ffmpeg.org/legal.html) says FFmpeg is LGPL 2.1 or later,
and turning on any GPL part makes all of it GPL. Its compliance checklist says to build without
`--enable-gpl` and `--enable-nonfree` and to link dynamically.
[LICENSE.md](https://github.com/FFmpeg/FFmpeg/blob/master/LICENSE.md) lists the GPL parts:

- some filters (`tinterlace`, `mcdeint` and `pullup` among them);
- x264, x265 and xvid.

None of the decoders seizurecheck needs is on that list. AV1 software decoding goes through libdav1d
(BSD). `vf_photosensitivity.c`, `bwdif` and `yadif` are LGPL. Statically linking a permissively
licensed tool against LGPL FFmpeg means shipping relinkable object files (a general reading of the
LGPL, UNVERIFIED for this case). Starting a separate ffmpeg executable involves no linking.

**A. Rust.**

- [ffmpeg-next](https://github.com/zmwangx/rust-ffmpeg) exposes `pts`, transfer, primaries, colour
  space, range, `is_interlaced`, `is_top_first` and raw planes. The fallback fork,
  [ffmpeg-the-third](https://github.com/shssoichiro/ffmpeg-the-third) (163★), released 6.0.0 for
  FFmpeg 9.0 on 2026-08-09.
- Two candidates fail the owner's rule that a dependency must have released within the last 12
  months: [rsmpeg](https://github.com/larksuite/rsmpeg) last released on 2025-08-24 and supports
  FFmpeg 6 and 7 only; [rav1d](https://github.com/memorysafety/rav1d) last released on 2025-05-06.
- gstreamer-rs 0.25.4 (2026-09-21) works, but it is a large runtime to ship. No pure-Rust H.264,
  HEVC or ProRes decoder is known (UNVERIFIED).
- Rust does not contract a multiply and an add into one fused instruction (Rust RFC 3514). For
  transfer functions, use the [`libm`](https://crates.io/crates/libm) crate, not std `powf`.
- `std::simd` is nightly-only. Stable SIMD needs a crate: `wide` 1.7.1, `pulp` or `fearless_simd`
  1.2.0.
- [re_video](https://github.com/rerun-io/rerun) (Rerun) uses ffmpeg-sidecar on the desktop and
  WebCodecs in WASM. [Gyroflow](https://github.com/gyroflow/gyroflow) downloads are 79 to 150 MB;
  that they bundle the FFmpeg libraries is UNVERIFIED.

**B. C++.** [IRIS](https://github.com/electronicarts/IRIS) pulls in `opencv[ffmpeg,contrib]` through
vcpkg. Its last release is 1.1.0 from 2024-04-21. OpenCV `VideoCapture` probably hides the colour
metadata and converts to 8-bit BGR (UNVERIFIED), so the tool would have to call libav* directly. FMA
contraction is on by default in [GCC](https://gcc.gnu.org/onlinedocs/gcc/Optimize-Options.html) and
[Clang](https://clang.llvm.org/docs/UsersManual.html), so `-ffp-contract=off` is required.
Renovate's [managers](https://github.com/renovatebot/renovate/tree/main/lib/modules/manager) include
`conan` but not `vcpkg`.

**C. Go.**

- In [go-astiav](https://github.com/asticode/go-astiav), transfer and primaries are on
  `CodecParameters` and `CodecContext` only; `Frame` has range, colour space and the interlace
  flags.
- [GoReleaser](https://github.com/goreleaser/goreleaser/blob/main/www/content/resources/limitations/cgo.md)
  calls cgo cross-compiling "tricky".
- The [Go specification](https://go.dev/ref/spec) lets the compiler fuse operations; only explicit
  conversions prevent it.
- SIMD exists only behind `GOEXPERIMENT=simd`.
- Owncast, PhotoPrism and Navidrome (24.7k★) all start the ffmpeg command-line program.

**D. Python.** [pyav-ffmpeg](https://github.com/PyAV-Org/pyav-ffmpeg) builds with x264 and x265,
which makes the bundled FFmpeg GPL. [PySceneDetect](https://github.com/Breakthrough/PySceneDetect)'s
Windows MSI is 171 MB. NumPy at 4K was estimated to run slower than real time (not measured).

**E. JVM.**

- [JEP 306](https://openjdk.org/jeps/306) made all floating point strict. The [`Math`
  javadoc](https://docs.oracle.com/en/java/javase/25/docs/api/java.base/java/lang/Math.html) says
  only `StrictMath` returns bit-for-bit identical results.
- bytedeco jars per OS: 27 MB (linux-x64), 30 MB (win-x64), 21 MB (macOS-arm64).
- The Vector API is still incubating in JDK 27 (JEP 537).
- jextract has only early-access builds; the latest is from 2025-11-25.
- [GraalVM
  FFM](https://www.graalvm.org/latest/reference-manual/native-image/native-code-interoperability/ffm-api/)
  runs on Linux x64 and arm64, Windows x64 and macOS arm64 only.

**F. Others.** [auto-editor](https://github.com/WyattBlue/auto-editor) (Nim, 5871★) ships single 27
to 46 MB binaries with FFmpeg linked in. It is the closest existing example of the install target
seizurecheck aims for.

**7. The command-line pipe.** The command would be `ffmpeg -i in -vf showinfo -fps_mode passthrough
-pix_fmt yuv420p10le -f nut pipe:`.

- `passthrough` keeps each frame's demuxer timestamp
  ([ffmpeg.texi](https://github.com/FFmpeg/FFmpeg/blob/master/doc/ffmpeg.texi)).
- [showinfo](https://github.com/FFmpeg/FFmpeg/blob/master/libavfilter/vf_showinfo.c) logs per-frame
  `pts_time`, the P/T/B interlace flag, and colour range, primaries, transfer and colour space.
- The raw pixel-format tags cover 10- and 16-bit planar formats
  ([raw_pix_fmt_tags.h](https://github.com/FFmpeg/FFmpeg/blob/master/libavcodec/raw_pix_fmt_tags.h)).
- [ffprobe -show_frames](https://github.com/FFmpeg/FFmpeg/blob/master/doc/ffprobe.xsd) gives the
  same fields.

The costs: the tool parses log text instead of calling a stable API, and 4K 10-bit 4:2:0 at 60 fps
is about 1.5 GB/s through the pipe (arithmetic, not measured). Whether NUT carries the colour tags
is UNVERIFIED.

**Determinism in any stack.**

- Keep the decoded values as integers.
- Use 65,536-entry lookup tables for PQ, HLG and gamma, built from a fixed table.
- Do the colour matrices in fixed point.
- Avoid swscale, or set `-sws_flags bitexact+accurate_rnd`
  ([scaler.texi](https://github.com/FFmpeg/FFmpeg/blob/master/doc/scaler.texi)).
- Check stored result fingerprints on all three operating systems in CI.

**WASM.** [WebCodecs](https://www.w3.org/TR/webcodecs/) has I420P10/P12, PQ, HLG, and the primaries,
transfer, matrix and range fields. Which codecs each browser decodes is UNVERIFIED; no ProRes, DNxHD
or FFV1 support is expected.

## Existing tools and their languages

| Tool | Language |
|---|---|
| EA IRIS | C++ (OpenCV, vcpkg) |
| Apple VideoFlashingReduction | Wolfram, Swift/Metal, MATLAB |
| FFmpeg `photosensitivity` filter | C (LGPL) |
| LeoLezury/Hydrogen (57★) | C++ |
| PEAT_V2 (7★) | C++ |
| tokoroten/iris-pse-detection | Python |

## Ranked shortlist

1. **Rust + ffmpeg-next with a decode-only LGPL FFmpeg.** Keep the analysis core free of FFmpeg so
   it also compiles to WASM. Main risk: one maintainer in maintenance mode. ffmpeg-the-third is the
   fallback.
2. **The same Rust core, starting an LGPL ffmpeg executable (NUT plus showinfo).** It has the
   simplest licensing and builds. Main risk: two executables to ship, log text to parse, and pipe
   throughput at 4K and 60 fps on Windows is untested (UNVERIFIED).
3. **Kotlin or Java + bytedeco FFmpeg, one jlink bundle per OS.** It has the strongest determinism
   and is a language the owner knows. Main risk: bundles of maybe 60 to 100 MB (UNVERIFIED), no
   stable SIMD, and a weak browser path.
