# Design

`mark_edges` in `motion.rs` marks a tile turned when the edges of one frame agree on a way along
a direction against the way they last agreed on. It now keeps a second way per tile and
direction: the way the edges of both kinds went over the window, summed as for a flowing tile
and read by the same test (`flow_way`, which `went_one_way` now uses too). When that way is the
opposite of the one the tile kept, the tile turns, unless the edges of one frame turned to that
way along that direction and the pixels still read that turn: the window sees a turn that one
frame showed some frames later, and it is the same turn. A tile that holds no pattern pixel
forgets this way with the others, and takes none from the window while the window holds a frame
from before then.

ADR 0220 has the reason and the counts.
