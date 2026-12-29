# Photosensitive epilepsy video analysis

Analysis of a video against published photosensitive epilepsy standards. The glossary fixes the
words the project uses for what it measures and what it reports.

## Language

**Source picture**:
One stored picture delivered by the decoder before a presentation model separates its fields.

**Presentation sample**:
One full-height picture measured at an exact time under a named presentation model. It identifies
the source picture and either its top field, bottom field or whole picture.

**Spatial-bob-repeat**:
A presentation assumption that reconstructs each field by repeating rows from that field. It
describes the pictures being measured, not the display used by an unknown player.

**Frames and fields**:
The two measurements of an interlaced file that spatial-bob-repeat admits. The frames are the
source pictures as decoded, both fields woven into one picture; the fields are the presentation
samples. A rule set fails when either fails, and each failure names the measurement that found
it.
_Avoid_: Presentation, for the measurement a user sees; stored pictures, in user-facing text

**Standard**:
A published photosensitive epilepsy guideline identified by name and version, for example ITU-R
BT.1702-3 or WCAG 2.2 Success Criterion 2.3.1.
_Avoid_: Guideline (unversioned), rules, criteria

**Rule set**:
The limits seizurecheck checks a video against for one standard, or for the Trace Center 2024
proposal, which is not a standard. Each rule set gives one verdict and keeps the boundaries its
own text states. Each has an identifier, such as `itu-r-bt1702-3`, that `--rule-set` and the
reports use. It names one edition and never moves to another: a new edition is a new rule set with
an identifier of its own (ADR 0731).
_Avoid_: Mode, profile

**Verdict**:
A pass or fail of one video against one standard. A video has one verdict per standard and no
overall verdict.
_Avoid_: Safe, unsafe, risk score, certified

**No verdict**:
The outcome of a run that could not analyse every frame of the file or could not finish what was
asked. The command either refuses the file or the run is unfinished, and it leaves no report.
_Avoid_: Unknown verdict, inconclusive, error verdict

**Refused file**:
A file that gets no verdict because of what is in it, such as a damaged file, a video whose layout is
not read or a still image. Checking it again changes nothing. The command exits with code 2.
_Avoid_: Rejected file, which reads like a fail; invalid file

**Unfinished run**:
A run that gives no verdict for a reason outside the file's content, such as a mistake in the
arguments, a missing file, too little memory or a report that can't be written. It says nothing
about the file. The command exits with code 3.
_Avoid_: Failed run, which reads like a fail; crash

**Flash that moves**:
Flashing on an object that moves across the picture, so that no single pixel need see enough of it to fail. seizurecheck
counts it over the whole frame: each change must overlap the one before by more than half, in place or where the object has
moved to (ADR 0465). Changes of luminance and changes to and from a saturated red are counted apart (ADR 0601). A failure
for it says that it breaks the limit of flashes that move.
_Avoid_: Motion, which counts as flashing in the count per pixel; moving picture

**Not checked**:
Said of a kind of flashing that seizurecheck does not look for yet, such as some flashes on an object
that moves across the picture. Every report names what is not checked in the video as not covered. It is one group
of the cases a pass does not cover, which `docs/what-a-pass-does-not-cover.md` lists in full.
_Avoid_: Unsupported, out of scope, the whole list of what a pass leaves out

**Not covered**:
Said of what a pass says nothing about: a kind of flashing that is not checked, or a part of the video that was not
analysed, such as a start that was left out. The JSON report lists what is not covered in the file in
`not_covered`, each entry with an id that keeps its meaning.
_Avoid_: Gap, blind spot, skipped

**Not read**:
Said of a video seizurecheck cannot read correctly because of its layout or reconstruction arithmetic.
Examples include an MPEG-2 stream that stores each field picture in a packet of its own, a
stream whose headers describe the colours in ways seizurecheck cannot measure together, or a file whose container states
other colours than its stream. The file may be well
formed, but nothing shows that the decoder gives the pictures, with their colour description,
that another decoder shows, so there is no verdict. For MPEG-1 and
MPEG-2 video the layouts that are read form a stated set.
_Avoid_: Damaged or corrupt, for a file that may be well formed

