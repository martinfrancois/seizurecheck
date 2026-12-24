//! Values that carry their unit on the command line, such as `70cm`, `27in`, `509x286mm`,
//! `300x200px` or `4GB`.
//!
//! One parser reads them for every option that takes a unit, so each such option takes the same
//! form and refuses a value with the same words: one number, or two joined by `x`, then the unit
//! with no space. The unit is required, so a bare `23` is never read as one unit or another. Why:
//! `docs/adr/0369-a-screen-and-a-distance-are-stated-with-their-units.md`, for the CSS pixel
//! `docs/adr/0370-a-file-can-be-checked-at-the-size-a-web-page-shows-it.md`, and for memory
//! `docs/adr/0522-the-memory-limit-is-stated-in-mb-or-gb.md`.

use seizurecheck_core::viewing_condition::{
    Distance, LONGEST_LENGTH_MICROMETRES, Length, LengthUnit, Screen, ViewingCondition,
};

use crate::memory::{GIGABYTE, MEGABYTE};

/// A number as written: its digits without the point, and how many of them follow the point.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Decimal {
    digits: u128,
    places: u32,
}

/// The number of a value read as [`Decimal::read`] reads it, or why it is none.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Number {
    /// A number.
    Read(Decimal),
    /// Something other than digits with an optional point and more digits.
    Malformed,
    /// More digits than 128 bits hold.
    TooLarge,
}

impl Decimal {
    /// Reads `text`: digits, optionally a point and more digits.
    fn read(text: &str) -> Number {
        let (whole, fraction) = text.split_once('.').unwrap_or((text, ""));
        let digits_only = |part: &str| part.bytes().all(|byte| byte.is_ascii_digit());
        if whole.is_empty()
            || !digits_only(whole)
            || !digits_only(fraction)
            || (text.contains('.') && fraction.is_empty())
        {
            return Number::Malformed;
        }
        // Zeros at the end of the decimals change nothing, so `1.000m` is read as `1m`.
        let fraction = fraction.trim_end_matches('0');
        let (Ok(places), Ok(digits)) = (
            u32::try_from(fraction.len()),
            format!("{whole}{fraction}").parse::<u128>(),
        ) else {
            return Number::TooLarge;
        };
        Number::Read(Self { digits, places })
    }

    /// The number times `factor`, when that is a whole number.
    fn times(self, factor: u64) -> Result<u128, Inexact> {
        let Some(product) = self.digits.checked_mul(u128::from(factor)) else {
            // Past 128 bits the number is too long, unless its whole part is in range, which
            // leaves decimals finer than the step.
            let whole = 10_u128
                .checked_pow(self.places)
                .map_or(0, |divisor| self.digits / divisor);
            return Err(
                if whole.saturating_mul(u128::from(factor))
                    <= u128::from(LONGEST_LENGTH_MICROMETRES)
                {
                    Inexact::NotWhole
                } else {
                    Inexact::TooLarge
                },
            );
        };
        // More places than 10^38 holds leave a value below one unit, which is not whole.
        let Some(divisor) = 10_u128.checked_pow(self.places) else {
            return Err(Inexact::NotWhole);
        };
        if product.is_multiple_of(divisor) {
            Ok(product / divisor)
        } else {
            Err(Inexact::NotWhole)
        }
    }

    /// The number rounded up to a whole number. Past 38 places the number is below 1, since its
    /// digits fit 128 bits.
    fn rounded_up(self) -> u128 {
        10_u128
            .checked_pow(self.places)
            .map_or(u128::from(self.digits > 0), |divisor| {
                self.digits.div_ceil(divisor)
            })
    }

    /// The number times `factor` without its decimals, or `None` when it does not fit 128 bits,
    /// which no size of memory in 64 bits comes near. Decimals past 18 places are dropped first: a
    /// factor of at most 10^9 cannot carry them to a whole number.
    fn whole(self, factor: u64) -> Option<u128> {
        let dropped = self.places.saturating_sub(18);
        let digits = 10_u128
            .checked_pow(dropped)
            .map_or(0, |divisor| self.digits / divisor);
        Some(digits.checked_mul(u128::from(factor))? / 10_u128.pow(self.places - dropped))
    }

