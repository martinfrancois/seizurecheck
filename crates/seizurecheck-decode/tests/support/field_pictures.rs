//! MPEG-2 streams coded as field pictures, written bit by bit, and the frames a decoder that
//! follows ISO/IEC 13818-2 shows for them.
//!
//! FFmpeg's encoder writes no field pictures, so `examples/fixture_sources.rs` writes these
//! streams itself and `tests/fixtures/generate.sh` copies them into the fixtures. Every
//! macroblock is flat: an intra macroblock codes one DC value for luma and one for each chroma
//! plane, and a predicted macroblock copies the macroblock at the same place of a reference
//! field with a zero vector, or takes the average of two. So [`Stream::frames`] knows every
//! sample without a decoder, and the tests compare the decoded frames with it.

/// The coding type of a picture.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// An intra-coded picture.
    I,
    /// A picture predicted from the reference fields before it.
    P,
    /// A picture predicted from the reference frames before and after it.
    B,
}

/// One change to a stream that a decoder must not read as a sound frame. `picture` counts the
/// frames in coded order from 0, `field` is 0 for the first field picture of the frame and 1
/// for the second, and `row` counts the macroblock rows of a field from 0.
#[derive(Clone, Copy, Debug)]
pub enum Damage {
    /// A row of a field picture has no slice.
    WithoutASlice {
        picture: usize,
        field: usize,
        row: usize,
    },
    /// A slice ends after its second macroblock.
    SliceCutShort {
        picture: usize,
        field: usize,
        row: usize,
    },
    /// A second slice of a row codes the last four macroblocks of the row again, and another
    /// slice of the field ends four macroblocks early: the field has as many macroblocks as a
    /// whole one.
    SlicesThatOverlap {
        picture: usize,
        field: usize,
        row: usize,
    },
    /// Zero bytes stand where a field picture was, from its picture header to its last slice.
    FieldOfZeros { picture: usize, field: usize },
    /// The second field picture of a frame has another temporal reference than the first.
    OtherTemporalReference { picture: usize },
    /// The second field picture of a frame says it is the field the first one is.
    SameParity { picture: usize },
    /// A sequence end code stands between the two field pictures of a frame.
    EndCodeBetweenTheFields { picture: usize },
    /// The last frame of the stream has no second field picture, and no sequence end code
    /// follows: a recording that stops between the two.
    StopsAfterAFirstField,
    /// One macroblock of the P field of an I frame, at `row` and `column`, predicts from the
    /// field of its own parity, which M2 7.6.3.5 forbids. `frame` counts the frames in the order
    /// shown: that field belongs to the reference frame before, and for frame 0 to a frame
    /// before the stream.
    PFieldOfAnIFrameReadsItsOwnParity {
        frame: usize,
        row: usize,
        column: usize,
    },
}

/// A stream of field pictures.
#[derive(Clone, Debug)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "five switches of a test stream that do not depend on each other"
)]
pub struct Stream {
    /// The width in pixels, a multiple of 16.
    pub width: usize,
    /// The height in pixels, a multiple of 32.
    pub height: usize,
    /// Whether chroma is 4:2:2 and not 4:2:0.
    pub chroma_422: bool,
    /// Whether the bottom field of each frame is coded and shown first.
    pub bottom_first: bool,
    /// The coding types of one group of pictures in the order shown, which repeats.
    pub pattern: &'static [Kind],
    /// How many frames the stream has in the order shown, before B frames at its end are
    /// dropped: the last frame shown is a reference frame.
    pub frames: usize,
    /// The coding type of the second field picture of an I frame: I or P.
    pub second_field_of_i: Kind,
    /// Whether the group headers set `closed_gop`. The B frames shown before the I frame of a
    /// later group predict from the group before, so the mark is false for them.
    pub closed: bool,
    /// Whether P field pictures skip macroblocks.
    pub skips: bool,
    /// Whether the top field holds a 40%-width white patch on black while the bottom field is black.
    pub field_patch: bool,
    /// The group of pictures the stream starts with, from 0: the groups before it are left
    /// out, as in a recording cut out of a longer stream.
    pub first_group: usize,
    /// What is wrong with the stream.
    pub damage: Option<Damage>,
}

