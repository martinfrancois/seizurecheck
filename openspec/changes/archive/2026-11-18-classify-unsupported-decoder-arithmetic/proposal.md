# Proposal

FFmpeg's typed refusal for unsupported legal arithmetic currently becomes a damaged-file
error. Preserve that distinction through the decoder API and command, without parsing log text.
This implements the error-classification part of [issue 145](https://github.com/martinfrancois/seizurecheck/issues/145).
It does not publish or pin a helper release, or implement coefficient saturation and a new IDCT.