    /// The number times `factor`, rounded half up to a whole number, when that is from 1 to
    /// [`LONGEST_LENGTH_MICROMETRES`]. Decimals past 18 places are dropped first: a factor of at
    /// most 10^6 cannot carry them to the first place, and dropping them never moves a value
    /// below a half up to it.
    fn nearest(self, factor: u64) -> Option<u64> {
        let dropped = self.places.saturating_sub(18);
        let digits = self.digits / 10_u128.checked_pow(dropped)?;
        let divisor = 10_u128.pow(self.places - dropped);
        let product = digits.checked_mul(u128::from(factor))?;
        let nearest = product / divisor + u128::from(product % divisor >= divisor.div_ceil(2));
        u64::try_from(nearest)
            .ok()
            .filter(|nearest| (1..=LONGEST_LENGTH_MICROMETRES).contains(nearest))
    }
}

/// Why a number times a unit is no whole number of the smallest step.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Inexact {
    /// The product has a fraction of the step.
    NotWhole,
    /// The product is longer than any length taken and does not fit 128 bits.
    TooLarge,
}

/// A unit that a value can end in.
trait Unit: Copy + 'static {
    /// How the unit is written after the number, such as `mm`.
    fn symbol(self) -> &'static str;
}

impl Unit for LengthUnit {
    fn symbol(self) -> &'static str {
        Self::symbol(self)
    }
}

/// The CSS pixel, `px`: the unit of a size on a web page.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct CssPixel;

impl Unit for CssPixel {
    fn symbol(self) -> &'static str {
        "px"
    }
}

/// A unit of memory, by powers of 1000 as the messages about memory count.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum MemoryUnit {
    Megabyte,
    Gigabyte,
}

impl MemoryUnit {
    fn bytes(self) -> u64 {
        match self {
            Self::Megabyte => MEGABYTE,
            Self::Gigabyte => GIGABYTE,
        }
    }
}

impl Unit for MemoryUnit {
    fn symbol(self) -> &'static str {
        match self {
            Self::Megabyte => "MB",
            Self::Gigabyte => "GB",
        }
    }
}

/// The numbers of a value and its unit, as [`read`] finds them.
struct Quantity<U> {
    numbers: Vec<Number>,
    unit: U,
}

/// What one option reads: the units it takes, an example of its value, and the units that a
/// value without one is shown with, for one number and for two, where the option takes them.
struct Form<U: 'static> {
    /// Whether the option takes a value: it reads the value whole, its numbers included.
    accepts: fn(&str) -> bool,
    units: &'static [U],
    example: &'static str,
    example_of_one: Option<&'static str>,
    example_of_two: Option<&'static str>,
}

impl<U: Unit> Form<U> {
    /// The symbols, as a message lists them: "one of mm, cm, m or in", or "px" for one.
    fn listed(&self) -> String {
        let symbols: Vec<&str> = self.units.iter().map(|unit| unit.symbol()).collect();
        match symbols.split_last() {
            Some((last, [])) => (*last).to_owned(),
            Some((last, rest)) => format!("one of {} or {last}", rest.join(", ")),
            None => String::new(),
        }
    }

    /// The unit of the examples for a value of `count` numbers, or `None` when the option takes
    /// no such value.
    fn unit_of(&self, count: usize) -> Option<&'static str> {
        match count {
            1 => self.example_of_one,
            2 => self.example_of_two,
            _ => None,
        }
    }

    /// `fixed`, a value with one mistake put right, when the option takes it, else the option's
    /// own example, so that a message never suggests a value that is refused in turn.
    fn suggestion(&self, fixed: String) -> String {
        if (self.accepts)(&fixed) {
            fixed
        } else {
            self.example.to_owned()
        }
    }

    /// `numbers` with the unit of the examples, such as `27in` or `509x286mm`, or the option's
    /// own example when it takes no value of `count` numbers.
    fn example(&self, numbers: &str, count: usize) -> String {
        self.unit_of(count).map_or_else(
            || self.example.to_owned(),
            |unit| format!("{numbers}{unit}"),
        )
    }
}

