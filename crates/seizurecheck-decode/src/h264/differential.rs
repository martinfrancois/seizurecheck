//! A differential test of the frame-number reader against FFmpeg's own H.264 decoder.
//!
//! The reader must hold the parameter sets FFmpeg holds, or it reads a frame number with another
//! width than FFmpeg. This test takes the sound sets of `h264-no-timestamps.h264`, whose frame
//! numbers have 4 bits, and a sequence parameter set 1 for 8-bit frame numbers with a picture
//! parameter set 0 that names it, and derives variants of those two sets: every bit turned over,
//! every cut, the bytes `00 00 01`, `00 00 02` and `00 00 03` at every place, bytes and units
//! right after the set, and the numbers and fields at their limits and one past them, each of
//! those picture parameter sets again with `00 00 01`, `00 00 02` and `00 00 03` at every place.
//! Each variant stands in seven places ([`Place`]): before the fifth slice in its packet, in a
//! packet of its own (where FFmpeg ends nearly every stream, see [`Place::OwnPacket`]), in a
//! configuration with start codes, in an MP4 configuration record, before the fifth slice in its
//! packet of units behind lengths, and in each of the two configurations again with a picture set
//! FFmpeg refuses before the fifth slice. A
//! variant unit with `00 00 01` inside stays one unit behind a length, as in an MP4 file, and a
//! unit that is no set stays after the set before it in a record.
//!
//! The seed stream loses its frame 6, after the variant, so every stream holds a gap the reader
//! must report or pass over as the set FFmpeg holds asks. Pairs of sequence parameter sets 1 that
//! differ in whether they allow gaps, the second with its header byte changed, test that. FFmpeg
//! logs the gap either way, so each pair comes again with 8 and 12 bits, where FFmpeg's numbers
//! show which of the two it holds. So does a sequence set 1 that allows gaps, with a picture set
//! naming it and then the seed's picture set 0 with its header byte changed, which comes again
//! with 8 bits. The test judges the first gap the reader reports in each such 4-bit stream by
//! the set FFmpeg holds, wherever the reader reads FFmpeg's numbers.
//!
//! FFmpeg decodes each stream with `debug=pict`, which logs the frame number of each slice whose
//! header it takes (`crate::ffi::h264_oracle`). The reader reads the same packets. A slice read
//! with 4 bits where FFmpeg read 8, or the other way round, gives frame numbers that can report a
//! gap FFmpeg does not see or hide one, so the two must read the same numbers, packet by packet. An
//! error FFmpeg logs or returns while it reads the variant, or the header of the slice after it,
//! ends the decoding in seizurecheck, unless the reader reported a gap before it, so nothing is
//! compared then. An error after that comes from the slice data, which was written for the seed's
//! 4-bit sets: every packet before the error's is still compared, and after it the packets whose
//! slices FFmpeg logged.
//!
//! A second test puts a data partition A in place of a lost frame and compares the first gap the
//! reader reports with the first one FFmpeg logs.
//!
//! The reader does not yet hold the sets FFmpeg holds in every stream (issue 27). The tests pin
//! where it reads otherwise than FFmpeg, stream by stream, so that a change to the reader shows
//! which streams it moves towards FFmpeg's reading and which away from it.
//!
//! The test builds its streams with its own bit reader and writer, not the reader's, so a
//! mistake in the reader's parsing cannot hide in the test. The variants are generated in a
//! fixed order, from the sets above and those of the seed file.

use std::borrow::Cow;
use std::fmt::Write as _;

use super::{FrameNumbers, Gap};
use crate::ffi::h264_oracle::{self, Failure, Reading};

/// The stream whose sets the variants derive from: nine pictures, one slice each, the first
/// with its sequence and picture parameter sets, numbered with 4 bits.
const SEED_STREAM: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/tests/fixtures/media/h264-no-timestamps.h264"
);

/// Sequence parameter set 1 of the seed stream's profile, with 8-bit frame numbers.
const EIGHT_BIT_SEQUENCE: [u8; 27] = [
    0x67, 0xF4, 0x00, 0x0A, 0x4B, 0x8A, 0xC8, 0xFF, 0x2C, 0xD4, 0x04, 0x04, 0x05, 0x00, 0x00, 0x03,
    0x00, 0x01, 0x00, 0x00, 0x03, 0x00, 0x32, 0x0F, 0x12, 0x26, 0x48,
];

/// Picture parameter set 0 naming sequence parameter set 1, with the seed's other fields.
const EIGHT_BIT_PICTURE: [u8; 6] = [0x68, 0xAA, 0xF0, 0x1A, 0xF2, 0xC0];

/// The seed's picture parameter set 0, which names its sequence parameter set 0 of 4-bit frame
/// numbers; the test checks it against the seed stream.
const FOUR_BIT_PICTURE: [u8; 5] = [0x68, 0xEB, 0xC0, 0x6B, 0xCB];

/// The slice before which a variant stands, counted from 0.
const VARIANT_BEFORE_SLICE: usize = 4;

/// The picture the seed stream loses, counted from 0, after the variant: a reader that holds a
/// set of another width or with gaps allowed reports the gap from 5 to 7 otherwise than FFmpeg's
/// numbers show it.
const LOST_PICTURE: usize = 6;

/// The header byte of the test's sequence parameter sets.
const SEQUENCE_HEADER: u8 = 0x67;

/// Unit types.
const SEQUENCE_SET: u8 = 7;
const PICTURE_SET: u8 = 8;
const IDR_SLICE: u8 = 5;
const SLICE: u8 = 1;
const ACCESS_UNIT_DELIMITER: [u8; 2] = [0x09, 0xF0];
/// A picture parameter set 0 that names the sequence parameter set 0 and asks for two slice
/// groups, which FFmpeg refuses with a warning, keeping the picture parameter set 0 it holds.
const REFUSED_PICTURE: [u8; 3] = [0x68, 0xC5, 0x80];

/// Where a variant stands.
#[derive(Clone, Copy, Debug)]
enum Place {
    /// In the packet of the fifth slice, before it.
    InPacket,
    /// In a packet of its own, before the packet of the fifth slice. FFmpeg logs the error
    /// "no frame!" for a packet without a slice (`h264_decode_frame` in `libavcodec/h264dec.c`),
    /// which ends the decoding in seizurecheck, so here the test checks that FFmpeg ends the stream.
    /// It does for every variant but those whose last unit is an end of sequence, such as the
    /// picture set whose header 68 has bit 1 turned over, 6A: FFmpeg returns for that packet
    /// without the error.
    OwnPacket,
    /// In a configuration with start codes, after the seed's sets.
    StartCodes,
    /// In an MP4 configuration record with the seed's sets, with packets of 4-byte lengths: a
    /// sequence set of the variant after the seed's sequence set and before its picture set
    /// (see `record`).
    Record,
    /// In the packet of the fifth slice, before it, each unit behind a 4-byte length, with the
    /// seed's sets in an MP4 configuration record.
    LengthPacket,
    /// As in [`Place::StartCodes`], and [`REFUSED_PICTURE`] before the fifth slice, so that
    /// what the reader holds after the variant meets a set FFmpeg refuses.
    StartCodesThenRefused,
    /// As in [`Place::Record`], and [`REFUSED_PICTURE`] before the fifth slice.
    RecordThenRefused,
}

impl Place {
    /// How many slices FFmpeg can log among the variant's units here: in a packet, each unit of
    /// a slice type whose header lacks the top bit; in a configuration, none, since FFmpeg reads
    /// only sets there. FFmpeg can refuse such a unit before it logs it, such as a sequence set
    /// whose header 67 has bit 1 turned over: an error of FFmpeg's at the slice after it then
    /// ends the stream, and so does a later one in that packet, which errs towards comparing
    /// less.
    fn slices_in(self, variant: &Variant) -> usize {
        match self {
            Self::InPacket | Self::OwnPacket | Self::LengthPacket => variant
                .units
                .iter()
                .filter(|unit| {
                    unit.first().is_some_and(|&header| {
                        header & 0x80 == 0 && matches!(header & 0x1F, SLICE | IDR_SLICE)
                    })
                })
                .count(),
            Self::StartCodes
            | Self::Record
            | Self::StartCodesThenRefused
            | Self::RecordThenRefused => 0,
        }
    }

    /// How many slices FFmpeg reads before the variant's units here.
    fn slices_before(self) -> usize {
        match self {
            Self::InPacket | Self::OwnPacket | Self::LengthPacket => VARIANT_BEFORE_SLICE,
            Self::StartCodes
            | Self::Record
            | Self::StartCodesThenRefused
            | Self::RecordThenRefused => 0,
        }
    }
}

/// A variant: the units that stand together where the variant is placed.
struct Variant {
    name: String,
    units: Vec<Vec<u8>>,
}

