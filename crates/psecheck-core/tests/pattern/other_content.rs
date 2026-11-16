//! The limit of 20 cd/m2 between the stripes of a stationary pattern on PQ and HLG, where the
//! darker stripe is below 160 cd/m2.

use crate::photometry::{HLG, PQ, stripes};
use crate::support::{ALL_FAIL, ALL_PASS};

#[test]
fn pq_stripes_on_both_sides_of_20_cd_m2() {
    // Black is code value 64. Code 376 is 19.80 cd/m2 and code 377 20.07, as in the flash tests
    // of `tests/flash/hdr.rs`. The other two pairs are the nearest to the limit among all pairs
    // of 10-bit greys whose darker grey is below 160 cd/m2. Code 303 is 7.05 cd/m2 and code 400
    // 27.05: 19.99987 apart, the nearest under 20 cd/m2. Code 236 is 2.29 cd/m2 and code 385
    // 22.29: 20.00058 apart, the nearest at or over it. No two greys are exactly 20 cd/m2 apart.
    assert_eq!(stripes(PQ, 10, 64, 376), ALL_PASS);
    assert_eq!(stripes(PQ, 10, 64, 377), ALL_FAIL);
    assert_eq!(stripes(PQ, 10, 303, 400), ALL_PASS);
    assert_eq!(stripes(PQ, 10, 236, 385), ALL_FAIL);
}

#[test]
fn hlg_stripes_on_both_sides_of_20_cd_m2() {
    // Black is code value 64. Code 361 is 19.96 cd/m2 and code 362 20.12, as in the flash tests.
    // The other two pairs are the nearest to the limit among all pairs of 10-bit greys whose
    // darker grey is below 160 cd/m2. Code 312 is 12.95 cd/m2 and code 430 32.95: 19.99994 apart,
    // the nearest under 20 cd/m2. Code 279 is 9.19 cd/m2 and code 412 29.19: 20.00044 apart, the
    // nearest at or over it. No two greys are exactly 20 cd/m2 apart.
    assert_eq!(stripes(HLG, 10, 64, 361), ALL_PASS);
    assert_eq!(stripes(HLG, 10, 64, 362), ALL_FAIL);
    assert_eq!(stripes(HLG, 10, 312, 430), ALL_PASS);
    assert_eq!(stripes(HLG, 10, 279, 412), ALL_FAIL);
}
