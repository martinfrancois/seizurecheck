//! Follows which pictures of an HEVC or VVC stream FFmpeg never returns where a new coded video
//! sequence starts inside the stream, as where a file joins two recordings. Why:
//! `docs/adr/0484-pictures-ffmpeg-drops-where-an-hevc-sequence-starts-are-counted.md` and
//! `docs/adr/0625-the-pictures-of-a-vvc-stream-that-ffmpeg-does-not-return-are-counted.md`.
//!
//! FFmpeg's decoder skips the leading pictures of a random access picture that starts a sequence
//! where they can depend on pictures before it (`decode_slice` in `libavcodec/hevc/hevcdec.c`,
//! `ff_vvc_set_new_ref` in `libavcodec/vvc/refs.c`). It also discards the pictures that still wait to
//! be shown, where that picture says not to output them (`ff_hevc_output_frames` in
//! `libavcodec/hevc/refs.c`, `ff_vvc_output_frame` in `libavcodec/vvc/refs.c`). It logs neither.
//!
//! Each packet gets a number that FFmpeg hands on to the frame it decodes from the packet. A picture
//! to be shown whose packet comes back with no frame was discarded.

use std::collections::{BTreeMap, VecDeque};

/// What FFmpeg dropped so far.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Dropped {
    /// How many pictures.
    pub(crate) pictures: u64,
    /// At how many starts of a sequence.
    pub(crate) places: u64,
}

/// Whether the edit list of the file shows a picture.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum InEdits {
    /// It does, or the file has no edit list.
    #[default]
    Shown,
    /// The picture has the media time `time`, at or before the start of the edit number `edit` and
    /// inside no other. The edit shows the last of these pictures, until the next one starts.
    AtTheStart { edit: usize, time: i64 },
    /// It does not.
    LeftOut,
}

/// A start of a sequence whose first frame has not come back.
#[derive(Debug)]
struct Start {
    /// The packet of the picture that starts it.
    packet: u64,
    /// The packets of its leading pictures that FFmpeg skips.
    skipped: Vec<u64>,
}

/// The pictures sent to FFmpeg that have not come back, and the starts of a sequence among them.
#[derive(Debug, Default)]
pub(crate) struct SequenceStarts {
    /// The number of the packet read last, from 1.
    packet: u64,
    /// Whether a picture was read.
    picture_read: bool,
    /// How many pictures to be shown came in each packet whose frames have not all come back.
    awaited: BTreeMap<u64, u64>,
    /// In the order of the stream.
    starts: VecDeque<Start>,
    /// How many starts of a sequence have had their first frame come back.
    passed: u64,
    /// The place and the number of the dropped pictures of each packet.
    missed: BTreeMap<u64, (u64, u64)>,
    /// How many pictures were dropped.
    dropped: u64,
    /// How many of them at each place, named by the starts passed before. The place 0 is the start of the
    /// stream.
    places: BTreeMap<u64, u64>,
    /// Whether the edit list shows the picture of the packet read last.
    in_edits: InEdits,
    /// The media time of the last picture at or before the start of each edit, and the packets of the
    /// pictures with that time.
    at_the_start: BTreeMap<usize, (i64, Vec<u64>)>,
}

impl SequenceStarts {
    /// Takes the next packet and gives it its number.
    pub(crate) fn packet(&mut self) {
        self.packet += 1;
    }

    /// Says whether the edit list of the file shows the picture of the packet read next. One it
    /// leaves out is not missing from what the file shows.
    pub(crate) fn next_in_edits(&mut self, in_edits: InEdits) {
        self.in_edits = in_edits;
    }

    /// The number of the packet read last.
    pub(crate) fn number(&self) -> u64 {
        self.packet
    }

    /// Takes a picture that starts a coded video sequence. [`Self::picture`] follows for it.
    pub(crate) fn start(&mut self) {
        // What comes before the first picture is the matter of `crate::stream_start`.
        if self.picture_read {
            self.starts.push_back(Start {
                packet: self.packet,
                skipped: Vec::new(),
            });
        }
    }

    /// Takes a picture FFmpeg decodes, and whether its header says that it is shown.
    pub(crate) fn picture(&mut self, shown: bool) {
        self.picture_read = true;
        if shown && self.shown_by_the_edits() {
            *self.awaited.entry(self.packet).or_default() += 1;
        }
    }

