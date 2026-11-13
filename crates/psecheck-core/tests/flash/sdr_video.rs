//! SDR video. ITU-R BT.1702-3 measures it on the BT.1886 display of its Annex
//! 2, Ofcom and ISO 9241-391 with the curve of Ofcom's voltage table, so the
//! same code values can be a flash under one rule set and not under another.

use psecheck_testgen::ColourEncoding;

use crate::support::{ALL_FAIL, ALL_PASS, Fail, Pass, Verdicts, Video, grey, toggling};

/// Seven changes between two narrow-range greys within a quarter of a
/// second, over the whole frame.
fn flashing(bit_depth: u8, darker: u16, brighter: u16) -> Verdicts {
    Video {
        width: 4,
        height: 4,
        bit_depth,
        colour_encoding: ColourEncoding::Bt709Video,
        frame_rate: (25, 1),
        background: grey(darker),
        area_pixels: 16,
        colours: toggling(grey(darker), grey(brighter), &[2, 3, 4, 5, 6, 7, 8], 40),
    }
    .verdicts()
}

// 8 bit: black is code value 16, white 235.

#[test]
fn eight_bit_below_20_cd_m2_under_both_displays() {
    // Code 89 is 19.98 cd/m2 on Ofcom's table, 19.91 above its black of
    // 0.07, and 14.32 cd/m2 on a BT.1886 display.
    assert_eq!(flashing(8, 16, 89), ALL_PASS);
}

#[test]
fn eight_bit_20_cd_m2_on_ofcoms_table_only() {
    // Code 90 is 20.47 cd/m2 above black on Ofcom's table and 14.80 cd/m2
    // on a BT.1886 display. Code 99 is 19.49 cd/m2 on a BT.1886 display.
    assert_eq!(flashing(8, 16, 90), [Pass, Fail, Fail]);
    assert_eq!(flashing(8, 16, 99), [Pass, Fail, Fail]);
}

#[test]
fn eight_bit_20_cd_m2_under_both_displays() {
    // Code 100 is 20.06 cd/m2 on a BT.1886 display.
    assert_eq!(flashing(8, 16, 100), ALL_FAIL);
}

#[test]
fn eight_bit_darker_state_around_160_cd_m2() {
    // Code 213 is 159.48 cd/m2 on Ofcom's table and code 214 is 161.21.
    // On a BT.1886 display code 215 is 158.93 cd/m2 and code 216 is 160.86.
    assert_eq!(flashing(8, 213, 235), ALL_FAIL);
    assert_eq!(flashing(8, 214, 235), [Fail, Pass, Pass]);
    assert_eq!(flashing(8, 215, 235), [Fail, Pass, Pass]);
    assert_eq!(flashing(8, 216, 235), ALL_PASS);
}

// 10 bit: black is code value 64, white 940.

#[test]
fn ten_bit_20_cd_m2_under_each_display() {
    // On Ofcom's table code 356 is 19.91 cd/m2 above black and code 357 is
    // 20.05. On a BT.1886 display code 399 is 19.91 cd/m2 and code 400 is
    // 20.06, the value ITU-R BT.1702-3 Annex 2 gives for it.
    assert_eq!(flashing(10, 64, 356), ALL_PASS);
    assert_eq!(flashing(10, 64, 357), [Pass, Fail, Fail]);
    assert_eq!(flashing(10, 64, 399), [Pass, Fail, Fail]);
    assert_eq!(flashing(10, 64, 400), ALL_FAIL);
}

#[test]
fn ten_bit_darker_state_around_160_cd_m2() {
    // Code 853 is 159.91 cd/m2 on Ofcom's table and code 854 is 160.34.
    // On a BT.1886 display code 862 is 159.89 cd/m2 and code 863 is 160.37.
    assert_eq!(flashing(10, 853, 940), ALL_FAIL);
    assert_eq!(flashing(10, 854, 940), [Fail, Pass, Pass]);
    assert_eq!(flashing(10, 862, 940), [Fail, Pass, Pass]);
    assert_eq!(flashing(10, 863, 940), ALL_PASS);
}