/// One stream: its configuration and its packets.
struct Stream<'a> {
    configuration: Cow<'a, [u8]>,
    packets: Vec<Cow<'a, [u8]>>,
}

/// What FFmpeg and the reader made of a variant.
#[derive(Debug, PartialEq, Eq)]
enum Outcome {
    /// Both read these numbers, and the reader reported this first gap.
    Same(Vec<u32>, Option<FirstGap>),
    /// FFmpeg logged an error while it read the variant's units or the header of the slice after
    /// them, before it logged that slice. The error ends the decoding in seizurecheck, so nothing
    /// after it changes a result. With it, the numbers of the slices FFmpeg logged before it,
    /// each with its packet.
    Ended(Failure, Vec<(usize, u32)>),
    /// The numbers FFmpeg read and the ones the reader read, `None` where it read none, each with
    /// the packet it stands in, counted from 0. A
    /// difference can report a gap FFmpeg's reading does not have, or miss one. An error FFmpeg
    /// logs after it logged a slice does not count: in this test it comes from slice data made
    /// for the seed's 4-bit sets, and a real stream holds slices made for the sets it holds.
    Differ(
        Vec<(usize, u32)>,
        Vec<(usize, Option<u32>)>,
        Option<FirstGap>,
    ),
}

/// The first gap the reader reported: the packet, counted from 0, and the two numbers.
type FirstGap = (usize, u32, u32);

/// The number before the gap and the number found.
fn numbers_of(gap: Gap) -> (u32, u32) {
    let (Gap::Skipped { previous, found } | Gap::Repeated { previous, found }) = gap;
    (previous, found)
}

#[test]
fn where_the_reader_reads_otherwise_than_ffmpeg_for_a_variant_of_the_sets_is_pinned() {
    let seed = SeedStream::read();
    let seed_numbers = seed_numbers_as_ffmpeg_reads_them(&seed);

    // `SEIZURECHECK_DIFFERENTIAL_DUMP=1` prints every stream's result, to compare a run of this test
    // on a changed reader, stream by stream.
    let dump = std::env::var_os("SEIZURECHECK_DIFFERENTIAL_DUMP").is_some();
    let mut report = String::new();
    let mut every = String::new();
    let places = [
        Place::InPacket,
        Place::OwnPacket,
        Place::StartCodes,
        Place::Record,
        Place::LengthPacket,
        Place::StartCodesThenRefused,
        Place::RecordThenRefused,
    ];
    let mut counts = [[0_u32; 4]; 7];
    let all = variants();
    assert_eq!(all.len(), 5321);
    let outcomes = outcomes(&seed, &all, &places);
    let (judged, gaps_otherwise) = gaps_against_the_set_ffmpeg_holds(&all, &outcomes, &places);
    for (variant, found) in all.iter().zip(outcomes) {
        for (index, (place, found)) in places.into_iter().zip(found).enumerate() {
            let found_line = format!("{found:?}");
            let (kind, line) = match found {
                // FFmpeg read the seed's numbers as far as it read. A set that changes only
                // whether gaps are allowed reads them too, which the twins below tell apart.
                Outcome::Same(numbers, _) if seed_numbers.starts_with(&numbers) => (0, None),
                Outcome::Same(..) => (1, None),
                Outcome::Ended(..) => (2, None),
                Outcome::Differ(ffmpeg, reader, gap) => (
                    3,
                    Some(format!(
                        "{} {place:?}: FFmpeg {ffmpeg:?}, reader {reader:?}, gap {gap:?}",
                        variant.name
                    )),
                ),
            };
            // Every stream with its result, for the comparison with a changed reader.
            if dump {
                eprintln!("ALL {} {place:?}: {found_line}", variant.name);
            }
            let _ = writeln!(every, "{} {place:?}: {found_line}", variant.name);
            counts[index][kind] += 1;
            if let Some(line) = line {
                let _ = writeln!(report, "{line}");
            }
        }
    }
    for (place, [kept, other, ended, differ]) in places.iter().zip(counts) {
        eprintln!(
            "{place:?}: read as the seed {kept}, read otherwise {other}, ended by an error \
             {ended}, different {differ}"
        );
    }
    let [kept, other, ended, differ] = counts.iter().fold([0; 4], |sum, place| {
        std::array::from_fn(|kind| sum[kind] + place[kind])
    });
    eprintln!(
        "read as the seed {kept}, read otherwise {other}, ended by an error {ended}, different \
         {differ}\n{report}"
    );
    // Per place: the streams read as the seed, read otherwise, ended by an error, and read
    // otherwise than FFmpeg. Each place but a packet of its own has many of each kind, so the
    // comparison covers keeping the older sets, taking the new ones and refusing the stream.
    // FFmpeg ends all but seven streams of a packet of its own, see [`Place::OwnPacket`]; the
    // reader reads one of those seven otherwise.
    assert_eq!(
        counts,
        [
            [267, 1233, 3000, 821],
            [4, 2, 5314, 1],
            [268, 1170, 3141, 742],
            [1330, 740, 2824, 427],
            [588, 747, 2998, 988],
            [267, 31, 3141, 1882],
            [1330, 31, 2824, 1136],
        ]
    );
    // The streams the reader reads otherwise than FFmpeg, each line with the whole result, packet
    // by packet: sets numbered 32 to 34, units with the top header bit, a configuration with
    // start codes that holds a set FFmpeg refuses, picture parameter sets FFmpeg refuses for
    // their fields, and damaged sets FFmpeg finishes from the bytes after them (issues 27, 330,
    // 334). A change in any of them changes the digest.
    let mut differing: Vec<&str> = report.lines().collect();
    differing.sort_unstable();
    assert_eq!(
        (differing.len(), digest(differing.join("\n").as_bytes())),
        (5997, 0xa156_9336_cf92_a11d)
    );
    // The streams of `header_variants` where the reader reads FFmpeg's numbers but reports the
    // gap otherwise than the sequence parameter set FFmpeg holds asks, of those whose twin with
    // wider sets shows that set.
    assert_eq!(
        (
            judged,
            gaps_otherwise.lines().count(),
            digest(gaps_otherwise.as_bytes())
        ),
        (560, 158, 0x36d3_7947_52de_a669)
    );
    // Every stream's result: FFmpeg's error for a stream it ends, with its packet and the
    // slices FFmpeg logged before it; else FFmpeg's numbers and the first gap the reader
    // reports where both read the same, or both readings in full where they differ. Where both
    // read the same after an error of FFmpeg's past the slice after the variant, a number the
    // reader reads in a packet FFmpeg logged no slice of is not in it. A change to the first gap
    // needs the comparison with the stream's 8- and 12-bit twin in `header_variants`, which
    // shows the set FFmpeg holds.
    assert_eq!(digest(every.as_bytes()), 0x2105_c207_e0d9_c3f9);
}

/// The number FFmpeg reads from the fifth slice of the seed, which holds the frame number 4 in 4
/// bits, with each width of frame numbers the twins of `header_variants` use.
const FIFTH_SLICE_READ_WITH: [(u32, u32); 3] = [(4, 4), (8, 69), (12, 1111)];

/// Judges the first gap the reader reports in each 4-bit stream of `header_variants` against the
/// set FFmpeg holds, which the same stream with wider sets shows: FFmpeg reads the fifth slice
/// with 4 bits when it holds the seed's sequence parameter set 0, which allows no gaps, with 8
/// bits when it holds the first set 1, and with 12 bits when it holds the second of a pair. Gives how
/// many streams it could judge, and a line for each where the reader reads FFmpeg's numbers but
/// reports the lost frame otherwise than that set asks.
fn gaps_against_the_set_ffmpeg_holds(
    all: &[Variant],
    outcomes: &[Vec<Outcome>],
    places: &[Place],
) -> (usize, String) {
    let by_name: std::collections::HashMap<&str, &Vec<Outcome>> = all
        .iter()
        .map(|variant| variant.name.as_str())
        .zip(outcomes)
        .collect();
    let mut judged = 0;
    let mut report = String::new();
    for (variant, found) in all.iter().zip(outcomes) {
        let Some((twin, first_allows, second_allows)) = twin_of(&variant.name) else {
            continue;
        };
        let Some(twin_found) = by_name.get(twin.as_str()) else {
            continue;
        };
        for ((place, found), twin_found) in places.iter().zip(found).zip(twin_found.iter()) {
            // The fifth slice FFmpeg logged, wherever its packet stands.
            let fifth = match twin_found {
                Outcome::Same(numbers, _) => numbers.get(VARIANT_BEFORE_SLICE).copied(),
                Outcome::Differ(ffmpeg, ..) => {
                    ffmpeg.get(VARIANT_BEFORE_SLICE).map(|&(_, number)| number)
                }
                Outcome::Ended(..) => None,
            };
            let width = fifth.and_then(|fifth| {
                FIFTH_SLICE_READ_WITH
                    .iter()
                    .find(|&&(_, read)| read == fifth)
                    .map(|&(width, _)| width)
            });
            let allows = match width {
                Some(4) => false,
                Some(8) => first_allows,
                Some(12) => second_allows,
                _ => continue,
            };
            let Outcome::Same(_, gap) = found else {
                continue;
            };
            judged += 1;
            // A set that allows no gaps asks for the gap from 5 to 7 in the packet of the seed's
            // frame 7, which a packet of its own moves one on.
            let lost_at = LOST_PICTURE + usize::from(matches!(place, Place::OwnPacket));
            let asked = (!allows).then_some((lost_at, 5, 7));
            if *gap != asked {
                let _ = writeln!(
                    report,
                    "{} {place:?}: FFmpeg holds the {}-bit set, which allows gaps: {allows}; \
                     the reader's first gap {gap:?}",
                    variant.name,
                    width.unwrap_or_default()
                );
            }
        }
    }
    (judged, report)
}

