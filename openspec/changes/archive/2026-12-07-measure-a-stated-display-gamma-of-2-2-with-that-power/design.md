# Design

## Context

`Transfer` in the core groups content by the display it is made for, and `PhotometricModel::for_content` picks the model from the transfer function and the display a rule set assumes for SDR video. The decoder put the gamma 2.2 of H.273 code 4 and the gamma 2.8 of code 5 into `Transfer::SdrVideo` (ADR 0075). FFmpeg's PNG decoder gives those codes to a `gAMA` chunk of 1 / 2.2 or 1 / 2.8.

## Goals / Non-Goals

**Goals:**

- The `gAMA`-only animated PNGs of issue 420 fail ITU-R, WCAG, the Trace proposal and NHK/JBA, as their `sRGB` and untagged twins do.
- The report names the transfer function the file states and the model each verdict used.
- Ofcom and ISO verdicts, and every result of a file with another transfer tag, stay as they are.

**Non-Goals:**

- Measuring one file on two displays. Issue 494 holds that.
- `gAMA` values FFmpeg gives no tag, and the `sRGB` plus `gAMA` case of issue 424.

## Decisions

`Transfer::Gamma22` is a new variant, and `PhotometricModel::Gamma22` is a table built from `V ^ 2.2` with white at 200 cd/m2, like the BT.1886 table with another exponent. `for_content` gives it under `SdrVideoDisplay::Bt1886` and gives the Ofcom table model under `SdrVideoDisplay::OfcomTable`. A model now says which transfer functions it measures (`measures`), because the Ofcom table model measures two. `Numbers::of` gives the new variant the numbers for SDR content.

Two interpretations name the choice, `gamma-2-2-content-on-a-gamma-2-2-display` and `gamma-2-2-content-on-the-ofcom-table`, relied on when the content states the gamma. They have the class of the other display interpretations: the lenient reading needs a second photometry.

The decoder maps `GAMMA22` to the new variant and leaves `GAMMA28` in the SDR video group. ADR 0332 has the counts behind both.

The report's `Curve` gets `gamma22`, and the mapping names the transfer function `bt470m`, FFmpeg's name for code 4.

## Risks / Trade-offs

- A video tagged code 4 that a television shows through a 2.4 power: 64 of 32,640 pairs of 8-bit greys are a transition there and not on the 2.2 power under ITU-R and WCAG, 53 under Trace and 51 under NHK/JBA. They counted before and do not count now. Issue 494 and the limits page hold it.
- FFmpeg gives code 4 to a range of `gAMA` values beside 1 / 2.2, and all are measured with 2.2. Issue 505 and the limits page hold it.
- The pinned digest of `colour-chunks-twice.mkv` changes, because the digest covers the name of the transfer function. Its samples are the same: with the old name put back into the hashed text, every pinned digest matches.
- The table digests are 18 new pins. They come from a script outside the code base that reproduces the 18 pinned BT.1886 digests.
