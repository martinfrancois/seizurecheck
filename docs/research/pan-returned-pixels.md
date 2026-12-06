# Returned pixels under a pan: three readings that were not adopted

Measured on 2026-11-29 for [issue 52](https://github.com/martinfrancois/seizurecheck/issues/52). A
steady pan across a photographed picket fence fails as a changing pattern, although every pixel of
the photograph only moves. This page holds three readings that would let such a pan flow, the
clips they were measured on, every number, and what a later attempt has to explain. None was
adopted: [ADR 0293](../adr/0293-returned-pixels-keep-counting-under-a-pan.md).

"Today" on this page is seizurecheck at `6913e59e`, which has the stage of
[ADR 0292](../adr/0292-turns-and-returns-do-not-count-where-the-stripes-are-shown-unchanged.md).
All thirteen clips of this page give the same findings and areas at `7e181e9b`, before that
stage, under the four rule sets with a pattern rule.

## What fails today

The clips are those of the issue: a crop of 448 by 64 pixels that moves one pixel per frame over
one photograph, 90 frames at 30 frames per second, lossless. The issue gives the photograph, its
licence and the recipe. The changing limit is 25% of the frame, more than 7,168 pixels.

Under ITU-R BT.1702-3 the pan has 10 changing failures, the largest with 8,402 pixels. The issue
measured that 8,083 of those pixels lie in tiles whose returned pixels alone reach half of the
tile's pattern pixels. A returned pixel is a place on the screen that left the
pattern and came back within half a second. A board that slides past leaves such places behind it
wherever the fence is not regular enough to hold six pairs of stripes. The same file also fails
the luminance flash check with 15,876 pixels, so its verdict is a failure with or without the
pattern finding.

A pan across drawn boards of 24 pixels and gaps of 12 fails for another reason: its flips have no
side in most tiles
([ADR 0117](../adr/0117-turning-patterns-and-pans-across-unequal-stripes-stay-partly-changing.md)).
No reading on this page was run on that case or on a pattern that turns.

## How it was run

The readings lived in one throwaway build that is not in the repository: seizurecheck with the stage
of ADR 0292 and each reading behind an environment variable. The readings were built one after
the other, and each run used the build as it was then. So no figure on this page can be run again
from the repository. The tiles of these clips are 8 pixels wide. The clips came from two scripts
outside the repository. The six of the issue follow its recipe, and the decoded frames of its
shadow control have the digest the issue states. Seven more start from the pan and add a change
of light that does not travel with the fence:

| Name | What is added to the pan |
| --- | --- |
| Blocks | Blocks of 56 columns that stay on the screen, at half exposure in linear light, odd and even blocks in turn every 5 frames |
| Blank | The same blocks, replaced by flat grey |
| Against | Bands of 31 columns at 0.3 of the exposure that move right one pixel per frame, against the pan |
| Sweep | A band of 24 rows at a quarter of the exposure that moves down 2 rows per frame |
| Rows | Half exposure on rows 20 to 43 in every other 5 frames |
| Small changes | The whole picture at 1, 0.92, 0.84 and 0.92 of the exposure in linear light, frame after frame. White at 200 cd/m2 changes by 16 cd/m2 from one frame to the next and by 32 cd/m2 over two |
| Large changes | The whole picture at 1, 0.9, 0.8, 0.7, 0.8 and 0.9 of the exposure |

The prediction for reading 1 was written down before its run: the pan loses its changing
failures, the pan with halved exposure keeps its 11, the held crop and the pan that stops keep
their stationary findings, and the shadow control keeps its 8,962 pixels. It held. The loss on
the small changes under reading 3 was predicted before that clip was drawn.

## What the stage shows of a pan

The stage of ADR 0292 gives the mean place of the rising and falling edges over 9 by 9 tiles,
along the axis the stripes cross more often. It asks for 64 tiles with rising edges and 64 with
falling ones before it gives a place. The figures here are over the 89 frames at which the
stage gave a step. In a pattern as small as this one, 16 to 42 of the 448 tiles of the frame
have that many around them in the pan, 58 to 92 in the shadow control and 34 in the held crop.

| Clip | Median step of those tiles per frame, in samples | Single tiles |
| --- | --- | --- |
| Pan | -1.03 to -1.07 | -1.01 to -1.10 at 73 frames; between -2.62 and 0.59 at the other 16, which are frames 71 to 86 counted from 0 |
| Fixed stripes under a moving shadow | 0.003 to 0.006 | -0.01 to 0.29 |
| Held crop | 0 | 0 |

The three readings ask for 24 tiles of each kind instead. From frame 15 on, counted from 0 and
the first with 15 steps behind it, 380 to 426 tiles of the pan then have a place, and 352 to 410
of them step one way over at least 15 frames. In the shadow control 32 to 64 of 419 to 442 do.

## The three readings

Each reading says when a tile is carried. In a carried tile the returned pixels do not count, and
everything else counts as today.

1. **One way.** The place steps the same way, by an eighth of a sample to 4 samples, at each of at
   least 15 frames of the turn memory, and the difference between the mean luminance of the light
   and the dark pattern pixels of the surroundings stays within 20 cd/m2 over the memory.
2. **One way, level per tile.** As 1, and the same difference stays within a floor in the tile and
   in each of its 8 neighbours. Floors of 20, 30, 40, 60 and 90 cd/m2 were run. The held crops and
   the blank blocks were run with 20 only.
3. **One way, each pixel equal to the one it came from.** As 1, and each pattern pixel is
   compared with the pixel of the frame before that the step says it came from. The step is the
   one measured a frame earlier, rounded to whole pixels, so a tile whose step rounds to no pixel
   is never carried. In the tile and in each neighbour, fewer than 1/16 of the compared pixels
   differ by 20 cd/m2 or more at every frame kept, except the two oldest.

Results under ITU-R as the number of changing failures and the largest area in pixels. "Same" is
the report of today. Bold marks a clip whose light changes and that loses changing failures or
changing area. Under Ofcom, ISO 9241-391 and NHK/JBA every clip fails in every run as well.
Ofcom gives the numbers of ITU-R. NHK/JBA gives other numbers of failures and other areas. ISO
gives other stationary areas, and no stationary finding for the bands that move against the pan
in any run. They are not listed.

| Clip | Today | 1 | 2, floor 20 | 2, floor 90 | 3 |
| --- | --- | --- | --- | --- | --- |
| Pan | 10, 8,402 | none | 10, 8,402 | 2, 7,489 | none |
| Pan, exposure halved every 5 frames | 11, 10,157 | same | same | same | same |
| Held crop | stationary 19,072, no changing | same | same | not run | same |
| Held crop, exposure halved every 5 frames | 1, 19,072 | same | same | not run | same |
| Pan for 30 frames, then held | 1, 8,082, then stationary 16,020 | stationary 16,020 only | same | stationary 16,020 only | stationary 16,020 only |
| Fixed stripes under a moving shadow | 1, 8,962 | same | same | same | same |
| Blocks | 8, 9,801 | **3, 8,089** | same | **8, 9,744** | same |
| Blank | none | same | same | not run | same |
| Against | 13, 13,226 and 2 stationary | **9, 11,146, no stationary** | same | same | same |
| Sweep | 13, 11,218 | same | same | same | same |
| Rows | 13, 10,167 | same | same | same | same |
| Small changes | 10, 8,907 | not run | not run | not run | **2, 8,085** |
| Large changes | 20, 9,196 | not run | not run | not run | same |

The luminance flash finding of every clip stays in every run.

## Why none was adopted

**Reading 1** clears the pan. The pan that stops loses the changing failure of its moving part
and keeps its stationary finding, and the other four clips of the issue keep their reports. But
it loses 5 of the 8 changing failures of the blocks and 4 of the 13 of the bands that move
against the pan. Light that changes in one half of the surroundings while it returns in the other
leaves the mean over 9 by 9 tiles where it was.

**Reading 2** has no floor that works. With 20 cd/m2 the pan keeps all 10 failures. With 90 the
pan still fails twice, and the blocks begin to lose area. A photograph that slides through a tile
changes the tile's levels as much as a change of light at that place does, so a level that is
read at a fixed place cannot tell the two apart.

**Reading 3** follows the picture. Of the thirteen clips ten keep the report of today. The pan
loses its changing failures and the pan that stops the one of its moving part, which is what the
reading is for. The small changes lose 8 of their 10. It was not adopted, for three reasons.

- It compares a frame with the frame before. Light that changes by less than 20 cd/m2 from one
  frame to the next adds up unseen, as in the small changes. Their 10 failures are the pan's own,
  and what that clip should give is open. The reading does not see light that changes slowly
  while the picture moves.
- It needs the step in whole pixels. A pan by a fraction of a pixel and any compressed footage
  give pixels that differ from the ones they came from at every edge. Neither was measured, and
  the two camera recordings of the issue have too little pattern area to decide anything.
- It was run on thirteen small clips only. The pattern tests, the encodes of
  [issue 205](https://github.com/martinfrancois/seizurecheck/issues/205) and the real footage were
  not run with it.

## What a later attempt has to explain

- The small changes. Either a reason why a pan under light that swings by 16% at 7.5 Hz may
  flow, or a comparison that follows a pixel over the whole turn memory instead of one frame.
- A pan by a fraction of a pixel, and one MPEG-2 or H.264 encode of the pan, with numbers.
- A camera recording of a pan whose motion is established independently and whose pattern covers
  enough of the frame, which the issue asks for.
- The fixed stripes under the moving shadow. That clip is itself a whole picture that moves one
  pixel per frame, so a comparison of carried pixels alone clears it. Readings 1 to 3 keep its
  finding only because its counted stripes show no step along the axis they cross. An earlier
  test on the endpoints of the counted stripe of each pixel lost 40 of its 67 changing frames
  (issue 52).
- The seven added clips, the pan with halved exposure, the stationary finding after the stop and
  the luminance flash findings keep their reports.
- How many tiles the surroundings need. 24 was taken because 64 leaves most of a small pattern
  without a place. The margin of the stationary encodes of issue 205 was measured with 64.
- The pan across unequal boards and the turning spokes of ADR 0117, which were not run.