**Transition**:
A change in luminance, or to or from saturated red, in one direction at one pixel, that reaches a
rule set's critical difference. Every rule set but the Trace Center 2024 proposal follows
adjacent luminance extrema. Their red tests also count synchronized excursions along one
linear-light RGB axis, and synchronized changes between turning points of the red share.
Sampled comparisons, the proposal's luminance transitions and NHK/JBA scene changes require the
difference within 66 ms of the first changed frame. An NHK/JBA inversion can take longer. ITU-R,
Ofcom, ISO and NHK/JBA count luminance transitions within 66 ms as well, apart, and a frame fails
when either count breaks the limit.
_Avoid_: Flash (for a single change), flicker

**Reading with breaks** and **unbroken reading**:
The two ways the red changes between turning points of the red share are counted, each apart. A
reversal of the share that is no red transition can start a pixel's sequence of transitions again in
the reading with breaks. In the unbroken reading it changes nothing.

**Critical difference**:
The least change between a darker and a brighter state that a rule set counts as a transition, for
example 20 cd/m2 with the darker state below 160 cd/m2. A rule set has one in its numbers for SDR
content and one in its numbers for HDR content.
_Avoid_: Delta, step size

**Numbers for SDR content, numbers for HDR content**:
A rule set's two sets of the limits that depend on the content: the critical difference, and the
strength limits of a relaxed tier and of scene changes. SDR content gets the numbers for SDR
content and HDR content those for HDR content, except under the NHK/JBA guideline: HDR content
whose pixels all stay at or below 200 cd/m2 in every frame analysed gets the numbers for SDR
content.
_Avoid_: HDR mode, SDR limits

**Run**:
One or more consecutive transitions of one pixel in the same direction, each less than one second
after the one before. A run counts as one transition, at the time of its first member.
_Avoid_: Streak, group

**Counting window**:
The second that ends at a frame, open at its start: a run counts at time `t` when its first
member is later than `t - 1 s` and no later than `t`. A pixel exceeds a rule set's count when more
runs count than the rule set allows. A transition continues a run only while the pixel's last
transition is inside the counting window that ends at the new transition, so a direction expires
after one second.
_Avoid_: Sliding window, lookback (the time within which a transition reaches the critical
difference), Window (a rectangle of the frame)

**Reported transition count**:
The largest run count supported by enough pixels in the rule set's required area or viewing
window, at each reported frame. For per-transition area admission, the transitions have already
passed admission. A count that can be higher than seizurecheck found is marked as a lower bound.
Counts alone do not replace the tier, strength, duration or pacing rules that decide a verdict.

**Flash**:
A pair of opposing transitions: an increase followed by a decrease, or a decrease followed by an
increase.
_Avoid_: Flicker, blink, strobe

**Flash area**:
The pixels that each saw more transitions in the last second than a rule set allows. A rule set
fails when the flash area is larger than its area limit, in the whole frame or in a window.
For its sampled count, WCAG tests the whole counting second and the lookback of its admitted sampled transitions.
It excludes the area if those pictures split into two successive intervals whose changing pixels
each fit in a rectangle at or below the limit. A luminance transition measured from an earlier
extreme keeps the per-pixel area for its counting second. The Trace Center 2024 proposal applies its area limit to each
transition and fails when any pixel then exceeds the count.
_Avoid_: Flash region, flashing zone

**Balanced transition**:
A transition of a pixel of the flash area, in a box of the frame where the rising and the falling
transitions of the flash area differ by a quarter of their number or less at that frame. A box is
128 pixels a side at 1920 by 1080 and scales with the frame. Motion makes balanced transitions,
and so do areas that flash in opposite directions, lights that are lit in turn and noise. A report
says how many of the transitions of a failure for luminance flashes are balanced. No verdict
depends on it.
_Avoid_: Motion share, motion score, motion transition

**False alarm**:
A failure for luminance flashes in whose time span nothing flashes, because motion alone made the
transitions seizurecheck counted. seizurecheck cannot tell which failures are false alarms, so a report
says only that a failure may be one, and only where the failure names the interpretation
`motion-counts-as-flashing`. The verdict stays a fail.
_Avoid_: Motion failure

**Red flash**:
A flash whose transitions go to or from a saturated red and change the colour on the CIE 1976
chromaticity diagram by the amount the rule set names: more than 0.2, or 0.2 or more under the
Trace Center 2024 proposal. Black has no place on the diagram, and a change between a saturated
red and black counts too. A red flash is counted regardless of luminance change.
_Avoid_: Red saturation flash, colour flash

