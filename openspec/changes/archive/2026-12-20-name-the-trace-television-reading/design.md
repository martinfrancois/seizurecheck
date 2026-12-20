## Context

A rule set lists the interpretations whose condition holds for what the analysis saw. Under
ITU-R, WCAG and NHK/JBA, SDR video lists `sdr-video-on-a-bt1886-display`, whose summary cites the
table of ITU-R BT.1702-3 Annex 2. The Trace rule set measures SDR video on the same display and
lists nothing.

## Goals / Non-Goals

**Goals:** a Trace verdict on SDR video names the reading that the file is SDR television, in the
JSON and the HTML report.

**Non-Goals:** a change in which display measures SDR video under any rule set; a lenient reading
of the choice; a summary line that lists interpretations, which the plain-text summary leaves to
the reports (ADR 0355).

## Decisions

- A new interpretation of the Trace rule set, first in its list as the display entries of the
  other rule sets are, with the condition `ReliedOn::SdrVideoContent`. The shared entry keeps
  citing the ITU-R table.
- Its class is "no reading to test", because the other reference of the proposal, the sRGB curve,
  fails more videos with dark flashes and fewer with flashes near white.

## Risks / Trade-offs

- Two ids name the BT.1886 display. The Trace one names the gap the proposal leaves, which is not
  the gap the shared one fills.
