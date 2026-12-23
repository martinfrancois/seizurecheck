# Scenes and scripts of the eighth motion attempt

Not for merge. The results are in the research page of the eighth attempt.

- `scenes.py`, `attack.py`: the generated scenes. `export.py` to `export8.py` write them as lossless files into `$S/att`.
- `core.py`, `today.py`, `coarse.py`, `residue2.py`, `repeat.py`, `m2.py`: the count and the ideas outside the detector.
- `pair.sh`, `cmp.py`: run a build with the review off and on, and compare every failure.

They read `S` (a working directory), `FF` (ffmpeg), `PY` (Python with numpy) and `SC` (the seizurecheck build).
