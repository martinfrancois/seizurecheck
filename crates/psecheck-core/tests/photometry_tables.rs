//! Pins every lookup table of the SDR photometric models.
//!
//! A table is the only part of photometry that is built with floating-point
//! functions, so it is the only part that could differ between platforms. The
//! digests below were computed outside this code base, from the same formulas
//! evaluated with 60-digit decimal arithmetic. A platform whose table differs
//! in one entry fails here.

use std::fmt::Write;

use psecheck_core::colour::{Primaries, Range};
use psecheck_core::frame::BitDepth;
use psecheck_core::photometry::{MAX_LIGHT, Photometer, PhotometricModel};
use sha3::{Digest, Sha3_256};

/// Model, range, bit depth and the SHA3-256 digest of the table: every entry
/// as four little-endian bytes, from code value 0 upwards.
const TABLE_DIGESTS: [(PhotometricModel, Range, u8, &str); 54] = [
    (
        PhotometricModel::Srgb,
        Range::Full,
        8,
        "0a2aeb325d13c6f5d20487774117f38364cfa067dee6b27cda420718dbc8006b",
    ),
    (
        PhotometricModel::Srgb,
        Range::Full,
        9,
        "d46709cb881bd224b9fcd44a6cea7db764e49c55048094e52c315b75ed97e34b",
    ),
    (
        PhotometricModel::Srgb,
        Range::Full,
        10,
        "ff49cb02201a2d10152a6055a178a0837decd925218f07cdce5d057f325d88a3",
    ),
    (
        PhotometricModel::Srgb,
        Range::Full,
        11,
        "892663fa3fe67f60ae5ba1b99a947aa9cd312ddb53c5bf25ab37714664c09822",
    ),
    (
        PhotometricModel::Srgb,
        Range::Full,
        12,
        "c6cf850113afdd7594f9d498f781961b0056ff78973a2b1d9b5151085251a335",
    ),
    (
        PhotometricModel::Srgb,
        Range::Full,
        13,
        "6c0d1560252d1214f5f6c0e681c95bf5d7e6ab55bf892c3bdfb588088f1f6e3d",
    ),
    (
        PhotometricModel::Srgb,
        Range::Full,
        14,
        "a8a8a00c8eda37b23d4a661e6cd6477c9c4249350918d5dfdecbad0fb4163306",
    ),
    (
        PhotometricModel::Srgb,
        Range::Full,
        15,
        "acce01a06186011920fa6cef119bdca720053c16ce7ce35fc9db5010cfa8eb6c",
    ),
    (
        PhotometricModel::Srgb,
        Range::Full,
        16,
        "4771a1fcc3976749cc504ef6bf0c592916b7b021f1497f72a41fc810e9633524",
    ),
    (
        PhotometricModel::Srgb,
        Range::Narrow,
        8,
        "7a5e5d59bbbe4ed9a8096cdc35d2ca7628778857c8b961cd6b030c7a4db5a4cd",
    ),
    (
        PhotometricModel::Srgb,
        Range::Narrow,
        9,
        "c594e0252359c18f0bf0977a650776a800afe0f39ee737b388263e2110769b87",
    ),
    (
        PhotometricModel::Srgb,
        Range::Narrow,
        10,
        "6b1349654705a732f2ba2f8432a4e819686996d78d7f5d098378407e688b1d25",
    ),
    (
        PhotometricModel::Srgb,
        Range::Narrow,
        11,
        "220fb606561df1e71116442e0ae89d0a9ddd875b7fc9d6660d7cba5076425693",
    ),
    (
        PhotometricModel::Srgb,
        Range::Narrow,
        12,
        "3167353dae70ab217121f7523f18c64e4d40f20e97b82e01acf2f29505d7bf16",
    ),
    (
        PhotometricModel::Srgb,
        Range::Narrow,
        13,
        "e46f1879f2bb83c08a5e9b00166b6ed5e8b64c8bdf32cf8c7e71ec378acdc499",
    ),
    (
        PhotometricModel::Srgb,
        Range::Narrow,
        14,
        "edcf195737c4e68bc812d2a45bf64238fb6ad0af9a0c55459b6af94e97a44c10",
    ),
    (
        PhotometricModel::Srgb,
        Range::Narrow,
        15,
        "6448a8c56f54b315fce5fbed2664afd75f64bb16d9ec579726339e3a34bf2d5d",
    ),
    (
        PhotometricModel::Srgb,
        Range::Narrow,
        16,
        "52db9cc50e4f8821a51ad48fa293a91e90baa7ff0af01ebb830286e427bd2639",
    ),
    (
        PhotometricModel::Bt1886,
        Range::Full,
        8,
        "d4926d2de654e0e019cd21df7be85fd402f1495b23d6e698818994637354a2a4",
    ),
    (
        PhotometricModel::Bt1886,
        Range::Full,
        9,
        "c4e150f6faa3722d81e86341d258b1ab60494b4665e39202921812c35722298e",
    ),
    (
        PhotometricModel::Bt1886,
        Range::Full,
        10,
        "ee0a9eae52181609b84de22e8755e7c8f2092231c50b43704359a6910f347397",
    ),
    (
        PhotometricModel::Bt1886,
        Range::Full,
        11,
        "3001e0facf208294181e485382a845c0ea88df4123762e4108967c9b9b4ea7f7",
    ),
    (
        PhotometricModel::Bt1886,
        Range::Full,
        12,
        "8bd0f1722ff541566643d8e44f11368945d78edc7973ce9e81496e5afe9bd55c",
    ),
    (
        PhotometricModel::Bt1886,
        Range::Full,
        13,
        "e43c5e57110016ce62102dbfd05f4b13dc3a61e86463f1e825eb1035cf130867",
    ),
    (
        PhotometricModel::Bt1886,
        Range::Full,
        14,
        "9b4a3789f285c5bd61a0e31cff307f8efd80139fe93b414c613562fa42341835",
    ),
    (
        PhotometricModel::Bt1886,
        Range::Full,
        15,
        "4b4611f363ab3bd5688bd6526625ac72af4d15e31b1e33e4160646f2eb67a178",
    ),
    (
        PhotometricModel::Bt1886,
        Range::Full,
        16,
        "7e20c09fd89456ebe2b9fc6d3532760d64af0ab7d9848bd5dcf49a574b8016b6",
    ),
    (
        PhotometricModel::Bt1886,
        Range::Narrow,
        8,
        "30abf783e4fbfb933029b0efbd87a591bc7ff62879bf164c80cdd13c2e1b2ca2",
    ),
    (
        PhotometricModel::Bt1886,
        Range::Narrow,
        9,
        "322410f3d90bc382a26c5e3329b1316dcc3060b3788395b7de22650472f69ab6",
    ),
    (
        PhotometricModel::Bt1886,
        Range::Narrow,
        10,
        "267535b96c29097ada3b60eeadaf73fb81951f2ff05ec2bf98e976cc4949e9bb",
    ),
    (
        PhotometricModel::Bt1886,
        Range::Narrow,
        11,
        "e4ce4673ad530ecfcfa3bf93d06ec0f26c54c0f2f856f308ecc5c70b95df5836",
    ),
    (
        PhotometricModel::Bt1886,
        Range::Narrow,
        12,
        "6d47148ccab2e198d4a59ad5ddc5cc9064e2f661e5b02dd3705c55c8009a7493",
    ),
    (
        PhotometricModel::Bt1886,
        Range::Narrow,
        13,
        "f8e9aff6c0d14d7e0ccc68c66aa3a42867b0546b4c2b4a02923db77aa0eee528",
    ),
    (
        PhotometricModel::Bt1886,
        Range::Narrow,
        14,
        "69f078b8ed4c5b1f6699b84bb546c5927e2a66d9a6e850ef15988f58e11d7af2",
    ),
    (
        PhotometricModel::Bt1886,
        Range::Narrow,
        15,
        "7b439a1c2c87846cf2496601da5e8f66be22d47a53d4f8cca277d363f703cedf",
    ),
    (
        PhotometricModel::Bt1886,
        Range::Narrow,
        16,
        "d6e13c7ce7661b36943858626651ef9d7ce3703fb93c1f76005f560a4d146f81",
    ),
    (
        PhotometricModel::OfcomTable,
        Range::Full,
        8,
        "d6748d4b60f9274677ebc7c5f0ccf4c808bd31ee9d2571bb7c6d2c2913adf2b5",
    ),
    (
        PhotometricModel::OfcomTable,
        Range::Full,
        9,
        "44c0e1c69725604d7b37321976708fe591bb986bf3225af413737c02a449aecb",
    ),
    (
        PhotometricModel::OfcomTable,
        Range::Full,
        10,
        "7b0828d37f94008fec8f04d2276c00487dd9d463ee9bc92176fe3bb04d6e33a5",
    ),
    (
        PhotometricModel::OfcomTable,
        Range::Full,
        11,
        "2d7f5fc0d04bb9789893a32e9fa094a5482dbadbbbf4f9be6a89d06617b3bb99",
    ),
    (
        PhotometricModel::OfcomTable,
        Range::Full,
        12,
        "09afcc9d11d8cea3187d4b67ce19a457a90d0b23119a131a7fcbbb3593feac0d",
    ),
    (
        PhotometricModel::OfcomTable,
        Range::Full,
        13,
        "7f51de0f5de412345dd70a207d5b48ebea078a2171f9a10c5fa92cffbf52b9e5",
    ),
    (
        PhotometricModel::OfcomTable,
        Range::Full,
        14,
        "beb7d1c671c73627567ce09611e582b4468a3827ff1b6137bc1a680c1a8c2a75",
    ),
    (
        PhotometricModel::OfcomTable,
        Range::Full,
        15,
        "7e760d9641153cf78464bcc27c1b7f473377f13a787267016355dc3eac6c3e63",
    ),
    (
        PhotometricModel::OfcomTable,
        Range::Full,
        16,
        "f5662e9c8bb8be733b988ebbe34b4d71399c2deaf63506e6ddda89ce0a351092",
    ),
    (
        PhotometricModel::OfcomTable,
        Range::Narrow,
        8,
        "88cbc8f6982c6a024af5e11f7be4d31fd363f1fab0b8c84d8a71b23f4613a4b0",
    ),
    (
        PhotometricModel::OfcomTable,
        Range::Narrow,
        9,
        "730839eae78992199545816f32c1729edd62f1489fb163c7dadd4b100ecbe3b4",
    ),
    (
        PhotometricModel::OfcomTable,
        Range::Narrow,
        10,
        "3b4829dea019ae0084d7ca0b3cde2a2fb964b9c0ad2dc57828d9e0c33374d110",
    ),
    (
        PhotometricModel::OfcomTable,
        Range::Narrow,
        11,
        "875bfa7b45808c2421d69bb4e20c1d0b00004330f0eb2be7be767159debde67d",
    ),
    (
        PhotometricModel::OfcomTable,
        Range::Narrow,
        12,
        "898cbed952667d9d65176c698ccee0b9b4d09d2b8c0d6b41f30fbf4fed43aa4a",
    ),
    (
        PhotometricModel::OfcomTable,
        Range::Narrow,
        13,
        "25f7d42c610dd47a1064df34ba067ebd726f22945a8fd5a3f06124f40584a14b",
    ),
    (
        PhotometricModel::OfcomTable,
        Range::Narrow,
        14,
        "049b9195687f6bd20d920fcb0e4c74e4e0e3ce7382a96c18dfa4e318ed553fbc",
    ),
    (
        PhotometricModel::OfcomTable,
        Range::Narrow,
        15,
        "d98ed49cebb3d7c5953cbfd8319a24544ab07261c0f2b7fcddede730d36615cd",
    ),
    (
        PhotometricModel::OfcomTable,
        Range::Narrow,
        16,
        "d15a98f0de2041fe10e2e1e0548e6b82bb86bdbcd1ba703eccfa1bef3517b381",
    ),
];

