---
status: accepted
date: 2026-11-14
decision-makers: ["implementing coding agent, under martinfrancois's autonomy rule of 2026-11-13"]
consulted: []
informed: [martinfrancois, Future maintainers and coding agents working on this repository]
---

# The WTFPL of the FFmpeg bindings is accepted

## Context and Problem Statement

[ADR 0024](0024-ffmpeg-built-in-behind-a-small-interface.md) chose the crate `ffmpeg-next` to
call FFmpeg. It and its companion `ffmpeg-sys-next` are published under the WTFPL, version 2.
Their code becomes part of the seizurecheck program. `deny.toml` lists the licences the dependency
graph may carry, and the WTFPL is not among them. The same build brings in `libloading` under
the ISC licence, through the generator of the bindings, which runs only while building. seizurecheck
itself is under Apache-2.0 ([ADR 0020](0020-apache-2-0-licence.md)). Are the two licences
accepted?

## Decision Drivers

* `deny.toml` allows permissive licences that let seizurecheck be distributed under Apache-2.0 as
  one program with an LGPL build of FFmpeg, and no licence that restricts use or redistribution.
* An unusual licence should not become acceptable for every future crate without a look.
* The binding was chosen for its fit with the pinned FFmpeg build, and that still holds.

## Considered Options

* Accept the WTFPL for the two binding crates only, and add ISC to the allowed licences
* Add the WTFPL to the allowed licences
* Use a binding under another licence
* Write the bindings in this repository

## Decision Outcome

Chosen option: "Accept the WTFPL for the two binding crates only, and add ISC to the allowed
licences", because the WTFPL puts no condition on use, change or redistribution, so it cannot
conflict with Apache-2.0 or the LGPL, and an exception per crate keeps it a decision each time.

* `deny.toml` has an exception that allows `WTFPL` for `ffmpeg-next` and for `ffmpeg-sys-next`.
* `ISC` joins the allowed list. It is a permissive licence equal in effect to the MIT licence,
  and the rule in `deny.toml` already named it as one that may be added.

### Consequences

* Good, because the build that
  [ADR 0030](0030-ffmpeg-helper-repo-and-platform-verification.md) set up is used as it was
  tested.
* Good, because another crate under the WTFPL fails `cargo deny check` until someone decides.
* Bad, because the WTFPL has no warranty disclaimer and is not approved by the Open Source
  Initiative, and some organisations do not accept it in software they use. Such a user would
  have to ask the authors of the bindings for other terms, or seizurecheck would have to change the
  binding.
* Neutral, because the Free Software Foundation lists the WTFPL as a free licence compatible
  with the GPL.

### Confirmation

`cargo deny --locked check` passes, and fails when the exception is removed. The licence field of
both crates on crates.io reads `WTFPL`.

## Pros and Cons of the Options

### Accept the WTFPL for the two binding crates only, and add ISC to the allowed licences

An exception in `deny.toml` names the two crates, and the general list gains ISC.

* Good, because it changes nothing in the code.
* Bad, because the notices a release ships must list one more licence text.

### Add the WTFPL to the allowed licences

The licence would be accepted for any crate.

* Good, because it is one word in one list.
* Bad, because the next crate under it would arrive without anyone looking.

### Use a binding under another licence

`rsmpeg` and `rusty_ffmpeg` are bindings under the MIT licence.

* Good, because no new licence would be needed.
* Bad, because the pinned FFmpeg build is tested with `ffmpeg-next`, and neither alternative was
  tried with FFmpeg 9.0 or with the build's static libraries on Windows and macOS.

### Write the bindings in this repository

A build script would run the binding generator on FFmpeg's headers, and this crate would call
the raw functions.

* Good, because the only licences would be those of the generator.
* Bad, because the safe wrappers of `ffmpeg-next` that this crate uses would have to be written
  and maintained here, in unsafe code that reads untrusted files.
