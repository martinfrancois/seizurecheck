# Digest lists for the Trace tests

## trace-video-digests.csv

One checksum per Trace video, 346 rows. Columns: `set`, `test`, `frames` (the video's frame count,
padding included) and `sha3_256` (lower-case hex). The checksum is the SHA3-256 of the SHA3-256
digests of all the video's frames, each as 32 raw bytes, concatenated in frame order. The frame
digests are made as below.

## trace-frame-digests.csv

SHA3-256 digests of frames of every Trace definition in `vendor/pse-test-media`, as Trace's own
generator makes them. `tests/trace_frames.rs` renders the same frames and compares.

Columns: `set`, `test`, `frames` (the video's frame count, padding included), `frame` (the frame's
index from 0, padding included) and `sha3_256` (lower-case hex). For each definition the file
holds the first frame of each distinct picture and the last frame: 1,638 frames of 346 videos.

Each digest covers the frame's packed R'G'B' bytes, row by row from the top left, three bytes per
pixel, with no padding and no alpha.

### How the digests were made

Both runs followed Trace's generator logic independently of seizurecheck's renderer.
The first used Python 3.13.16, Pillow 13.0.0 and NumPy 2.5.4 on 2026-11-13.
After Trace [corrected four area masks](https://github.com/traceRERC/pse-test-media/pull/43),
we recomputed the eight affected video digests and 40 frame digests on 2026-12-19 with
Python 3.15.0, Pillow 13.0.0 and NumPy 2.5.5.

1. For each definition, read the generator settings from `video_config.json` (`padding: 10`), the
   background, and per layer the mask and the pattern.
2. For each pattern row index up to the longest pattern, recolour each layer whose pattern has
   that row as `generate_frames.py` does in `recolor_image`: open the mask with Pillow, convert
   it to RGBA, and set every pixel whose alpha is not 0 to the row's `r, g, b, a`. A layer whose
   pattern has ended is left out.
3. Composite as `merge_images` does: `Image.alpha_composite` of the recoloured layers in list
   order, then of the result over a new RGBA image filled with the background colour.
4. Drop the alpha channel, as OpenCV's `cv2.imread` in `generate_video.py` does when it reads the
   merged PNG back. Every composited pixel had an alpha of 255.
5. Put `padding` copies of the first frame before the sequence, as `generate_video.py` does.
6. Hash each frame's RGB bytes with `hashlib.sha3_256`. Write the selected frames' digests to
   `trace-frame-digests.csv` and each video's checksum to `trace-video-digests.csv`.

The same script also rendered every distinct frame a second way, by painting each layer's covered
pixels over the background in list order, and found the two identical for all 346 definitions.
The script is not part of the repository; the steps above are enough to rebuild it.

## pattern-video-digests.csv

One checksum per test of the pattern set, `docs/research/data/pattern-synthetic-set.json` in the
repository, 118 rows. Columns: `id`, `frames` and `sha3_256` (lower-case hex), made like the
checksums of `trace-video-digests.csv`: the SHA3-256 of the SHA3-256 digests of all the video's
frames, each as 32 raw bytes, concatenated in frame order. A frame's digest covers its packed
R'G'B' bytes, three equal bytes per pixel, row by row from the top left.

### How the digests were made

The digests come from the renderer of the throwaway prototype that measured the set, not from
seizurecheck's: Python 3.13.16 and NumPy 2.5.4, on 2026-11-14. It draws each frame from the
definition as `docs/research/pattern-prototype.md` describes under "Definition format", in NumPy
arrays of 64-bit integers, with NumPy's own `cos`, `arctan2` and `sqrt` for the sine, radial and
spiral patterns. `tests/pattern_frames.rs` renders every frame with seizurecheck's renderer and
compares. The two agree on all 118 videos, the three with floating point included.
