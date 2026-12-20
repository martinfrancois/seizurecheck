## Context

FFmpeg reads the container first and then probes packets. Probing can replace
the field order that the container supplied with the decoded order.

## Decisions

Read the order before probing and retain the entry for the selected track.
The second letter in TT, TB, BT and BB gives the first field on display.
Compare the two interlaced orders only after field measurement. Use the
report's existing list of limitations so the summary, JSON and HTML agree.

## Risks

A progressive flag or a missing flag supplies no opposite interlaced order.
The existing explanation of a refused field pass still applies to files
where no fields were measured.