impl Stream {
    /// A sound stream of `frames` frames of 96 by 64 pixels with 4:2:0 chroma, the top field
    /// first: I, B, B and P frames in open groups of six, each I frame with a P field.
    pub const fn of(frames: usize) -> Self {
        Self {
            width: 96,
            height: 64,
            chroma_422: false,
            bottom_first: false,
            pattern: &[Kind::I, Kind::B, Kind::B, Kind::P, Kind::B, Kind::B],
            frames,
            second_field_of_i: Kind::P,
            closed: false,
            skips: false,
            field_patch: false,
            first_group: 0,
            damage: None,
        }
    }

    fn columns(&self) -> usize {
        self.width / 16
    }

    fn field_rows(&self) -> usize {
        self.height / 32
    }

    /// The coding type of each frame in the order shown.
    fn shown(&self) -> Vec<Kind> {
        let mut kinds: Vec<Kind> = (0..self.frames)
            .map(|index| self.pattern[index % self.pattern.len()])
            .collect();
        while kinds.last() == Some(&Kind::B) {
            kinds.pop();
        }
        kinds
    }

    /// The frames in coded order, each as its place in the order shown, and for an I frame the
    /// place of the first frame of its group: B frames coded after it are shown before it.
    fn coded(shown: &[Kind]) -> Vec<(usize, usize)> {
        let mut order = Vec::new();
        let mut held = Vec::new();
        for (index, kind) in shown.iter().enumerate() {
            if *kind == Kind::B {
                held.push(index);
            } else {
                order.push((index, index - held.len()));
                order.extend(held.drain(..).map(|held| (held, 0)));
            }
        }
        order
    }

    /// The parity of the first and of the second field picture of a frame: 0 top, 1 bottom.
    fn parities(&self) -> [usize; 2] {
        if self.bottom_first { [1, 0] } else { [0, 1] }
    }

    /// The pictures in coded order, and the two fields of each frame in the order shown.
    fn build(&self) -> (Vec<Picture>, Vec<[Field; 2]>) {
        let shown = self.shown();
        let blank = Field::new(self.field_rows(), self.columns(), 0);
        let mut decoded = vec![[blank.clone(), blank]; shown.len()];
        let mut pictures = Vec::new();
        // The reference frame before the newest, and the newest.
        let (mut past, mut future) = (None, None);
        let mut base = 0;
        for (index, group_base) in Self::coded(&shown) {
            let kind = shown[index];
            let mut before = Vec::new();
            if kind == Kind::I {
                base = group_base;
                before.extend(sequence_header(self.width, self.height));
                before.extend(sequence_extension(self.chroma_422));
                before.extend(group_header(base, self.closed));
            }
            if kind != Kind::B {
                (past, future) = (future, Some(index));
            }
            let reference = index - base;
            let mut parts = Vec::new();
            for (position, parity) in self.parities().into_iter().enumerate() {
                let field_kind = if kind == Kind::I && position == 1 {
                    self.second_field_of_i
                } else {
                    kind
                };
                let place = Place {
                    index,
                    frame_kind: kind,
                    kind: field_kind,
                    parity,
                    position,
                    past,
                    future,
                };
                let writers = self.field_slices(place, &mut decoded);
                parts.push(Part {
                    headers: [
                        picture_header(reference, field_kind),
                        picture_coding_extension(field_kind, parity),
                    ]
                    .concat(),
                    slices: writers.iter().map(Slice::bytes).collect(),
                    writers,
                    after: Vec::new(),
                });
            }
            pictures.push(Picture {
                index,
                starts_a_group: kind == Kind::I,
                before,
                parts,
            });
        }
        (pictures, decoded)
    }