    /// Takes a leading picture FFmpeg skips after a start of a sequence, and whether its header says that
    /// it is shown.
    pub(crate) fn skipped(&mut self, shown: bool) {
        if !shown || !self.shown_by_the_edits() {
            return;
        }
        if let Some(start) = self.starts.back_mut() {
            start.skipped.push(self.packet);
        } else {
            // The frame of the start came back before.
            self.miss(self.packet, 1);
        }
    }

    /// Whether the edit list shows the picture read last, which its header says is shown, as far as
    /// the packets read so far tell. A picture before it that an edit started with until now is
    /// then left out.
    fn shown_by_the_edits(&mut self) -> bool {
        let (edit, time) = match self.in_edits {
            InEdits::Shown => return true,
            InEdits::LeftOut => return false,
            InEdits::AtTheStart { edit, time } => (edit, time),
        };
        let (last, packets) = self.at_the_start.entry(edit).or_insert((time, Vec::new()));
        if time < *last {
            return false;
        }
        let replaced = if time > *last {
            *last = time;
            std::mem::take(packets)
        } else {
            Vec::new()
        };
        packets.push(self.packet);
        for packet in replaced {
            self.leave_out(packet);
        }
        true
    }

    /// Whether a picture that FFmpeg decodes was read.
    pub(crate) fn picture_read(&self) -> bool {
        self.picture_read
    }

    /// Takes the picture of a packet out of the count, dropped or not.
    fn leave_out(&mut self, packet: u64) {
        self.awaited.remove(&packet);
        for start in &mut self.starts {
            start.skipped.retain(|&skipped| skipped != packet);
        }
        while self.missed.contains_key(&packet) {
            self.found(packet);
        }
    }

    /// Takes a frame FFmpeg returned, with the number of its packet. FFmpeg returns or discards
    /// every picture before the start of a sequence before the first frame after it.
    pub(crate) fn returned(&mut self, packet: u64) {
        while let Some(start) = self.starts.pop_front_if(|start| start.packet <= packet) {
            self.passed += 1;
            let after = self.awaited.split_off(&start.packet);
            for (missed, pictures) in std::mem::replace(&mut self.awaited, after) {
                self.miss(missed, pictures);
            }
            for skipped in start.skipped {
                self.miss(skipped, 1);
            }
        }
        if let Some(pictures) = self.awaited.get_mut(&packet) {
            *pictures -= 1;
            if *pictures == 0 {
                self.awaited.remove(&packet);
            }
        } else {
            self.found(packet);
        }
    }

    /// Counts the pictures before `packet` that were skipped or have not come back. They count at the
    /// start of a sequence passed last, or at the start of the stream where none was passed. One that
    /// comes back later leaves the count.
    pub(crate) fn miss_before(&mut self, packet: u64) {
        let after = self.awaited.split_off(&packet);
        for (missed, pictures) in std::mem::replace(&mut self.awaited, after) {
            self.miss(missed, pictures);
        }
        let mut passed = Vec::new();
        for start in &mut self.starts {
            passed.extend(start.skipped.extract_if(.., |skipped| *skipped < packet));
        }
        for skipped in passed {
            self.miss(skipped, 1);
        }
    }

    /// Takes the end of the stream, once FFmpeg returned its last frame.
    pub(crate) fn end(&mut self) {
        self.returned(u64::MAX);
        self.passed += 1;
        for (missed, pictures) in std::mem::take(&mut self.awaited) {
            self.miss(missed, pictures);
        }
    }

    /// Counts pictures of a packet as dropped at the start of a sequence passed last.
    fn miss(&mut self, packet: u64, pictures: u64) {
        self.missed.entry(packet).or_insert((self.passed, 0)).1 += pictures;
        *self.places.entry(self.passed).or_default() += pictures;
        self.dropped += pictures;
    }

    /// Takes one dropped picture of a packet, if there is one, out of the count.
    fn found(&mut self, packet: u64) {
        let Some((place, pictures)) = self.missed.get_mut(&packet) else {
            return;
        };
        let place = *place;
        *pictures -= 1;
        self.dropped -= 1;
        if *pictures == 0 {
            self.missed.remove(&packet);
        }
        if let Some(pictures) = self.places.get_mut(&place) {
            *pictures -= 1;
            if *pictures == 0 {
                self.places.remove(&place);
            }
        }
    }