/// Reads `text` as numbers joined by `x`, each digits with an optional point and more digits,
/// followed by one of `units` with no space. A number that is none comes back as such, so that
/// the option can say what it expected in its own words.
fn read<U: Unit>(text: &str, form: &Form<U>) -> Result<Quantity<U>, String> {
    if text.contains(',') {
        return Err(format!(
            "write decimals with a point, such as {}",
            form.suggestion(text.replace(',', "."))
        ));
    }
    if text.contains(char::is_whitespace) {
        return Err(format!(
            "write the unit right after the number, with no space, such as {}",
            form.suggestion(text.replace(char::is_whitespace, ""))
        ));
    }
    if text.contains('×') {
        return Err(format!(
            "join the numbers with the letter x, such as {}",
            form.suggestion(text.replace('×', "x"))
        ));
    }
    // The unit is what follows the last digit or point; `x` joins the numbers before it.
    let end = text
        .rfind(|character: char| character.is_ascii_digit() || character == '.')
        .map_or(0, |last| last + 1);
    let (numbers, symbol) = text.split_at(end);
    let parts: Vec<&str> = numbers.split('x').collect();
    let unit = form.units.iter().find(|unit| unit.symbol() == symbol);
    // A unit before an `x` as well as at the end, found whole, since `px` holds an `x` itself.
    if let Some(known) = unit.map(|unit| unit.symbol()) {
        let once = text.replace(&format!("{known}x"), "x");
        if once != text
            && once.strip_suffix(known).is_some_and(|numbers| {
                numbers
                    .split('x')
                    .all(|number| matches!(Decimal::read(number), Number::Read(_)))
            })
        {
            return Err(format!(
                "write the unit once, after the last number, such as {}",
                form.suggestion(once)
            ));
        }
    }
    let numbers: Vec<Number> = parts.iter().map(|part| Decimal::read(part)).collect();
    if numbers.contains(&Number::Malformed) {
        return Err(format!(
            "{text} is not a number with a unit, such as {}",
            form.example
        ));
    }
    if symbol.is_empty() {
        return Err(format!(
            "{text} has no unit; write {} right after the number, such as {}",
            form.listed(),
            form.suggestion(form.example(text, parts.len()))
        ));
    }
    let Some(&unit) = unit else {
        return Err(format!(
            "{symbol} is not a unit seizurecheck reads here; write {}, such as {}",
            form.listed(),
            form.example
        ));
    };
    Ok(Quantity { numbers, unit })
}

/// Reads `--screen`: a diagonal or a width and height, each above 0 and at most 1 km, in whole
/// micrometres.
///
/// # Errors
///
/// Why `text` is not one, in words for the user, with an example of the right form.
pub fn screen(text: &str) -> Result<Screen, String> {
    let form = Form {
        accepts: |text| screen(text).is_ok(),
        units: &LengthUnit::ALL,
        example: "27in",
        example_of_one: Some("in"),
        example_of_two: Some("mm"),
    };
    let quantity = read(text, &form)?;
    match quantity.numbers.as_slice() {
        [diagonal] => Ok(Screen::Diagonal(length(text, *diagonal, &quantity, &form)?)),
        [width, height] => Ok(Screen::Picture {
            width: length(text, *width, &quantity, &form)?,
            height: length(text, *height, &quantity, &form)?,
        }),
        _ => Err(format!(
            "{text} is neither a diagonal, such as 27in, nor a width and height, such as \
             509x286mm"
        )),
    }
}

/// What joins the two ends of a range of distances, such as `50cm..150cm`.
const RANGE: &str = "..";

/// Reads `--distance`: one length, or the nearest and the farthest joined by `..`, each with its
/// own unit, above 0 and at most 1 km, in whole micrometres. Why a range:
/// `docs/adr/0590-a-range-of-distances-checks-patterns-over-the-range-and-flashes-from-its-ends.md`.
///
/// # Errors
///
/// Why `text` is neither, in words for the user, with an example of the right form.
pub fn distance(text: &str) -> Result<Distance, String> {
    let Some((nearest, farthest)) = text.split_once(RANGE) else {
        return one_distance(text).map(Distance::One);
    };
    if nearest.is_empty() || farthest.is_empty() {
        return Err(format!(
            "{text} is not a range of distances; write its nearest and its farthest distance, such \
             as 50cm..150cm"
        ));
    }
    let (nearest, farthest) = (one_distance(nearest)?, one_distance(farthest)?);
    if farthest.micrometres() == nearest.micrometres() {
        return Err(format!(
            "both ends of {text} are the same distance; write it once, such as {}",
            given(nearest)
        ));
    }
    if farthest.micrometres() < nearest.micrometres() {
        return Err(format!(
            "{text} starts at the farther distance; write the nearest first, such as {}{RANGE}{}",
            given(farthest),
            given(nearest)
        ));
    }
    Ok(Distance::Range { nearest, farthest })
}