    /// Writes the slices of one field picture and sets the field in `decoded`.
    fn field_slices(&self, place: Place, decoded: &mut [[Field; 2]]) -> Vec<Slice> {
        let Place {
            index,
            kind,
            parity,
            ..
        } = place;
        let columns = self.columns();
        let grey = Field::new(self.field_rows(), columns, 128);
        let mut slices = Vec::new();
        for row in 0..self.field_rows() {
            let mut slice = Slice::new(row, self.chroma_422, kind);
            for column in 0..columns {
                let choice = (index * 7 + parity * 3 + row * 5 + column) % 4;
                let value = if kind == Kind::I || choice == 0 {
                    let values = if self.field_patch {
                        if parity == 0 && (3..7).contains(&column) {
                            [235, 128, 128]
                        } else {
                            [16, 128, 128]
                        }
                    } else {
                        [0, 1, 2].map(|plane| content(index, parity, row, column, plane))
                    };
                    slice.intra(values);
                    values
                } else if kind == Kind::P {
                    let select = self.p_field_select(place, choice, row, column);
                    // The reference fields of a P field are the two fields decoded last: for
                    // the second field picture of a frame, the first field of its own frame,
                    // which has the other parity, and the field of its own parity of the
                    // reference frame before.
                    let source = if place.position == 1 && select != parity {
                        &decoded[index][select]
                    } else {
                        place.past.map_or(&grey, |past| &decoded[past][select])
                    };
                    let inside_the_row = 0 < column && column + 1 < columns;
                    if self.skips && select == parity && inside_the_row {
                        slice.skip();
                    } else {
                        slice.predicted(Some(select), None);
                    }
                    source.at(row, column)
                } else {
                    let forward = &decoded[place.past.expect("a B frame follows two references")];
                    let backward = &decoded[place.future.expect("a reference frame")];
                    match choice {
                        1 => {
                            let select = (parity + column) % 2;
                            slice.predicted(Some(select), None);
                            forward[select].at(row, column)
                        }
                        2 => {
                            let select = (parity + column + 1) % 2;
                            slice.predicted(None, Some(select));
                            backward[select].at(row, column)
                        }
                        _ => {
                            slice.predicted(Some(parity), Some(1 - parity));
                            average(
                                forward[parity].at(row, column),
                                backward[1 - parity].at(row, column),
                            )
                        }
                    }
                };
                decoded[index][parity].set(row, column, value);
            }
            slices.push(slice);
        }
        slices
    }

    /// The parity of the field a macroblock of a P field picture predicts from.
    fn p_field_select(&self, place: Place, choice: usize, row: usize, column: usize) -> usize {
        let parity = place.parity;
        if place.frame_kind != Kind::I {
            return if choice == 1 { parity } else { 1 - parity };
        }
        // The P field of an I frame predicts from the I field of its frame alone, M2 7.6.3.5,
        // but for the one macroblock that is asked to do otherwise.
        let own_parity = matches!(
            self.damage,
            Some(Damage::PFieldOfAnIFrameReadsItsOwnParity { frame, row: at_row, column: at_column })
                if (frame, at_row, at_column) == (place.index, row, column)
        );
        if own_parity { parity } else { 1 - parity }
    }

    /// The pictures with the damage of the stream applied.
    fn damaged(&self, pictures: &mut [Picture]) {
        let Some(damage) = self.damage else {
            return;
        };
        match damage {
            Damage::WithoutASlice {
                picture,
                field,
                row,
            } => {
                pictures[picture].parts[field].slices.remove(row);
            }
            Damage::SliceCutShort {
                picture,
                field,
                row,
            } => {
                let part = &mut pictures[picture].parts[field];
                part.slices[row] = part.writers[row].cut_after(2);
            }
            Damage::SlicesThatOverlap {
                picture,
                field,
                row,
            } => {
                let part = &mut pictures[picture].parts[field];
                let other = if row == 0 { part.slices.len() - 1 } else { 0 };
                part.slices[other] = part.writers[other].cut_after(2);
                let again = part.writers[row].starting_at_macroblock(2);
                part.slices.insert(row + 1, again);
            }
            Damage::FieldOfZeros { picture, field } => {
                let part = &mut pictures[picture].parts[field];
                let size = part.headers.len() + part.slices.iter().map(Vec::len).sum::<usize>();
                part.headers = vec![0; size];
                part.slices.clear();
            }
            Damage::OtherTemporalReference { picture } => {
                // `temporal_reference` is the first 10 bits after the picture start code.
                pictures[picture].parts[1].headers[5] ^= 0x40;
            }
            Damage::SameParity { picture } => {
                let first = self.parities()[0];
                let headers = &mut pictures[picture].parts[1].headers;
                // `picture_structure` is the last 2 bits of the third byte after the start
                // code of the picture coding extension.
                let extension = headers
                    .windows(4)
                    .position(|code| code == [0, 0, 1, 0xB5])
                    .expect("a picture coding extension");
                let at = extension + 6;
                headers[at] = (headers[at] & 0xFC) | u8::try_from(1 + first).expect("1 or 2");
            }
            Damage::EndCodeBetweenTheFields { picture } => {
                pictures[picture].parts[0].after = SEQUENCE_END_CODE.to_vec();
            }
            Damage::StopsAfterAFirstField => {
                pictures.last_mut().expect("a picture").parts.pop();
            }
            Damage::PFieldOfAnIFrameReadsItsOwnParity { .. } => {}
        }
    }

