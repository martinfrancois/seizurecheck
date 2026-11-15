# Reading the output of psecheck

What `psecheck <file>` tells you, and what it does not.

## Exit codes

| Code | Meaning |
| --- | --- |
| 0 | The file was analysed in full, and every rule set you checked passes. With `--from` or `--to`, every rule set passes in that time range only, not in the file. |
| 1 | The file was analysed in full, and at least one rule set you checked fails. With `--from` or `--to`, at least one fails in that time range. |
| 2 | No verdict. The file could not be analysed in full, or the command could not finish what you asked for. |

Code 2 covers every case without a verdict: a file that does not exist or can't be read, a file
that is not a video, a file damaged at any frame, a codec, pixel format or colour description
psecheck has no reading for, a still image or a file with fewer than two frames, a report that
can't be written, a file that changed while psecheck read it, a mistake in the arguments, a time
range the file does not have, and an internal error of the program. Standard error says what was
wrong. Standard output is empty, and no report of that run is left on disk. A report an earlier
run wrote to the same path stays, so read the exit code rather than checking whether the report
file exists.

A rule set you did not select with `--standard` never changes the exit code.

## What a verdict means

psecheck gives one verdict per rule set and no verdict across them. A pass means the video stays
within the limits that rule set sets, as psecheck measures them. It does not mean the video is
harmless to everyone who watches it. Some people react to video that passes every standard.

A verdict covers only what psecheck checks today. Where some kind of hazard is not checked yet,
the summary and both reports name it.

A verdict rests on interpretations: where a standard does not say how to measure something,
psecheck makes a documented choice. Each verdict lists them, and each links to the decision record
that explains it. What the decoder had to decide for your file, such as the colour of a file
without colour tags or the loop of an animated image, is listed the same way.

Each verdict also names its photometric model: how psecheck turned the stored colour values into
light, such as "a BT.1886 display, white at 200 cd/m2" for SDR video under ITU-R BT.1702-3. The
same file can get a different model under another rule set, because each standard assumes its own
screen.

## Failures, limits and warnings

Under each rule set the summary and the reports list every failure: what failed (luminance
flashes, red flashes, scene changes, a stationary or a changing pattern), when, the clause, each
measured value next to its limit, and the area. Where a failure breaks a limit other than the
flash limit, the line names it, such as "Limit: the strength of the relaxed tier, a run of more
than 40 cd/m2" under the NHK/JBA guideline. A failure of ISO 9241-391 5.3.1 says that the clause
is a recommendation: psecheck reports a pattern over its limits there as a failure all the same.
A pattern failure also gives the period of its stripes and when the pattern came on screen.

A warning never changes a verdict. It marks something a reader should look at: a pass under the
NHK/JBA guideline that needed its relaxed tier, patterns that are each within the limit but
together over it, stripes psecheck did not count, a flowing pattern the text exempts, or a
pattern that left before it had been on screen for 0.5 s. Each warning gives its time span, its
clause and the area it is about.

## Provisional verdicts and proposals

A provisional verdict is one against a standard whose published text psecheck has not read. The
verdict under ISO 9241-391 is provisional: its limits come from the 2014 draft and from secondary
sources. The Trace Center 2024 proposal is a proposal, not a standard.

## The viewing condition

WCAG 2.3.1 and the Trace Center 2024 proposal limit flashes to a part of the viewer's field of
view, so their verdicts depend on how large the picture is and how far away the viewer sits. A
file says neither. Without `--screen-mm` and `--viewing-distance-mm`, psecheck assumes the video
fills a display of 1920 by 1080 CSS pixels, and the summary says which verdicts rest on that. To
get verdicts for your screen, state its picture size and your distance from it in millimetres:

```sh
psecheck --screen-mm 509x286 --viewing-distance-mm 711 video.mp4
```

## Checking a time range

`--from TIME` and `--to TIME` check only the part of the file between the two times, counted
from its first frame and both included. A time is seconds, such as `90` or `90.5`, minutes and
seconds, such as `1:30.5`, or hours, minutes and seconds, such as `1:01:30`. Either option can be
left out: `--from 5:00` checks from 5 minutes to the end, `--to 30` the first 30 seconds. A frame
counts as inside the range by the time it starts, the time the reports give it.

```sh
psecheck --from 5:00 --to 5:20 film.mov
```

A verdict then covers that time range only. It is not the file's verdict and says nothing about
the rest of the file: a file whose range passes can fail elsewhere. The summary says so on its
first line, the HTML report near its top, and the JSON report in its `time_range`, which is null
for a check of the whole file.

