//! Pins every lookup table of the photometric models.
//!
//! A table is the only part of photometry that is built with floating-point
//! functions, so it is the only part that could differ between platforms. The
//! digests below were computed outside this code base, from the same formulas
//! evaluated with 60-digit decimal arithmetic. A platform whose table differs
//! in one entry fails here.

use std::fmt::Write;

use seizurecheck_core::colour::{PngGamma, Primaries, Range};
use seizurecheck_core::frame::BitDepth;
use seizurecheck_core::photometry::{MAX_LIGHT, Photometer, PhotometricModel};
use sha3::{Digest, Sha3_256};

/// Model, range, bit depth and the SHA3-256 digest of the table: every entry
/// as four little-endian bytes, from code value 0 upwards.
const TABLE_DIGESTS: [(PhotometricModel, Range, u8, &str); 126] = [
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
    (
        PhotometricModel::Gamma22,
        Range::Full,
        8,
        "32ffe120a3ed106043d0a5aebc5ad160a3d1142c44298d42986d5410f96f5d2c",
    ),
    (
        PhotometricModel::Gamma22,
        Range::Full,
        9,
        "acecbeb02f5fe445b32112fac245a2393ac19f152b3c651fa471a1e065fc3424",
    ),
    (
        PhotometricModel::Gamma22,
        Range::Full,
        10,
        "57796a6a70a118a654e0d7827b397a50ea4b8289e449b0fecb06154eae5e8b0c",
    ),
    (
        PhotometricModel::Gamma22,
        Range::Full,
        11,
        "7704bd65e9a70a753bbb778f094af6231851b7188d0db941e0ca29f89e778f94",
    ),
    (
        PhotometricModel::Gamma22,
        Range::Full,
        12,
        "6f4cda88d6cd0f1181edbc50e3030ba32b425b62eef3579c8e9fd5e2f2a8ed0a",
    ),
    (
        PhotometricModel::Gamma22,
        Range::Full,
        13,
        "cee5b34161837b6235ea0bd7100912566b7c1c7bf10f2a5196b8fac7884724e5",
    ),
    (
        PhotometricModel::Gamma22,
        Range::Full,
        14,
        "da87030f3040316bea6fc41001d578515df71c6b22a42c72429da2ea935ad7ae",
    ),
    (
        PhotometricModel::Gamma22,
        Range::Full,
        15,
        "7f701816b89c295043f725f78dba7f636e7b6cef1bbe47a3abdfe4e9ee33cd18",
    ),
    (
        PhotometricModel::Gamma22,
        Range::Full,
        16,
        "f315992330b1180a03ed206d4a300680301f73bc4a9c914d0d9970f1700512ac",
    ),
    (
        PhotometricModel::Gamma22,
        Range::Narrow,
        8,
        "bde1abbfe76ff23f41dcb5178ebe1b6415bec949c6004947e0b0565c0e15224d",
    ),
    (
        PhotometricModel::Gamma22,
        Range::Narrow,
        9,
        "11e48ce52612ce68baf4932e5a23246901a1548dc3b55b2b0cfb414d10a02bfe",
    ),
    (
        PhotometricModel::Gamma22,
        Range::Narrow,
        10,
        "9da3175339327437c07b1544a5c75e74cfaaa1b2255254b133f44bb6f8fd2fed",
    ),
    (
        PhotometricModel::Gamma22,
        Range::Narrow,
        11,
        "f5362f1c1661b4f4f5199182c899a713ed1e8a23d200a04bff6e551832e81b30",
    ),
    (
        PhotometricModel::Gamma22,
        Range::Narrow,
        12,
        "a7bd878773150ad8abe9118ccfc3f60438bdf0131386b80a3c355806fce70a00",
    ),
    (
        PhotometricModel::Gamma22,
        Range::Narrow,
        13,
        "ea7e957a1a0fe56ba918943ab38c42089bf18dc8a1dcc5d80ec72f35334cbda8",
    ),
    (
        PhotometricModel::Gamma22,
        Range::Narrow,
        14,
        "1b1f7184b7a2b6c576835bde86ef60a1c4cc0233458a1b29a27b2318b2a390a5",
    ),
    (
        PhotometricModel::Gamma22,
        Range::Narrow,
        15,
        "f29e175206024ca323b7b3d3697623003d644aa71662efb6821dbf88e4bcd478",
    ),
    (
        PhotometricModel::Gamma22,
        Range::Narrow,
        16,
        "9e19bdb16d81e0e467f8b34f685bc85d01adabf142878ce4ebc42faf09d3f280",
    ),
    (
        PhotometricModel::Gamma28,
        Range::Full,
        8,
        "dade35a4cd94467004add14d2f0bd8743583cdb959d600ef4ac6b07e11a52878",
    ),
    (
        PhotometricModel::Gamma28,
        Range::Full,
        9,
        "7ccd0ef9c7e3c7c6d766de05fda2b23cd6ab30ff928d02b8b43ec620e47a775c",
    ),
    (
        PhotometricModel::Gamma28,
        Range::Full,
        10,
        "75577a375abe8dd478a744a7e95096d03fcf8df8cbd36f44de6baaf8c6cd0018",
    ),
    (
        PhotometricModel::Gamma28,
        Range::Full,
        11,
        "e0d1f31568d727f5fedfec3f8bb70cfe95f4e23ee9d0f8f655f4baef0b7001a1",
    ),
    (
        PhotometricModel::Gamma28,
        Range::Full,
        12,
        "c406a18b9a84b11f36b5ecc77804da029613f2fb50fde58a149f2842243517ee",
    ),
    (
        PhotometricModel::Gamma28,
        Range::Full,
        13,
        "b0b47b9163d4d2759af1e6094428254725e4fb4e0d878dfc078d97392d1ea72f",
    ),
    (
        PhotometricModel::Gamma28,
        Range::Full,
        14,
        "fc60bc84640f46da65b070e6cd382783b97d5049c72bbd4a8a07bff5382d867e",
    ),
    (
        PhotometricModel::Gamma28,
        Range::Full,
        15,
        "fd6a9b931e0e838b42256e05f286a96a18b7baadb6215f719cb24e84ed27c690",
    ),
    (
        PhotometricModel::Gamma28,
        Range::Full,
        16,
        "249e8020491d174c06c1934299b304755a15998b35a9a928243f603b38c22f59",
    ),
    (
        PhotometricModel::Gamma28,
        Range::Narrow,
        8,
        "9242e692517b088ab2819f5cd744dfdf77e55f82bb23fc082b40c0578b82ac16",
    ),
    (
        PhotometricModel::Gamma28,
        Range::Narrow,
        9,
        "61bed32c424c8b0dfd7f16df80b16daa1381dbb620dca468eb75cd53d29aa41d",
    ),
    (
        PhotometricModel::Gamma28,
        Range::Narrow,
        10,
        "178a9352e5dc3d01a1034debc19d69b8ffd90cc4db786f16562dcb02d41fb794",
    ),
    (
        PhotometricModel::Gamma28,
        Range::Narrow,
        11,
        "64567f72a45ac3cb7670db7e28bda21ca090513fa9bcf53df5c6a5570db81b29",
    ),
    (
        PhotometricModel::Gamma28,
        Range::Narrow,
        12,
        "7eb1d8ed20eb045f91c91bea3e53e5c93e480399f1fdf8524f6788f8d5854e04",
    ),
    (
        PhotometricModel::Gamma28,
        Range::Narrow,
        13,
        "303c45d6876654c7cdc22da8d332b3e2e4160cec6b962ba9cff7dbd22c87ed81",
    ),
    (
        PhotometricModel::Gamma28,
        Range::Narrow,
        14,
        "62366d3587b6bbf57291b5fa204812ac7a9b812f9c73b7c81112e13391b63fa2",
    ),
    (
        PhotometricModel::Gamma28,
        Range::Narrow,
        15,
        "a4e819db14b077811094225b7daa90e597760b50648606053c722fb5100a1759",
    ),
    (
        PhotometricModel::Gamma28,
        Range::Narrow,
        16,
        "381817e6998a9aa31c54c7dd8801c52c0c9ec32ae2ab0cf761a774cb02547a3e",
    ),
    (
        PhotometricModel::Pq,
        Range::Full,
        8,
        "f072688ebd1681ca850060fea28fb3c932bb5188a9812eeea2629e2ea7856550",
    ),
    (
        PhotometricModel::Pq,
        Range::Full,
        9,
        "0814bbea80f9b8709b7b2fb3555cbe727596992b3a4e6d22aa9c2a91602a6c9b",
    ),
    (
        PhotometricModel::Pq,
        Range::Full,
        10,
        "2fed07570c0df9600b641b38d96e37e09245320616800c967029f3f7c272e41b",
    ),
    (
        PhotometricModel::Pq,
        Range::Full,
        11,
        "3b954c76e07a17b2daa49b387128cf34b7df69b4510db51cd4bc0f6054c4db85",
    ),
    (
        PhotometricModel::Pq,
        Range::Full,
        12,
        "9e5b60f8c9f1a18b0f98f9e89168f3b88e6d7a8bb65bc489a5fd764c7093b6d9",
    ),
    (
        PhotometricModel::Pq,
        Range::Full,
        13,
        "ef0fbd59d68584397c14ade315881c062672ad5101ec33347cd58c93520ba313",
    ),
    (
        PhotometricModel::Pq,
        Range::Full,
        14,
        "92f352ce65c2d985e4a421367440ae39cc47837895bbabc925cee046d64625a7",
    ),
    (
        PhotometricModel::Pq,
        Range::Full,
        15,
        "26f4a31a40ef1a2f2cd90c03ed08cd57dcb2e3514552786746812d2296de8986",
    ),
    (
        PhotometricModel::Pq,
        Range::Full,
        16,
        "1a87dad95405c2d14391f7a052b3e8fb283d6a517ef6c54a6e57be0c082bbb43",
    ),
    (
        PhotometricModel::Pq,
        Range::Narrow,
        8,
        "cd7a3ebbdb8650aa167d3a9d3fbf0f28a00a1e8ecddf9e4a713a49d76fb3d668",
    ),
    (
        PhotometricModel::Pq,
        Range::Narrow,
        9,
        "625708151af09d36732e19bfb00f811c7bb0a7763a54bf2d3393e3a7db3b0213",
    ),
    (
        PhotometricModel::Pq,
        Range::Narrow,
        10,
        "7e8cf12ef65fd6fd7f864ae07d488c97b30398a196418e1beb9794a0e0b5f372",
    ),
    (
        PhotometricModel::Pq,
        Range::Narrow,
        11,
        "e114b7c50915e84132636a6bc660758efdfd7bb13938a8c60f867250c79e31cb",
    ),
    (
        PhotometricModel::Pq,
        Range::Narrow,
        12,
        "c6fd4fb3b02040ea6c32e4d9603d569a80c675c7397f1a8516defbf9d652e63d",
    ),
    (
        PhotometricModel::Pq,
        Range::Narrow,
        13,
        "d13a04d306574062e1da0f085bea4cca69d54146577a44ac086f8cdd5b43896c",
    ),
    (
        PhotometricModel::Pq,
        Range::Narrow,
        14,
        "85f514df61367f7948a8260447ff3595511f67072a30575a1b430a6cfa2065de",
    ),
    (
        PhotometricModel::Pq,
        Range::Narrow,
        15,
        "841e1ba26b08055bdb0423182f4a1bc16d0087a4705c6ea481f2cb3e37d963ec",
    ),
    (
        PhotometricModel::Pq,
        Range::Narrow,
        16,
        "8251c7f94cdf19b45f79c61b39ed323540612d2902448bfcc0910d52bd318455",
    ),
    (
        PhotometricModel::Hlg,
        Range::Full,
        8,
        "b293b11de158e236fd40bffeb04b22d9997c9f566cf0ed457c3b2e3405edfa87",
    ),
    (
        PhotometricModel::Hlg,
        Range::Full,
        9,
        "9d5564f961e512e7ffed3a58c83bf9a7c60f9527d66617e63f243288334daa09",
    ),
    (
        PhotometricModel::Hlg,
        Range::Full,
        10,
        "4602e7d9da212ae93cdf8f8296fa8ddf766631a4927d87db5a6f93c6c65cd1a9",
    ),
    (
        PhotometricModel::Hlg,
        Range::Full,
        11,
        "2a4f61d3d2423f95653d1acb3d61d4353c0c36c203e83014973355e7f15d4b6b",
    ),
    (
        PhotometricModel::Hlg,
        Range::Full,
        12,
        "d8a2e3afa8e9db0bf108bb25f5628a20515864d0f76264384b820b186a30c7be",
    ),
    (
        PhotometricModel::Hlg,
        Range::Full,
        13,
        "35e8518a312df592be7147100cc144510f4361e5009ab2854f49c60a089dac57",
    ),
    (
        PhotometricModel::Hlg,
        Range::Full,
        14,
        "58b31e4335ea7f54fe7d1ffbd62b65d8529bbe098fb166206b5be14cfb457fe7",
    ),
    (
        PhotometricModel::Hlg,
        Range::Full,
        15,
        "6e5dedb173eab38a936909ca5a853bf2b061d752f37404a4b00b68f8368c80c6",
    ),
    (
        PhotometricModel::Hlg,
        Range::Full,
        16,
        "29183ae37297233bd8a9b2b8df15005981da2a814dcbabb05f701db3867cf50b",
    ),
    (
        PhotometricModel::Hlg,
        Range::Narrow,
        8,
        "3a46eb53cbbc1bf158737501d92e4817a6535dc49931d677492a9c779143c6d8",
    ),
    (
        PhotometricModel::Hlg,
        Range::Narrow,
        9,
        "63f09e32a4cf779bd080fb1b1b93eccb58ed22e685016604ac96e040bac2cd6e",
    ),
    (
        PhotometricModel::Hlg,
        Range::Narrow,
        10,
        "b2ccc25e904ec6600a5d95b6bc99101c77ef95c5af0e4e93c7ec93d678c3bbfd",
    ),
    (
        PhotometricModel::Hlg,
        Range::Narrow,
        11,
        "a207b512231add850a8cfd32687ad44767923959e6fe1a0059f40b82c6fd1694",
    ),
    (
        PhotometricModel::Hlg,
        Range::Narrow,
        12,
        "47eab05779c3738e9fd4b5d8652844b66a2b8dfc112864c752a4921a4f6a38b5",
    ),
    (
        PhotometricModel::Hlg,
        Range::Narrow,
        13,
        "8a8127fc5206f80ad9368eacc449e8f93b663198b00db99ad2051baaa5b084d0",
    ),
    (
        PhotometricModel::Hlg,
        Range::Narrow,
        14,
        "63570d45ecdd8b60a96b4b758fad4a84df9981072976e416af0d7df1ccd1de71",
    ),
    (
        PhotometricModel::Hlg,
        Range::Narrow,
        15,
        "1a372b166736c22635049532072a4721ca361128184df5707da0b6d8ce235ec4",
    ),
    (
        PhotometricModel::Hlg,
        Range::Narrow,
        16,
        "0170d8671236a0c0b9136c12677f08d6d7072a3fc59dd6ce47758121a6fbeee2",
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
    hex_digest(hasher)
}

fn hex_digest(hasher: Sha3_256) -> String {
    let mut hex = String::new();
    for byte in hasher.finalize() {
        write!(hex, "{byte:02x}").expect("a string takes any text");
    }
    hex
}

#[test]
fn eight_bit_chromaticity_tables_match_independent_channel_contributions() {
    // For each set of primaries, hash the eight-bit entries in TABLE_DIGESTS order.
    // Each channel contributes 4X, 9Y and X + 15Y + 3Z as little-endian u64 values.
    // Independent decimal calculations at 60 and 90 digits gave the digests before the gamma 2.8
    // tables. The current ones were recomputed outside this code base from the tables pinned in
    // TABLE_DIGESTS, and the same calculation gives the earlier digests without the gamma 2.8 rows.
    for (primaries, expected) in [
        (
            Primaries::Bt709,
            "4bbfcb80f9bcf96fc7d9204b39cd0a593992358bab3a1583b2395b8170ce7f59",
        ),
        (
            Primaries::Bt601Line525,
            "b5ed5b942837e135fd209e6f9a351eeb7b38f2936ef2215ecac9d2543537eee0",
        ),
        (
            Primaries::Bt601Line625,
            "a9885ec135f707067d7f6abe2c4d750a0080610ad3f13bd554db881b209314b5",
        ),
        (
            Primaries::Bt2020,
            "53772a65c47e6fa5a7ece7e6727a65f88c27db3f1df4c698df1ba158a2e36ba7",
        ),
        (
            Primaries::P3D65,
            "191d1699774c55f4dd6544866e3d216940d90847a314e96f099fe48d73a81de7",
        ),
        (
            Primaries::P3Cinema,
            "083f60fa89399f7cea2b9260ddb243f057f609083e44fbe234f66dbd9d54dd01",
        ),
    ] {
        let mut hasher = Sha3_256::new();
        for (model, range, bits, _) in TABLE_DIGESTS {
            if bits != 8 {
                continue;
            }
            let depth = BitDepth::new(bits).expect("eight bits");
            let meter = Photometer::new(model, depth, range, primaries);
            let table = meter.chromaticity_table().expect("eight-bit table");
            for entry in table.iter().flatten() {
                hasher.update(entry.to_le_bytes());
            }
        }
        assert_eq!(hex_digest(hasher), expected, "{primaries:?}");
    }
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
        PhotometricModel::Gamma22,
        PhotometricModel::Gamma28,
        PhotometricModel::Pq,
        PhotometricModel::Hlg,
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

/// The chromaticity division and the luminance sum are wide enough while no
/// table entry exceeds `MAX_LIGHT`. PQ reaches 10,000 cd/m2, 655,360,000
/// units, the most of any model.
#[test]
fn no_table_exceeds_the_light_photometry_can_hold() {
    for (model, range, bits, _) in TABLE_DIGESTS {
        let photometer = photometer(model, range, bits);
        let brightest = photometer.table().iter().copied().max();

        assert!(
            brightest <= Some(MAX_LIGHT),
            "{model:?} {range:?} {bits} bit reaches {brightest:?}"
        );
    }
}

/// The display luminance of HLG at 65,537 steps of scene luminance, from 0
/// to nominal peak: `1,000 * 65,536 * (i / 65,536) ^ 1.2`, rounded half up.
/// It is the same for every bit depth and range.
const SYSTEM_GAMMA_DIGEST: &str =
    "6ffe7a84319ea39b291bcd57c10e0ef00cdc5962629b27dee7e444a46579efbf";

/// A PNG states the exponent of its table, so the table is built when the file is read and has
/// no row in [`TABLE_DIGESTS`]. These three values pin the formula: 55,556 (1 / 1.8), the 50,994
/// that FFmpeg 4 and 5 wrote and the 45,554 at the end of FFmpeg's code-4 range, each full range.
/// The digests were computed outside this code base with 60-digit decimal arithmetic from the
/// exponent as one IEEE 754 division gives it. No entry lies closer than 4.5e-6 to a rounding
/// boundary.
#[test]
fn png_gamma_tables_are_pinned() {
    for (scaled, bits, expected) in [
        (
            55_556,
            8,
            "e6ef482c91c8ee4ae48d3bfe9ecc43ef3ba282777618e111fce5bd0aca2ae384",
        ),
        (
            55_556,
            16,
            "3e2109c970bd3d4f2e9397a4782d0abe762f4f028900992176a822a381e5fa7f",
        ),
        (
            50_994,
            8,
            "32d36694111e834c1553fab245e095beecbd92df0daa037f9470fc003801a814",
        ),
        (
            50_994,
            16,
            "6d65926a8417c874b469ce83aa558a09bcb93a1be7ff6a1943beb217cf399c2d",
        ),
        (
            45_554,
            8,
            "8adda2c0b647e19dc22ac3f90de56b5d7889a847758ceab46e503c455b6bd815",
        ),
        (
            45_554,
            16,
            "284037e034633bca7019e7e06b41ce32d35fceeedb2558686e147ab35a08d731",
        ),
    ] {
        let gamma = PngGamma::new(scaled).expect("a gamma");
        let model = PhotometricModel::PngGamma(gamma);
        assert_eq!(
            digest(photometer(model, Range::Full, bits).table()),
            expected,
            "{scaled} at {bits} bits"
        );
    }
}

/// An exponent the file states can carry a level above white past [`MAX_LIGHT`]. Such an entry
/// is held there.
#[test]
fn a_png_gamma_table_stays_within_the_light_photometry_can_hold() {
    for scaled in [1, 1_000, 2_000, u32::MAX] {
        let model = PhotometricModel::PngGamma(PngGamma::new(scaled).expect("a gamma"));
        for range in [Range::Full, Range::Narrow] {
            let table = photometer(model, range, 16).table().to_vec();
            assert!(
                table.iter().all(|&entry| entry <= MAX_LIGHT),
                "{scaled} {range:?}"
            );
            assert!(
                table.windows(2).all(|pair| pair[0] <= pair[1]),
                "{scaled} {range:?}"
            );
        }
    }
}

#[test]
fn the_hlg_system_gamma_table_has_its_pinned_digest() {
    for range in [Range::Full, Range::Narrow] {
        for bits in BitDepth::MIN..=BitDepth::MAX {
            let photometer = photometer(PhotometricModel::Hlg, range, bits);
            let table = photometer
                .system_gamma_table()
                .expect("HLG has a system gamma table");
            assert_eq!(table.len(), 65_537, "{range:?} {bits} bit");
            assert_eq!(digest(table), SYSTEM_GAMMA_DIGEST, "{range:?} {bits} bit");
        }
    }
}

#[test]
fn only_hlg_has_a_system_gamma_table() {
    for model in [
        PhotometricModel::Srgb,
        PhotometricModel::Bt1886,
        PhotometricModel::OfcomTable,
        PhotometricModel::Pq,
    ] {
        assert_eq!(
            photometer(model, Range::Narrow, 10).system_gamma_table(),
            None,
            "{model:?}"
        );
    }
}

#[test]
fn bt2020_constant_curve_tables_match_independent_smooth_functions() {
    let (forward, inverse) = seizurecheck_core::conversion::constant_luminance_tables();
    // Every entry was independently rounded in 60- and 80-digit Decimal arithmetic,
    // then certified against exact rational bounds on the smooth constants and powers.
    for (table, expected) in [
        (
            forward,
            "a286272e7a591ef143b2a3e87f4aa72eea1d4912b4d4234f41701014e502e303",
        ),
        (
            inverse,
            "a821c6b86fdfb2c402942061e74fc81a83af690e25c1ab3662626c9a374b3da9",
        ),
    ] {
        assert_eq!(table.len(), 65_537);
        assert_eq!(digest(table), expected);
    }
}