/// Reads one distance of `--distance`.
fn one_distance(text: &str) -> Result<Length, String> {
    let form = Form {
        accepts: |text| one_distance(text).is_ok(),
        units: &LengthUnit::ALL,
        example: "70cm",
        example_of_one: Some("cm"),
        example_of_two: None,
    };
    let quantity = read(text, &form)?;
    match quantity.numbers.as_slice() {
        [distance] => length(text, *distance, &quantity, &form),
        _ => Err("a distance is one length, such as 70cm".to_owned()),
    }
}

/// Reads `--shown-at`: a width and height in whole CSS pixels, each above 0, such as
/// `300x200px`.
///
/// # Errors
///
/// Why `text` is not one, in words for the user, with an example of the right form.
pub fn shown_at(text: &str) -> Result<ViewingCondition, String> {
    let form = Form {
        accepts: |text| shown_at(text).is_ok(),
        units: &[CssPixel],
        example: "300x200px",
        example_of_one: None,
        example_of_two: Some("px"),
    };
    let quantity = read(text, &form)?;
    let [width, height] = quantity.numbers.as_slice() else {
        return Err(format!(
            "{text} is not a width and a height, such as 300x200px"
        ));
    };
    let side = |number: &Number| match number {
        Number::Read(decimal) => decimal.times(1),
        Number::Malformed | Number::TooLarge => Err(Inexact::TooLarge),
    };
    let sides = [side(width), side(height)];
    if sides.contains(&Ok(0)) {
        return Err(format!(
            "{text}: a width and a height must be above 0, such as {}",
            form.example
        ));
    }
    if sides.contains(&Err(Inexact::NotWhole)) {
        // A larger size draws each pixel of the frame larger, so the CSS-pixel window covers
        // fewer of them and the limit is lower: rounding up is the strict side for a flash in one
        // place.
        let rounded = [width, height].map(|number| match number {
            Number::Read(decimal) => decimal.rounded_up().to_string(),
            Number::Malformed | Number::TooLarge => String::new(),
        });
        return Err(format!(
            "{text} is not whole CSS pixels; round each side up, such as {}",
            form.suggestion(format!("{}x{}px", rounded[0], rounded[1]))
        ));
    }
    let [Some(width), Some(height)] =
        sides.map(|side| side.ok().and_then(|side| u32::try_from(side).ok()))
    else {
        return Err(format!(
            "{text} is larger than {}px a side, the largest size seizurecheck reads; write a \
             smaller size, such as {}",
            u32::MAX,
            form.example
        ));
    };
    ViewingCondition::shown_at(width, height).map_err(|error| error.to_string())
}

/// Reads `--memory`: a size above 0 whose bytes fit in 64 bits, in whole bytes.
///
/// # Errors
///
/// Why `text` is not one, in words for the user, with an example of the right form.
pub fn memory(text: &str) -> Result<u64, String> {
    let form = Form {
        accepts: |text| memory(text).is_ok(),
        units: &[MemoryUnit::Megabyte, MemoryUnit::Gigabyte],
        example: "4GB",
        // A bare 4000 may mean megabytes and a bare 4 gigabytes, so no unit is guessed.
        example_of_one: None,
        example_of_two: None,
    };
    // In 4,000MB the comma may group thousands, and in 1,5GB it stands before the decimals.
    if text.contains(',') {
        return Err(
            "write the number without commas, and decimals with a point, such as 1500MB or 1.5GB"
                .to_owned(),
        );
    }
    let quantity = read(text, &form)?;
    let [number] = quantity.numbers.as_slice() else {
        return Err("a size of memory is one number with its unit, such as 4GB".to_owned());
    };
    let bytes = match number {
        Number::Read(decimal) => decimal.whole(quantity.unit.bytes()),
        Number::Malformed | Number::TooLarge => None,
    };
    match bytes.and_then(|bytes| u64::try_from(bytes).ok()) {
        Some(0) => Err(format!(
            "{text}: a size of memory must be above 0, such as {}",
            form.example
        )),
        Some(bytes) => Ok(bytes),
        None => Err(format!(
            "{text} is larger than {}GB, the largest size seizurecheck reads; write a smaller \
             size, such as {}",
            u64::MAX / GIGABYTE,
            form.example
        )),
    }
}