psecheck reads a little more than the range: a margin before it, so that the flashes and patterns
just before the range count, and for the Trace Center proposal 20 ms after it. The margins come
from the rule sets you check, about 7.1 s before the range for the rule sets the command offers
today, and the reports give them. Nothing found in a margin is reported. A failure or a warning
that goes on across an edge of the range is reported for the part inside it. psecheck decides
whether a pattern draws a warning over every frame it read. A pattern that began in the margin
can therefore draw a warning for its part inside the range.

The verdict for a range is the verdict a video would get that holds only the frames psecheck read,
from the start of the margin before to the end of the margin after. The margin before is long
enough for a flash in the range to count as it does in a check of the whole file. A count looks
back one second, and each change in that second looks back one more second, to see whether it
continues a change in the same direction. psecheck forgets a pixel's last change after that
second, so nothing older than the margin decides a flash. A flash failure in the range is then
the one a check of the whole file reports on the same frames.

A check of the whole file can still give another result at an edge of the range. A failure that
goes on across an edge is reported for the part inside, with its area taken over those frames. A
warning of extended flashing needs five seconds of flashing, so one whose five seconds end after
the range is not in the range's report. A
pattern that appears less than 0.5 s before the end of the frames psecheck read can get a
short-pattern warning in the range, where the whole file shows it for longer and fails it after
the range. An uncounted pattern that appears there gets no warning in the range, where the whole
file warns once it has lasted 0.5 s. The margin before is the widest any rule set you check needs,
so psecheck reads more when you check other rule sets with it, and a pattern warning at the start
of the range can change with that.

On the real footage, each of 23 ranges reports the failures and warnings the whole file has on
its frames, see `docs/reference-set/real-footage.md`. To know the file's verdict, check the whole
file.

The frames before the range are decoded and skipped, so a check of a range near the end of a long
file still takes the time to decode the file up to there. Decoding stops after the margin and the
few frames the decoder reads ahead, so psecheck does not see damage later in the file, and the
JSON report gives no duration for the file. A range that ends where it starts or before, or that
starts or ends after the end of the file, gets no verdict and exit code 2.

## How many threads the analysis takes

psecheck analyses each frame on one thread per processor and decodes the next frames at the same
time. `--threads N` holds the analysis to N threads, for example to leave the machine free for
other work. The verdicts and the reports are the same for every N.

## A file without errors is no proof that it is complete

psecheck refuses a file in which the decoder finds damage. Some damage leaves a file that is still
well formed, for example a stream that was cut at a frame boundary or lost a frame that no other
frame depends on. Such a file decodes without an error, and psecheck analyses the frames it has.
Check the duration and frame count in the report against what you expect.

## Frame times that repeat or step back

The analysis needs to know when each frame is shown. In some files a frame carries a time that is
not later than the frame before it, for example in MP4 files made from HLS segments, where the
frame after a key frame often carries the key frame's time. psecheck then takes the time the file's
decoding times give that frame, when that time is exactly one frame after the frame before and the
next frame follows one frame later. Every verdict lists how many frames got their time this way
and where the first and the last are. Any other frame time that does not rise gets no verdict, and
standard error says at which frame the time is unclear.

Players do not all agree on such a frame. Some show the frame before it for no time and hold it
for two frames. psecheck analyses every frame for one frame duration, so it sees every frame
those players show, and the one they skip too. At each such frame, from the first to the last
that the verdict names, the frame times can differ from such a player's by one frame, so a count
that sits exactly on a limit there can come out on the other side in that player. Look there when
a verdict is close.

## The reports

`--json PATH` writes the JSON report, and `--json -` writes it to standard output in place of the
summary. Its schema is `crates/psecheck-report/schema/report.schema.json` in the psecheck
repository, and `schema_version` says which version a report follows. Version 2.0 added the time
range and allows a null duration.

`--html PATH` writes the HTML report: one file that loads nothing, never plays the video and
never animates. Each failure shows a still frame, the first frame of the failure, with the flash
area, the window or the pattern outlined.

Both reports identify the input file by its name, its size and the SHA3-256 fingerprint of its
bytes, never by its folder.

The chart of the transition count shows the count only during the failures for now. Counts at or
below the limit are not recorded, and the report says so. Where two failures of one kind overlap,
as the limits of the NHK/JBA guideline's relaxed tier can, the chart shows the higher count. The
NHK/JBA chart has a line for the count above which the relaxed tier applies, next to the limits
that fail.