/// The name of the twin with wider sets of a 4-bit stream of `header_variants`, whether its first
/// set 1 allows gaps, and whether its second does (a stream with one set 1 has no second, which
/// FFmpeg's 12-bit reading never shows); `None` for any other variant.
fn twin_of(name: &str) -> Option<(String, bool, bool)> {
    if let Some(rest) = name.strip_prefix("SPS 1 of 4 bits, gaps ") {
        let first_allows = rest.starts_with("true");
        let rest = rest.split_once(", then of 4 bits with gaps ")?;
        let twin = format!(
            "SPS 1 of 8 bits, gaps {}, then of 12 bits with gaps {}",
            rest.0, rest.1
        );
        return Some((twin, first_allows, !first_allows));
    }
    let rest = name.strip_prefix("SPS 1 of 4 bits with gaps, ")?;
    Some((format!("SPS 1 of 8 bits with gaps, {rest}"), true, false))
}

/// Checks that the test sees what FFmpeg holds, with the seed alone and with the 8-bit sets
/// unchanged, and gives the numbers FFmpeg reads from the seed.
fn seed_numbers_as_ffmpeg_reads_them(seed: &SeedStream) -> Vec<u32> {
    assert_eq!(seed.sets()[1], FOUR_BIT_PICTURE);
    let mut seed_numbers: Vec<u32> = (0..9).collect();
    seed_numbers.remove(LOST_PICTURE);
    let none = Variant {
        name: "none".into(),
        units: vec![],
    };
    let plain = seed.with(&none, Place::InPacket);
    let reading = h264_oracle::reading(&plain.configuration, &plain.packets);
    // FFmpeg reads 7 after 5, where the seed lost picture 6, and so does the reader.
    assert_eq!(
        reading,
        Reading {
            numbers: seed_numbers.iter().copied().enumerate().collect(),
            error: None,
            gaps: vec![(LOST_PICTURE, 7, 5)],
            partitions: vec![],
        }
    );
    assert_eq!(
        outcome(seed, &none, Place::InPacket),
        Outcome::Same(seed_numbers.clone(), Some((LOST_PICTURE, 5, 7)))
    );
    let taken = Variant {
        name: "8-bit sets".into(),
        units: vec![EIGHT_BIT_SEQUENCE.to_vec(), EIGHT_BIT_PICTURE.to_vec()],
    };
    // From the fifth slice on, the 4-bit numbers 4 to 8 read with 8 bits.
    assert_eq!(
        outcome(seed, &taken, Place::InPacket),
        Outcome::Same(vec![0, 1, 2, 3, 69, 85, 117, 133], Some((5, 69, 85)))
    );
    seed_numbers
}

/// The outcome of each variant in each place, in their order. FFmpeg's log goes to a trace of
/// each thread, so the streams decode on several threads.
fn outcomes(seed: &SeedStream, all: &[Variant], places: &[Place]) -> Vec<Vec<Outcome>> {
    let threads = std::thread::available_parallelism().map_or(1, std::num::NonZero::get);
    std::thread::scope(|scope| {
        let workers: Vec<_> = all
            .chunks(all.len().div_ceil(threads))
            .map(|chunk| {
                scope.spawn(move || {
                    chunk
                        .iter()
                        .map(|variant| {
                            places
                                .iter()
                                .map(|&place| outcome(seed, variant, place))
                                .collect()
                        })
                        .collect::<Vec<Vec<Outcome>>>()
                })
            })
            .collect();
        workers
            .into_iter()
            .flat_map(|worker| worker.join().expect("a worker of the test"))
            .collect()
    })
}

/// The 64-bit FNV-1a hash of `data`, which stays the same from one build to the next.
fn digest(data: &[u8]) -> u64 {
    data.iter().fold(0xcbf2_9ce4_8422_2325, |hash, &byte| {
        (hash ^ u64::from(byte)).wrapping_mul(0x0100_0000_01b3)
    })
}

#[test]
fn where_the_reader_finds_another_gap_than_ffmpeg_around_a_data_partition_is_pinned() {
    let seed = SeedStream::read();
    let mut cases = Vec::with_capacity(1 + 2 * 34 * 3 * 2);
    cases.push((None, false));
    for header in [0x02, 0x42] {
        for slice_type in 0..=33 {
            for number in [5, 6, 7] {
                for own_packet in [false, true] {
                    cases.push((Some((header, slice_type, number)), own_packet));
                }
            }
        }
    }
    let threads = std::thread::available_parallelism().map_or(1, std::num::NonZero::get);
    let results: Vec<_> = std::thread::scope(|scope| {
        let workers: Vec<_> = cases
            .chunks(cases.len().div_ceil(threads))
            .map(|chunk| {
                scope.spawn(|| {
                    chunk
                        .iter()
                        .map(|&(partition, own_packet)| {
                            check_data_partition(&seed, partition, own_packet)
                        })
                        .collect::<Vec<_>>()
                })
            })
            .collect();
        workers
            .into_iter()
            .flat_map(|worker| worker.join().expect("a worker of the test"))
            .collect()
    });
    let mut report = String::new();
    let mut differing = String::new();
    let mut gap_first = String::new();
    let mut compared = 0;
    let mut ended = 0;
    for result in results {
        report.push_str(&result.report);
        differing.push_str(&result.differing);
        gap_first.push_str(&result.gap_first);
        if result.ended {
            ended += 1;
        } else {
            compared += 1;
        }
    }
    // Every partition in the packet of frame 7 is compared, and the stream without one.
    assert_eq!(compared, 2 * 34 * 3 + 1, "{report}");
    assert_eq!(ended, 2 * 34 * 3, "{report}");
    assert!(report.is_empty(), "{report}");
    // FFmpeg skips every data partition A (`decode_nal_units` in `libavcodec/h264dec.c`). The
    // reader takes the frame number of a partition others depend on, so one carrying 6, the
    // number of the lost frame, hides the gap; and it reads the slice types 32 and 33 as no
    // slice type, which clears the number before and hides the gap too. Each such stream, as a
    // digest.
    assert_eq!(
        (differing.lines().count(), digest(differing.as_bytes())),
        (44, 0x9913_1ad3_76a3_d501)
    );
    // The partitions in a packet of their own where the reader reports a gap before FFmpeg's
    // "no frame!": those carrying 7, of the slice types 0 to 31 under both headers, where it
    // reports 5 to 7 in packet 6. As a digest.
    assert_eq!(
        (gap_first.lines().count(), digest(gap_first.as_bytes())),
        (64, 0xc59f_9dce_e1bd_6b99),
        "{gap_first}"
    );
}

struct PartitionCheck {
    report: String,
    differing: String,
    gap_first: String,
    ended: bool,
}