**Saturated red**:
A colour whose red share R/(R+G+B), taken from linear light values, is at least 0.8 under a red
test.
_Avoid_: Pure red, vivid red, deep red

**Red test**:
The primaries a red share is read in: the content's own, or BT.709 primaries for the same light.
Content in BT.709 primaries and in 525-line primaries has the first alone. The red rule is read
under each red test apart, so a red transition has one colour that passes a test and one that
fails the same test.
_Avoid_: Red check, red region test

**Scene change**:
A frame in which at least 80% of the pixels have a transition stronger than the NHK/JBA limit for
scene changes. Only the NHK/JBA rule set counts scene changes. A scene change has a direction
when at least 80% of the pixels go that way.
_Avoid_: Shot change

**Inversion**:
A scene change without a direction: parts of the picture brighten while others darken, and
neither part alone is 80% of the pixels. An inversion counts every time, where scene changes in
one direction less than a second apart count once. A change that takes longer than a scene change
may is an inversion too when at least 80% of the pixels go the other way than in the change of the
picture before it.

**Relaxed tier**:
The limits of rule 1 (3) of the NHK/JBA guideline for luminance flashes. Where more than a
quarter of the frame has more than 3 flashes within one second, the tier applies unless a
pixel in the luminance flash area has a red transition in that second. In that case the
three-flash limit applies and that use of the tier draws no warning. A red transition outside
the area leaves the tier unchanged. A flash that moves is refused the tier by a red transition in
that second in a cell where the flash is, of 8 by 8 pixels or fewer in a small frame. That can be a red
pixel just beside it (ADR 0600).
The tier allows up to 5 flashes within one second, changes of 40 cd/m2 or less and a duration
of 2 seconds or less. For HDR content with a darker state of 160 cd/m2 or more, a quarter of
the darker state takes the place of the 40 cd/m2.
Flashing that stays within the limits only under the relaxed tier draws a warning, also when other
flashing fails the video. Red flashes have no relaxed tier.
_Avoid_: Second tier, soft limit, tolerance

**Strength**:
How large a luminance change is, in cd/m2. The strength of a transition is the difference between
the newest luminance and the earlier luminance it is measured against. The strength of a run is
the largest difference between the luminance before its first member and the luminance at any of
its members. The relaxed tier and the scene-change rule of the NHK/JBA guideline compare it with
their own limit, which is higher than the critical difference.
_Avoid_: Amplitude, magnitude, depth

**Extended flashing**:
Frames near the limit that fill at least 80% of a five-second span. The standards
speak of flashing that lasts more than five seconds and set no limit. It draws a warning and never
changes a verdict.
_Avoid_: Prolonged flashing, long flash

**Near the limit**:
A frame is near the limit of a rule set with extended flashing, for luminance flashes or apart from
them for red flashes, when its pixels with four or more runs of that kind in the last second cover
more than the rule set's area limit, or its pixels over the count limit cover more than 1.5% of the
frame. Four runs are two flashes a second. The time near the limit decides the extended-flashing
warning.
_Avoid_: Close to failing, borderline

**Lit area**:
The pixels of a frame that turned up last less those that turned down last, each by the critical
difference from its turning point before, counted since the first frame. Movement leaves it as it
is, because an object lights as many pixels as it leaves. A flash changes it.
_Avoid_: Brightness, bright area

**Swing**:
A rise or a fall of the lit area by more than an area limit, up and down in turn. More swings in a
second than the transition limit draw the warning for a possible flash on a moving object.
_Avoid_: Transition, which is a change of one pixel

**Possible flash on a moving object**:
A stretch of frames whose lit area has more swings in a second than the transition limit, while the
pixels that see as many transitions themselves are within the area limit. It is an object that
flashes while it moves, or lights in different places that flash in turn. seizurecheck can't judge
which, so it draws a warning and never changes a verdict. Where the count of a flash that moves finds
it, the rule set fails and the warning is left out.
_Avoid_: Moving flash as the name of a finding, motion flash

**Regular pattern**:
Light and dark stripes that a viewer can clearly tell apart, in any orientation, straight or
curved, including rows of repeated elements such as dots.
_Avoid_: Spatial pattern, stripes, grating

**Stripe pair**:
A light stripe and the dark stripe next to it, counted along a straight line across a regular
pattern. The pattern rules limit how many pairs a pattern may have.
_Avoid_: Cycle, bar pair, line pair

