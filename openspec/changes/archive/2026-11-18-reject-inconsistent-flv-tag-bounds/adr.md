# Decision review

ADR 0251, `docs/adr/0251-flv-tags-must-fit-and-agree-with-their-backward-sizes.md`, narrows
ADRs 0234 and 0222. A metadata size match alone does not show an FLV tag chain intact.
The check reads container framing only and leaves coded payloads with FFmpeg.
