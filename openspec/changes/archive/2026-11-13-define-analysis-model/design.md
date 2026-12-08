# Design

## Context

martinfrancois decided that a gap in a standard is filled by a named interpretation, settled by the
four-step procedure of `docs/adr/0015-four-step-procedure-for-interpretations.md`: a published
source in a fixed order, then measurement on the reference set, then the stricter reading. The
standards digests under `docs/standards/` list the gaps. This change runs step 1 for every gap in
the measurement of flashes and writes down the result. Step 2 needs real footage, which the
reference set does not hold yet.

The only published test material with expected results is the Trace Center's: 346 definitions in
18 sets, read at commit `ef78542aad496827f25064f57aaf13d6a741ba75`. A throwaway Python prototype
rendered every definition in memory and evaluated each candidate reading against the per-set
lists. The prototype stays outside the repository. Its agreement tables are in
`docs/research/trace-test-media.md`.

## Goals / Non-Goals

**Goals:**

- One page from which the analysis can be implemented or audited without another source than the
  standards.
- For every interpretation: the step that decided it, the evidence, and a decision record.
- A list of the tests Trace's media can't provide, for the test generator.
- A shape for `seizurecheck-core` that evaluates six rule sets in one pass and takes a new edition of
  a standard as data plus tests.

**Non-Goals:**

- Code in any crate.
- Requirements in `openspec/specs/`. Each rule set's implementing change writes its own.
- Regular patterns. They get their own page and records.
- Motion, noise and interlace handling. They have no published source and wait for step 2.

## Decisions

The full model is `docs/architecture/analysis-model.md`. The decisions, each with its record:

- **Photometric model per rule set and content type** (ADR 0042). sRGB content is decoded with the
  sRGB function at 200 cd/m2 under every rule set, because Trace's lists for ITU-R, Ofcom and ISO
  agree in 137 of 138 cases that way and in 110 or 105 with a pure power. SDR video follows each
  standard's own table.
- **Transition detection** (ADR 0043). Per pixel, a new extreme that differs by the critical
  difference from a sample at most 66 ms old. The 66 ms are the Trace proposal's number, and
  Trace's broadcast lists expect it too.
- **Counting** (ADR 0044). Consecutive transitions in one direction form a run that counts once,
  at its first member. More than 6 runs in a half-open second on exact timestamps fail. The pacing
  allowances of ITU-R and Ofcom follow from this and need no test of their own.
- **Flash area** (ADR 0045). The pixels that each exceed the count limit, as Harding FPA publishes
  and Trace's interference sets expect.
- **Trace 2024 synchrony gate** (ADR 0046). A transition is admitted when a 416 x 416 window
  around the pixel holds at least 25% of pixels with the same kind and direction within 20 ms.
- **Fast flashes** (ADR 0047). ISO's upper limit of 65 and the Trace proposal's 15 ms become a
  merge interval.
- **Red flashes** (ADR 0048). Red share on linear values in the content's primaries, counted
  apart from luminance.
- **Windows** (ADR 0049). Scaled with the frame, rounded down, tested at every position with an
  integral image.
- **NHK/JBA** (ADR 0050). Percentages as shares of 200 cd/m2, a relaxed tier with three limits,
  scene changes as events on 80% of the frame.
- **Extended-flashing warning** (ADR 0051). Four runs a second over the area limit for 80% of five
  seconds.
- **ITU-R boundary for bright images** (ADR 0052). Guideline 1 as written.
- **Integer arithmetic** (ADR 0053). Luminance in 1/65,536 cd/m2 from pinned lookup tables,
  comparisons by cross-multiplication, exact rational time.
- **Shape of the core** (ADR 0054). One pass, shared detectors, rule sets as data.
- **WCAG fine balanced patterns** (ADR 0055). A block test for the size of 0.1 degree and a
  balance test in a box of 0.2 degree.

## Risks / Trade-offs

- The model agrees with all of Trace's lists only after nine definitions are corrected. The page
  on Trace's media explains each one. If Trace disagrees with a correction, the affected reading
  is reopened.
- Trace's media are all 30 frames per second, sRGB, 8 bit and 1920 x 1080. Other frame rates,
  video transfer functions, HDR, NHK/JBA and every exact boundary rest on the texts and on tests
  seizurecheck must generate.
- Per-pixel detection without motion or noise handling will report transitions on pans and grain.
  The pipeline keeps a named stage for each, and they are settled on real footage.
- The balance limit of the WCAG fine-pattern test and the level of the extended-flashing warning
  have thin sources and are the first candidates for step 2.