    /// The place in coded order of the I frame the stream starts with.
    fn first_picture(&self, pictures: &[Picture]) -> usize {
        pictures
            .iter()
            .enumerate()
            .filter(|(_, picture)| picture.starts_a_group)
            .nth(self.first_group)
            .expect("the stream has the group it starts with")
            .0
    }

    /// The stream as its bytes.
    pub fn bytes(&self) -> Vec<u8> {
        let (mut pictures, _) = self.build();
        self.damaged(&mut pictures);
        let mut bytes: Vec<u8> = pictures[self.first_picture(&pictures)..]
            .iter()
            .flat_map(|picture| {
                let parts = picture.parts.iter().flat_map(|part| {
                    [&part.headers[..], &part.slices.concat(), &part.after].concat()
                });
                picture.before.iter().copied().chain(parts)
            })
            .collect();
        if !matches!(self.damage, Some(Damage::StopsAfterAFirstField)) {
            bytes.extend(SEQUENCE_END_CODE);
        }
        bytes
    }

    /// The frames a decoder shows for the sound stream, in the order shown: each as its luma
    /// plane, then Cb, then Cr, 8 bits a sample. A stream that starts with a later group shows
    /// its frames from the I frame of that group on: the B frames coded after that I frame
    /// predict from a frame the stream does not hold.
    pub fn frames(&self) -> Vec<Vec<u8>> {
        let (pictures, decoded) = self.build();
        let chroma_height = if self.chroma_422 {
            self.height
        } else {
            self.height / 2
        };
        // The lines of a field that a chroma macroblock row holds.
        let chroma_lines = if self.chroma_422 { 16 } else { 8 };
        decoded[pictures[self.first_picture(&pictures)].index..]
            .iter()
            .map(|frame| {
                let plane = |plane: usize, height: usize, width: usize, lines: usize| {
                    let columns = width / self.columns();
                    (0..height).flat_map(move |line| {
                        let field = &frame[line % 2];
                        let row = line / 2 / lines;
                        (0..width).map(move |x| field.at(row, x / columns)[plane])
                    })
                };
                plane(0, self.height, self.width, 16)
                    .chain(plane(1, chroma_height, self.width / 2, chroma_lines))
                    .chain(plane(2, chroma_height, self.width / 2, chroma_lines))
                    .collect()
            })
            .collect()
    }
}

/// The streams of the fixtures: the name of each without its extension, and the stream.
pub fn fixtures() -> Vec<(&'static str, Stream)> {
    let mut fixtures = whole_streams();
    fixtures.extend(
        streams_with_damage()
            .into_iter()
            .map(|(name, damage)| (name, damaged(damage))),
    );
    // The stream that starts with an open group, with its groups marked closed: FFmpeg decodes
    // the two B frames after the first I frame from a grey frame.
    fixtures.push((
        "unproven-b-field-pictures-first-in-a-group-marked-closed",
        Stream {
            first_group: 1,
            frames: 14,
            closed: true,
            ..Stream::of(10)
        },
    ));
    fixtures
}

/// The stream of 10 frames that every damaged fixture is made of, with its damage.
fn damaged(damage: Damage) -> Stream {
    Stream {
        damage: Some(damage),
        ..Stream::of(10)
    }
}

