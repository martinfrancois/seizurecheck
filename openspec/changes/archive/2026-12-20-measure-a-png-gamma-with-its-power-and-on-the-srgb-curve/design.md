# Design

## The gamma travels with the frames

The decoder already reads the `gAMA` chunk before the picture data (`stated_gamma` in
`crates/seizurecheck-decode/src/png.rs`). Where a frame carries no transfer tag, or code 4 or 5
without a `cICP` chunk, the gamma stands, and `Transfer::PngGamma` holds it with the frames.
`VideoInfo::png_gamma_tag` keeps the transfer function FFmpeg's tag named, Gamma22 or Gamma28, so
the command can measure it without copying FFmpeg's ranges.

## The table

`PhotometricModel::PngGamma` builds its table when the file is read: the exponent is one IEEE 754
division, 100,000 over the value, and the power is the `libm` one every table uses. A level above
white under an exponent above about 48 is held at `MAX_LIGHT`. A test pins the 8-bit and 16-bit
tables of 55,556, 50,994 and 45,554 by digest, computed with 60-digit decimals.

## The other displays

`crates/seizurecheck-cli/src/displays.rs` lists the other displays of a file: for a PNG gamma, FFmpeg's
display gamma and a television where its tag names one, then the sRGB curve. Each display is a
pass with `Options::transfer`, under the rule sets whose model of it is new: Ofcom and ISO
9241-391 measure Ofcom's curve once for code 4 and a television. `combined` joins the results
with `RuleSetResult::measured_on_displays`, which takes any number of displays, and the lenient
reading names the interpretation of a PNG gamma or of a television by the curve of the stated
result.
