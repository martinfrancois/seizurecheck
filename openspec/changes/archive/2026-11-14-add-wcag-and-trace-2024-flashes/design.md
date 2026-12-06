# Design

## Context

`docs/architecture/analysis-model.md` is the design of the whole analysis. `seizurecheck-core` has
its stages for luminance flashes and red flashes under ITU-R BT.1702-3, Ofcom and ISO 9241-391:
photometry, detection and counting per kind, the flash area on the whole frame, failures. This
change adds the two rule sets that limit flashes to a quarter of a 10 degree field of view,
WCAG 2.3.1 and the Trace Center 2024 proposal. The sections "Synchronised transitions (Trace
2024)", "Windows", "Fast flashes", "Red flashes", "Fine balanced patterns under WCAG" and the
two rule set tables of that page say what to compute. This page says how the code is laid out
and which points that page left open.

## Goals / Non-Goals

**Goals:**

- A verdict for luminance flashes and red flashes on SDR content under WCAG 2.3.1 and under the
  Trace Center 2024 proposal, identical on every platform.
- The viewing condition as an input, with the default and a stated screen, recorded in the
  result.
- Every window position measured exactly.
- The listed verdict on every Trace test video for the two rule sets, apart from the errors in
  the media and lists that `docs/research/trace-test-media.md` describes.
- No change to any result of the three rule sets that exist.

**Non-Goals:**

- NHK/JBA, HDR content, regular patterns, the warning for extended flashing, decoding, the
  command and the report.
- WCAG's contrast rule for bright states. Its guidance has it for HDR content only, which is
  refused.
- Speed. The new stages are measured and reported. Nothing was tuned.

## Decisions

- The two rule sets are data, like the three before: `WCAG_2_3_1` and `TRACE_2024`, each in the
  module of its text with one named constant per threshold. The limit types grow where the texts
  need it: a critical difference can carry a Michelson contrast for bright states, an area limit
  has a comparison (`MoreThan` or `OrMore`) and a region (`WholeFrame` or `Window`), and an
  admission rule is `All`, `FinePattern` or `SynchronyGate`.
- A red flash rule stays what it is: a clause, a chromaticity distance and the note on its
  evidence. WCAG takes "more than 0.2" from note 3 of its definition as WCAG 2.2 words it, the
  Trace proposal "0.2 or more". Everything else comes from the luminance rule of the rule set,
  so a red flash is measured in the same window, goes through the same fine pattern test or
  synchrony gate, and merges at the same interval. The stages for the two kinds are built by one
  function and differ only in the detection they read.
- The two comparisons of the red distance give the same verdict on every video, because no two
  colours are exactly 0.2 apart in the units of the analysis. Both stay in the data, and one
  test moves the limit to a distance two 8-bit colours do have, 12,165 units, where the two rule
  sets differ.
- A rule set has no flag for "proposal". The Trace proposal says so in its `standard` and
  `edition` texts, which every report prints. A flag would be a second place for the same fact.
- The area test follows from the admission rule and is not stored: a rule set with the synchrony
  gate has applied its area limit to every transition it counted, so it fails on any pixel over
  the count. Every other rule set compares the flash area with its limit. Stored apart, the two
  could contradict each other.
- The viewing condition is a public type of its own module, `ViewingCondition::Default` or
  `ViewingCondition::stated(width, height, distance)` in millimetres. `Analyzer::new` takes it
  between the rule sets and the format, as the analysis model has it. A constructor without it
  would hide the viewing condition, which every WCAG verdict depends on. ADR 0070 records the
  geometry of a stated screen and why the input is three whole numbers.
- Window sizes come out of integer arithmetic: a ratio of frame pixels to screen units, taken
  from the axis that fills the screen, times the window in CSS pixels, or times the viewing
  distance and a constant held in units of 10^-12. Products are formed in 128 bits.
- `flash::window` holds the integral image and a cover: the window positions that pass a test,
  as a second integral image over the grid of positions, so that "is this pixel in any window
  that passed" is four reads. Both the synchrony gate and the fine pattern test use it. One set
  of these buffers serves every stage in turn.