    /// What FFmpeg dropped before the frame returned last, without [`Self::left_out_at_the_start`].
    pub(crate) fn dropped(&self) -> Dropped {
        let at_the_start = u64::from(self.places.contains_key(&0));
        Dropped {
            pictures: self.dropped - self.left_out_at_the_start(),
            places: self.places.len() as u64 - at_the_start,
        }
    }

    /// How many pictures were skipped or missed before a second sequence was passed.
    pub(crate) fn left_out_at_the_start(&self) -> u64 {
        self.places.get(&0).copied().unwrap_or_default()
    }
}

#[cfg(test)]
mod tests {
    use super::{Dropped, InEdits, SequenceStarts};

    /// Takes packets of one picture each: `S` starts a sequence, `L` is a leading picture FFmpeg
    /// skips and `l` one that is not shown, `H` is not shown and `P` is. The edit list leaves out
    /// `O` and the skipped leading picture `o`.
    fn stream(starts: &mut SequenceStarts, pictures: &str) {
        for picture in pictures.chars() {
            starts.packet();
            starts.next_in_edits(match picture {
                'O' | 'o' => InEdits::LeftOut,
                _ => InEdits::Shown,
            });
            match picture {
                'L' | 'l' | 'o' => starts.skipped(picture != 'l'),
                kind => {
                    if kind == 'S' {
                        starts.start();
                    }
                    starts.picture(kind != 'H');
                }
            }
        }
    }

    fn dropped(pictures: &str, returned: &[u64]) -> (Dropped, Dropped) {
        let mut starts = SequenceStarts::default();
        stream(&mut starts, pictures);
        for &packet in returned {
            starts.returned(packet);
        }
        let before_the_end = starts.dropped();
        starts.end();
        (before_the_end, starts.dropped())
    }

    const NONE: Dropped = Dropped {
        pictures: 0,
        places: 0,
    };

    #[test]
    fn a_stream_whose_pictures_all_come_back_drops_nothing() {
        // Packet 3 is shown before packet 2, and packet 6 says it is not shown.
        assert_eq!(dropped("SPPSPHP", &[1, 3, 2, 4, 5, 7]), (NONE, NONE));
    }

    #[test]
    fn skipped_leading_pictures_count_once_the_frame_of_their_start_comes_back() {
        let two = Dropped {
            pictures: 2,
            places: 1,
        };
        let mut starts = SequenceStarts::default();
        stream(&mut starts, "SPSLLP");
        starts.returned(1);
        starts.returned(2);
        assert_eq!(starts.dropped(), NONE);
        starts.returned(3);
        assert_eq!(starts.dropped(), two);
        starts.returned(6);
        starts.end();
        assert_eq!(starts.dropped(), two);
    }

    #[test]
    fn pictures_that_waited_when_a_sequence_started_count_with_its_leading_pictures() {
        let first = Dropped {
            pictures: 3,
            places: 1,
        };
        let both = Dropped {
            pictures: 4,
            places: 2,
        };
        // Packets 2 and 3 waited when packet 4 came, packet 7 when packet 8 came.
        assert_eq!(dropped("SPPSLPPSP", &[1, 4, 6, 8, 9]), (both, both));
        assert_eq!(dropped("SPPSLPPSP", &[1, 4, 6, 7, 8, 9]), (first, first));
    }

    #[test]
    fn pictures_that_never_come_back_count_at_the_end() {
        let end = |pictures, places| (NONE, Dropped { pictures, places });
        // The last sequence starts with a picture that does not come back.
        assert_eq!(dropped("SPS", &[1]), end(2, 2));
        assert_eq!(dropped("SPP", &[1, 2]), end(1, 1));
    }

    #[test]
    fn the_leading_pictures_after_a_start_whose_frame_came_back_count() {
        let mut starts = SequenceStarts::default();
        starts.packet();
        starts.start();
        starts.picture(true);
        starts.returned(1);
        for place in 1..=2 {
            stream(&mut starts, "S");
            starts.returned(starts.number());
            stream(&mut starts, "LL");
            let expected = Dropped {
                pictures: 2 * place,
                places: place,
            };
            assert_eq!(starts.dropped(), expected);
        }
    }