fn check_data_partition(
    seed: &SeedStream,
    partition: Option<(u8, u32, u32)>,
    own_packet: bool,
) -> PartitionCheck {
    let mut report = String::new();
    let mut differing = String::new();
    let mut gap_first = String::new();
    // The seed lost frame 6; its place is the one of the packet of frame 7.
    let mut packets: Vec<Cow<'_, [u8]>> = seed
        .start_code_packets
        .iter()
        .map(|packet| Cow::Borrowed(packet.as_slice()))
        .collect();
    if let Some((header, slice_type, number)) = partition {
        let mut bits = BitWriter::default();
        bits.unsigned(0);
        bits.unsigned(slice_type);
        bits.unsigned(0);
        bits.bits(number, 4);
        bits.0.push(true);
        let unit = unit(header, &bits.0);
        if own_packet {
            packets.insert(LOST_PICTURE, Cow::Owned(with_start_codes(&[unit])));
        } else {
            let mut combined = with_start_codes(&[unit]);
            combined.extend_from_slice(&seed.start_code_packets[LOST_PICTURE]);
            packets[LOST_PICTURE] = Cow::Owned(combined);
        }
    }
    let ffmpeg = h264_oracle::reading(&[], &packets);
    // A packet of a partition alone holds no picture, and FFmpeg logs "no frame!" for
    // it, which ends the decoding in seizurecheck unless the reader's gap came first, as it
    // does for a partition the reader takes with the number 7. In the packet of frame 7
    // FFmpeg logs no error.
    let no_frame = ffmpeg.error.as_ref().is_some_and(|failure| {
        failure.packet == Some(LOST_PICTURE) && failure.message == "no frame!"
    });
    // FFmpeg met the partition in its place, not some other unit without a picture.
    let met = if partition.is_some() {
        vec![LOST_PICTURE]
    } else {
        vec![]
    };
    if ffmpeg.partitions != met {
        let _ = writeln!(
            report,
            "{partition:?}: FFmpeg met partitions in {:?}",
            ffmpeg.partitions
        );
    }
    if ffmpeg.error.is_some() != own_packet || (own_packet && !no_frame) {
        let _ = writeln!(
            report,
            "{partition:?} own packet {own_packet}: FFmpeg error {:?}",
            ffmpeg.error
        );
    }
    let mut reader = FrameNumbers::new(&[]);
    // The first gap ends the decoding in seizurecheck.
    let found = packets
        .iter()
        .enumerate()
        .find_map(|(index, packet)| Some((index, reader.packet(packet).err()?)))
        .map(|(index, gap)| {
            let (previous, found) = numbers_of(gap);
            (index, found, previous)
        });
    if ffmpeg.error.is_some() {
        // seizurecheck reads a packet before FFmpeg does, so a gap the reader reports up to
        // the packet of FFmpeg's error ends the decoding first.
        if let Some(gap) = found.filter(|&(packet, ..)| packet <= LOST_PICTURE) {
            let _ = writeln!(gap_first, "{partition:?}: reader {gap:?}");
        }
        return PartitionCheck {
            report,
            differing,
            gap_first,
            ended: true,
        };
    }
    // FFmpeg's first gap, in the packet it logged it in.
    let expected = ffmpeg.gaps.first().copied();
    // FFmpeg skips every partition, so it finds the gap 5 to 7 in each stream, at frame
    // 7 in the place of the lost frame.
    if expected != Some((LOST_PICTURE, 7, 5)) {
        let _ = writeln!(report, "{partition:?}: FFmpeg found {:?}", ffmpeg.gaps);
    }
    if found != expected {
        let _ = writeln!(
            differing,
            "{partition:?} own packet {own_packet}: FFmpeg {:?}, reader {found:?}",
            ffmpeg.gaps
        );
    }
    PartitionCheck {
        report,
        differing,
        gap_first,
        ended: false,
    }
}

/// The seed stream, with its constant packet layouts pre-serialised once.
struct SeedStream {
    /// The seed's own sequence and picture parameter sets.
    sets: Vec<Vec<u8>>,
    /// The seed's sets as a start-code configuration prefix.
    sets_start_codes: Vec<u8>,
    /// The seed's sets as an MP4 configuration record.
    record_of_sets: Vec<u8>,
    /// All packets serialised with start codes, packet 0 holding the seed's sets.
    start_code_packets: Vec<Vec<u8>>,
    /// Packet 0 without the seed's sets, serialised with start codes.
    start_code_packet0_no_sets: Vec<u8>,
    /// Packet 4 with [`REFUSED_PICTURE`] before its slice, serialised with start codes.
    start_code_packet4_refused: Vec<u8>,
    /// All packets serialised with 4-byte lengths, packet 0 without the seed's sets.
    length_packets: Vec<Vec<u8>>,
    /// Packet 4 with [`REFUSED_PICTURE`] before its slice, serialised with 4-byte lengths.
    length_packet4_refused: Vec<u8>,
}

impl SeedStream {
    fn read() -> Self {
        let data = std::fs::read(SEED_STREAM).expect("the seed stream is a fixture");
        let mut packets = Vec::new();
        let mut packet = Vec::new();
        for unit in start_code_units(&data) {
            let kind = unit[0] & 0x1F;
            packet.push(unit);
            if kind == SLICE || kind == IDR_SLICE {
                packets.push(std::mem::take(&mut packet));
            }
        }
        packets.remove(LOST_PICTURE);
        let sets: Vec<Vec<u8>> = packets[0]
            .iter()
            .filter(|unit| matches!(unit[0] & 0x1F, SEQUENCE_SET | PICTURE_SET))
            .cloned()
            .collect();
        let sets_start_codes = with_start_codes(&sets);
        let record_of_sets = record(&sets, &[]);
        let start_code_packets: Vec<Vec<u8>> = packets
            .iter()
            .map(|units| with_start_codes(units))
            .collect();
        let packet0_no_sets: Vec<Vec<u8>> = packets[0]
            .iter()
            .filter(|unit| !matches!(unit[0] & 0x1F, SEQUENCE_SET | PICTURE_SET))
            .cloned()
            .collect();
        let start_code_packet0_no_sets = with_start_codes(&packet0_no_sets);
        let mut packet4_refused = Vec::with_capacity(1 + packets[VARIANT_BEFORE_SLICE].len());
        packet4_refused.push(REFUSED_PICTURE.to_vec());
        packet4_refused.extend(packets[VARIANT_BEFORE_SLICE].iter().cloned());
        let start_code_packet4_refused = with_start_codes(&packet4_refused);
        let mut length_packets: Vec<Vec<u8>> =
            packets.iter().map(|units| with_lengths(units)).collect();
        length_packets[0] = with_lengths(&packet0_no_sets);
        let length_packet4_refused = with_lengths(&packet4_refused);
        Self {
            sets,
            sets_start_codes,
            record_of_sets,
            start_code_packets,
            start_code_packet0_no_sets,
            start_code_packet4_refused,
            length_packets,
            length_packet4_refused,
        }
    }

    /// The seed's own sequence and picture parameter sets.
    fn sets(&self) -> &[Vec<u8>] {
        &self.sets
    }

    /// The stream with a variant at `place`.
    fn with(&self, variant: &Variant, place: Place) -> Stream<'_> {
        fn borrow(packets: &[Vec<u8>]) -> Vec<Cow<'_, [u8]>> {
            packets
                .iter()
                .map(|packet| Cow::Borrowed(packet.as_slice()))
                .collect()
        }
        match place {
            Place::InPacket => {
                let mut packets = borrow(&self.start_code_packets);
                if !variant.units.is_empty() {
                    let mut combined = with_start_codes(&variant.units);
                    combined.extend_from_slice(&self.start_code_packets[VARIANT_BEFORE_SLICE]);
                    packets[VARIANT_BEFORE_SLICE] = Cow::Owned(combined);
                }
                Stream {
                    configuration: Cow::Borrowed(&[]),
                    packets,
                }
            }
            Place::OwnPacket => {
                let mut packets = borrow(&self.start_code_packets);
                if !variant.units.is_empty() {
                    packets.insert(
                        VARIANT_BEFORE_SLICE,
                        Cow::Owned(with_start_codes(&variant.units)),
                    );
                }
                Stream {
                    configuration: Cow::Borrowed(&[]),
                    packets,
                }
            }
            Place::StartCodes => {
                let mut packets = borrow(&self.start_code_packets);
                packets[0] = Cow::Borrowed(&self.start_code_packet0_no_sets);
                let mut configuration = self.sets_start_codes.clone();
                append_with_start_codes(&mut configuration, &variant.units);
                Stream {
                    configuration: Cow::Owned(configuration),
                    packets,
                }
            }
            Place::StartCodesThenRefused => {
                let mut packets = borrow(&self.start_code_packets);
                packets[0] = Cow::Borrowed(&self.start_code_packet0_no_sets);
                packets[VARIANT_BEFORE_SLICE] = Cow::Borrowed(&self.start_code_packet4_refused);
                let mut configuration = self.sets_start_codes.clone();
                append_with_start_codes(&mut configuration, &variant.units);
                Stream {
                    configuration: Cow::Owned(configuration),
                    packets,
                }
            }
            Place::Record => Stream {
                configuration: Cow::Owned(record(&self.sets, &variant.units)),
                packets: borrow(&self.length_packets),
            },
            Place::RecordThenRefused => {
                let mut packets = borrow(&self.length_packets);
                packets[VARIANT_BEFORE_SLICE] = Cow::Borrowed(&self.length_packet4_refused);
                Stream {
                    configuration: Cow::Owned(record(&self.sets, &variant.units)),
                    packets,
                }
            }
            Place::LengthPacket => {
                let mut packets = borrow(&self.length_packets);
                if !variant.units.is_empty() {
                    let mut combined = with_lengths(&variant.units);
                    combined.extend_from_slice(&self.length_packets[VARIANT_BEFORE_SLICE]);
                    packets[VARIANT_BEFORE_SLICE] = Cow::Owned(combined);
                }
                Stream {
                    configuration: Cow::Borrowed(&self.record_of_sets),
                    packets,
                }
            }
        }
    }
}

