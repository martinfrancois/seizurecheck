# Reading the output of psecheck

What `psecheck <file>` tells you, and what it does not.

## Exit codes

| Code | Meaning |
| --- | --- |
| 0 | The file was analysed in full, and every rule set you checked passes. |
| 1 | The file was analysed in full, and at least one rule set you checked fails. |
| 2 | No verdict. The file could not be analysed in full, or the command could not finish what you asked for. |

Code 2 covers every case without a verdict: a file that does not exist or can't be read, a file
that is not a video, a file damaged at any frame, a codec, pixel format or colour description
psecheck has no reading for, a still image or a file with fewer than two frames, a report that
can't be written, a file that changed while psecheck read it, a mistake in the arguments, and an
internal error of the program. Standard error says what was wrong. Standard output is empty, and
no report of that run is left on disk. A report an earlier run wrote to the same path stays, so
read the exit code rather than checking whether the report file exists.

A rule set you did not select with `--standard` never changes the exit code.

## What a verdict means

psecheck gives one verdict per rule set and no verdict across them. A pass means the video stays
within the limits that rule set sets, as psecheck measures them. It does not mean the video is
harmless to everyone who watches it. Some people react to video that passes every standard.

A verdict covers only what psecheck checks today. The summary and both reports list what no
verdict covers yet. Regular patterns, such as stripes and checkerboards, are among them: a pass
says nothing about them.

A verdict rests on interpretations: where a standard does not say how to measure something,
psecheck makes a documented choice. Each verdict lists them, and each links to the decision record
that explains it. What the decoder had to decide for your file, such as the colour of a file
without colour tags or the loop of an animated image, is listed the same way.

Each verdict also names its photometric model: how psecheck turned the stored colour values into
light, such as "a BT.1886 display, white at 200 cd/m2" for SDR video under ITU-R BT.1702-3. The
same file can get a different model under another rule set, because each standard assumes its own
screen.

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

## A file without errors is no proof that it is complete

psecheck refuses a file in which the decoder finds damage. Some damage leaves a file that is still
well formed, for example a stream that was cut at a frame boundary or lost a frame that no other
frame depends on. Such a file decodes without an error, and psecheck analyses the frames it has.
Check the duration and frame count in the report against what you expect.

## The reports

`--json PATH` writes the JSON report, and `--json -` writes it to standard output in place of the
summary. Its schema is `crates/psecheck-report/schema/report.schema.json` in the psecheck
repository, and `schema_version` says which version a report follows.

`--html PATH` writes the HTML report: one file that loads nothing, never plays the video and
never animates. Each failure shows a still frame, the first frame of the failure, with the flash
area outlined.

Both reports identify the input file by its name, its size and the SHA3-256 fingerprint of its
bytes, never by its folder.

The chart of the transition count shows the count only during the failures for now. Counts at or
below the limit are not recorded, and the report says so.
