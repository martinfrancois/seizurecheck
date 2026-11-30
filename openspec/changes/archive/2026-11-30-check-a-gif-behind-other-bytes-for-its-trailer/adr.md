## Decision review

[ADR 0312](../../../../docs/adr/0312-a-gif-behind-other-bytes-is-checked-for-its-trailer-from-its-signature.md)
records why the trailer check reads a GIF from its first signature rather than past ID3 tags or
refusing the file, the measurements with FFmpeg 9.0.2 and Chromium, and why the other image
formats need no change. It narrows ADR 0304.