    #[test]
    fn a_picture_that_is_not_shown_or_that_the_edit_list_leaves_out_is_not_dropped() {
        assert_eq!(dropped("SHOSloP", &[1, 4, 7]), (NONE, NONE));
        let two = Dropped {
            pictures: 2,
            places: 1,
        };
        // Packet 2 waited, and the edit list ends between the leading pictures.
        assert_eq!(dropped("SPOSLoP", &[1, 4, 7]), (two, two));
        // A frame the edit list leaves out comes back all the same.
        assert_eq!(dropped("SOSP", &[1, 2, 3, 4]), (NONE, NONE));
    }

    /// What counts as dropped of a picture that comes back, one FFmpeg drops, the start of a
    /// sequence and a leading picture FFmpeg skips, where one edit starts at the media time 10. The
    /// times are those of the last three pictures, and the edit shows what comes after 10.
    fn dropped_before_an_edit(times: [i64; 3], leading_first: bool) -> u64 {
        let mut starts = SequenceStarts::default();
        let place = |time| match time {
            ..=10 => InEdits::AtTheStart { edit: 0, time },
            _ => InEdits::Shown,
        };
        starts.packet();
        starts.next_in_edits(place(0));
        starts.picture(true);
        starts.returned(1);
        for (index, time) in times.into_iter().enumerate() {
            starts.packet();
            starts.next_in_edits(place(time));
            match index {
                0 => starts.picture(true),
                1 => {
                    starts.start();
                    starts.picture(true);
                    if !leading_first {
                        starts.returned(3);
                    }
                }
                _ => starts.skipped(true),
            }
        }
        if leading_first {
            starts.returned(3);
        }
        starts.end();
        starts.dropped().pictures
    }

    #[test]
    fn an_edit_starts_with_the_last_picture_at_or_before_its_start() {
        for leading_first in [true, false] {
            let dropped = |times| dropped_before_an_edit(times, leading_first);
            // The edit shows the second dropped picture alone, then the start of the sequence.
            assert_eq!(dropped([4, 12, 8]), 1);
            assert_eq!(dropped([8, 12, 4]), 1);
            assert_eq!(dropped([4, 12, 10]), 1);
            // The start of the sequence, which comes back, replaces both before the edit.
            assert_eq!(dropped([4, 10, 8]), 0);
            assert_eq!(dropped([4, 9, 8]), 0);
            // Both lie inside the edit.
            assert_eq!(dropped([11, 13, 12]), 2);
        }
    }

    #[test]
    fn pictures_with_the_same_time_are_replaced_together() {
        // Two pictures wait and a sequence starts. The edit starts at 10.
        let dropped = |waiting: [i64; 2], start: i64, later: i64| {
            let mut starts = SequenceStarts::default();
            for (index, time) in [0, waiting[0], waiting[1], start, later].iter().enumerate() {
                starts.packet();
                starts.next_in_edits(InEdits::AtTheStart {
                    edit: 0,
                    time: *time,
                });
                if index == 3 {
                    starts.start();
                }
                starts.picture(true);
            }
            for packet in [1, 4, 5] {
                starts.returned(packet);
            }
            starts.end();
            starts.dropped()
        };
        assert_eq!(dropped([4, 4], 6, 8), NONE);
        assert_eq!(dropped([4, 6], 6, 8), NONE);
        // Nothing replaces the pictures of the latest time.
        let two = Dropped {
            pictures: 2,
            places: 1,
        };
        assert_eq!(dropped([8, 8], 6, 7), two);
    }

    #[test]
    fn a_picture_that_is_not_shown_starts_no_edit() {
        let mut starts = SequenceStarts::default();
        stream(&mut starts, "SPS");
        for (time, shown) in [(6, true), (8, false)] {
            starts.packet();
            starts.next_in_edits(InEdits::AtTheStart { edit: 0, time });
            starts.skipped(shown);
        }
        for packet in 1..=3 {
            starts.returned(packet);
        }
        assert_eq!(starts.dropped().pictures, 1);
    }
}