/// The fixtures without damage.
fn whole_streams() -> Vec<(&'static str, Stream)> {
    let sound = Stream::of(10);
    vec![
        ("mpeg2-field-pictures-top-first", sound.clone()),
        (
            "mpeg2-field-pictures-bottom-first",
            Stream {
                bottom_first: true,
                ..sound.clone()
            },
        ),
        (
            "mpeg2-field-pictures-422",
            Stream {
                chroma_422: true,
                ..sound.clone()
            },
        ),
        (
            "mpeg2-field-pictures-with-i-fields",
            Stream {
                second_field_of_i: Kind::I,
                bottom_first: true,
                height: 96,
                ..sound.clone()
            },
        ),
        (
            "mpeg2-field-pictures-with-skipped-macroblocks",
            Stream {
                pattern: &[Kind::I, Kind::P, Kind::P, Kind::P],
                skips: true,
                ..sound.clone()
            },
        ),
        (
            "mpeg2-field-pictures-starting-with-an-open-group",
            Stream {
                first_group: 1,
                frames: 14,
                ..sound.clone()
            },
        ),
        (
            "mpeg2-field-pictures-field-patch-tff",
            Stream {
                width: 160,
                height: 64,
                frames: 25,
                pattern: &[Kind::I],
                second_field_of_i: Kind::I,
                field_patch: true,
                ..sound.clone()
            },
        ),
        (
            "mpeg2-field-pictures-field-patch-bff",
            Stream {
                width: 160,
                height: 64,
                frames: 25,
                bottom_first: true,
                pattern: &[Kind::I],
                second_field_of_i: Kind::I,
                field_patch: true,
                ..sound
            },
        ),
    ]
}

/// What is wrong with each other fixture. The first is a recording that stops, which is read
/// up to its last whole frame. In coded order the second frame holds two P field pictures, the
/// fourth two B field pictures and the fifth an I and a P field picture.
fn streams_with_damage() -> Vec<(&'static str, Damage)> {
    vec![
        (
            "mpeg2-field-pictures-stopping-after-a-first-field",
            Damage::StopsAfterAFirstField,
        ),
        (
            "damaged-field-picture-without-a-slice",
            Damage::WithoutASlice {
                picture: 1,
                field: 1,
                row: 0,
            },
        ),
        (
            "damaged-field-picture-with-a-slice-cut-short",
            Damage::SliceCutShort {
                picture: 3,
                field: 0,
                row: 1,
            },
        ),
        (
            "damaged-second-field-picture-with-a-slice-cut-short",
            Damage::SliceCutShort {
                picture: 1,
                field: 1,
                row: 1,
            },
        ),
        (
            "damaged-field-picture-with-slices-that-overlap",
            Damage::SlicesThatOverlap {
                picture: 1,
                field: 1,
                row: 1,
            },
        ),
        (
            "unproven-zeros-for-a-second-field-picture",
            Damage::FieldOfZeros {
                picture: 1,
                field: 1,
            },
        ),
        (
            "unproven-zeros-for-a-first-field-picture",
            Damage::FieldOfZeros {
                picture: 3,
                field: 0,
            },
        ),
        (
            "damaged-field-pictures-of-two-frames",
            Damage::OtherTemporalReference { picture: 1 },
        ),
        (
            "damaged-field-pictures-of-one-parity",
            Damage::SameParity { picture: 1 },
        ),
        (
            "unproven-sequence-end-code-between-two-field-pictures",
            Damage::EndCodeBetweenTheFields { picture: 4 },
        ),
        (
            "damaged-p-field-predicted-from-before-the-stream",
            Damage::PFieldOfAnIFrameReadsItsOwnParity {
                frame: 0,
                row: 1,
                column: 2,
            },
        ),
        (
            "damaged-p-field-of-an-i-frame-predicted-from-the-frame-before",
            Damage::PFieldOfAnIFrameReadsItsOwnParity {
                frame: 6,
                row: 1,
                column: 3,
            },
        ),
    ]
}

/// The sequence end code.
const SEQUENCE_END_CODE: [u8; 4] = [0, 0, 1, 0xB7];