/// What FFmpeg and the reader make of the seed stream with `variant` at `place`.
fn outcome(seed: &SeedStream, variant: &Variant, place: Place) -> Outcome {
    let stream = seed.with(variant, place);
    let stop_limit = place.slices_before() + place.slices_in(variant);
    let Reading {
        numbers: ffmpeg,
        mut error,
        ..
    } = h264_oracle::reading_stopping(&stream.configuration, &stream.packets, Some(stop_limit));
    if let Some(failure) = error.take_if(|failure| failure.slices_before <= stop_limit) {
        let logged = ffmpeg[..failure.slices_before].to_vec();
        return Outcome::Ended(failure, logged);
    }
    let mut reader = FrameNumbers::new(&stream.configuration);
    let mut read = Vec::new();
    let mut first_gap = None;
    for (index, packet) in stream.packets.iter().enumerate() {
        if let Err(gap) = reader.packet(packet) {
            let (previous, found) = numbers_of(gap);
            first_gap.get_or_insert((index, previous, found));
        }
        read.extend(reader.read.drain(..).map(|number| (index, number)));
    }
    let as_read: Vec<(usize, Option<u32>)> = ffmpeg
        .iter()
        .map(|&(packet, number)| (packet, Some(number)))
        .collect();
    let same = match &error {
        // After an error that does not count, FFmpeg can pass over slices. Every packet before
        // the error's is compared, and after it the packets whose slices FFmpeg logged.
        Some(Failure { packet: failed, .. }) => {
            let logged = |packet: usize| ffmpeg.iter().any(|&(logged, _)| logged == packet);
            let kept: Vec<_> = read
                .iter()
                .copied()
                .filter(|&(packet, _)| {
                    failed.is_some_and(|failed| packet < failed) || logged(packet)
                })
                .collect();
            kept == as_read
        }
        None => read == as_read,
    };
    if same {
        Outcome::Same(
            ffmpeg.iter().map(|&(_, number)| number).collect(),
            first_gap,
        )
    } else {
        Outcome::Differ(ffmpeg, read, first_gap)
    }
}

/// Every variant, in a fixed order.
fn variants() -> Vec<Variant> {
    let mut all = Vec::new();
    for (target, set) in [
        ("SPS", &EIGHT_BIT_SEQUENCE[..]),
        ("PPS", &EIGHT_BIT_PICTURE[..]),
    ] {
        let with = |name: String, changed: Vec<u8>| -> Variant {
            let units = if target == "SPS" {
                vec![changed, EIGHT_BIT_PICTURE.to_vec()]
            } else {
                vec![EIGHT_BIT_SEQUENCE.to_vec(), changed]
            };
            Variant {
                name: format!("{target} {name}"),
                units,
            }
        };
        for bit in 0..set.len() * 8 {
            let mut changed = set.to_vec();
            changed[bit / 8] ^= 0x80 >> (bit % 8);
            all.push(with(format!("bit {bit} turned over"), changed));
        }
        for length in 1..set.len() {
            all.push(with(
                format!("cut to {length} bytes"),
                set[..length].to_vec(),
            ));
        }
        let content = content_bits(set);
        for length in 0..content.len() {
            let mut bits = content[..length].to_vec();
            bits.push(true);
            all.push(with(
                format!("cut to {length} bits and a stop bit"),
                unit(set[0], &bits),
            ));
        }
        for at in 1..=set.len() {
            for inserted in [[0, 0, 1], [0, 0, 2], [0, 0, 3]] {
                let changed = [&set[..at], &inserted, &set[at..]].concat();
                all.push(with(format!("{inserted:x?} at byte {at}"), changed));
            }
        }
        for zeros in 1..=3 {
            let changed = [set, &vec![0; zeros]].concat();
            all.push(with(format!("{zeros} zero bytes after it"), changed));
        }
        // The unit right after the set, before the other set of the pair.
        let after = if target == "SPS" { 1 } else { 2 };
        let mut delimited = with("an access unit delimiter after it".into(), set.to_vec());
        delimited
            .units
            .insert(after, ACCESS_UNIT_DELIMITER.to_vec());
        all.push(delimited);
        let mut e0 = with(
            "a zero byte and a unit 0xE0 after it".into(),
            [set, &[0]].concat(),
        );
        e0.units.insert(after, vec![0xE0, 0x80]);
        all.push(e0);
    }
    let fields = field_variants();
    all.extend(with_bytes_inserted(&fields));
    all.extend(with_a_unit_inside(&fields));
    all.extend(fields);
    let behind = with_a_unit_before(&all);
    all.extend(behind);
    all.extend(sequence_field_variants());
    all.extend(found_in_review());
    all.extend(header_variants());
    all
}

/// Sets that FFmpeg and the reader may hold apart through their header byte: a
/// sequence parameter set 1 of the seed's 4-bit numbers, with gaps allowed or not, followed by
/// the same set with the other gaps flag and another header byte (the top bit set, another
/// reference value, another unit type), then a picture parameter set 0 naming it, sound,
/// refused for slice groups, with `00 00 02` or with zero bytes after it; and a picture parameter
/// set 0 naming that set 1, followed by the seed's own picture parameter set 0 with another
/// header byte. After the lost picture, a reader that holds another gaps flag than FFmpeg reads
/// the same numbers but reports the gap otherwise. Each comes again with wider sets 1, a pair
/// with 8 and 12 bits and a single set with 8 bits, where FFmpeg's numbers show which set it
/// holds.
fn header_variants() -> Vec<Variant> {
    let seed = SeedStream::read().sets()[0].clone();
    let renumbered = |gaps: bool, header: u8, bits: u32| {
        let mut fields = SequenceFields::of(&seed);
        fields.id = 1;
        fields.gaps = gaps;
        fields.frame_bits = bits - 4;
        [vec![header], fields.unit()[1..].to_vec()].concat()
    };
    let naming_one = |groups: u32| {
        let mut fields = PictureFields::of(&FOUR_BIT_PICTURE);
        fields.sequence = 1;
        fields.groups = groups;
        fields.unit()
    };
    let pictures = [
        ("a PPS 0 naming it", naming_one(0)),
        ("a refused PPS 0 naming it", naming_one(1)),
        (
            "a PPS 0 naming it with 00 00 02",
            [naming_one(0), vec![0, 0, 2]].concat(),
        ),
        (
            "a PPS 0 naming it with zero bytes",
            [naming_one(0), vec![0, 0, 0]].concat(),
        ),
    ];
    let mut all = Vec::new();
    // With 4 bits in both sets, the reader must report the gap as the set FFmpeg holds asks.
    // With 8 and 12 bits, FFmpeg's numbers show which set it holds: the seed's PPS 0 reads 4
    // bits, the first SPS 1 8 bits, the second 12; the reader must read the same numbers.
    for (first, second) in [(4, 4), (8, 12)] {
        for gaps in [true, false] {
            for header in [0xE7, 0x07, 0x27, 0x6F, 0x6D, 0x66, 0x60, 0x77, 0x68, 0x61] {
                for (name, picture) in &pictures {
                    all.push(Variant {
                        name: format!(
                            "SPS 1 of {first} bits, gaps {gaps}, then of {second} bits with gaps \
                             {} and header {header:02X}, then {name}",
                            !gaps
                        ),
                        units: vec![
                            renumbered(gaps, SEQUENCE_HEADER, first),
                            renumbered(!gaps, header, second),
                            picture.clone(),
                        ],
                    });
                }
            }
        }
    }
    for (bits, header) in [4, 8]
        .into_iter()
        .flat_map(|bits| [0xE8, 0x08, 0x28, 0x67, 0x6A, 0x60, 0x78].map(|header| (bits, header)))
    {
        for (name, picture) in &pictures[..3] {
            all.push(Variant {
                name: format!(
                    "SPS 1 of {bits} bits with gaps, {name}, then the seed's PPS 0 with header \
                     {header:02X}"
                ),
                units: vec![
                    renumbered(true, SEQUENCE_HEADER, bits),
                    picture.clone(),
                    [vec![header], FOUR_BIT_PICTURE[1..].to_vec()].concat(),
                ],
            });
        }
    }
    all
}