**Pattern area**:
The pixels of one connected regular pattern, as a share of the frame. Separate patterns in one
frame are measured one by one.
_Avoid_: Pattern region, pattern coverage

**Hold**:
Two or more consecutive frames with identical luminance at every pixel under the detector's
photometric model. A hold starts at the first of those frames and ends when a different plane
arrives or the video ends.

**Stationary pattern**:
A regular pattern whose stripes stay where they are, or drift too slowly to count as a flowing
pattern. It has the higher of the two area limits.
_Avoid_: Static pattern, still pattern

**Changing pattern**:
A regular pattern whose stripes change direction, oscillate, flash or reverse in contrast. Its
area limit is lower than that of a stationary pattern.
_Avoid_: Moving pattern, dynamic pattern

**Pulse**:
A step of the level of a stripe of a regular pattern, the mean luminance across it, by the
critical difference one way and back within half a second, while the stripe stays in place or
drifts. A pulse on screen counts even when a pan over stripes of different levels produces it. Where
stripes slide by more than two pixels a frame, it is often lost (ADR 0455).
A tile whose pulses within half a second, with the pixels that return, reach half of its pattern
pixels is changing.
_Avoid_: Throb, breathing

**Flowing pattern**:
A regular pattern whose stripes move smoothly in one direction, across, into or out of the
screen without pulsing or reversing contrast. The pattern rules exempt it.
_Avoid_: Scrolling pattern, panning pattern, drifting pattern

**Uncounted pattern**:
Stripes that the pattern check found but did not count, because they do not continue from one
line to the next or cross like a checkerboard. Over a quarter of the frame for 0.5 s, they raise
a warning.
_Avoid_: Ignored pattern, rejected pattern

**Patterns that add up**:
Patterns that are each under an area limit but together over it. seizurecheck measures each pattern
on its own, so they raise a warning and do not fail.
_Avoid_: Combined pattern, total pattern area

**Short pattern**:
A pattern over a quarter of the frame that left before it had been on screen for 0.5 s, under a
rule set whose text does not state that time. It raises a warning.
_Avoid_: Brief pattern, flashed pattern

**Interpretation**:
A named, documented choice of a measurable value where a standard bans something without saying
how to measure it. A verdict lists every interpretation it relied on. A report sentence names an
interpretation by its applied reading, with its identifier in parentheses.
_Avoid_: Assumption, heuristic, default, working value

**Applied reading**:
The reading of a standard's text, for one interpretation, that seizurecheck applies and that the
verdict rests on.
_Avoid_: Default reading, strict reading

**Lenient reading**:
The reading of a standard's text, for one interpretation, under which the fewest videos fail. The
verdict keeps the reading seizurecheck applies. seizurecheck evaluates some lenient readings exactly and
names the ones it does not evaluate. For a rule set the video fails, the report says whether it
would pass under the lenient readings seizurecheck evaluates. That is no second verdict: the video
keeps one verdict per standard.
_Avoid_: Loose reading, relaxed reading, benefit of the doubt, lenient verdict

**Rests on**:
A failure rests on an interpretation when its lenient reading alone removes the failure: under it,
seizurecheck would not report the failure.
_Avoid_: Depends on, caused by

**Stricter side**:
The applied reading of an interpretation where the standard's text is silent and seizurecheck
reads it so that more videos fail, with a lenient reading it evaluates. A choice of how to
measure, and an applied reading whose lenient reading leaves out a rule the text states, are no
stricter side. When every failure of a rule set rests on one, the summary and the HTML report name
it next to the fail, unless another flash that moves is left out of the failures.
_Avoid_: Strict reading, strict verdict, conservative reading

**Shared pattern scan**:
The one search for regular patterns in a frame that answers for ITU-R BT.1702-3 and NHK/JBA
together. It can read part of the lines first and leave out lines that have not changed. Each rule
set gets the result that a search of its own would give. It is not the scan of a video, below.
_Avoid_: Scan alone, pair scan, double scan

**Scan**:
Whether a video's frames are progressive or interlaced, and for interlaced frames which field is
shown first, as each decoded picture states it. A stream whose pictures state more than one is
mixed. Where the pictures are interlaced and neither they nor the container state the order, the scan is
interlaced without one. The report gives it with the frame count, the frame rate, the codec and the container.
_Avoid_: Interlace mode, scan type