/// `number` of `unit` as a length, or why it is none: 0, finer than a micrometre or longer than
/// a kilometre.
fn length(
    text: &str,
    number: Number,
    quantity: &Quantity<LengthUnit>,
    form: &Form<LengthUnit>,
) -> Result<Length, String> {
    let unit = quantity.unit;
    let too_long = || format!("{text} is longer than 1000m, the longest length seizurecheck reads");
    let Number::Read(number) = number else {
        return Err(too_long());
    };
    let micrometres = match number.times(unit.micrometres()) {
        Ok(micrometres) => micrometres,
        Err(Inexact::NotWhole) => {
            // Each number to the nearest micrometre in millimetres, which every unit's value can
            // be written in, or the option's example when one rounds to none.
            let example = quantity
                .numbers
                .iter()
                .map(|number| match number {
                    Number::Read(decimal) => decimal
                        .nearest(unit.micrometres())
                        .map(|nearest| exact(nearest, 1_000)),
                    Number::Malformed | Number::TooLarge => None,
                })
                .collect::<Option<Vec<String>>>()
                .map_or_else(
                    || form.example.to_owned(),
                    |numbers| format!("{}mm", numbers.join("x")),
                );
            return Err(format!(
                "{text} is finer than a micrometre, the smallest step seizurecheck reads; write \
                 it to the micrometre, such as {example}"
            ));
        }
        Err(Inexact::TooLarge) => return Err(too_long()),
    };
    if micrometres == 0 {
        return Err(format!(
            "{text}: a length must be above 0, such as {}",
            form.example
        ));
    }
    u64::try_from(micrometres)
        .ok()
        .filter(|micrometres| *micrometres <= LONGEST_LENGTH_MICROMETRES)
        .map(|micrometres| Length::new(micrometres, unit))
        .ok_or_else(too_long)
}

/// `length` as it was given: the number in its unit, with as many decimals as it needs, and the
/// unit's symbol, such as `0.711m` or `23in`.
pub(crate) fn given(length: Length) -> String {
    format!("{}{}", number(length), length.unit().symbol())
}

/// `distance` as it was given, such as `70cm` or `50cm..150cm`.
pub(crate) fn given_distance(distance: Distance) -> String {
    match distance {
        Distance::One(distance) => given(distance),
        Distance::Range { nearest, farthest } => {
            format!("{}{RANGE}{}", given(nearest), given(farthest))
        }
    }
}

/// The number of `length` in its unit, as [`given`] writes it without the symbol.
pub(crate) fn number(length: Length) -> String {
    exact(length.micrometres(), length.unit().micrometres())
}

/// `numerator / denominator` written out in full. A length read by [`length`] is a decimal of
/// its unit, so the expansion ends; 12 places cover any decimal that is a whole number of
/// micrometres, whose unit holds at most 10^6 of them.
fn exact(numerator: u64, denominator: u64) -> String {
    let whole = numerator / denominator;
    let mut remainder = numerator % denominator;
    let mut text = whole.to_string();
    if remainder > 0 {
        text.push('.');
        for _ in 0..12 {
            if remainder == 0 {
                break;
            }
            remainder *= 10;
            text.push(char::from(
                b'0' + u8::try_from(remainder / denominator).unwrap_or(0),
            ));
            remainder %= denominator;
        }
    }
    text
}

#[cfg(test)]
mod tests {
    use seizurecheck_core::viewing_condition::{Distance, Length, LengthUnit, Screen};

    use super::{distance, given_distance, memory, screen};

    fn micrometres(length: Length) -> (u64, LengthUnit) {
        (length.micrometres(), length.unit())
    }