/// Where a field picture stands in its stream.
#[derive(Clone, Copy)]
struct Place {
    /// The place of its frame in the order shown.
    index: usize,
    /// The coding type of its frame: that of the first field picture.
    frame_kind: Kind,
    kind: Kind,
    /// 0 for a top field, 1 for a bottom field.
    parity: usize,
    /// 0 for the first field picture of its frame, 1 for the second.
    position: usize,
    /// The reference frame before the newest, as its place in the order shown.
    past: Option<usize>,
    /// The newest reference frame.
    future: Option<usize>,
}

/// One frame of the stream in coded order.
struct Picture {
    /// Its place in the order shown.
    index: usize,
    starts_a_group: bool,
    /// The sequence header, the sequence extension and the group header before it.
    before: Vec<u8>,
    parts: Vec<Part>,
}

/// One field picture.
struct Part {
    /// The picture header and the picture coding extension.
    headers: Vec<u8>,
    slices: Vec<Vec<u8>>,
    /// What wrote each slice, to write a part of it again.
    writers: Vec<Slice>,
    /// What follows the last slice.
    after: Vec<u8>,
}

/// The Y, Cb and Cr value of each macroblock of one field.
#[derive(Clone)]
struct Field {
    columns: usize,
    values: Vec<[u8; 3]>,
}

impl Field {
    fn new(rows: usize, columns: usize, fill: u8) -> Self {
        Self {
            columns,
            values: vec![[fill; 3]; rows * columns],
        }
    }

    fn at(&self, row: usize, column: usize) -> [u8; 3] {
        self.values[row * self.columns + column]
    }

    fn set(&mut self, row: usize, column: usize, value: [u8; 3]) {
        self.values[row * self.columns + column] = value;
    }
}

/// The value an intra macroblock codes: it differs with the frame, the field, the place and
/// the plane.
fn content(frame: usize, parity: usize, row: usize, column: usize, plane: usize) -> u8 {
    let base = (frame * 37 + parity * 101 + row * 23 + column * 11 + plane * 59) % 200;
    u8::try_from(28 + base).expect("at most 227")
}

/// The average of two predictions, rounded up, M2 7.6.7.1.
fn average(one: [u8; 3], two: [u8; 3]) -> [u8; 3] {
    [0, 1, 2].map(|plane| {
        let sum = u16::from(one[plane]) + u16::from(two[plane]);
        u8::try_from(sum.div_ceil(2)).expect("the average of two bytes")
    })
}

/// Bits written most significant bit first.
#[derive(Clone, Default)]
struct Bits(Vec<bool>);

impl Bits {
    /// Writes the low `count` bits of `value`.
    fn put(&mut self, value: usize, count: usize) {
        self.0
            .extend((0..count).rev().map(|shift| (value >> shift) & 1 == 1));
    }

    /// Writes a code of a table of the standard, given as its digits.
    fn code(&mut self, digits: &str) {
        self.0.extend(digits.bytes().map(|digit| digit == b'1'));
    }

    /// The bits as bytes, with zero bits up to the next byte.
    fn bytes(&self) -> Vec<u8> {
        self.0
            .chunks(8)
            .map(|byte| {
                byte.iter()
                    .enumerate()
                    .fold(0, |byte, (at, &bit)| byte | (u8::from(bit) << (7 - at)))
            })
            .collect()
    }
}

/// A start code and the bits after it.
fn unit(code: u8, bits: &Bits) -> Vec<u8> {
    [vec![0, 0, 1, code], bits.bytes()].concat()
}

/// `dct_dc_size_luminance`, M2 table B.12, for the sizes 0 to 9.
const LUMA_SIZE: [&str; 10] = [
    "100", "00", "01", "101", "110", "1110", "11110", "111110", "1111110", "11111110",
];
/// `dct_dc_size_chrominance`, M2 table B.13, for the sizes 0 to 9.
const CHROMA_SIZE: [&str; 10] = [
    "00",
    "01",
    "10",
    "110",
    "1110",
    "11110",
    "111110",
    "1111110",
    "11111110",
    "111111110",
];
/// `macroblock_address_increment`, M2 table B.1, for the increments 1 to 6.
const INCREMENT: [&str; 6] = ["1", "011", "010", "0011", "0010", "00011"];