**Start timecode**:
The SMPTE timecode a file states for its first frame, such as 10:00:00:00: in its container, as an
MXF material package or a MOV timecode track does, or else in its video stream, as the group of
pictures header of MPEG-2 video does. The report counts on from it to give each time a timecode.
_Avoid_: Source timecode, house timecode

**Frame number**:
A frame's place counted from 0 at the first frame, in steps of the frame rate the frames hold. A
frame lost from the grid keeps its number empty, so the number follows the clock and the timecode.
_Avoid_: Frame index, frame count

**Edit list**:
The part of an MP4 or MOV track that says which stretches of its media are shown, from when and
at which rate. seizurecheck applies the edit list of the video track itself: a frame that an edit
shows in part is analysed for the time it is shown, and a form that players show in different
ways, such as a later edit that starts inside a frame, gets no verdict.
_Avoid_: Trim list, edit box

**Placed frame**:
A frame whose stored time is not after the time of the frame before and that the decoder places
one frame after the frame before instead, by the decoding times the file gives. A verdict lists
the placed frames as an interpretation.
_Avoid_: Repaired frame, fixed timestamp

**Empty frame slot**:
A slot of the grid of a video's frame rate that holds no frame, while the frames around it sit
on that grid. A frame lost from a file that decodes without an error leaves one, and so does an
encoder that leaves out a frame repeating the one before. The report names the empty frame slots
and the verdicts stay as they are.
_Avoid_: Dropped frame, frame gap

**Dropped pictures**:
Pictures an HEVC video holds and says are shown, for which FFmpeg returns no frame where a coded
video sequence starts inside the video, as where a file joins two recordings. In a VVC video, every
picture behind the start that FFmpeg returns no frame for, also one the video says is not shown. The
report says how many there are and where, and each verdict lists them as an interpretation. An empty
frame slot is a time without a frame, whatever the reason.
_Avoid_: Dropped frames, lost pictures

**Unstated length**:
The case where seizurecheck has no verified total length or frame count for the selected video
stream. A cut at a frame boundary can leave a file that looks complete. The report gives the
note for an elementary stream, an MPEG transport or program stream, and an AVI, IVF, FLV,
ASF or animated WebP file whose writer left the length out, and an MXF whose header gives no footer location.
It also gives the note for fragmented MP4. A
movie-wide duration names the longest track and cannot establish the length of the selected
video stream. For a stream with B pictures the report also names the frames a hole in display
order near the end leaves out. This hole shows a cut after a picture coded ahead of pictures
shown before it.
_Avoid_: Truncated stream, missing length

**Stated length**:
What a container states about the whole file, which a file cut at a frame boundary falls short
of: the index and the frame count of an AVI file, the frame count of an IVF file, the file size
of an FLV file, the data packet count of an ASF file, the flag that ends the video stream on the
last page of an Ogg file, the index at the end of a NUT file, the footer location in an
MXF header, the trailer that ends a GIF file, the `IEND` chunk that ends an APNG file and the file
size of an animated WebP.
seizurecheck refuses a file that falls short of it as damaged.
_Avoid_: Declared length, expected duration

**Cut recording**:
A video that was cut out of a longer stream, as a capture of a broadcast is. An MPEG-1 or MPEG-2
video starts inside a sequence, before its first sequence header, or stops inside its last
picture. An H.264 or HEVC video starts before its first random access picture, and a VVC video at
one that has pictures after it that predict from before it. Where seizurecheck can tell the cut
from damage, it analyses the whole pictures between the cuts, and a verdict lists what was left
out at each end as an interpretation.
_Avoid_: Damaged file, truncated file, partial file

**Random access picture**:
A picture of an H.264 or HEVC stream that decoding can start at, with every picture after it in
output order shown whole: an IDR picture, an H.264 picture of I slices alone after a recovery
point message with a recovery frame count of 0 and the exact match flag, or an HEVC broken link
access or clean random access picture. In a VVC stream it is an IDR, clean random access or gradual
decoding refresh picture, and after the last of these only the pictures from its recovery point on are
shown whole. A cut recording is analysed from its first one.
_Avoid_: I-frame, sync point

**Evidence note**:
A statement that a limit's number has little published evidence behind it, kept with the limit so
that a report prints it wherever a verdict rests on that limit. It is not an interpretation: the
number can be a standard's own. Today the chromaticity distance of 0.2 of a red flash has one.
_Avoid_: Caveat, disclaimer, warning