/// The picture parameter sets of `variants` with `00 00 01`, `00 00 02` and `00 00 03` at each
/// place, where a start code or escape byte can end or change a set whose numbers and fields
/// stand at their limits.
fn with_bytes_inserted(variants: &[Variant]) -> Vec<Variant> {
    let mut all = Vec::new();
    for variant in variants {
        let [sequence, picture] = &variant.units[..] else {
            panic!("a pair of sets");
        };
        for at in 1..=picture.len() {
            for inserted in [[0, 0, 1], [0, 0, 2], [0, 0, 3]] {
                all.push(Variant {
                    name: format!("{} with {inserted:x?} at byte {at}", variant.name),
                    units: vec![
                        sequence.clone(),
                        [&picture[..at], &inserted, &picture[at..]].concat(),
                    ],
                });
            }
        }
    }
    all
}

/// The picture parameter sets of `variants`, each followed inside its unit by a start code and
/// another unit: the 8-bit picture parameter set, the seed's 4-bit one, or an access unit
/// delimiter. Behind a length, FFmpeg ends the set at the start code and reads the unit after it
/// as a unit of its own.
fn with_a_unit_inside(variants: &[Variant]) -> Vec<Variant> {
    let mut all = Vec::new();
    for variant in variants {
        let [sequence, picture] = &variant.units[..] else {
            panic!("a pair of sets");
        };
        for (name, inside) in [
            ("the 8-bit PPS 0", &EIGHT_BIT_PICTURE[..]),
            ("the 4-bit PPS 0", &FOUR_BIT_PICTURE[..]),
            ("an access unit delimiter", &ACCESS_UNIT_DELIMITER[..]),
        ] {
            all.push(Variant {
                name: format!("{} then 00 00 01 and {name} in its unit", variant.name),
                units: vec![
                    sequence.clone(),
                    [&picture[..], &[0, 0, 1], inside].concat(),
                ],
            });
        }
    }
    all
}

/// Each variant of `variants` whose last unit is a picture parameter set, with an access unit
/// delimiter and a start code before that set inside its unit. Behind a length, FFmpeg reads the
/// delimiter, then the set as a unit of its own.
fn with_a_unit_before(variants: &[Variant]) -> Vec<Variant> {
    variants
        .iter()
        .filter(|variant| {
            // The unchanged 8-bit set, after each variant of the sequence parameter set, stands
            // behind a delimiter once, in the first of them.
            variant.units.last().is_some_and(|unit| {
                unit[0] & 0x1F == PICTURE_SET && unit.as_slice() != EIGHT_BIT_PICTURE
            }) || variant.name == "SPS bit 0 turned over"
        })
        .map(|variant| {
            let mut units = variant.units.clone();
            if let Some(last) = units.last_mut() {
                *last = [&ACCESS_UNIT_DELIMITER[..], &[0, 0, 1], last].concat();
            }
            Variant {
                name: format!(
                    "{} behind a delimiter and 00 00 01 in its unit",
                    variant.name
                ),
                units,
            }
        })
        .collect()
}

/// Sets that review found the reader read otherwise than FFmpeg in an MP4 record.
fn found_in_review() -> Vec<Variant> {
    // An SPS 15 of 4-bit frame numbers and 11-bit luma, which FFmpeg does not decode.
    let mut eleven_bits = SequenceFields::of(&EIGHT_BIT_SEQUENCE);
    eleven_bits.id = 15;
    eleven_bits.depths = [3, 3];
    eleven_bits.frame_bits = 0;
    vec![
        Variant {
            // Without its escape bytes, the set has a chroma offset of -14; with them, 0.
            name: "PPS 0 for 8 bits whose escape bytes decide its chroma offset".into(),
            units: vec![
                EIGHT_BIT_SEQUENCE.to_vec(),
                vec![0x68, 0xA3, 0x84, 0, 0, 3, 0x80, 0, 3, 0xA0],
            ],
        },
        Variant {
            // A start code inside the code of the number 15.
            name: "PPS 0 for 11-bit SPS 15 cut inside that number by a start code".into(),
            units: vec![eleven_bits.unit(), vec![0x68, 0x84, 0, 0, 1, 0x09, 0xF0]],
        },
    ]
}

/// Sequence parameter sets 1 whose fields stand at their limits and one past them, written from
/// the fields of [`EIGHT_BIT_SEQUENCE`], each with [`EIGHT_BIT_PICTURE`] after it.
fn sequence_field_variants() -> Vec<Variant> {
    let seed = SequenceFields::of(&EIGHT_BIT_SEQUENCE);
    let mut all = Vec::new();
    let mut push = |name: String, fields: SequenceFields| {
        all.push(Variant {
            name: format!("SPS {name}"),
            units: vec![fields.unit(), EIGHT_BIT_PICTURE.to_vec()],
        });
    };
    push("as written by the test".into(), seed.clone());
    format_variants(&seed, &mut push);
    count_variants(&seed, &mut push);
    all
}

/// The variants of the profile, level, chroma format and depths.
fn format_variants(seed: &SequenceFields, push: &mut impl FnMut(String, SequenceFields)) {
    for profile in [66, 77, 88, 100, 110, 122, 244] {
        push(
            format!("profile {profile}"),
            SequenceFields {
                profile,
                ..seed.clone()
            },
        );
    }
    for level in [0, 255] {
        push(
            format!("level {level}"),
            SequenceFields {
                level,
                ..seed.clone()
            },
        );
    }
    for chroma in [0, 2, 3, 4, 32] {
        push(
            format!("chroma format {chroma}"),
            SequenceFields {
                chroma,
                ..seed.clone()
            },
        );
    }
    push(
        "separate colour planes".into(),
        SequenceFields {
            chroma: 3,
            separate_planes: true,
            ..seed.clone()
        },
    );
    for luma in [1, 2, 3, 4, 5, 6, 7, 8, 32] {
        push(
            format!("luma depth minus 8 of {luma}"),
            SequenceFields {
                depths: [luma, luma],
                ..seed.clone()
            },
        );
    }
    for chroma_depth in [1, 7] {
        push(
            format!("chroma depth minus 8 of {chroma_depth}"),
            SequenceFields {
                depths: [seed.depths[0], chroma_depth],
                ..seed.clone()
            },
        );
    }
}

/// The variants of the frame number, picture order count, reference frames, gaps and frame
/// layout.
fn count_variants(seed: &SequenceFields, push: &mut impl FnMut(String, SequenceFields)) {
    for frame_bits in [0, 1, 12, 13, 32, 8191] {
        push(
            format!("frame number bits minus 4 of {frame_bits}"),
            SequenceFields {
                frame_bits,
                ..seed.clone()
            },
        );
    }
    for order_bits in [0, 12, 13, 8191] {
        push(
            format!("order count type 0, bits minus 4 of {order_bits}"),
            SequenceFields {
                order: Order::Type0(order_bits),
                ..seed.clone()
            },
        );
    }
    for cycle in [0, 1, 255, 256] {
        push(
            format!("order count type 1, cycle of {cycle}"),
            SequenceFields {
                order: Order::Type1(cycle),
                ..seed.clone()
            },
        );
    }
    for order in [3, 32] {
        push(
            format!("order count type {order}"),
            SequenceFields {
                order: Order::Other(order),
                ..seed.clone()
            },
        );
    }
    for references in [0, 16, 17, 8191] {
        push(
            format!("{references} reference frames"),
            SequenceFields {
                references,
                ..seed.clone()
            },
        );
    }
    push(
        "gaps allowed".into(),
        SequenceFields {
            gaps: true,
            ..seed.clone()
        },
    );
    for size in [1, 1023, 8191] {
        push(
            format!("width in macroblocks minus 1 of {size}"),
            SequenceFields {
                size: [size, seed.size[1]],
                ..seed.clone()
            },
        );
        push(
            format!("height in map units minus 1 of {size}"),
            SequenceFields {
                size: [seed.size[0], size],
                ..seed.clone()
            },
        );
    }
    for adaptive in [false, true] {
        push(
            format!("fields, adaptive {adaptive}"),
            SequenceFields {
                fields: Some(adaptive),
                ..seed.clone()
            },
        );
    }
}

/// How a sequence parameter set counts the picture order.
#[derive(Clone, Debug)]
enum Order {
    /// Type 0 with this many bits minus 4.
    Type0(u32),
    /// Type 1 with this many offsets in a cycle, each 1.
    Type1(u32),
    /// Type 2, or a type with no fields.
    Other(u32),
}

