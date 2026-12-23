---
status: accepted
date: 2026-12-23
decision-makers: ["implementing coding agent, under martinfrancois's instruction to bring the milestones to version 1.0.0; he has yet to confirm it"]
consulted: []
informed: [martinfrancois, Future maintainers and coding agents working on this repository]
---

# A composition playlist is refused by name

## Context and Problem Statement

An IMF package and a digital cinema package hold their video in MXF track files. An XML file, the
composition playlist, says which parts of which track file play in which order (SMPTE ST 2067-3 and
ST 429-7). A person with such a package can take the playlist for the film, since a mastering tool
opens it. seizurecheck answered "no readable video header. Check that this is a complete video in a
supported format", which does not say what the file is or what to do.
[Issue 589](https://github.com/martinfrancois/seizurecheck/issues/589) asks for a clear message.

FFmpeg has a reader for the IMF playlist (`libavformat/imfdec.c`). It opens the asset map beside the
playlist and the track files the asset map names. What does seizurecheck do with a composition
playlist?

## Decision Drivers

* A file must never make seizurecheck open a file nobody named
  ([ADR 0079](0079-only-listed-containers-are-opened.md)).
* A person who gets no verdict should learn what to check instead.
* A verdict must not leave out a flash that the package shows.

## Considered Options

* Refuse it with a message that names it and what to do
* Read the composition through FFmpeg's IMF reader
* Keep the general message

## Decision Outcome

Chosen option: "Refuse it with a message that names it and what to do", because the reader opens
files that a text file names, which ADR 0079 rules out, and the message costs only the look at the
start of a file that no reader opened.

* When FFmpeg cannot open a file, seizurecheck reads its first 65,536 bytes. A first XML element with
  the local name `CompositionPlaylist` makes the error `DecodeError::CompositionPlaylist`. Its
  namespace tells the two packages apart: that of ST 429-7 and the older `PROTO-ASDCP-CPL` are
  digital cinema, and any other counts as IMF.
* For IMF the message says to export the whole composition as one video file and check that, or to
  check each MXF video track file. It says that a flash across the join of two track files is only
  checked in an export: flashes are counted over a second, and two files that pass alone can fail
  joined.
* For digital cinema it says that the pictures are in CIE XYZ, which seizurecheck does not measure,
  and to export a video file.

### Consequences

* Good, because the message names the file and the next step.
* Good, because no file is opened that nobody named.
* Bad, because a whole IMF composition needs an export or one run for each track file. A run on a
  track file also covers parts the composition leaves out, so a fail can be about pictures the
  composition does not show.
* Neutral, because an asset map or a packing list, the other XML files of a package, keeps the
  general message.

### Confirmation

`a_composition_playlist_is_refused_by_name` in `crates/seizurecheck-decode/tests/decode/imf.rs`, the
unit tests of `crates/seizurecheck-decode/src/composition_playlist.rs`, and
`a_composition_playlist_says_what_to_check_instead` in `crates/seizurecheck-cli/tests/cli.rs`.

## Pros and Cons of the Options

### Refuse it with a message that names it and what to do

seizurecheck recognises the root element and gives exit code 2 with its own message.

* Good, because it needs no XML reader beyond the start of the file.
* Bad, because the person has one more step to take.

### Read the composition through FFmpeg's IMF reader

The reader joins the parts of the track files as the playlist orders them.

* Good, because one run covers the composition, with the flashes across its joins.
* Bad, because the playlist decides which files are opened, by paths in the asset map.
* Bad, because FFmpeg marks the reader as experimental, and it reads no digital cinema package.

### Keep the general message

The file is one more XML file that no reader knows.

* Good, because there is nothing to maintain.
* Bad, because "Check that this is a complete video" sends the person to look for damage.

## More Information

The composition playlist of Meridian, which Netflix publishes as Open Content under CC BY 4.0, gives
the IMF message in a check by hand. The decision should be looked at again when a person asks for a
verdict on a whole composition: seizurecheck could then take the track files on the command line,
named by the person.