**Viewing condition**:
The screen size and viewing distance a verdict assumes. A check needs one when it measures flash
area as a part of the viewer's vision, and when it looks for regular patterns. It is the default,
a display of 1920 by 1080 CSS pixels that the video fills as far as its shape allows, seen from
3 to 9 picture heights where a pattern check needs a distance, a stated one: the screen's
diagonal or its picture's width and height, and the viewing distance or a range of distances, each
with its unit, or a size shown at: the width and height in CSS pixels at which a web page draws the file's picture.
_Avoid_: Display profile, screen setup

**Display focus**:
A rectangle used to direct the reader of a Trace failure report to the window holding the
most pixels over the count limit at its first reported frame. It is a viewing aid, not the
measured region or the bounds of every failing pixel in the span.

**Window**:
A rectangle of whole pixels of the frame that holds a 10 degree field. Its width and height
are the field's rounded up, so it holds every pixel the field reaches into. A rule set tests
the window at every position and compares its flashing pixels with a share of the field's own
area. On a stated screen a rule set can measure the field with more than one window, and over a
range of distances it measures each from both ends. A frame fails when it fails in any of them.
_Avoid_: Region of interest, tile, field

**10 degree field**:
The part of the viewer's vision that WCAG and the Trace proposal limit flashes in, as a rectangle
on the frame of a size in pixels that need not be whole: a rule set's CSS-pixel rectangle scaled
to the frame, or its field on a stated screen. A window holds it.
_Avoid_: Window, for the field itself. Say "10 degree field" wherever "field" alone could mean
one of the fields of an interlaced frame

**Band of rows**:
16 whole rows of a frame, the last band holding the rows left over, that one thread works on at a
time. The bands depend on the frame size alone, so every result is the same on any number of
threads. Not the band of periods a pattern counts in.
_Avoid_: Chunk, strip, tile

**Photometric model**:
The mapping from a file's stored colour values to luminance in cd/m2 and to chromaticity, on the
screen a rule set assumes for that kind of content.
_Avoid_: Colour pipeline, display profile

**Colour description**:
The four properties that say how a frame's stored values relate to light: the primaries, the
transfer function, the matrix and the range. A verdict lists the colour description it used.
_Avoid_: Colour space, colour profile, pixel format

**Reconstruction curve**:
The component transfer relation used to undo nonlinear sample coding before RGB code values enter
the photometric model. It does not specify display luminance or the primary set.
_Avoid_: Display curve when undoing sample coding

**Cinema-white P3**:
The P3 primaries with white x = 0.314, y = 0.351 identified by H.273 primaries code 11,
called SMPTE431, distinct from P3-D65 and from a complete cinema projection system.
_Avoid_: P3 without naming its white, DCI-P3 when a complete playback system is meant

**HDR content**:
Content whose colour description has the PQ or the HLG transfer function. All other content is SDR
content. The tags decide, not how bright the pictures are. Which numbers a rule set measures HDR
content with can depend on its light, see numbers for HDR content.
_Avoid_: HDR video when a file's brightness is meant, wide colour gamut

**Content that states a display gamma of 2.2**:
Content whose colour description has transfer code 4 of ITU-T H.273. A PNG whose `gAMA` value
FFmpeg turns into this code is a PNG that states a gamma instead. It is SDR content and not SDR
video. Its photometric model is a
2.2 power where a rule set measures SDR video on the BT.1886 display, and the Ofcom table model
under Ofcom and ISO. Content that states a display gamma of 2.8, transfer code 5, is the same with
a 2.8 power. Both are measured on a television as well.
_Avoid_: Gamma 2.2 video, BT.470 System M content

**PNG that states a gamma**:
A PNG whose `gAMA` chunk before its picture data has a value other than 0, with no `iCCP` chunk
there and no transfer tag from an `sRGB` or a `cICP` chunk. Its photometric model is a power of
1 / gamma under every rule set. It is SDR content.
_Avoid_: Gamma-corrected PNG, PNG with gamma 1.8

**Stated display and television**:
The displays content that states a display gamma is measured on, under the rule sets whose
photometric model differs between them. The stated display is the power the transfer code names;
the television is the BT.1886 display, which shows every SDR signal whatever its tag says. A PNG
that states a gamma has its power as the stated display, and is measured on the sRGB curve too,
and with FFmpeg's display gamma and on a television where FFmpeg's tag names one. A rule set fails
when any display fails, and each failure names the display it was measured on.
_Avoid_: Second photometry, alternative display, reading, for the measurement on another display