fn photometer(model: PhotometricModel, range: Range, bits: u8) -> Photometer {
    let bit_depth = BitDepth::new(bits).expect("a supported bit depth");
    Photometer::new(model, bit_depth, range, Primaries::Bt709)
}

fn digest(table: &[u32]) -> String {
    let mut hasher = Sha3_256::new();
    for entry in table {
        hasher.update(entry.to_le_bytes());
    }
    let mut hex = String::new();
    for byte in hasher.finalize() {
        write!(hex, "{byte:02x}").expect("a string takes any text");
    }
    hex
}

#[test]
fn every_table_has_its_pinned_digest() {
    for (model, range, bits, expected) in TABLE_DIGESTS {
        let photometer = photometer(model, range, bits);

        assert_eq!(
            photometer.table().len(),
            1 << bits,
            "{model:?} {range:?} {bits} bit has one entry per code value"
        );
        assert_eq!(
            digest(photometer.table()),
            expected,
            "{model:?} {range:?} {bits} bit"
        );
    }
}

#[test]
fn every_model_range_and_bit_depth_is_pinned() {
    let models = [
        PhotometricModel::Srgb,
        PhotometricModel::Bt1886,
        PhotometricModel::OfcomTable,
    ];

    for model in models {
        for range in [Range::Full, Range::Narrow] {
            for bits in BitDepth::MIN..=BitDepth::MAX {
                let pinned = TABLE_DIGESTS
                    .iter()
                    .filter(|&&(m, r, b, _)| m == model && r == range && b == bits)
                    .count();
                assert_eq!(pinned, 1, "{model:?} {range:?} {bits} bit");
            }
        }
    }
}

/// The chromaticity division multiplies light by 9 * 65,536 * 65,536 in 64
/// bits. That holds while no table entry exceeds `MAX_LIGHT`.
#[test]
fn no_sdr_table_exceeds_the_light_the_chromaticity_division_can_hold() {
    for (model, range, bits, _) in TABLE_DIGESTS {
        let photometer = photometer(model, range, bits);
        let brightest = photometer.table().iter().copied().max();

        assert!(
            brightest <= Some(MAX_LIGHT),
            "{model:?} {range:?} {bits} bit reaches {brightest:?}"
        );
    }
}