/// A sequence header, M2 6.2.2.1: square pixels, 25 frames per second, a variable bit rate and
/// the default quantiser matrices.
fn sequence_header(width: usize, height: usize) -> Vec<u8> {
    let mut bits = Bits::default();
    bits.put(width, 12);
    bits.put(height, 12);
    bits.put(1, 4);
    bits.put(3, 4);
    bits.put(0x3FFFF, 18);
    bits.put(1, 1);
    // `vbv_buffer_size_value`, `constrained_parameters_flag` and the two flags that load a
    // quantiser matrix.
    bits.put(112, 10);
    bits.put(0, 3);
    unit(0xB3, &bits)
}

/// A sequence extension, M2 6.2.2.3, of an interlaced sequence: the main profile at main level,
/// or the 4:2:2 profile at main level.
fn sequence_extension(chroma_422: bool) -> Vec<u8> {
    let mut bits = Bits::default();
    bits.put(1, 4);
    bits.put(if chroma_422 { 0x85 } else { 0x48 }, 8);
    // `progressive_sequence`.
    bits.put(0, 1);
    bits.put(if chroma_422 { 2 } else { 1 }, 2);
    // The size extensions, the bit rate extension, a marker bit, the VBV buffer size extension,
    // `low_delay` and the frame rate extension.
    bits.put(0, 4);
    bits.put(0, 12);
    bits.put(1, 1);
    bits.put(0, 8);
    bits.put(0, 8);
    unit(0xB5, &bits)
}

/// A group of pictures header, M2 6.2.2.6, whose time code is that of the frame `frame` at 25
/// frames per second.
fn group_header(frame: usize, closed: bool) -> Vec<u8> {
    let mut bits = Bits::default();
    // `drop_frame_flag`, hours and minutes, a marker bit.
    bits.put(0, 12);
    bits.put(1, 1);
    bits.put(frame / 25, 6);
    bits.put(frame % 25, 6);
    bits.put(usize::from(closed), 1);
    // `broken_link`.
    bits.put(0, 1);
    unit(0xB8, &bits)
}

/// A picture header, M2 6.2.3.
fn picture_header(reference: usize, kind: Kind) -> Vec<u8> {
    let mut bits = Bits::default();
    bits.put(reference, 10);
    bits.put(
        match kind {
            Kind::I => 1,
            Kind::P => 2,
            Kind::B => 3,
        },
        3,
    );
    // `vbv_delay`.
    bits.put(0xFFFF, 16);
    // For each direction the picture predicts from: `full_pel_vector` and the `f_code` 7.
    let directions = match kind {
        Kind::I => 0,
        Kind::P => 1,
        Kind::B => 2,
    };
    for _ in 0..directions {
        bits.put(0b0111, 4);
    }
    // `extra_bit_picture`.
    bits.put(0, 1);
    unit(0x00, &bits)
}

/// The picture coding extension, M2 6.2.3.1, of the field picture of `parity`: 8 bits of DC and
/// every flag clear.
fn picture_coding_extension(kind: Kind, parity: usize) -> Vec<u8> {
    let mut bits = Bits::default();
    bits.put(8, 4);
    let forward = if kind == Kind::I { 15 } else { 1 };
    let backward = if kind == Kind::B { 1 } else { 15 };
    for f_code in [forward, forward, backward, backward] {
        bits.put(f_code, 4);
    }
    // `intra_dc_precision`.
    bits.put(0, 2);
    // `picture_structure`: 1 for a top field, 2 for a bottom field.
    bits.put(1 + parity, 2);
    bits.put(0, 10);
    unit(0xB5, &bits)
}

/// Writes the macroblocks of one slice and follows the DC predictors.
#[derive(Clone)]
struct Slice {
    bits: Bits,
    row: usize,
    chroma_422: bool,
    kind: Kind,
    dc: [i32; 3],
    /// The address increment of the next coded macroblock.
    pending: usize,
    /// How many bits were written after each coded macroblock.
    ends: Vec<usize>,
}

/// The bits of a slice before its first macroblock: the quantiser scale code 2 and no extra
/// information.
fn slice_start() -> Bits {
    let mut bits = Bits::default();
    bits.put(2, 5);
    bits.put(0, 1);
    bits
}