**Code value**:
The whole number a file stores for one component of one pixel, from 0 to the highest value of its
bit depth. A photometric model turns code values into light.
_Avoid_: Pixel value, intensity

**Pixel format**:
FFmpeg's name for how a decoder lays out the samples of a picture in memory, such as
`yuv420p10le`: which components, how many bits, and how the chroma is subsampled. It does not say
how the samples relate to light. That is the colour description.
_Avoid_: Using it for the colour description

**Animated image**:
A GIF, an APNG, an animated WebP or an AVIF sequence with two or more frames. A viewer sees it in
a loop, so it is analysed as a loop.
_Avoid_: Animation (for the file), moving picture

**Pass of a loop**:
One showing of all frames of an animated image, counted from 1. The first pass has the times of the
file, and a time in a later pass is also given as the time since that pass started, "of the file".
Write "the second pass" and never "pass" alone where a verdict could be meant.
_Avoid_: Iteration, cycle, repetition

**Loop tail**:
How long an animated image is repeated after the end of its first pass, 5 seconds unless the
caller sets it. A loop tail that would take more than 1,000 passes is refused.
_Avoid_: Loop count, replay time

**Shown delay**:
How long a browser shows a frame of an animated image. Chromium, Firefox and Safari all show a
frame of a GIF, an APNG or an animated WebP whose delay is under 11 ms, and a frame of an AVIF
sequence whose delay is 10 ms or less, for 100 ms. A GIF image without a graphic control extension
has a delay of 0, which Firefox and Chromium show for 100 ms. The analysis does the same.
_Avoid_: Clamped delay, minimum delay

**Play count**:
How often an animated image states that it plays on one page load, the first play included: a
number, or for ever. A GIF stores the number of plays after the first, so a stored 2 is 3 plays.
The report names it, and the image is analysed as a loop all the same.
_Avoid_: Loop count, repetition count

**Backdrop**:
The white or black that is put behind the transparent pixels of a picture before it is analysed.
A report names the backdrop when a frame had transparent pixels.
_Avoid_: Background colour, matte

**Reference set**:
The videos with a known expected result that the project tests against and uses to decide
interpretations: synthetic threshold tests, real broadcasts with a documented outcome, ordinary
footage known to be harmless, and test clips published with the result their makers expect.
_Avoid_: Corpus, test data, golden set

**Self-test**:
The check `seizurecheck --self-test` makes of the program itself: whether this copy, on this
machine, gives the expected verdict in each case. A case is one of the short clips of the reference
set that are built into the program, under one rule set. It says nothing about any other video.
_Avoid_: Self-check, diagnosis, health check

**Footage finding**:
A written-down difference between the verdict a clip of real footage is expected to get and the
one seizurecheck gives it, or a clip that gets no verdict, with what is on screen and the issue that
follows it up. It is a `[[finding]]` in `docs/reference-set/real-footage.toml`.
_Avoid_: Known failure, exception, allowlist entry

**Rebuild**:
A synthetic video made from a published finding about a real broadcast: the flash rate, the
duration and what else the finding states, with the values it leaves out chosen by a fixed rule.
It shows that the described flashing gets the regulator's verdict; it does not stand for the
broadcast itself.
_Avoid_: Reconstruction, replica, recreation

**Test definition**:
The data a synthetic test video is rendered from: size, bit depth, colour encoding, frame rate, a
background, layers of masks with a colour per frame, and a lead-in of copies of the first frame.
The Trace Center's published definitions and seizurecheck's own take this form.
_Avoid_: Test pattern, test script

**Analysis version**:
A counter per standard that goes up whenever a change could alter any verdict against that
standard. A verdict is identified by input file, standard and analysis version.
_Avoid_: Algorithm version, engine version, rules version

**Tool version**:
The version of seizurecheck itself, shared by every crate of the workspace and raised by each
release. It is separate from every analysis version and from the report's schema version.
_Avoid_: App version, product version

