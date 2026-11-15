# Reference set

The reference set is the videos with a known expected result that psecheck is tested against and
uses to decide interpretations ([ADR 0015](../adr/0015-four-step-procedure-for-interpretations.md)).
It has three kinds of video, and each lives where its licence allows
([ADR 0031](../adr/0031-reference-set-storage.md)).

| Kind | Where it lives | What the repository holds |
| --- | --- | --- |
| Synthetic threshold tests | Rendered when the tests run | The generator and the definitions in `crates/psecheck-testgen`, with a digest per video |
| Harmless real footage | The public media repository [martinfrancois/pse-reference-media](https://github.com/martinfrancois/pse-reference-media), openly licensed clips only | The commit and the digest of its manifest in [real-footage.toml](real-footage.toml), and the verdicts psecheck gave in [real-footage-results.toml](real-footage-results.toml) |
| Real broadcasts with a documented outcome, most of them failures | The owner's storage | The list [broadcasts.toml](broadcasts.toml) |

Openly licensed footage that flashes stays at its original sources. [real-footage.toml](real-footage.toml)
names each file by address and digest, and [Real footage](real-footage.md) has the method, the
results and what they show about the analysis.

## Real broadcasts with a documented outcome

The broadcasts are copyrighted, so neither this repository nor the public media repository may
hold them. [broadcasts.toml](broadcasts.toml) lists 26 of them: what each clip is, who judged it,
in which bulletin or ruling, where the flashing is, the verdict per rule set the finding supports,
and the SHA3-256 digest of the owner's copy once he holds one. The header of the file describes
every field.

Each entry has a precision mark for how well the finding's numbers predict a verdict:

- **A**: the finding states a flash rate and a duration. Ten entries; each has a rebuild.
- **B**: it states durations or counts but no rate. The failure is certain under the rule set the
  regulator applied, but the stimulus can't be rebuilt and the verdict under other rule sets is
  not yet predictable.
- **C**: it says only that the clip failed or passed, or no primary text was read.

The field `checked` says whether the entry was read in the finding itself, rests on secondary
sources only, or still comes from the research summary. No entry comes from the summary any more.
Among the entries on secondary sources, Kaun Banega Crorepati (Sony TV, 2024) is the one where a
regulator did publish a finding, according to a press report, but Ofcom's text could not be
fetched. Its `kind` is empty, as is that of Girls & Boys (BBC Two, 2005), whose finding says
"flashing images" and no more: the test checks those two entries' verdict and not the kind of
their failures.

Left out: films, games and online clips with a flashing warning but no test result (Twilight:
Breaking Dawn Part 1, Incredibles 2, Star Wars: The Rise of Skywalker, Cyberpunk 2077 and others),
because nobody documented a verdict. Kanye West's video is listed because a Harding test was run
on it. Of the versions re-edited to pass, the list holds the one the studio names, with a named
shot in a dated post: the broadcast version of the Demon Slayer: Mugen Train Arc opening.

### Checking the owner's files

The test `crates/psecheck-decode/tests/broadcasts.rs` reads the list, looks for each broadcast in
the directory the variable `PSECHECK_BROADCASTS` names, and prints one line per entry: "checked"
or "skipped" with the reason. Without the variable every entry is skipped, which is the normal
case on every machine but the owner's.

To add a broadcast:

1. Put the file in the directory, named after its `id` with any extension, for example
   `ofcom-obb-275-clubaholic-trailer-2014.ts`. Cut nothing: the digest identifies the file as it
   was obtained.
2. Run `PSECHECK_BROADCASTS=/path/to/directory ci/run`. `ci/run` mounts the directory read-only
   in the container. The test fails for the new file and prints its digest.
3. Check that the file is the broadcast the finding describes, then copy the digest into the
   entry's `sha3_256`.
4. Run the same command again. The file must now get every verdict in `expected`, and for an
   expected fail at least one failure of the kind the finding names. Fix the cause of any
   difference, or record why the finding and psecheck disagree; never change `expected` to
   match psecheck.

The test does not check the time range: the list gives it in the broadcast's own time, and a file
may start anywhere in the broadcast. [ADR 0104](../adr/0104-the-list-of-real-broadcasts-is-a-toml-file-and-their-files-are-found-by-id.md)
records these choices.

A long recording could be checked in its failing part only, as the real footage is, with the
analysis's time range ([ADR 0153](../adr/0153-a-time-range-is-analysed-with-margins-the-rule-sets-set.md)).
That needs the time range in the file's own time, so each entry would first need the offset of its
file into the broadcast. A range's verdict can also differ from the whole file's in the same span,
so a broadcast whose documented outcome is a pass needs care. The test reads every file whole
until then.

## Rebuilds

For the ten A entries and two documented passes, `psecheck_testgen::documented` renders a small
synthetic video from the finding's numbers, and
`crates/psecheck-core/tests/documented_cases.rs` checks it under the rule set the regulator
applied. Each value of a rebuild records whether the finding states it or the rebuild assumes it,
and why.

A rebuild proves less than the broadcast would. It shows that flashing at the rate and for the
time the regulator described gets the regulator's verdict, with luminance levels, an area and a
waveform that psecheck chose: for an expected fail the weakest the finding allows, for an
expected pass the strongest ([ADR 0103](../adr/0103-rebuilds-of-documented-broadcasts-take-the-weakest-stimulus-the-finding-allows.md)).
It says nothing about the broadcast's motion, its real levels or its real area. The go-public bar
([ADR 0019](../adr/0019-go-public-bar.md)) asks for the real broadcasts; the rebuilds stand in
until the owner holds them.

| Rebuild | Finding | Checked under | Expected | psecheck |
| --- | --- | --- | --- | --- |
| `pokemon-episode-38` | Study group report, 1998: 12 Hz red and blue, 4 s (the 4 s from a secondary source) | ITU-R, Ofcom, ISO, WCAG, Trace 2024, NHK/JBA | Fail, red flashes only | Fail, red flashes only |
| `the-x-factor-2009` | Ofcom bulletin 150: about 15 flashes per second, two sequences, just over 3 s | Ofcom | Fail | Fail in both sequences |
| `bbc-news-at-ten-2010` | Ofcom bulletin 176: about 11 flashes per second for 13 s | Ofcom | Fail | Fail |
| `itv-news-2011` | Ofcom bulletin 181: about 7 flashes in one second | Ofcom | Fail | Fail |
| `clubaholic-trailer-2014` | Ofcom bulletin 275: about 9 flashes per second for about 1.5 s at about 25 s, the rest below the limits | Ofcom | Fail at 25 s only | Fail at 25 s only |
| `south-east-today-2014` | Ofcom bulletin 276: about 6 flashes per second for about 11 s | Ofcom | Fail | Fail |
| `the-voice-uk-2015` | Ofcom bulletin 287: about 12 flashes in just over 1.5 s, about 20 in over 3.5 s | Ofcom | Fail | Fail in both |
| `big-church-day-out-2015` | Ofcom bulletin 297: 9 flashes per second on the whole screen, just over 3 s in two sequences | Ofcom | Fail | Fail in both |
| `geo-news-2019` | Ofcom bulletin 383: 6 flashes in one second, then 4, then the 6 again | Ofcom | Fail | Fail in each |
| `citroen-yes-small-words-2012` | ASA ruling A11-164759: seven pairs of changes in just over half a second over nearly 40% | Ofcom | Fail | Fail |
| `citroen-yes-large-word-2012` | The same ruling: the large word, about 15%, no breach on its own | Ofcom | Pass | Pass |
| `dolce-gabbana-watches-2007` | ASA adjudication of 1 August 2007: flashing over the rate and amplitude limits, area not over 25%; Ofcom called it possibly borderline | Ofcom | Pass | Pass |

The Pokemon rebuild is checked under every rule set with a red flash rule, the NHK/JBA guideline
among them. No regulator applied a standard to the episode, so these verdicts follow from the rule
sets, not from the finding.
