---
status: accepted
date: 2026-11-16
decision-makers: ["orchestrating and implementing coding agents, under the owner's autonomy rule of 2026-11-13; the owner has yet to confirm it"]
consulted: []
informed: [martinfrancois, Future maintainers and coding agents working on this repository]
---

# The play count an animated image states is reported, and the analysis still loops

## Context and Problem Statement

[ADR 0078](0078-animated-images-are-analysed-as-loops.md) analyses every animated image as a loop
and does not read how often the file says it plays. An image that states "play once" is
therefore analysed more strictly than a browser shows it on one page load
([issue 16](https://github.com/martinfrancois/seizurecheck/issues/16)).

Each format states the count in its own way:

* GIF: the application extension `NETSCAPE2.0`, or `ANIMEXTS1.0`, holds a 16-bit count of the
  plays after the first, and 0 means for ever. A GIF without the extension plays once. Chrome
  reads it this way: Wuffs adds one to a count above 0 and keeps the count of the last such
  extension it reads (`decode_ae` in `std/gif/decode_gif.wuffs`), Skia reads every frame header
  to the end of the file and takes one off again for its count of repetitions
  (`SkWuffsCodec::onGetRepetitionCount`). FFmpeg's GIF demuxer also keeps the last count, takes
  it as the count of every play, and uses it only when it is asked to repeat the packets.
* APNG: `num_plays` in the `acTL` chunk counts every play, and 0 means for ever.
* Animated WebP: the 16-bit count in the `ANIM` chunk counts every play, and 0 means for ever.
  Skia's `SkWebpCodec::onGetRepetitionCount` gives one repetition fewer than the count.

FFmpeg 9.0.2 reads all three in its demuxers (`gifdec.c`, `apngdec.c`, `webp_anim_dec.c`) and
hands none of them on: the count lives in each demuxer's private context and in a log line at
debug level.

Should the count a file states change the analysis, or only what the report says?

## Decision Drivers

* A pass must hold for what a viewer can see
  ([ADR 0078](0078-animated-images-are-analysed-as-loops.md)). A reload, a page that shows the
  image again, or a viewer who opens it in another tab plays the image again.
* The report must say what the file states, so a reader can judge the strict reading.
* The count must be read the way browsers read it.

## Considered Options

* Report the stated count, and keep analysing the image as a loop
* Analyse only the plays the file states
* Leave the count unread

## Decision Outcome

Chosen option: "Report the stated count, and keep analysing the image as a loop", because it keeps
the verdict on the side where a pass cannot be wrong for a viewer who sees the image again, and
still tells the reader what the file states.

* `VideoInfo::play_count` holds the count of a GIF, an APNG or an animated WebP, as
  `PlayCount::Forever` or `PlayCount::Times(n)`, with the first play counted as browsers count
  it. The count a GIF stores is raised by one, and the last extension that holds one counts. A
  GIF of a single frame gets its count too. It is `None` for an AVIF sequence, a video file, a
  picture in any other format, and an APNG or WebP whose chunks state no count.
* The interpretation `animated-image-repeated-as-a-loop` names the count: "The file is an animated
  image that states it plays once, and a reload plays it again, so its frames were analysed as a
  loop that runs 5 s past the end of the first pass." When it names a count, its record is this
  one, which links ADR 0078.
* The loop and its tail stay as [ADR 0078](0078-animated-images-are-analysed-as-loops.md) sets
  them.
* The JSON report keeps its shape: the count is in the title of an interpretation that every
  such report already lists, so the schema version stays at 2.5
  ([ADR 0060](0060-json-report-is-a-versioned-contract-with-a-generated-schema.md)).

### Consequences

* Good, because a reader sees that a verdict on an image that plays once rests on a reload.
* Good, because no verdict changes.
* Bad, because a GIF that plays once and flashes only across the seam between its last and first
  frame still fails, although one page load never shows that seam.
* Neutral, because the count is read from the file a second time, as the delays of an APNG
  already are ([ADR 0170](0170-animated-png-delays-reach-the-analysis-at-their-stored-fraction.md)).

### Confirmation

The unit tests in `crates/seizurecheck-decode/src/plays.rs` hold the GIF and WebP counts: no
extension, 0, 2 and 65,535, the older application name, an extension after the first image, two
extensions of which the last counts, an application block of another length, a file that ends
early, and a WebP without an `ANIM` chunk.
`an_animated_gif_apng_or_webp_reports_how_often_it_states_that_it_plays` in
`crates/seizurecheck-decode/tests/decode/facts.rs` reads the fixtures, among them GIFs that FFmpeg
wrote with `-loop -1` (no extension) and `-loop 2`.
`the_loop_names_how_often_the_file_states_that_it_plays` in `crates/seizurecheck-cli/src/decoder.rs`
and `an_animated_image_that_states_it_plays_once_is_still_analysed_as_a_loop` in
`crates/seizurecheck-cli/tests/reports.rs` check the sentence.

## Pros and Cons of the Options

### Report the stated count, and keep analysing the image as a loop

The decoder reads the count, the report names it, and the analysis loops every animated image as
before.

* Good, because a pass holds also for a viewer who sees the image again.
* Good, because the reader learns what the file states.
* Bad, because an image that plays once can fail on a seam one page load does not show.

### Analyse only the plays the file states

An image that states three plays would be decoded three times, and one that plays for ever would
keep the loop tail.

* Good, because it matches one page load in a browser.
* Bad, because a reload or a second view plays the image again, so a pass could be wrong for
  what a viewer sees.
* Bad, because a GIF's count is read differently by FFmpeg and by browsers, so the analysis would
  rest on a reading of the file the verdict cannot show.

### Leave the count unread

The decoder and the report stay as they are.

* Good, because nothing changes.
* Bad, because the reader of a report cannot tell that the image states it plays once.

## More Information

The count is read by a short reader of the blocks and chunks in `plays.rs` and in the pass of
`apng.rs` that reads the delays. The crates `gif` and `image-webp` read the same counts, but each
would add a decoder and further crates to the build to read one number, and `apng.rs` already
walks the chunks of an APNG. FFmpeg's log line at debug level was not used, because its text is
no interface and the GIF line appears only where the demuxer finds the extension.
