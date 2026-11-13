# Photosensitive epilepsy video analysis

Analysis of a video against published photosensitive epilepsy standards. The glossary fixes the
words the project uses for what it measures and what it reports.

## Language

**Standard**:
A published photosensitive epilepsy guideline identified by name and version, for example ITU-R
BT.1702-3 or WCAG 2.2 Success Criterion 2.3.1.
_Avoid_: Guideline (unversioned), rules, criteria

**Rule set**:
The limits psecheck checks a video against for one standard, or for the Trace Center 2024
proposal, which is not a standard. Each rule set gives one verdict and keeps the boundaries its
own text states.
_Avoid_: Mode, profile

**Verdict**:
A pass or fail of one video against one standard. A video has one verdict per standard and no
overall verdict.
_Avoid_: Safe, unsafe, risk score, certified

**Provisional verdict**:
A verdict against a standard whose published text the project has not read, built from secondary
sources and drafts. ISO 9241-391:2016 is the only such standard.
_Avoid_: Best-effort result, approximate verdict

**Transition**:
A change in luminance, or to or from saturated red, in one direction that meets a standard's
threshold.
_Avoid_: Flash (for a single change), flicker

**Flash**:
A pair of opposing transitions: an increase followed by a decrease, or a decrease followed by an
increase.
_Avoid_: Flicker, blink, strobe

**Red flash**:
A flash whose transitions go to or from a saturated red and change the colour on the CIE 1976
chromaticity diagram by the amount the rule set names: more than 0.2, or 0.2 or more under the
Trace Center 2024 proposal. It is counted regardless of luminance change.
_Avoid_: Red saturation flash, colour flash

**Saturated red**:
A colour whose red share R/(R+G+B), taken from linear light values, is at least 0.8.
_Avoid_: Pure red, vivid red, deep red

**Regular pattern**:
Light and dark stripes that a viewer can clearly tell apart, in any orientation, straight or
curved, including rows of repeated elements such as dots.
_Avoid_: Spatial pattern, stripes, grating

**Interpretation**:
A named, documented choice of a measurable value where a standard bans something without saying
how to measure it. A verdict lists every interpretation it relied on.
_Avoid_: Assumption, heuristic, default, working value

**Viewing condition**:
The screen size and viewing distance a verdict assumes. A check needs one when it measures flash
area as a part of the viewer's vision, and when it looks for regular patterns.
_Avoid_: Display profile, screen setup

**Reference set**:
The videos with a known expected result that the project tests against and uses to decide
interpretations: synthetic threshold tests, real broadcasts known to have failed, and ordinary
footage known to be harmless.
_Avoid_: Corpus, test data, golden set

**Test definition**:
The data a synthetic test video is rendered from: size, bit depth, colour encoding, frame rate, a
background, layers of masks with a colour per frame, and a lead-in of copies of the first frame.
The Trace Center's published definitions and psecheck's own take this form.
_Avoid_: Test pattern, test script

**Analysis version**:
A counter per standard that goes up whenever a change could alter any verdict against that
standard. A verdict is identified by input file, standard and analysis version.
_Avoid_: Algorithm version, engine version, rules version