    #[test]
    fn a_distance_takes_each_unit_with_decimals() {
        for (text, expected) in [
            ("711mm", (711_000, LengthUnit::Millimetre)),
            ("711.5mm", (711_500, LengthUnit::Millimetre)),
            ("0.001mm", (1, LengthUnit::Millimetre)),
            ("70cm", (700_000, LengthUnit::Centimetre)),
            ("71.12cm", (711_200, LengthUnit::Centimetre)),
            ("0.7m", (700_000, LengthUnit::Metre)),
            ("1000m", (1_000_000_000, LengthUnit::Metre)),
            ("28in", (711_200, LengthUnit::Inch)),
            ("27.5in", (698_500, LengthUnit::Inch)),
            ("23.125in", (587_375, LengthUnit::Inch)),
            ("070cm", (700_000, LengthUnit::Centimetre)),
            // 1 m with 40 zeros after the point, more digits than 128 bits hold: the zeros are
            // dropped before the number is read.
            (
                "1.0000000000000000000000000000000000000000m",
                (1_000_000, LengthUnit::Metre),
            ),
        ] {
            assert_eq!(
                distance(text).map(|distance| (
                    micrometres(distance.nearest()),
                    distance.farthest_of_a_range()
                )),
                Ok((expected, None)),
                "{text}"
            );
        }
    }

    #[test]
    fn a_range_of_distances_takes_a_unit_at_each_end() {
        let Ok(Distance::Range { nearest, farthest }) = distance("50.5cm..1.5m") else {
            panic!("a range");
        };
        assert_eq!(micrometres(nearest), (505_000, LengthUnit::Centimetre));
        assert_eq!(micrometres(farthest), (1_500_000, LengthUnit::Metre));
    }

    #[test]
    fn a_range_of_distances_with_a_mistake_is_refused_with_an_example() {
        for (text, reason) in [
            (
                "50..150cm",
                "50 has no unit; write one of mm, cm, m or in right after the number, such as 50cm",
            ),
            (
                "50cm..150",
                "150 has no unit; write one of mm, cm, m or in right after the number, such as \
                 150cm",
            ),
            (
                "50cm..",
                "50cm.. is not a range of distances; write its nearest and its farthest distance, \
                 such as 50cm..150cm",
            ),
            (
                "..150cm",
                "..150cm is not a range of distances; write its nearest and its farthest \
                 distance, such as 50cm..150cm",
            ),
            (
                "1.5m..50cm",
                "1.5m..50cm starts at the farther distance; write the nearest first, such as \
                 50cm..1.5m",
            ),
            (
                "70cm..0.7m",
                "both ends of 70cm..0.7m are the same distance; write it once, such as 70cm",
            ),
            (
                "50cm...150cm",
                ".150cm is not a number with a unit, such as 70cm",
            ),
            (
                "50cm..100cm..150cm",
                "100cm..150cm is not a number with a unit, such as 70cm",
            ),
            (
                "50cm-150cm",
                "50cm-150cm is not a number with a unit, such as 70cm",
            ),
            (
                "50cm .. 150cm",
                "write the unit right after the number, with no space, such as 50cm",
            ),
            ("0cm..150cm", "0cm: a length must be above 0, such as 70cm"),
            (
                "50cm..1001m",
                "1001m is longer than 1000m, the longest length seizurecheck reads",
            ),
        ] {
            assert_eq!(distance(text).err().as_deref(), Some(reason), "{text}");
        }
    }

    #[test]
    fn a_screen_is_a_diagonal_or_a_width_and_height() {
        let Ok(Screen::Diagonal(diagonal)) = screen("23in") else {
            panic!("a diagonal");
        };
        assert_eq!(micrometres(diagonal), (584_200, LengthUnit::Inch));
        let Ok(Screen::Picture { width, height }) = screen("50.9x28.6cm") else {
            panic!("a width and a height");
        };
        assert_eq!(micrometres(width), (509_000, LengthUnit::Centimetre));
        assert_eq!(micrometres(height), (286_000, LengthUnit::Centimetre));
        let Ok(Screen::Picture { width, height }) = screen("0.509x0.286m") else {
            panic!("a width and a height");
        };
        assert_eq!(micrometres(width), (509_000, LengthUnit::Metre));
        assert_eq!(micrometres(height), (286_000, LengthUnit::Metre));
    }

