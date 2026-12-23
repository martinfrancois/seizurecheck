//! The colours of the HTML report, for the light and the dark theme. The template takes every
//! colour from here, and the test below checks each foreground against each background it is
//! drawn on: WCAG AAA asks for 7:1 for normal text, and the report holds graphics to the same
//! ratio. The reasons are in `docs/adr/0028-html-report-follows-the-owners-ui-standards.md`. The
//! outline on still frames is drawn on the video's pixels and follows
//! `docs/adr/0063-still-frame-outline-is-a-white-and-a-black-stroke.md` instead.

/// One theme. Every field is a CSS colour `#rrggbb`.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Theme {
    /// The page.
    pub(crate) background: &'static str,
    /// Cards and panels, drawn on the page.
    pub(crate) surface: &'static str,
    /// Body text, the count limit line and chart axes.
    pub(crate) text: &'static str,
    /// Secondary text, borders and the timeline track.
    pub(crate) muted: &'static str,
    /// Links, and the line of luminance flashes in the count chart.
    pub(crate) link: &'static str,
    /// Fail verdicts, failures on the timeline, and the line of red flashes.
    pub(crate) fail: &'static str,
    /// Pass verdicts.
    pub(crate) pass: &'static str,
    /// Warnings, on the page and on the timeline.
    pub(crate) warning: &'static str,
    /// The line of scene changes in the count chart.
    pub(crate) scene: &'static str,
}

impl Theme {
    /// Every foreground colour of the theme. Each is drawn on the page and on cards.
    #[cfg(test)]
    pub(crate) fn foregrounds(&self) -> [(&'static str, &'static str); 7] {
        [
            ("text", self.text),
            ("muted", self.muted),
            ("link", self.link),
            ("fail", self.fail),
            ("pass", self.pass),
            ("warning", self.warning),
            ("scene", self.scene),
        ]
    }

    /// The backgrounds foreground colours are drawn on.
    #[cfg(test)]
    pub(crate) fn backgrounds(&self) -> [(&'static str, &'static str); 2] {
        [("background", self.background), ("surface", self.surface)]
    }
}

/// The two strokes of the outline on a still frame, the same in both themes because they are drawn
/// on the video's pixels, not on the page. No one colour reaches 7:1 against every pixel. A white
/// stroke beside a black one does better than any single colour: against any pixel one of them
/// reaches at least the square root of 21, about 4.58:1, above the 3:1 that WCAG 2.2 Success
/// Criterion 1.4.11 asks of graphics, and the two strokes differ by 21:1.
pub(crate) const OUTLINE_OUTER: &str = "#ffffff";
/// The inner stroke of the outline; see [`OUTLINE_OUTER`].
pub(crate) const OUTLINE_INNER: &str = "#000000";

/// The pixels over the limit in a marked picture.
pub(crate) const MARKED: [u8; 3] = [255; 3];
/// The brightest grey of the darkened frame around them, in each channel: the brightest from
/// which [`MARKED`] stands out by 7:1. Why the marks are no colour:
/// `docs/adr/0511-the-report-marks-the-pixels-over-the-limit-from-a-second-count.md`.
pub(crate) const MARKED_GROUND: u8 = 0x59;

pub(crate) const LIGHT: Theme = Theme {
    background: "#ffffff",
    surface: "#f2f3f5",
    text: "#16191f",
    muted: "#3d4350",
    link: "#1a3d8f",
    fail: "#9b1c1c",
    pass: "#14532d",
    warning: "#6b3f05",
    scene: "#4c1d95",
};

pub(crate) const DARK: Theme = Theme {
    background: "#121418",
    surface: "#1d2027",
    text: "#f1f3f6",
    muted: "#c9ced8",
    link: "#a8c7ff",
    fail: "#ffb3b3",
    pass: "#9be7b4",
    warning: "#f5cf7a",
    scene: "#d6c2ff",
};

#[cfg(test)]
mod tests {
    use super::{DARK, LIGHT, MARKED, MARKED_GROUND, OUTLINE_INNER, OUTLINE_OUTER};

    /// WCAG 2.2, Success Criterion 1.4.6 (Contrast, enhanced): 7:1 for normal text.
    const AAA_RATIO: f64 = 7.0;

    /// The least contrast one stroke of the outline has against any pixel, the square root of 21
    /// rounded down.
    const OUTLINE_RATIO: f64 = 4.58;

    /// Relative luminance of an sRGB colour `#rrggbb`, by the WCAG 2.2 definition.
    fn relative_luminance(colour: &str) -> f64 {
        let hex = colour.strip_prefix('#').expect("a #rrggbb colour");
        assert_eq!(hex.len(), 6, "{colour} is not #rrggbb");
        let channel = |index: usize| {
            let value = u8::from_str_radix(&hex[index..index + 2], 16).expect("hex digits");
            let fraction = f64::from(value) / 255.0;
            if fraction <= 0.040_45 {
                fraction / 12.92
            } else {
                ((fraction + 0.055) / 1.055).powf(2.4)
            }
        };
        0.2126 * channel(0) + 0.7152 * channel(2) + 0.0722 * channel(4)
    }

    fn contrast(first: &str, second: &str) -> f64 {
        let (first, second) = (relative_luminance(first), relative_luminance(second));
        (first.max(second) + 0.05) / (first.min(second) + 0.05)
    }

    #[test]
    fn known_contrast_ratios() {
        assert!((contrast("#000000", "#ffffff") - 21.0).abs() < 1e-9);
        assert!((contrast("#777777", "#ffffff") - 4.478).abs() < 1e-3);
    }

    #[test]
    fn every_foreground_reaches_aaa_on_every_background_in_both_themes() {
        for (theme_name, theme) in [("light", LIGHT), ("dark", DARK)] {
            for (background_name, background) in theme.backgrounds() {
                for (name, colour) in theme.foregrounds() {
                    let ratio = contrast(colour, background);
                    assert!(
                        ratio >= AAA_RATIO,
                        "{theme_name}: {name} {colour} on {background_name} {background} is \
                         {ratio:.2}:1"
                    );
                }
            }
        }
    }

    #[test]
    fn marked_pixels_reach_aaa_against_the_brightest_ground() {
        let hex = |[red, green, blue]: [u8; 3]| format!("#{red:02x}{green:02x}{blue:02x}");
        let ratio = |ground| contrast(&hex(MARKED), &hex([ground; 3]));
        assert!(
            ratio(MARKED_GROUND) >= AAA_RATIO,
            "{:.2}:1",
            ratio(MARKED_GROUND)
        );
        assert!(
            ratio(MARKED_GROUND + 1) < AAA_RATIO,
            "a brighter ground would do"
        );
    }

    #[test]
    fn one_stroke_of_the_outline_stands_out_against_any_pixel() {
        assert!((contrast(OUTLINE_OUTER, OUTLINE_INNER) - 21.0).abs() < 1e-9);
        for red in (0..=255).step_by(5) {
            for green in (0..=255).step_by(5) {
                for blue in (0..=255).step_by(5) {
                    let pixel = format!("#{red:02x}{green:02x}{blue:02x}");
                    let best = contrast(OUTLINE_OUTER, &pixel).max(contrast(OUTLINE_INNER, &pixel));
                    assert!(best >= OUTLINE_RATIO, "{pixel}: {best:.2}:1");
                }
            }
        }
    }
}
