//! Vector instructions that not every processor has, chosen while the program runs.
//!
//! A hot loop has a plain form that runs everywhere and may have a second form for processors with AVX2. The
//! second form is a function in [`fearless_simd::kernel!`], which turns the instructions of a processor family
//! into safe calls: it takes an [`Avx2`] value as its first argument, and only a processor that has those
//! instructions can produce one. Inside such a function, safe functions marked
//! `#[target_feature(enable = "avx2,bmi1,bmi2,lzcnt,popcnt")]` can be called and are inlined.
//!
//! Both forms return the same integers, and a test compares them on random values and on the ends of the
//! range. See docs/adr/0739-hot-loops-have-a-second-form-for-avx2-chosen-while-the-program-runs.md

pub(crate) use fearless_simd::Avx2;

/// The proof that this processor has AVX2, BMI1, BMI2, LZCNT and POPCNT, or none. The processor is asked once
/// for the whole run, so a call costs a load and a comparison. Ask once per band, not once per block.
#[inline]
pub(crate) fn avx2() -> Option<Avx2> {
    fearless_simd::Level::new().as_avx2()
}
