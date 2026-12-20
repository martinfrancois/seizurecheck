---
status: accepted
date: 2026-12-19
decision-makers: [implementing coding agent]
consulted: []
informed: [martinfrancois]
---

# Regenerate the decoder fixtures every week

## Context and Problem Statement

Alpine replaced FFmpeg 8.1.3-r0 with 8.1.4-r0 in its 3.24 repository.
[Issue 493](https://github.com/martinfrancois/seizurecheck/issues/493) records how this stopped
fixture generation even though the base image still had the pinned digest. The decoder tests
read committed files, so they kept passing. How do we detect a missing tool before the next
fixture change?

## Decision Drivers

* A fresh checkout needs to reproduce the committed files byte for byte.
* A change to a generator package needs a check independent of the decoded frame digests.

## Considered Options

* Pin the Alpine packages and regenerate weekly
* Publish a generator image by digest
* Build the encoders from source

## Decision Outcome

Chosen option: "Pin the Alpine packages and regenerate weekly", because the available packages
reproduce 676 of the 680 files exactly and leave the media data of the other four intact.

In `container-crop-around-a-flash.mp4` and the three MPEG-2 edit-list files that hide B pictures
or start at one, FFmpeg 8.1.4 omits a 27-byte descriptor in the MP4 `esds` box. Its 22 bytes of
MPEG-2 sequence data are already in `mdat`. The other differences are the lengths of the
enclosing descriptors and boxes.

### Consequences

* Good, because the check catches missing packages and changes to the encoded files.
* Bad, because the generator stops working when Alpine removes a pinned package. A maintainer
  still has to update the pin and check what changed.

### Confirmation

Run the [Decoder fixtures workflow](../../.github/workflows/decoder-fixtures.yml) by hand or
check Tuesday's run. After a package change, run `every_fixture_decodes_to_its_pinned_digest`
against the existing `digests.txt`.

## Pros and Cons of the Options

### Pin the Alpine packages and regenerate weekly

The workflow runs the same generator a contributor runs and checks the result with Git.

* Good, because a fresh runner also checks that the required downloads still work.
* Bad, because updates to dependencies of the pinned packages can change the result.

### Publish a generator image by digest

The project would distribute a copy of the finished image, including the encoders.

* Good, because a package disappearing from Alpine would leave the image usable.
* Bad, because the project would need to maintain the corresponding sources and notices for
  the GPL builds of FFmpeg and x264.

### Build the encoders from source

The generator would build a pinned FFmpeg and its encoder libraries before encoding.

* Good, because it would no longer need Alpine's FFmpeg package.
* Bad, because each encoder would need its own source pin and build recipe.