impl Slice {
    fn new(row: usize, chroma_422: bool, kind: Kind) -> Self {
        Self {
            bits: slice_start(),
            row,
            chroma_422,
            kind,
            dc: [128; 3],
            pending: 1,
            ends: Vec::new(),
        }
    }

    /// A skipped macroblock: the next coded one gets a larger address increment.
    fn skip(&mut self) {
        self.pending += 1;
        self.dc = [128; 3];
    }

    fn increment(&mut self) {
        self.bits.code(INCREMENT[self.pending - 1]);
        self.pending = 1;
    }

    /// A block with a DC coefficient alone, M2 7.2.1, and the end of block code of table B.14.
    fn dc_block(&mut self, plane: usize, value: u8) {
        let difference = i32::from(value) - self.dc[plane];
        self.dc[plane] = i32::from(value);
        let size = usize::try_from(difference.unsigned_abs().bit_width()).expect("at most 32");
        self.bits
            .code(if plane == 0 { LUMA_SIZE } else { CHROMA_SIZE }[size]);
        if size > 0 {
            let coded = if difference > 0 {
                difference
            } else {
                difference + (1 << size) - 1
            };
            self.bits
                .put(usize::try_from(coded).expect("not negative"), size);
        }
        self.bits.code("10");
    }

    /// An intra macroblock of one value for each plane.
    fn intra(&mut self, values: [u8; 3]) {
        self.increment();
        // `macroblock_type` "intra", M2 tables B.2 to B.4.
        self.bits
            .code(if self.kind == Kind::I { "1" } else { "00011" });
        for _ in 0..4 {
            self.dc_block(0, values[0]);
        }
        for _ in 0..if self.chroma_422 { 2 } else { 1 } {
            self.dc_block(1, values[1]);
            self.dc_block(2, values[2]);
        }
        self.ends.push(self.bits.0.len());
    }

    /// A zero vector into the field of the parity `select`: `motion_vertical_field_select` and
    /// the motion code 0 twice, M2 6.2.5.2.
    fn vector(&mut self, select: usize) {
        self.bits.put(select, 1);
        self.bits.code("11");
    }

    /// A macroblock without coefficients that predicts from the field of the parity `forward`
    /// of the reference frame before, of the parity `backward` of the one after, or from both.
    fn predicted(&mut self, forward: Option<usize>, backward: Option<usize>) {
        self.increment();
        // `macroblock_type` with motion and without a coded pattern, M2 tables B.3 and B.4.
        self.bits.code(match (self.kind, forward, backward) {
            (Kind::P, ..) => "001",
            (_, Some(_), Some(_)) => "10",
            (_, None, _) => "010",
            (_, Some(_), None) => "0010",
        });
        // `field_motion_type`: field-based prediction, M2 table 6-18.
        self.bits.code("01");
        for select in [forward, backward].into_iter().flatten() {
            self.vector(select);
        }
        self.dc = [128; 3];
        self.ends.push(self.bits.0.len());
    }

    fn bytes(&self) -> Vec<u8> {
        unit(self.code(), &self.bits)
    }

    /// The start code of the slice: its row, from 1.
    fn code(&self) -> u8 {
        u8::try_from(self.row + 1).expect("a small picture")
    }

    /// The slice with only its first `macroblocks` coded macroblocks.
    fn cut_after(&self, macroblocks: usize) -> Vec<u8> {
        unit(
            self.code(),
            &Bits(self.bits.0[..self.ends[macroblocks - 1]].to_vec()),
        )
    }

    /// A slice of the same row that starts at the macroblock of the column `first`, in a slice
    /// that skips no macroblock. Its DC predictors start where the whole slice had them, so it
    /// shows other values: only its macroblock count matters.
    fn starting_at_macroblock(&self, first: usize) -> Vec<u8> {
        let mut bits = slice_start();
        bits.code(INCREMENT[first]);
        // Without the address increment "1" of that macroblock.
        bits.0
            .extend_from_slice(&self.bits.0[self.ends[first - 1] + 1..]);
        unit(self.code(), &bits)
    }
}