    /// Values of `--screen` that are refused, with the reason.
    const REFUSED_SCREENS: &[(&str, &str)] = &[
        (
            "23",
            "23 has no unit; write one of mm, cm, m or in right after the number, such as \
             23in",
        ),
        (
            "509x286",
            "509x286 has no unit; write one of mm, cm, m or in right after the number, such \
             as 509x286mm",
        ),
        (
            "23inch",
            "inch is not a unit seizurecheck reads here; write one of mm, cm, m or in, such \
             as 27in",
        ),
        (
            "23IN",
            "IN is not a unit seizurecheck reads here; write one of mm, cm, m or in, such as \
             27in",
        ),
        (
            "23\"",
            "\" is not a unit seizurecheck reads here; write one of mm, cm, m or in, such as \
             27in",
        ),
        (
            "509mmx286mm",
            "write the unit once, after the last number, such as 509x286mm",
        ),
        (
            "509x286mmx",
            "mmx is not a unit seizurecheck reads here; write one of mm, cm, m or in, such as \
             27in",
        ),
        (
            "50,9x28,6cm",
            "write decimals with a point, such as 50.9x28.6cm",
        ),
        (
            "23 in",
            "write the unit right after the number, with no space, such as 23in",
        ),
        (
            "509×286mm",
            "join the numbers with the letter x, such as 509x286mm",
        ),
        ("in", "in is not a number with a unit, such as 27in"),
        ("23.in", "23.in is not a number with a unit, such as 27in"),
        (".5in", ".5in is not a number with a unit, such as 27in"),
        ("-5in", "-5in is not a number with a unit, such as 27in"),
        ("x5in", "x5in is not a number with a unit, such as 27in"),
        (
            "1x2x3mm",
            "1x2x3mm is neither a diagonal, such as 27in, nor a width and height, such as \
             509x286mm",
        ),
        ("0in", "0in: a length must be above 0, such as 27in"),
        ("0x286mm", "0x286mm: a length must be above 0, such as 27in"),
        (
            "1x2x3",
            "1x2x3 has no unit; write one of mm, cm, m or in right after the number, such as \
             27in",
        ),
        (
            "1000.001m",
            "1000.001m is longer than 1000m, the longest length seizurecheck reads",
        ),
        (
            "99999999999999999999999999999999999999999in",
            "99999999999999999999999999999999999999999in is longer than 1000m, the longest \
             length seizurecheck reads",
        ),
        // 23.0625 in are 585,787.5 micrometres, rounded half up.
        (
            "23.0625in",
            "23.0625in is finer than a micrometre, the smallest step seizurecheck reads; \
             write it to the micrometre, such as 585.788mm",
        ),
        // Each side to the micrometre: 1.0005 mm is 1000.5 micrometres.
        (
            "2x1.0005mm",
            "2x1.0005mm is finer than a micrometre, the smallest step seizurecheck reads; write \
             it to the micrometre, such as 2x1.001mm",
        ),
        // A correction that still has an unknown unit gives the option's example.
        ("2,5cmm", "write decimals with a point, such as 27in"),
        // A unit after the first number that is not the last one's.
        ("1cmx2m", "1cmx2m is not a number with a unit, such as 27in"),
        (
            "0.0000001in",
            "0.0000001in is finer than a micrometre, the smallest step seizurecheck reads; \
             write it to the micrometre, such as 27in",
        ),
    ];

    #[test]
    fn a_value_without_a_known_unit_is_refused_with_an_example() {
        for &(text, reason) in REFUSED_SCREENS {
            assert_eq!(screen(text).err().as_deref(), Some(reason), "{text}");
        }
        assert_eq!(
            distance("70").err().as_deref(),
            Some(
                "70 has no unit; write one of mm, cm, m or in right after the number, such as \
                 70cm"
            )
        );
        assert_eq!(
            distance("70x80cm").err().as_deref(),
            Some("a distance is one length, such as 70cm")
        );
        // Corrections the option would refuse in turn give its own example.
        assert_eq!(
            distance("1×2cm").err().as_deref(),
            Some("join the numbers with the letter x, such as 70cm")
        );
        // Just over 1 m, with more digits than the product holds.
        assert_eq!(
            distance("1.000000000000000000000000000000001m")
                .err()
                .as_deref(),
            Some(
                "1.000000000000000000000000000000001m is finer than a micrometre, the smallest \
                 step seizurecheck reads; write it to the micrometre, such as 1000mm"
            )
        );
        assert_eq!(
            distance("70cmx80cm").err().as_deref(),
            Some("write the unit once, after the last number, such as 70cm")
        );
        assert_eq!(
            distance("70x80").err().as_deref(),
            Some(
                "70x80 has no unit; write one of mm, cm, m or in right after the number, such as \
                 70cm"
            )
        );
    }

