## Decision review

[ADR 0309](../../../../docs/adr/0309-the-pinned-ffmpeg-build-refuses-forbidden-mpeg-macroblock-syntax.md)
records why the checks live in the FFmpeg build and not in exported motion vectors or a
macroblock reader of seizurecheck's own, which five kinds of syntax are refused, which two
combinations stay unchecked and why, and the measurements against libmpeg2.