/// The fields of a sequence parameter set up to its frame layout. The rest is kept as bits.
#[derive(Clone, Debug)]
struct SequenceFields {
    profile: u32,
    constraints: u32,
    level: u32,
    id: u32,
    chroma: u32,
    separate_planes: bool,
    depths: [u32; 2],
    bypass: bool,
    frame_bits: u32,
    order: Order,
    references: u32,
    gaps: bool,
    size: [u32; 2],
    /// `None` for frames only, else whether macroblocks adapt between frame and field.
    fields: Option<bool>,
    rest: Vec<bool>,
}

impl SequenceFields {
    /// The profiles whose sets state the chroma format and depths.
    const HIGH_PROFILES: [u32; 13] = [100, 110, 122, 244, 44, 83, 86, 118, 128, 138, 139, 134, 135];

    /// Reads the fields of a set of a high profile without scaling lists.
    fn of(set: &[u8]) -> Self {
        let content = content_bits(set);
        let mut bits = BitReader::new(&content);
        let profile = bits.bits(8);
        let constraints = bits.bits(8);
        let level = bits.bits(8);
        let id = bits.unsigned();
        assert!(
            Self::HIGH_PROFILES.contains(&profile),
            "the seed is of a high profile"
        );
        let chroma = bits.unsigned();
        let separate_planes = chroma == 3 && bits.flag();
        let depths = [bits.unsigned(), bits.unsigned()];
        let bypass = bits.flag();
        assert!(!bits.flag(), "the seed has scaling lists");
        let frame_bits = bits.unsigned();
        let order = match bits.unsigned() {
            0 => Order::Type0(bits.unsigned()),
            1 => panic!("the seed counts the order by type 1"),
            other => Order::Other(other),
        };
        let references = bits.unsigned();
        let gaps = bits.flag();
        let size = [bits.unsigned(), bits.unsigned()];
        let fields = (!bits.flag()).then(|| bits.flag());
        let rest = content[bits.at..].to_vec();
        Self {
            profile,
            constraints,
            level,
            id,
            chroma,
            separate_planes,
            depths,
            bypass,
            frame_bits,
            order,
            references,
            gaps,
            size,
            fields,
            rest,
        }
    }

    /// The set as a unit.
    fn unit(&self) -> Vec<u8> {
        let mut bits = BitWriter::default();
        bits.bits(self.profile, 8);
        bits.bits(self.constraints, 8);
        bits.bits(self.level, 8);
        bits.unsigned(self.id);
        if Self::HIGH_PROFILES.contains(&self.profile) {
            bits.unsigned(self.chroma);
            if self.chroma == 3 {
                bits.flag(self.separate_planes);
            }
            bits.unsigned(self.depths[0]);
            bits.unsigned(self.depths[1]);
            bits.flag(self.bypass);
            bits.flag(false);
        }
        bits.unsigned(self.frame_bits);
        match self.order {
            Order::Type0(order_bits) => {
                bits.unsigned(0);
                bits.unsigned(order_bits);
            }
            Order::Type1(cycle) => {
                bits.unsigned(1);
                bits.flag(false);
                bits.signed(0);
                bits.signed(0);
                bits.unsigned(cycle);
                for _ in 0..cycle {
                    bits.signed(1);
                }
            }
            Order::Other(order) => bits.unsigned(order),
        }
        bits.unsigned(self.references);
        bits.flag(self.gaps);
        bits.unsigned(self.size[0]);
        bits.unsigned(self.size[1]);
        bits.flag(self.fields.is_none());
        if let Some(adaptive) = self.fields {
            bits.flag(adaptive);
        }
        bits.0.extend_from_slice(&self.rest);
        bits.0.push(true);
        unit(EIGHT_BIT_SEQUENCE[0], &bits.0)
    }
}

/// Picture parameter sets whose numbers and fields stand at their limits and one past them,
/// written from the fields of [`EIGHT_BIT_PICTURE`], and sequence parameter sets 1 renumbered.
fn field_variants() -> Vec<Variant> {
    let seed = PictureFields::of(&EIGHT_BIT_PICTURE);
    let mut all = Vec::new();
    let mut push = |name: String, fields: PictureFields| {
        all.push(Variant {
            name: format!("PPS {name}"),
            units: vec![EIGHT_BIT_SEQUENCE.to_vec(), fields.unit()],
        });
    };
    for id in [0, 255, 256] {
        push(format!("number {id}"), PictureFields { id, ..seed.clone() });
    }
    for groups in [0, 1, 7, 8, 8190, 8191, 8192] {
        push(
            format!("slice groups minus 1 of {groups}"),
            PictureFields {
                groups,
                ..seed.clone()
            },
        );
    }
    for references in [30, 31, 32, 33, 8191, 8192] {
        push(
            format!("first reference count minus 1 of {references}"),
            PictureFields {
                references: [references, 0],
                ..seed.clone()
            },
        );
        push(
            format!("second reference count minus 1 of {references}"),
            PictureFields {
                references: [0, references],
                ..seed.clone()
            },
        );
    }
    for weighted in 0..4 {
        push(
            format!("weighted bi-prediction {weighted}"),
            PictureFields {
                bipred: weighted,
                ..seed.clone()
            },
        );
    }
    for quantiser in [-27, -26, 25, 26, 1 << 24, -(1 << 24)] {
        push(
            format!("pic_init_qp_minus26 of {quantiser}"),
            PictureFields {
                quantisers: [quantiser, seed.quantisers[1]],
                ..seed.clone()
            },
        );
        push(
            format!("pic_init_qs_minus26 of {quantiser}"),
            PictureFields {
                quantisers: [seed.quantisers[0], quantiser],
                ..seed.clone()
            },
        );
    }
    for offset in [-13, -12, 12, 13] {
        push(
            format!("chroma offset {offset}"),
            PictureFields {
                chroma: offset,
                ..seed.clone()
            },
        );
        for transform in [false, true] {
            push(
                format!("second chroma offset {offset}, 8x8 transform {transform}"),
                PictureFields {
                    tail: Some((transform, None, offset)),
                    ..seed.clone()
                },
            );
        }
    }
    all.extend(tail_variants(&seed));
    all
}

/// Picture parameter sets with scaling lists whose first delta stands at its limits and one past
/// them, and sets naming sequence parameter sets 0 to 63, with the set they name.
fn tail_variants(seed: &PictureFields) -> Vec<Variant> {
    let mut all = Vec::new();
    let mut push = |name: String, fields: PictureFields| {
        all.push(Variant {
            name: format!("PPS {name}"),
            units: vec![EIGHT_BIT_SEQUENCE.to_vec(), fields.unit()],
        });
    };
    for delta in [-129, -128, -8, 127, 128] {
        for transform in [false, true] {
            push(
                format!("scaling list delta {delta}, 8x8 transform {transform}"),
                PictureFields {
                    tail: Some((transform, Some(delta), 0)),
                    ..seed.clone()
                },
            );
        }
    }
    for sequence in [0, 1, 2, 30, 31, 32, 33, 34, 35, 62, 63] {
        let fields = PictureFields {
            sequence,
            ..seed.clone()
        };
        let numbers: &[u32] = if sequence == 1 { &[1] } else { &[1, sequence] };
        for &numbered in numbers {
            all.push(Variant {
                name: format!("PPS naming SPS {sequence}, SPS numbered {numbered}"),
                units: vec![renumbered_sequence(numbered), fields.unit()],
            });
        }
    }
    all
}

/// The fields of a picture parameter set up to those FFmpeg checks.
#[derive(Clone, Debug)]
struct PictureFields {
    id: u32,
    sequence: u32,
    entropy: bool,
    bottom_field: bool,
    groups: u32,
    references: [u32; 2],
    weighted: bool,
    bipred: u32,
    quantisers: [i32; 2],
    chroma: i32,
    flags: [bool; 3],
    /// The 8x8 transform flag, the first delta of the first 4x4 scaling list if the set has
    /// scaling lists, and the second chroma offset.
    tail: Option<(bool, Option<i32>, i32)>,
}

impl PictureFields {
    /// Reads the fields of a set without slice groups.
    fn of(set: &[u8]) -> Self {
        let content = content_bits(set);
        let mut bits = BitReader::new(&content);
        let mut fields = Self {
            id: bits.unsigned(),
            sequence: bits.unsigned(),
            entropy: bits.flag(),
            bottom_field: bits.flag(),
            groups: bits.unsigned(),
            references: [bits.unsigned(), bits.unsigned()],
            weighted: bits.flag(),
            bipred: bits.bits(2),
            quantisers: [bits.signed(), bits.signed()],
            chroma: bits.signed(),
            flags: [bits.flag(), bits.flag(), bits.flag()],
            tail: None,
        };
        if !bits.at_end() {
            let transform = bits.flag();
            assert!(!bits.flag(), "the seed set has scaling lists");
            fields.tail = Some((transform, None, bits.signed()));
        }
        assert!(
            bits.at_end(),
            "the seed set has fields after its second chroma offset"
        );
        fields
    }