    #[test]
    fn a_size_of_memory_takes_megabytes_and_gigabytes_with_decimals() {
        for (text, bytes) in [
            ("4GB", 4_000_000_000),
            ("4000MB", 4_000_000_000),
            ("1.5GB", 1_500_000_000),
            ("0.5MB", 500_000),
            ("0.000000001GB", 1),
            // A part of a byte is left out, so the limit is never larger than stated.
            ("1.0000000019GB", 1_000_000_001),
            ("1.3333333333333333333333333333333333GB", 1_333_333_333),
            ("18446744073GB", 18_446_744_073_000_000_000),
            ("18446744073709.551615MB", u64::MAX),
        ] {
            assert_eq!(memory(text), Ok(bytes), "{text}");
        }
    }

    #[test]
    fn a_size_of_memory_without_a_known_unit_is_refused_with_an_example() {
        let too_large = |text: &str| {
            format!(
                "{text} is larger than 18446744073GB, the largest size seizurecheck reads; write \
                 a smaller size, such as 4GB"
            )
        };
        let with_a_comma =
            "write the number without commas, and decimals with a point, such as 1500MB or 1.5GB";
        for (text, reason) in [
            (
                "4000",
                "4000 has no unit; write one of MB or GB right after the number, such as 4GB"
                    .to_owned(),
            ),
            (
                "4g",
                "g is not a unit seizurecheck reads here; write one of MB or GB, such as 4GB"
                    .to_owned(),
            ),
            (
                "4GiB",
                "GiB is not a unit seizurecheck reads here; write one of MB or GB, such as 4GB"
                    .to_owned(),
            ),
            (
                "4 GB",
                "write the unit right after the number, with no space, such as 4GB".to_owned(),
            ),
            ("4,000MB", with_a_comma.to_owned()),
            ("1,5GB", with_a_comma.to_owned()),
            (
                "GB",
                "GB is not a number with a unit, such as 4GB".to_owned(),
            ),
            (
                "-4GB",
                "-4GB is not a number with a unit, such as 4GB".to_owned(),
            ),
            (
                "4x5GB",
                "a size of memory is one number with its unit, such as 4GB".to_owned(),
            ),
            (
                "0GB",
                "0GB: a size of memory must be above 0, such as 4GB".to_owned(),
            ),
            (
                "0.0000000009GB",
                "0.0000000009GB: a size of memory must be above 0, such as 4GB".to_owned(),
            ),
            ("18446744073.8GB", too_large("18446744073.8GB")),
            (
                "18446744073709.551616MB",
                too_large("18446744073709.551616MB"),
            ),
            (
                "99999999999999999999999999999999999999999GB",
                too_large("99999999999999999999999999999999999999999GB"),
            ),
        ] {
            assert_eq!(memory(text), Err(reason), "{text}");
        }
    }

    #[test]
    fn a_length_is_given_back_as_it_was_written() {
        for text in [
            "711mm",
            "711.5mm",
            "0.001mm",
            "70cm",
            "71.12cm",
            "0.7m",
            "0.000001m",
            "28in",
            "23.125in",
            "0.005in",
        ] {
            assert_eq!(
                distance(text).map(given_distance).as_deref(),
                Ok(text),
                "{text}"
            );
        }
        // Zeros that say nothing are left out.
        assert_eq!(
            distance("70.0cm").map(given_distance).as_deref(),
            Ok("70cm")
        );
        assert_eq!(distance("070cm").map(given_distance).as_deref(), Ok("70cm"));
        for text in ["50cm..150cm", "0.5m..60in"] {
            assert_eq!(
                distance(text).map(given_distance).as_deref(),
                Ok(text),
                "{text}"
            );
        }
    }
}