- `flash::admission` holds the two admission rules. An admission rule sits between detection and
  counting, so a counting stage is shared only between rule sets whose admission rules are equal
  in pixels of the frame.
- The synchrony gate decides a frame when a frame more than 20 ms later has arrived, or when the
  video ends. Until then it holds the frame's transitions and what counting needs to know about
  the frame, so a failure keeps the position and time of its own frames.
- Where the whole flash area is within a window's limit, no window is searched. Where the pixels
  in step are fewer than the gate's limit, no window is searched either.
- A window larger than the frame is clipped to the frame for the search, and the limit stays a
  share of the whole window. This is what ADR 0049 says for a stated viewing condition. The code
  does the same for a default window on a frame narrower or lower than it, such as a strip of
  100 by 1080 pixels: the frame then covers that much less of the viewer's 10 degrees.
- A format of 2^32 pixels or more is refused when a selected rule set measures windows, before
  any stage reserves memory. The integral images count in 32 bits, as the analysis model says.
- A failure of a rule set with a window reports the most pixels one window holds as its area,
  the whole window as its region, and the first such window in row order. Under the Trace
  proposal the area is every pixel over the count and no window is named, because the flash area
  was never compared with the limit. `RuleSetResult` holds the window size per rule set, so a
  report can say what the verdict assumed.
- A transition is dated at the frames in which its pixel changes, see ADR 0071. The detector
  reported a step again at every later frame from which the old level was still inside the
  66 ms. Counting never saw the difference. The synchrony gate did: areas 33 ms apart added up at
  60 frames per second and stayed apart at 30. The rule is in the detector, not in the admission
  rules, because only the detector holds the frame before. The red detector compares the code
  values of the two frames, which it keeps anyway, because a red and a far colour can be equally
  bright.
- Interpretations gain three conditions: under the default viewing condition, under a stated
  one, and when the fine pattern test dropped a transition. The Trace proposal lists no
  interpretation for SDR video, because its text names the BT.1886 display.
- `RULE_SETS` lists the five rule sets in the order of the README table. Tests that are about the
  whole frame select the three rule sets that measure it.
- The Trace test analyses each of the 334 videos of 17 sets against the rule sets its set
  applies to, for both kinds of flash. The one list of expectations that are not met has 11
  entries for 9 videos: one video of `broadcast_30fps_inf02` under each of the three broadcast
  rule sets, four videos of the WCAG sets and four of the Trace sets. Each is an error in the
  media or the list that `docs/research/trace-test-media.md` describes, and the agreement per
  set equals the table of that page.
- The result digest of a rule set covers the videos of the sets that apply to it. A window is
  part of the text only where there is one, so the three pinned digests stay as they are.

## Risks / Trade-offs

- The default viewing condition is strict: under WCAG a flash on 1.05% of a 1920 by 1080 frame
  can fail. ADR 0021 accepted that, and a report must say which viewing condition a verdict
  assumed.
- Memory is 293 bytes per pixel for sRGB content under the five rule sets and 370 for SDR video:
  608 MB and 767 MB for 1920 by 1080, against 151 and 226 bytes for the three rule sets of
  before. Eight tenths are the run rings, 29 bytes per counting stage, and every rule set but
  Ofcom, which counts with ITU-R, has a counting stage per kind of flash. Allocating the rings
  of a kind at its first transition would bring a video without red flashes back to about half.
  It was not built.
- One thread analysed a 1920 by 1080 frame of sRGB content under the five rule sets in 27 ms
  when nothing changes, 129 ms when the whole frame flashes between black and white, 279 ms
  between black and red and 302 ms on noise. The machine ran other work: ITU-R, Ofcom and ISO
  together took 15, 56, 128 and 126 ms in the same run, about twice their figures in ADR 0067,
  so the five rule sets take 1.8 to 2.4 times as long as those three. On noise every pixel goes
  through the fine pattern test and the gate at every frame. Restricting both to the bounding
  box of a frame's transitions would help most content and was not built or measured.
- The balance limit of the fine pattern test has no published source (ADR 0055). A WCAG verdict
  that relied on it says so.
- The test run of the crate analyses 334 Trace videos and many full-size frames of its own and
  takes about 170 s on a machine that ran other work.
