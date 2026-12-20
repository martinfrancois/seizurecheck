# Design

## The second display

The core keeps one photometric model per rule set and kind of content. The command decides the
displays: `crates/seizurecheck-cli/src/displays.rs` gives a file whose frames state a display
gamma of 2.2 or 2.8 a second display, the BT.1886 display of SDR video, and picks the rule sets
whose model differs between the two. Ofcom's curve stands for both, so Ofcom and ISO 9241-391 run
once.

The second pass opens the file again with `Options::transfer` set to SDR video. The decoder gives
the frames that transfer function and keeps `VideoInfo::tagged` as the file states it. The pass
runs on one thread, as the field measurement does, and gives an analysis with full detail.

## Combining the results

`RuleSetResult::measured_on_displays` combines the stated display's result with the
television's, as `measured_both_ways` combines frames and fields: either failing fails, the
stated display's failures come first, the transition count is the higher at each time, and the
interpretations and evidence notes are joined. Each failure and warning gets `measured_with`, and
the entry `also_measured_with`. The command then adds the interpretation
`stated-display-gamma-also-on-a-television`: a failure measured on the television rests on it,
because its lenient reading, the stated display alone, leaves that failure out.

The still frames of the television's failures are the same pictures, so they come from the same
reading of stills as the stated display's, offset by the number of its failures.

An interlaced file's fields are measured on one display, the one that measured them before: the
2.2 power for code 4 and the television for code 5. `measured_both_ways` accepts fields measured
on any display the frames list and names that display on each failure of the fields. The lenient
reading is added after the fields join, so a field failure on the television rests on it too.
Issue 789 tracks measuring the fields on both displays.

## The report

The JSON schema goes from 1.0 to 1.1: `also_measured_with` on a rule set's entry and
`measured_with` on a failure and a warning are new and left out where a file was measured on one
display. A report refuses a failure that names its display in an entry measured on one, one that
names none in an entry measured on several, and one that names a display the entry does not list.