    /// The set as a unit.
    fn unit(&self) -> Vec<u8> {
        let mut bits = BitWriter::default();
        bits.unsigned(self.id);
        bits.unsigned(self.sequence);
        bits.flag(self.entropy);
        bits.flag(self.bottom_field);
        bits.unsigned(self.groups);
        if self.groups > 0 {
            // Map type 6, explicit, with one group per map unit, as FFmpeg reads no further.
            bits.unsigned(6);
        }
        bits.unsigned(self.references[0]);
        bits.unsigned(self.references[1]);
        bits.flag(self.weighted);
        bits.bits(self.bipred, 2);
        bits.signed(self.quantisers[0]);
        bits.signed(self.quantisers[1]);
        bits.signed(self.chroma);
        for flag in self.flags {
            bits.flag(flag);
        }
        if let Some((transform, scaling, second)) = self.tail {
            bits.flag(transform);
            bits.flag(scaling.is_some());
            if let Some(delta) = scaling {
                // The first 4x4 list with this delta, then the other 15 deltas 0 unless the
                // first ends the list; every other list absent, 5 more of 4x4 and, with 8x8
                // transforms, 2 of 8x8 for 4:2:0.
                bits.flag(true);
                bits.signed(delta);
                if (8 + delta).rem_euclid(256) != 0 {
                    for _ in 1..16 {
                        bits.signed(0);
                    }
                }
                for _ in 0..if transform { 7 } else { 5 } {
                    bits.flag(false);
                }
            }
            bits.signed(second);
        }
        bits.0.push(true);
        unit(0x68, &bits.0)
    }
}

/// [`EIGHT_BIT_SEQUENCE`] with another number: profile, constraints and level, 24 bits, come
/// before it.
fn renumbered_sequence(number: u32) -> Vec<u8> {
    const NUMBER_AT: usize = 24;
    let content = content_bits(&EIGHT_BIT_SEQUENCE);
    let mut reader = BitReader::new(&content[NUMBER_AT..]);
    let _number = reader.unsigned();
    let mut bits = BitWriter(content[..NUMBER_AT].to_vec());
    bits.unsigned(number);
    bits.0.extend_from_slice(&content[NUMBER_AT + reader.at..]);
    bits.0.push(true);
    unit(EIGHT_BIT_SEQUENCE[0], &bits.0)
}

/// The bits of a unit's payload without its escape bytes, up to its stop bit.
fn content_bits(unit: &[u8]) -> Vec<bool> {
    let mut plain = Vec::new();
    let mut zeros = 0;
    for &byte in &unit[1..] {
        if zeros >= 2 && byte == 3 {
            zeros = 0;
            continue;
        }
        zeros = if byte == 0 { zeros + 1 } else { 0 };
        plain.push(byte);
    }
    let mut bits: Vec<bool> = plain
        .iter()
        .flat_map(|&byte| (0..8).rev().map(move |bit| byte >> bit & 1 == 1))
        .collect();
    while bits.pop() == Some(false) {}
    bits
}

/// A unit of `header` whose payload holds `bits`, padded with zeros, with escape bytes.
fn unit(header: u8, bits: &[bool]) -> Vec<u8> {
    let mut escaped = vec![header];
    for chunk in bits.chunks(8) {
        let byte = chunk
            .iter()
            .enumerate()
            .fold(0_u8, |byte, (at, &bit)| byte | u8::from(bit) << (7 - at));
        if escaped.len() >= 3 && escaped.ends_with(&[0, 0]) && byte <= 3 {
            escaped.push(3);
        }
        escaped.push(byte);
    }
    escaped
}

/// The units of a stream with start codes.
fn start_code_units(data: &[u8]) -> Vec<Vec<u8>> {
    let mut starts = Vec::new();
    let mut at = 0;
    while at + 3 <= data.len() {
        if data[at..at + 3] == [0, 0, 1] {
            starts.push(at + 3);
            at += 3;
        } else {
            at += 1;
        }
    }
    starts
        .iter()
        .enumerate()
        .map(|(index, &start)| {
            let mut end = starts.get(index + 1).map_or(data.len(), |&next| next - 3);
            while end > start && data[end - 1] == 0 && starts.get(index + 1).is_some() {
                end -= 1;
            }
            data[start..end].to_vec()
        })
        .collect()
}

fn append_with_start_codes(out: &mut Vec<u8>, units: &[Vec<u8>]) {
    let additional: usize = units.iter().map(|unit| 4 + unit.len()).sum();
    out.reserve(additional);
    for unit in units {
        out.extend_from_slice(&[0, 0, 0, 1]);
        out.extend_from_slice(unit);
    }
}

fn with_start_codes(units: &[Vec<u8>]) -> Vec<u8> {
    let mut out = Vec::new();
    append_with_start_codes(&mut out, units);
    out
}

fn with_lengths(units: &[Vec<u8>]) -> Vec<u8> {
    let total: usize = units.iter().map(|unit| 4 + unit.len()).sum();
    let mut out = Vec::with_capacity(total);
    for unit in units {
        let length = u32::try_from(unit.len())
            .expect("a short unit")
            .to_be_bytes();
        out.extend_from_slice(&length);
        out.extend_from_slice(unit);
    }
    out
}

/// An MP4 configuration record of 4-byte lengths with the seed's units and the variant's, in
/// their order within each list: the sequence parameter sets, each with the units that are no
/// set after it, and then the picture parameter sets, each with those after it. A sequence set
/// of the variant thus comes before the seed's picture set.
fn record(seed: &[Vec<u8>], variant: &[Vec<u8>]) -> Vec<u8> {
    let all = [seed, variant].concat();
    // A unit that is no set stays in the list of the set before it, so that it follows that set
    // in the record as it does in the other places.
    let mut in_sequences = true;
    let (sequences, pictures): (Vec<_>, Vec<_>) = all.iter().partition(|unit| {
        match unit.first().map(|&header| header & 0x1F) {
            Some(SEQUENCE_SET) => in_sequences = true,
            Some(PICTURE_SET) => in_sequences = false,
            _ => {}
        }
        in_sequences
    });
    let first = &sequences[0];
    let mut record = vec![1, first[1], first[2], first[3], 0xFF];
    record.push(0xE0 | u8::try_from(sequences.len()).expect("few sets"));
    for set in &sequences {
        record.extend(u16::try_from(set.len()).expect("a short set").to_be_bytes());
        record.extend(set.iter());
    }
    record.push(u8::try_from(pictures.len()).expect("few sets"));
    for set in &pictures {
        record.extend(u16::try_from(set.len()).expect("a short set").to_be_bytes());
        record.extend(set.iter());
    }
    record
}

/// Reads Exp-Golomb codes from bits, for the test's own sets.
struct BitReader<'a> {
    bits: &'a [bool],
    at: usize,
}

impl<'a> BitReader<'a> {
    fn new(bits: &'a [bool]) -> Self {
        Self { bits, at: 0 }
    }

    fn bits(&mut self, count: usize) -> u32 {
        let value = self.bits[self.at..self.at + count]
            .iter()
            .fold(0, |value, &bit| value << 1 | u32::from(bit));
        self.at += count;
        value
    }

    fn flag(&mut self) -> bool {
        self.bits(1) == 1
    }

    fn unsigned(&mut self) -> u32 {
        let zeros = self.bits[self.at..].iter().take_while(|&&bit| !bit).count();
        self.at += zeros + 1;
        (1 << zeros) - 1 + self.bits(zeros)
    }

    fn signed(&mut self) -> i32 {
        let code = i64::from(self.unsigned());
        let value = if code % 2 == 1 {
            (code + 1) / 2
        } else {
            -(code / 2)
        };
        i32::try_from(value).expect("a short code")
    }

    fn at_end(&self) -> bool {
        self.at == self.bits.len()
    }
}

/// Writes Exp-Golomb codes, for the test's own sets.
#[derive(Default)]
struct BitWriter(Vec<bool>);

impl BitWriter {
    fn bits(&mut self, value: u32, count: u32) {
        self.0
            .extend((0..count).rev().map(|bit| value >> bit & 1 == 1));
    }

    fn flag(&mut self, value: bool) {
        self.0.push(value);
    }

    fn unsigned(&mut self, value: u32) {
        let code = u64::from(value) + 1;
        let width = 64 - code.leading_zeros();
        self.0.extend((0..width - 1).map(|_| false));
        self.0
            .extend((0..width).rev().map(|bit| code >> bit & 1 == 1));
    }

    fn signed(&mut self, value: i32) {
        let code = if value > 0 { 2 * value - 1 } else { -2 * value };
        self.unsigned(u32::try_from(code).expect("a small number"));
    }
}