**Breaking change**:
A change after which something that worked as intended with the last release no longer does: a command fails or means
something else, a default that can change a verdict is changed, a value in the JSON report has another place, form or
meaning, an exit code means something else, a rule set is gone, or no longer runs by default although no newer edition
of its standard took its place (ADR 0730 names a rare exception), or a file format or the newest version of a
supported operating system no longer works. From version 1.0.0 on, a change that makes seizurecheck behave the way it
was meant to is a fix and no breaking change, also when it changes a verdict or whether a file gets one. The
exception is a fix that changes the form or meaning of a field in the JSON report, which is breaking.
[ADR 0730](docs/adr/0730-from-1-0-0-on-a-fix-is-breaking-only-if-it-changes-the-reports-contract.md) sorts the
cases, and a breaking change raises the major part of the tool version. Until then the definition of
[ADR 0357](docs/adr/0357-breaking-changes-stay-allowed-until-1-0-0.md) holds, a breaking change raises the minor part,
and a changed verdict is marked as one too.
_Avoid_: Incompatible change, API break

**Release archive**:
One downloadable file of a release for one platform: the program, its licences and the facts of
the FFmpeg build it contains.
_Avoid_: Binary, bundle, package

**Reference-set results**:
What a release publishes about its results on the reference set: per rule set, the analysis
version and the digest of every result on the test videos, and what changed since the release
before.
_Avoid_: Benchmark, scores

**Failure**:
One place where a video breaks a limit of a rule set: what failed, the clause, the limit it
breaks, the start and end time, the measured values next to their limits, and the flash area or
the pattern area. A rule set's verdict is a fail exactly when it has at least one failure.
_Avoid_: Violation, error, hit, incident

**Warning**:
A finding of a rule set that does not change its verdict, such as extended flashing, flashing
that stays within the limits only under the relaxed tier of the NHK/JBA guideline, a possible flash
on a moving object, a large flash within the area limit, or a flowing pattern over a quarter of the
frame.
_Avoid_: Soft fail, caution, partial fail

**Large flash within the area limit**:
Flashing over the count limit on an area that a rule set allows as a share of the frame, and that
covers more than 0.006 sr of the view at the viewing condition. It draws a warning.
_Avoid_: Near miss, oversized flash

**Viewer warning**:
A notice to the audience before a video that it holds flashing images or patterns. Ofcom's
guidance on Rule 2.12 and ISO 9241-391:2016, 5.2.5, name it. seizurecheck can't see one, and it
changes no verdict.
_Avoid_: Warning, which is a finding of a rule set

**Fingerprint**:
The SHA3-256 digest of the input file's bytes, which identifies the file in a report without its
name or location.
_Avoid_: Checksum, hash (for the input file)

**Report**:
The result of one analysis of one video, written as JSON for programs or as one HTML file for
people. Both forms hold the same facts.
_Avoid_: Certificate, result file

**Report digest**:
The SHA3-256 digest of a JSON report without its `tool_version` field, so that it changes with
any result but not with the tool version. The smoke test pins one for its generated video, and the
real-footage results pin one for each whole file and one for each run on a stated screen.
_Avoid_: Fingerprint, which identifies the input file

**Time range**:
The part of a file a check covers when the user gives `--from` or `--to`: the frames whose time from
the first frame lies between the two, both included. A frame number or a timecode stands for every
time the report gives that frame, so a range to one ends where the next frame's times begin. Each
verdict then covers the time range only, and is the verdict a video holding only the frames from the
start of the margin before to the end of the margin after would get. A check of the whole file can
give another verdict there.
_Avoid_: Segment, clip (for a part of a file), excerpt

**Margin**:
The video an analysis of a time range reads before and after it so that every window ending in
the range sees what it looks back over. Its length comes from the rule sets; nothing found in a
margin is reported.
_Avoid_: Lead-in (that is the copies of the first frame in a test definition), padding

**Still frame**:
One decoded frame from a failure, its first or its last, shown in the HTML report as a single image
with the flash area outlined. A failure of more than one frame has two. The report never shows
motion.
_Avoid_: Screenshot, thumbnail, preview

**Marked picture**:
The first frame of a failure in dark grey, with the pixels over the limit at that frame in white. The
HTML report shows it between the still frames, or says why the failure has none. The pixels come from
a second count, whose flash area can differ from the one of the check by up to 2%.
_Avoid_: Overlay, heat map, mask, tint

**Flash map**:
The still image of one rule set that shows how many transitions it took into account for its flash
limits in each part of the picture, added up over the whole video or time range. The HTML report draws it, and the JSON
report has its numbers. It shows where flashing happened, not where the video fails.
_Avoid_: Heat map, danger map, hot spots
