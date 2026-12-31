//! The HTML report, tested through the crate's public interface.

mod support;

use std::io::{self, Write};
use std::num::{NonZeroU32, NonZeroU64, NonZeroUsize};
use std::sync::mpsc;
use std::thread;

use base64::Engine as _;
use seizurecheck_report::{
    Area, Comparison, CountStretch, Curve, FailureKind, MapFrame, Mark, MarkPicture, MarkedPicture,
    NotCovered, NotCoveredId, NotMarked, Number, PhotometricModel, Report, ReportError,
    RuleSetResult, SolidAngle, StartLeftOut, Still, StillData, Time, TwoAreas, UnstatedLength,
    Verdict, ViewingCondition, WarningKind, WindowSize,
};
use support::{
    MOTION_COUNTS_AS_FLASHING, default_viewing_condition, dropped_pictures, frame_pixels, input,
    iso, itu, itu_pattern, itu_with_a_pattern_warning, nhk, nhk_failing, nine_empty_slots,
    not_covered, number, one_to_seven_seconds, sharing_an_interpretation, still, time, video, wcag,
};

fn example() -> Report {
    Report::new(
        "0.1.0",
        input(),
        video(),
        default_viewing_condition(),
        not_covered(),
        vec![wcag(), itu_with_a_pattern_warning(), nhk()],
    )
    .expect("the example report is consistent")
}

/// The first and the last frame of the first failure of two rule sets.
fn stills() -> Vec<Still> {
    [itu_with_a_pattern_warning(), wcag()]
        .iter()
        .flat_map(|result| {
            let failure = &result.failures[0];
            [failure.start, failure.end].map(|time| Still {
                time,
                ..still(&result.id, 0)
            })
        })
        .collect()
}

/// What the example says of the pixels over the limit of each of its failures.
fn marks() -> Vec<Mark> {
    let mark = |rule_set: &str, failure, picture| Mark {
        rule_set: rule_set.to_owned(),
        failure,
        picture: MarkPicture::from(picture),
    };
    vec![
        mark("wcag-2-2-sc-2-3-1", 0, Ok(marked_picture())),
        mark("itu-r-bt1702-3", 0, Err(NotMarked::NotCountedAgain(None))),
    ]
}

/// A disc of pixels over the limit on the picture of [`still`].
fn marked_picture() -> MarkedPicture {
    let still = still("wcag-2-2-sc-2-3-1", 0);
    let over: Vec<bool> = (0..36_i32)
        .flat_map(|row| {
            (0..64_i32).map(move |column| (column - 24).pow(2) + (row - 14).pow(2) < 80)
        })
        .collect();
    MarkedPicture {
        width: still.image.width,
        height: still.image.height,
        data_uri: still
            .image
            .with_marked_pixels(&over)
            .encode_validated_png_data_uri(),
        outline: still.outline,
        pixels: 226_000,
        areas: None,
        frame_pixels: NonZeroU64::new(1920 * 1080).expect("not 0"),
        transitions: 7,
    }
}

fn marked_picture_with_its_outline_outside() -> MarkedPicture {
    let mut marked = marked_picture();
    marked.outline.as_mut().expect("an outline").x = 40;
    marked
}

/// The frame the example's flash maps are drawn over.
fn map_frame() -> MapFrame {
    MapFrame {
        time: time(67, 30),
        data_uri: still("wcag-2-2-sc-2-3-1", 0)
            .image
            .encode_validated_png_data_uri(),
    }
}

fn html() -> String {
    example()
        .to_html_with_marks(stills(), &marks(), Some(&map_frame()), NonZeroUsize::MIN)
        .expect("the stills and the marks match failures")
}

/// The text of every attribute `name="..."` in `html`.
fn attribute_values<'html>(html: &'html str, name: &str) -> Vec<&'html str> {
    let marker = format!(" {name}=\"");
    html.match_indices(&marker)
        .map(|(start, _)| {
            let value = &html[start + marker.len()..];
            &value[..value.find('"').expect("a closed attribute")]
        })
        .collect()
}

#[test]
fn is_one_file_that_loads_nothing() {
    let html = html();

    for element in [
        "<script", "<link", "<video", "<audio", "<iframe", "<object", "<embed", "<img",
    ] {
        assert!(!html.contains(element), "found {element}");
    }
    assert!(!html.contains("url("));
    assert!(!html.contains("@import"));
    let sources = attribute_values(&html, "href");
    assert_ne!(sources, Vec::<&str>::new(), "the report links its records");
    for source in sources {
        assert!(
            source.starts_with("data:image/png;base64,")
                || source.starts_with('#')
                || source.starts_with(
                    "https://github.com/martinfrancois/seizurecheck/blob/main/docs/adr/"
                )
                || source.starts_with(FIXING_A_FAILURE)
                || source == WHAT_A_PASS_DOES_NOT_COVER,
            "unexpected address {source}"
        );
    }
}

#[test]
fn links_are_only_in_anchors_and_images_only_in_data() {
    let html = html();
    for (start, _) in html.match_indices(" href=\"https://") {
        let tag_start = html[..start].rfind('<').expect("inside a tag");
        assert!(html[tag_start..].starts_with("<a "), "a link outside <a>");
    }
    for (start, _) in html.match_indices(" href=\"data:") {
        let tag_start = html[..start].rfind('<').expect("inside a tag");
        assert!(
            html[tag_start..].starts_with("<image "),
            "data outside <image>"
        );
    }
}

#[test]
fn never_animates() {
    let html = html();
    let style_start = html.find("<style>").expect("a style element");
    let style = &html[style_start..html.find("</style>").expect("a closed style element")];

    assert_eq!(html.matches("<style").count(), 1);
    assert!(!html.contains(" style=\""));
    for marker in ["@keyframes", "animation", "transition"] {
        assert!(!style.contains(marker), "found {marker} in the styles");
    }
    for marker in ["<animate", "<set", "http-equiv", "<marquee"] {
        assert!(!html.contains(marker), "found {marker}");
    }
    let images: Vec<&str> = attribute_values(&html, "href")
        .into_iter()
        .filter_map(|source| source.strip_prefix("data:image/png;base64,"))
        .collect();
    assert_eq!(images.len(), 6);
    for image in images {
        let bytes = base64::engine::general_purpose::STANDARD
            .decode(image)
            .expect("base64");
        assert!(bytes.starts_with(b"\x89PNG\r\n\x1a\n"), "a PNG");
        assert!(
            !bytes.windows(4).any(|window| window == b"acTL"),
            "an animated PNG"
        );
    }
}

#[test]
fn opens_with_what_failed_and_why() {
    let html = html();
    let summary = html
        .find("3 rule sets checked: 2 fail, 1 passes.")
        .expect("counts");
    let first_detail = html
        .find("id=\"rule-set-itu-r-bt1702-3\"")
        .expect("details");

    assert!(summary < first_detail);
    let itu_line = html.find(
        "Luminance flashes: 8 transitions in one second (the limit is 6; more than 6 fails), \
         over 25.2% of the frame (the limit is 25%; more than 25% fails), from 0:02.23 to \
         0:03.50.",
    );
    assert!(itu_line.is_some_and(|line| line < first_detail));
}

#[test]
fn shows_a_failure_inside_a_wcag_window() {
    assert!(html().contains(
        "25.7% of a 341 x 256 pixel window at column 800, row 400 (the limit is 25%; more than \
         25% fails)"
    ));
}

#[test]
fn shows_each_failure_with_its_clause() {
    let html = html();

    assert!(html.contains("Clause: Annex 1, Guideline 1"));
    assert!(html.contains("Clause: Success Criterion 2.3.1, general flash threshold"));
    assert!(html.contains("Red flashes, 0:05.00 to 0:06.00"));
    assert!(html.contains(
        "Relaxed tier, 0:02.23 to 0:03.50: the flashing in this time span stays within the \
         limits only under the tier of this rule set that allows more flashes for a short time. \
         Clause: rule 1 (3)."
    ));
}

#[test]
fn marks_a_failure_that_rests_on_an_interpretation_alone() {
    assert!(html().contains(
        "<p class=\"rests-on\">This failure rests on one interpretation alone, and under its \
         lenient reading seizurecheck would not report it: ISO&#39;s red flash definition, within \
         the limits of luminance flashes (red-flash-by-the-iso-definition).</p>"
    ));
}

#[test]
fn a_failure_that_remains_names_the_lenient_readings_seizurecheck_does_not_evaluate() {
    // So that nobody reads it as a failure that rests on no interpretation.
    assert!(html().contains(
        "<p class=\"rests-on\">seizurecheck evaluates no lenient reading for this kind of failure. \
         seizurecheck does not evaluate the lenient readings of these interpretations, so the \
         failure can still rest on one of them: the pixels that each saw too many transitions \
         within one second (flash-area-per-pixel).</p>"
    ));
    let mut rule_set = itu();
    let failure = &mut rule_set.failures[0];
    failure.lenient_readings_evaluated = vec!["red-flash-by-the-iso-definition".to_owned()];
    assert_eq!(
        failure.lenient_readings_in_words(&rule_set.interpretations),
        "This failure remains under every lenient reading seizurecheck evaluates for it: ISO's red \
         flash definition, within the limits of luminance flashes \
         (red-flash-by-the-iso-definition). seizurecheck does not evaluate the lenient readings of \
         these interpretations, so the failure can still rest on one of them: the pixels that \
         each saw too many transitions within one second (flash-area-per-pixel)."
    );
}

#[test]
fn a_failure_that_lenient_readings_remove_only_together_rests_on_none_alone() {
    let mut rule_set = itu();
    let mut failure = rule_set.failures.remove(1);
    failure.rests_on_interpretation = false;
    failure.rests_on = vec![];
    failure.lenient_readings_evaluated = vec![
        "red-flash-by-the-iso-definition".to_owned(),
        "flash-area-per-pixel".to_owned(),
    ];
    assert_eq!(
        failure.lenient_readings_in_words(&rule_set.interpretations),
        "No interpretation alone removes this failure, but seizurecheck would not report it under \
         the lenient readings it evaluates for it read together: ISO's red flash definition, \
         within the limits of luminance flashes (red-flash-by-the-iso-definition); the pixels \
         that each saw too many transitions within one second (flash-area-per-pixel)."
    );
}

#[test]
fn a_failure_that_rests_on_several_interpretations_alone_names_each() {
    let mut rule_set = itu();
    let mut failure = rule_set.failures.remove(1);
    failure.rests_on = vec![
        "red-flash-by-the-iso-definition".to_owned(),
        "flash-area-per-pixel".to_owned(),
    ];
    assert_eq!(
        failure.lenient_readings_in_words(&rule_set.interpretations),
        "This failure rests on each of these interpretations alone, and under the lenient \
         reading of any one of them seizurecheck would not report it: ISO's red flash definition, \
         within the limits of luminance flashes (red-flash-by-the-iso-definition); the pixels \
         that each saw too many transitions within one second (flash-area-per-pixel)."
    );
}

/// When every failure of a rule set rests on a reading where the text is silent and seizurecheck
/// takes the stricter side, the verdict names it, see
/// `docs/adr/0453-the-verdict-names-the-stricter-side-every-failure-rests-on.md`.
#[test]
fn a_fail_names_the_stricter_side_every_failure_rests_on() {
    // The core never marks the red reading so, since its lenient side leaves out a stated rule.
    // The fixture marks it to test the words, which take any interpretation.
    let side = |rule_set: &mut RuleSetResult| {
        for interpretation in &mut rule_set.interpretations {
            interpretation.stricter_side = interpretation.id == "red-flash-by-the-iso-definition";
        }
    };
    // The luminance flash failure rests on no interpretation.
    let mut both = itu();
    side(&mut both);
    assert_eq!(both.stricter_sides_in_words(), None);
    // The red flash failure alone rests on it, but it is no stricter side.
    let mut red = itu();
    red.failures.remove(0);
    red.verdict_under_lenient_readings = Verdict::Pass;
    assert_eq!(red.stricter_sides_in_words(), None);
    side(&mut red);
    assert_eq!(
        red.stricter_sides_in_words().as_deref(),
        Some(
            "every failure rests on the stricter side seizurecheck takes where the text is \
             silent: ISO's red flash definition, within the limits of luminance flashes \
             (red-flash-by-the-iso-definition)"
        )
    );
    // Each of two failures rests on a stricter side, but on another one, so neither is named.
    let mut apart = itu();
    side(&mut apart);
    for interpretation in &mut apart.interpretations {
        interpretation.stricter_side |= interpretation.id == "flash-area-per-pixel";
    }
    apart.failures[0].rests_on = vec!["flash-area-per-pixel".to_owned()];
    assert_eq!(apart.stricter_sides_in_words(), None);
    // Where both rest on one of them too, that one is named.
    apart.failures[0]
        .rests_on
        .push("red-flash-by-the-iso-definition".to_owned());
    assert_eq!(
        apart.stricter_sides_in_words(),
        red.stricter_sides_in_words()
    );
    // Flashes that move elsewhere, which the failures leave out, may not rest on it.
    let mut elsewhere = red.clone();
    elsewhere.moving_flashes_elsewhere = true;
    assert_eq!(elsewhere.stricter_sides_in_words(), None);
    let html = Report::new(
        "0.1.0",
        input(),
        video(),
        default_viewing_condition(),
        not_covered(),
        vec![red],
    )
    .expect("the report is consistent")
    .to_html(&[still("itu-r-bt1702-3", 0)])
    .expect("the still matches the failure");
    let sentence = "<p class=\"stricter-side\">Every failure rests on the stricter side \
                    seizurecheck takes where the text is silent: ISO&#39;s red flash definition, \
                    within the limits of luminance flashes (red-flash-by-the-iso-definition).</p>";
    // Under the verdict in the list of verdicts and in the rule set's section.
    assert_eq!(html.matches(sentence).count(), 2, "{html}");
    assert!(
        !example()
            .to_html(&stills())
            .expect("stills")
            .contains("stricter-side")
    );
}

#[test]
fn says_whether_a_failing_video_would_pass_under_the_lenient_readings_seizurecheck_evaluates() {
    // The luminance flash failure remains under them.
    assert!(html().contains(
        "The video would still fail under the lenient readings seizurecheck evaluates for this rule \
         set."
    ));
    let mut rule_set = itu();
    rule_set.verdict_under_lenient_readings = Verdict::Pass;
    assert_eq!(
        rule_set.verdict_under_lenient_readings_in_words(),
        Some(
            "The video would pass under the lenient readings seizurecheck evaluates for this rule \
             set. The verdict is the one of the readings seizurecheck applies."
        )
    );
    // A pass says nothing more.
    assert_eq!(nhk().verdict_under_lenient_readings_in_words(), None);
}

#[test]
fn says_how_many_transitions_are_balanced_under_a_failure_that_names_the_interpretation() {
    let html = html();

    // What was measured, that seizurecheck counts these transitions as flashing whatever makes
    // them, that a failure from motion alone may be a false alarm, that flashing is real where
    // an area lights up and goes dark in place, and that the still frames show which it is.
    // Inside the HTML report the still frames are those of the report itself.
    assert!(html.contains(
        "<p class=\"relies-on\">61% of the transitions of this failure are balanced. \
         Transitions are balanced where about as many pixels turned brighter as darker in the \
         same frame. Motion makes such transitions: a pan, scrolling text or a moving object. \
         So do areas that flash in opposite directions, such as words that turn from black to \
         white while their background turns from white to black, or lights that are lit in turn, \
         and so does noise. seizurecheck cannot tell them apart and counts all of them as flashing, \
         so the verdict is a fail either way. Where motion alone made them, the failure may be a \
         false alarm. Where an area lights up and goes dark in place, the flashing is real. The \
         still frames of this report show which it is.</p>"
    ));
    assert!(!html.contains("the HTML report"));
    // The JSON report keeps the words of the analysis, which the summary prints too.
    let json: serde_json::Value =
        serde_json::from_str(&example().to_json()).expect("the report is JSON");
    assert_eq!(
        json["rule_sets"][1]["interpretations"][1]["title"],
        MOTION_COUNTS_AS_FLASHING
    );
    // The failure under WCAG has 2% of its transitions balanced and names no interpretation,
    // and the red flash rests on its interpretation alone.
    assert_eq!(html.matches("class=\"relies-on\"").count(), 1);
    assert_eq!(
        html.matches("of the transitions of this failure are balanced")
            .count(),
        1
    );
}

#[test]
fn links_each_interpretation_to_its_record() {
    assert!(html().contains(
        "<a href=\"https://github.com/martinfrancois/seizurecheck/blob/main/docs/adr/\
         0045-flash-area-is-the-pixels-that-each-exceed-the-limit.md\">Flash area is the pixels \
         that each exceed the limit</a>"
    ));
}

#[test]
fn says_when_a_rule_set_is_a_proposal() {
    let mut trace = nhk();
    trace.id = "trace-2024".to_owned();
    trace.name = "Trace Center 2024 proposal".to_owned();
    trace.kind = seizurecheck_report::RuleSetKind::Proposal;
    let html = Report::new(
        "0.1.0",
        input(),
        video(),
        default_viewing_condition(),
        Vec::new(),
        vec![iso(), trace],
    )
    .expect("consistent")
    .to_html(&[])
    .expect("no stills");

    assert!(html.contains("A proposal, not a standard."));
}

#[test]
fn draws_a_timeline_and_a_count_chart_per_rule_set() {
    let html = html();

    assert_eq!(html.matches("<svg class=\"timeline\"").count(), 3);
    assert_eq!(html.matches("<svg class=\"count-chart\"").count(), 3);
    assert!(html.contains("Limit for luminance flashes and red flashes: 6; more than 6 fails"));
    assert!(html.contains("Limit for scene changes: 3; more than 3 fails"));
    // NHK/JBA has two limits; each line has its own dash pattern, in the chart and the legend.
    assert_eq!(html.matches("class=\"limit limit-second\"").count(), 2);
    assert!(html.contains("Highest count: 8 transitions in one second, from 0:01.23 to 0:03.53."));
}

#[test]
fn parallel_still_encoding_preserves_order_and_handles_duplicate_rgb() {
    let report = example();
    let mut pictures = stills();
    pictures[1].image = pictures[0].image.clone();
    for _ in 0..2 {
        let expected = report.to_html(&pictures).unwrap();
        let actual = report
            .to_html_with_threads(&pictures, NonZeroUsize::MAX)
            .unwrap();
        assert_eq!(actual, expected);
        pictures[1].image.rgb[0] ^= 1;
    }
}

#[test]
fn shows_still_frames_with_the_area_outlined() {
    let html = html();
    let failure = html
        .find("Luminance flashes, 0:02.23 to 0:03.50")
        .expect("failure");
    let still = html[failure..]
        .find("data:image/png;base64,")
        .expect("a still after the failure");
    let next_failure = html[failure..].find("Red flashes, 0:05.00").expect("next");

    assert!(still < next_failure);
    assert!(html.contains("First frame at 0:02.23, flash area outlined"));
    assert!(
        html.contains("<rect class=\"outline-outer\" x=\"8\" y=\"4\" width=\"32\" height=\"20\"")
    );
}

#[test]
fn a_marked_picture_says_what_it_counts_beside_the_first_frame() {
    let html = html();
    let caption = "The first frame, 0:02.23, darkened, with the pixels over the limit in white: \
                   226,000 pixels, 10.8% of the frame, each with at least 7 luminance transitions \
                   in the second up to this frame";
    let place = |words| html.find(words).expect("each picture has its caption");
    assert!(place("First frame at 0:02.23") < place(caption));
    assert!(place(caption) < place("Last frame at 0:03.50"));
    assert!(html.contains(&format!("role=\"img\" aria-label=\"{caption}\"")));
    assert!(html.contains(&format!("<figcaption>{caption}</figcaption>")));
    // The same outline as on the still frames: two of each failure, and the marked picture.
    assert_eq!(html.matches("<rect class=\"outline-outer\"").count(), 5);
}

#[test]
fn a_marked_picture_from_a_count_that_differs_gives_both_counts() {
    let caption = |check, second_count, in_window| {
        let mut marked = marked_picture();
        marked.areas = Some(TwoAreas {
            check,
            second_count,
            in_window,
        });
        let mark = Mark {
            rule_set: "wcag-2-2-sc-2-3-1".to_owned(),
            failure: 0,
            picture: Ok(marked).into(),
        };
        let html = example()
            .to_html_with_marks(&[], &[mark], None, NonZeroUsize::MIN)
            .expect("the mark matches a failure");
        let (_, caption) = html
            .split_once("<figcaption>The first frame, ")
            .expect("a caption");
        caption
            .split_once("</figcaption>")
            .expect("its end")
            .0
            .to_owned()
    };
    assert_eq!(
        caption(227_100, 226_000, false),
        "0:02.23, darkened, with the pixels over the limit in white. The check counted 227,100 \
         pixels over the limit, a second count 226,000. The white pixels are all 226,000 of the \
         second count, 10.8% of the frame, each with at least 7 luminance transitions in the \
         second up to this frame"
    );
    // The window with the most pixels holds a part of the white ones.
    assert!(caption(22_244, 22_466, true).contains(
        "The check counted 22,244 pixels over the limit in the window with the most of them, a \
         second count 22,466. The white pixels are all 226,000 of the second count, 10.8% of the \
         frame, each with at least 7"
    ));
    assert!(caption(226_000, 226_000, false).contains(
        "The check counted 226,000 pixels over the limit, a second count as many, which may \
         not all be the same pixels. The white pixels are all 226,000 of the second count, 10.8%"
    ));
    // Each way of counting finds pixels that the other does not, and the larger one is the number.
    assert!(caption(221_000, 220_000, false).contains(
        "a second count 220,000. The white pixels are all 226,000 that the second count found in \
         its two ways of counting, 10.8% of the frame, each with at least 7"
    ));
}

/// The writer of the example with `marks`, on two threads.
fn writer_with(marks: &[Mark]) -> impl Fn(&mut dyn Write) -> io::Result<()> + Send + Sync {
    let stills = stills();
    let stills = stills.iter().map(|still| {
        (
            still.rule_set.as_str(),
            still.failure,
            still.time,
            still.image.width,
            still.image.height,
            still.outline,
            StillData::from_validated_uri(still.image.encode_validated_png_data_uri()),
        )
    });
    let two = NonZeroUsize::new(2).expect("not 0");
    example()
        .html_writer_with_still_data(stills, marks, Some(&map_frame()), two)
        .expect("the stills and the marks match failures")
}

#[test]
fn marks_that_come_while_the_report_is_written_change_no_byte() {
    let early = html();
    let late: Vec<Mark> = marks()
        .into_iter()
        .map(|mark| Mark {
            picture: MarkPicture::default(),
            ..mark
        })
        .collect();
    let write = writer_with(&late);
    let (begun, begins) = mpsc::channel();
    let written = thread::scope(|scope| {
        let written = scope.spawn(|| {
            let mut html = FirstByte {
                bytes: Vec::new(),
                begun: Some(begun),
            };
            write(&mut html).expect("a vector takes every byte");
            html.bytes
        });
        begins.recv().expect("the writer begins without the marks");
        assert!(!written.is_finished(), "the writer waits for the marks");
        // The last one first: no order is promised.
        for (late, early) in late.iter().zip(marks()).rev() {
            late.picture.set(early.picture.wait().clone());
        }
        written.join().expect("the writer ends")
    });
    assert!(written == early.as_bytes(), "late marks changed the report");

    // After a full disk the report is written again.
    let mut again = Vec::new();
    write(&mut again).expect("a vector takes every byte");
    assert!(again == early.as_bytes(), "the second report differs");
}

/// Holds what is written and says when that begins.
struct FirstByte {
    bytes: Vec<u8>,
    begun: Option<mpsc::Sender<()>>,
}

impl Write for FirstByte {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        self.bytes.extend_from_slice(bytes);
        if let Some(begun) = self.begun.take() {
            begun.send(()).expect("the test waits for it");
        }
        Ok(bytes.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

#[test]
fn only_the_first_picture_of_a_mark_counts() {
    let picture = MarkPicture::default();
    assert_eq!(picture.get(), None);
    let clone = picture.clone();
    clone.set(Err(NotMarked::Pattern));
    picture.set(Ok(marked_picture()));
    assert_eq!(picture.get(), Some(&Err(NotMarked::Pattern)));
    assert_eq!(picture.wait(), &Err(NotMarked::Pattern));
}

#[test]
fn a_late_mark_with_an_outline_outside_its_picture_ends_the_report_with_an_error() {
    let mut late = marks().remove(0);
    late.picture = MarkPicture::default();
    let write = writer_with(std::slice::from_ref(&late));
    late.picture
        .set(Ok(marked_picture_with_its_outline_outside()));
    write(&mut Vec::new()).expect_err("no report");
}

#[test]
fn a_failure_without_a_marked_picture_says_why() {
    let reasons = [
        (
            NotMarked::CountedOverTheWholePicture,
            "scene changes are counted over the whole picture",
        ),
        (
            NotMarked::MovesAcrossThePicture,
            "this flash moves across the picture",
        ),
        (
            NotMarked::Pattern,
            "seizurecheck keeps the rectangle around a pattern",
        ),
        (
            NotMarked::ChangesTogether,
            "this red flash is an area that changes together",
        ),
        (
            NotMarked::FoundInFields,
            "not for those found in the fields",
        ),
        (
            NotMarked::SeveralDisplays,
            "only when it measures the file on one display",
        ),
        (
            NotMarked::AfterTheFirst(NonZeroU32::new(3).expect("not 0")),
            "seizurecheck marks them for the first 3 failures of each rule set",
        ),
        (
            NotMarked::NotCountedAgain(None),
            "a second time with the same result.</p>",
        ),
        (
            NotMarked::NotCountedAgain(Some(TwoAreas {
                check: 23_032,
                second_count: 22_560,
                in_window: true,
            })),
            "with the same result. The check counted 23,032 pixels over the limit in the window \
             with the most of them, the second count 22,560.",
        ),
    ];
    for (reason, words) in reasons {
        let mark = Mark {
            rule_set: "wcag-2-2-sc-2-3-1".to_owned(),
            failure: 0,
            picture: Err(reason).into(),
        };
        let html = example()
            .to_html_with_marks(&[], &[mark], None, NonZeroUsize::MIN)
            .expect("the mark matches a failure");
        assert_eq!(
            html.matches("No pixels are marked: ").count(),
            1,
            "{reason:?}"
        );
        assert!(html.contains(words), "{reason:?}");
        assert!(!html.contains("data:image/png"), "{reason:?}");
    }
}

#[test]
fn refuses_a_mark_for_a_failure_that_does_not_exist_or_with_an_outline_outside_it() {
    let refused = |mark: Mark| {
        example()
            .to_html_with_marks(&[], &[mark], None, NonZeroUsize::MIN)
            .expect_err("no report")
    };
    let mut unknown = marks().remove(0);
    unknown.failure = 9;
    assert_eq!(
        refused(unknown),
        ReportError::StillForUnknownFailure {
            rule_set: "wcag-2-2-sc-2-3-1".to_owned(),
            failure: 9,
        }
    );
    let mut outside = marks().remove(0);
    outside.picture = Ok(marked_picture_with_its_outline_outside()).into();
    assert_eq!(
        refused(outside),
        ReportError::OutlineOutsideStill {
            rule_set: "wcag-2-2-sc-2-3-1".to_owned(),
            failure: 0,
        }
    );
}

#[test]
fn names_the_first_and_the_last_frame_of_a_failure() {
    let still_at = |numerator| {
        let mut still = still("wcag-2-2-sc-2-3-1", 0);
        still.time = time(numerator, 30);
        still
    };
    let html = example()
        .to_html(&[still_at(67), still_at(105)])
        .expect("the stills match a failure");
    let first = html
        .find("First frame at 0:02.23, flash area outlined")
        .expect("the first frame");
    let last = html
        .find("Last frame at 0:03.50, flash area outlined")
        .expect("the last frame");
    assert!(first < last);
}

#[test]
fn calls_the_still_of_a_failure_of_one_frame_a_frame() {
    let mut one_frame = wcag();
    one_frame.failures[0].end = one_frame.failures[0].start;
    let report = Report::new(
        "0.1.0",
        input(),
        video(),
        default_viewing_condition(),
        not_covered(),
        vec![one_frame],
    )
    .expect("a report with a failure of one frame");
    let mut still = still("wcag-2-2-sc-2-3-1", 0);
    still.time = time(67, 30);

    let html = report
        .to_html(&[still])
        .expect("the still matches a failure");

    assert!(
        html.contains("Frame at 0:02.23, flash area outlined"),
        "{html}"
    );
    assert!(!html.contains("First frame at"));
}

#[test]
fn refuses_a_still_for_a_failure_that_does_not_exist() {
    let error = example()
        .to_html(&[still("itu-r-bt1702-3", 2)])
        .expect_err("ITU-R has two failures");

    assert_eq!(
        error,
        ReportError::StillForUnknownFailure {
            rule_set: "itu-r-bt1702-3".to_owned(),
            failure: 2
        }
    );
    let error = example()
        .to_html(&[still("ofcom-2017", 0)])
        .expect_err("no such rule set");
    assert_eq!(
        error,
        ReportError::StillForUnknownFailure {
            rule_set: "ofcom-2017".to_owned(),
            failure: 0
        }
    );
}

#[test]
fn refuses_a_still_whose_pixels_do_not_match_its_size() {
    let mut wrong = still("wcag-2-2-sc-2-3-1", 0);
    wrong.image.rgb.pop();

    let error = example().to_html(&[wrong]).expect_err("size mismatch");

    assert_eq!(
        error,
        ReportError::StillSizeMismatch {
            rule_set: "wcag-2-2-sc-2-3-1".to_owned(),
            failure: 0
        }
    );
}

#[test]
fn refuses_an_outline_outside_the_still() {
    let mut wrong = still("wcag-2-2-sc-2-3-1", 0);
    let outline = wrong.outline.as_mut().expect("the fixture has an outline");
    // The still is 64 pixels wide: 40 + 32 reaches past it.
    outline.x = 40;

    let error = example().to_html(&[wrong]).expect_err("outline outside");

    assert_eq!(
        error,
        ReportError::OutlineOutsideStill {
            rule_set: "wcag-2-2-sc-2-3-1".to_owned(),
            failure: 0
        }
    );
}

#[test]
fn a_saturated_chart_highest_count_says_at_least() {
    let mut rule_set = itu();
    rule_set.transition_counts_scope = seizurecheck_report::CountScope::WholeVideo;
    for stretch in &mut rule_set.transition_counts {
        stretch.lower_bound = stretch.kind == FailureKind::RedFlash;
    }
    let html = Report::new(
        "0.1.0",
        input(),
        video(),
        default_viewing_condition(),
        Vec::new(),
        vec![rule_set],
    )
    .expect("consistent")
    .to_html(&[])
    .expect("no stills");
    assert!(html.contains("Highest count: at least 8 transitions"));
}

#[test]
fn steps_between_touching_stretches_without_dropping_to_zero() {
    let mut rule_set = itu();
    // Given out of order, and touching at 3 s written two ways.
    rule_set.transition_counts = vec![
        CountStretch {
            kind: FailureKind::LuminanceFlash,
            start: time(6, 2),
            until: time(4, 1),
            count: 5,
            lower_bound: false,
        },
        CountStretch {
            kind: FailureKind::LuminanceFlash,
            start: time(2, 1),
            until: time(3, 1),
            count: 4,
            lower_bound: false,
        },
    ];
    let html = Report::new(
        "0.1.0",
        input(),
        video(),
        default_viewing_condition(),
        Vec::new(),
        vec![rule_set],
    )
    .expect("consistent")
    .to_html(&[])
    .expect("no stills");

    // 10 s over 1000 units; counts up to 7 (the limit 6 plus 1) over 190 units below y 200.
    assert!(html.contains(
        "<polyline class=\"series-luminance\" points=\"0.0,200.0 200.0,200.0 200.0,91.4 \
         300.0,91.4 300.0,64.3 400.0,64.3 400.0,200.0 1000.0,200.0\"/>"
    ));
}

#[test]
fn names_scene_changes_in_the_chart_title() {
    let html = html();

    assert!(html.contains("<h3>Transition count over time</h3>"));
    assert!(html.contains("<h3>Transition and scene change counts over time</h3>"));
    assert!(html.contains("aria-label=\"Transitions and scene changes in the last second"));
}

#[test]
fn warns_about_the_default_viewing_condition() {
    let html = html();
    let warning = html
        .find(
            "These verdicts assume a 1920 x 1080 CSS-pixel display that the video fills, with \
             patterns seen from 3 to 9 picture heights.",
        )
        .expect("warning");

    // Above the verdicts, so it stays on the first screen however many rule sets there are.
    assert!(warning < html.find("class=\"summary\"").expect("verdicts"));
    assert!(html.contains("class=\"viewing-warning\""));
}

#[test]
fn shows_a_stated_viewing_condition_without_a_warning() {
    let stated = ViewingCondition::Stated {
        screen: "121x68cm".to_owned(),
        screen_diagonal_mm: None,
        screen_width_mm: 1210.into(),
        screen_height_mm: 680.into(),
        distance: "2.5m".to_owned(),
        viewing_distance_mm: 2500.into(),
        farthest_viewing_distance_mm: None,
    };
    let html = Report::new("0.1.0", input(), video(), stated, Vec::new(), vec![itu()])
        .expect("consistent")
        .to_html(&[])
        .expect("no stills");

    assert!(
        html.contains(
            "a screen of 121x68cm (1210×680 mm), seen from 2.5m (2500 mm), as you stated"
        )
    );
    assert!(!html.contains("class=\"viewing-warning\""));
}

#[test]
fn shows_a_range_of_distances_as_given_and_in_millimetres() {
    for (distance, expected) in [
        (
            "2.5m..4m",
            "seen from 2.5m..4m (2500–4000 mm), as you stated",
        ),
        ("2500mm..4000mm", "seen from 2500mm..4000mm, as you stated"),
    ] {
        let stated = ViewingCondition::Stated {
            screen: "1210x680mm".to_owned(),
            screen_diagonal_mm: None,
            screen_width_mm: 1210.into(),
            screen_height_mm: 680.into(),
            distance: distance.to_owned(),
            viewing_distance_mm: 2500.into(),
            farthest_viewing_distance_mm: Some(4000.into()),
        };
        let html = Report::new("0.1.0", input(), video(), stated, Vec::new(), vec![itu()])
            .expect("consistent")
            .to_html(&[])
            .expect("no stills");

        assert!(
            html.contains(&format!("a screen of 1210x680mm, {expected}")),
            "{distance}"
        );
    }
}

#[test]
fn shows_a_size_shown_at_without_a_warning() {
    let shown_at = ViewingCondition::ShownAt {
        shown_width_css_px: NonZeroU32::new(300).expect("above 0"),
        shown_height_css_px: NonZeroU32::new(200).expect("above 0"),
        pattern_nearest_viewing_distance_css_px: 3240,
        pattern_farthest_viewing_distance_css_px: 9720,
    };
    let html = Report::new(
        "0.1.0",
        input(),
        video(),
        shown_at.clone(),
        Vec::new(),
        vec![itu()],
    )
    .expect("consistent")
    .to_html(&[])
    .expect("no stills");

    assert!(
        html.contains(
            "Viewing condition: the video shown at 300×200 CSS pixels on a web page, with \
             patterns seen from 3,240 to 9,720 CSS pixels away. The size is as you stated; the \
             distances are those of the default."
        ),
        "{html}"
    );
    assert!(!html.contains("class=\"viewing-warning\""));
    assert!(html.contains("stated: the video shown at 300×200 CSS pixels"));
    assert_eq!(
        shown_at.in_brief_words(true),
        "shown at 300×200 CSS pixels, as you stated, patterns seen from 3,240–9,720 CSS pixels \
         away"
    );
    assert_eq!(
        shown_at.in_brief_words(false),
        "shown at 300×200 CSS pixels, as you stated"
    );
    assert_eq!(shown_at.assumption_in_words(true), None);
}

#[test]
fn explains_why_rule_sets_disagree() {
    assert!(html().contains("A video can pass one rule set and fail another"));
}

#[test]
fn escapes_values_from_the_file() {
    let mut file = input();
    // A name can't hold `/`, which Report::new refuses as a directory.
    file.name = "<script>alert(1)&\".mp4".to_owned();
    let mut colour = video();
    colour.colour.primaries = "<b>bt709</b>".to_owned();
    let html = Report::new(
        "0.1.0",
        file,
        colour,
        default_viewing_condition(),
        Vec::new(),
        vec![itu()],
    )
    .expect("consistent")
    .to_html(&[])
    .expect("no stills");

    assert!(html.contains("&#60;script&#62;alert(1)&#38;&#34;.mp4"));
    assert!(html.contains("&#60;b&#62;bt709&#60;/b&#62;"));
    assert!(!html.contains("<script"));
    assert!(!html.contains("<b>"));
}

#[test]
fn equal_input_gives_identical_html() {
    assert_eq!(html(), html());
}

/// Set this variable to rewrite the checked-in example from the fixtures.
const WRITE_VARIABLE: &str = "SEIZURECHECK_WRITE_EXAMPLE_HTML";

/// The example is checked in so a reviewer can open it in a browser and see what a template
/// change does to the page.
#[test]
fn checked_in_example_matches_the_template() {
    let path =
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/data/example-report.html");
    let generated = html();
    if std::env::var_os(WRITE_VARIABLE).is_some() {
        std::fs::write(&path, &generated).expect("the example file is writable");
    }
    let checked_in = std::fs::read_to_string(&path).unwrap_or_default();

    assert!(
        checked_in == generated,
        "{} differs from the HTML the template writes. If the change is intended, run \
         `{WRITE_VARIABLE}=1 cargo test -p seizurecheck-report --test html`, open the file in a \
         browser in light and dark mode, and commit it.",
        path.display()
    );
}

#[test]
fn never_calls_a_video_safe() {
    let mut passing = itu();
    passing.verdict = seizurecheck_report::Verdict::Pass;
    passing.verdict_under_lenient_readings = seizurecheck_report::Verdict::Pass;
    passing.failures.clear();
    let passing = Report::new(
        "0.1.0",
        input(),
        video(),
        default_viewing_condition(),
        Vec::new(),
        vec![passing, nhk(), iso()],
    )
    .expect("consistent")
    .to_html(&[])
    .expect("no stills");

    for text in [passing, html()] {
        assert!(!text.to_lowercase().contains("safe"));
    }
}

/// The summary leaves the count of interpretations to the reports; each counts once, however
/// many rule sets rest on it.
#[test]
fn counts_the_interpretations_the_verdicts_rest_on_once_each() {
    let html = sharing_an_interpretation().to_html(&[]).expect("no stills");

    assert!(
        html.contains("The verdicts rest on 4 interpretations, each listed under its rule set."),
        "{html}"
    );
}

#[test]
fn shows_the_versions_and_the_fingerprint() {
    let html = html();

    assert!(html.contains("seizurecheck 0.1.0"));
    assert!(html.contains("JSON schema version 5.0"));
    assert!(html.contains("11/2023, analysis version 3"));
    assert!(html.contains("000102030405060708090a0b0c0d0e0f101112131415161718191a1b1c1d1e1f"));
    assert!(html.contains("1,048,576 bytes"));
}

#[test]
fn follows_the_readers_light_or_dark_setting_and_underlines_links() {
    let html = html();

    assert!(html.contains("@media (prefers-color-scheme: dark)"));
    assert!(html.contains("text-decoration: underline"));
}

#[test]
fn says_when_a_count_is_a_lower_bound() {
    assert!(
        html().contains("at least 7 transitions in one second (the limit is 6; more than 6 fails)")
    );
}

/// The words the summary opens with and gives after the verdicts are the HTML report's.
#[test]
fn a_summary_can_print_the_counts_and_the_flash_sentence_of_the_report() {
    let counts = seizurecheck_report::verdict_counts_in_words(&[itu(), wcag(), nhk()]);

    assert_eq!(counts, "3 rule sets checked: 2 fail, 1 passes.");
    assert!(html().contains(&counts), "{}", html());
    assert_eq!(
        seizurecheck_report::verdict_counts_in_words(&[itu()]),
        "1 rule set checked: 1 fails, 0 pass."
    );
    assert_eq!(
        seizurecheck_report::TRANSITIONS_MAKE_FLASHES,
        "Two transitions, one up and one down in luminance or into and out of saturated red, \
         make one flash."
    );
    assert!(html().contains(seizurecheck_report::TRANSITIONS_MAKE_FLASHES));
    assert_eq!(
        seizurecheck_report::reading_the_output_url(),
        "https://github.com/martinfrancois/seizurecheck/blob/main/docs/reading-the-output.md"
    );
    assert_eq!(
        one_to_seven_seconds().in_sentences().join(" "),
        one_to_seven_seconds().in_words()
    );
}

#[test]
fn prints_the_evidence_notes_of_a_rule_set() {
    let html = html();

    assert!(html.contains(
        "The distance of 0.2 on the CIE 1976 u&#39;v&#39; diagram rests on thin evidence."
    ));
    assert!(html.contains(
        "<a href=\"https://github.com/martinfrancois/seizurecheck/blob/main/docs/adr/\
         0016-iso-red-flash-definition-for-broadcast-standards.md\">"
    ));
}

#[test]
fn shows_the_window_a_rule_set_measured_in() {
    assert!(html().contains(
        "Window of the area limit: 341 x 256 pixels of the frame, holding a 10 degree field of \
         87,296 pixels that the limit is a share of."
    ));
}

fn window_size(width: u32, height: u32, field_pixels: u64) -> WindowSize {
    WindowSize {
        width: NonZeroU32::new(width).expect("non-zero"),
        height: NonZeroU32::new(height).expect("non-zero"),
        field_pixels: NonZeroU64::new(field_pixels).expect("non-zero"),
    }
}

fn html_with_other_windows(other_windows: Vec<WindowSize>) -> String {
    let mut stated = wcag();
    stated.window = Some(window_size(469, 352, 164_660));
    stated.other_windows = other_windows;
    Report::new(
        "0.1.0",
        input(),
        video(),
        ViewingCondition::Stated {
            screen: "509x286mm".to_owned(),
            screen_diagonal_mm: None,
            screen_width_mm: 509.into(),
            screen_height_mm: 286.into(),
            distance: "711mm".to_owned(),
            viewing_distance_mm: 711.into(),
            farthest_viewing_distance_mm: None,
        },
        not_covered(),
        vec![stated],
    )
    .expect("the report is consistent")
    .to_html(&[still("wcag-2-2-sc-2-3-1", 0)])
    .expect("the stills match failures")
}

#[test]
fn shows_the_other_windows_a_rule_set_measured_in_on_a_stated_screen() {
    let html = html_with_other_windows(vec![window_size(369, 470, 173_343)]);

    assert!(html.contains(
        "Windows of the area limit: 469 x 352 pixels of the frame, holding a 10 degree field of \
         164,660 pixels and 369 x 470 pixels of the frame, holding a 10 degree field of 173,343 \
         pixels. The limit is a share of each field. A frame \
         fails when it fails in any of them."
    ));
}

#[test]
fn separates_three_windows_with_semicolons_and_a_final_and() {
    let html = html_with_other_windows(vec![
        window_size(369, 470, 173_343),
        window_size(341, 256, 87_296),
    ]);

    assert!(html.contains(
        "Windows of the area limit: 469 x 352 pixels of the frame, holding a 10 degree field of \
         164,660 pixels; 369 x 470 pixels of the frame, holding a 10 degree field of 173,343 \
         pixels; and 341 x 256 pixels of the frame, holding a 10 degree field of 87,296 pixels. \
         The limit is a share of each field. A frame fails when it fails in any of them."
    ));
}

#[test]
fn says_how_each_verdict_measured_the_light() {
    let html = html();

    assert!(html.contains("<p>Light measured with a BT.1886 display, white at 200 cd/m2.</p>"));
    assert!(html.contains(
        "<p>Light measured with the PQ curve at the luminance it codes, up to 10,000 cd/m2.</p>"
    ));
}

/// Where a test build links the page of what a pass does not cover.
const WHAT_A_PASS_DOES_NOT_COVER: &str =
    "https://github.com/martinfrancois/seizurecheck/blob/main/docs/what-a-pass-does-not-cover.md";

/// Where a test build links the page that says what to change.
const FIXING_A_FAILURE: &str =
    "https://github.com/martinfrancois/seizurecheck/blob/main/docs/fixing-a-failure.md";

#[test]
fn links_each_failure_and_warning_to_its_section_of_the_fixing_page() {
    let html = html();

    // The example has a luminance flash failure, a red flash failure, a relaxed-tier warning and
    // a patterns-that-add-up warning.
    for (anchor, label) in [
        ("luminance-flashes", "luminance flashes"),
        ("red-flashes", "red flashes"),
        ("relaxed-tier", "the relaxed tier"),
        ("patterns-that-add-up", "patterns that add up"),
    ] {
        let url = format!("{FIXING_A_FAILURE}#{anchor}");
        assert!(
            html.contains(&format!("<a href=\"{url}\">How to fix it: {label}</a>")),
            "no link to {url}"
        );
    }
}

#[test]
fn says_what_seizurecheck_does_not_check_yet_and_links_what_a_pass_does_not_cover() {
    let passing = Report::new(
        "0.1.0",
        input(),
        video(),
        default_viewing_condition(),
        vec![
            NotCovered::new(
                NotCoveredId::MovingFlashes,
                "some flashes on an object that moves across the picture",
            ),
            NotCovered::new(
                NotCoveredId::FlashesBetweenFields,
                "flashes between the two fields of an interlaced frame",
            )
            .because("The fields were not measured: the model reads no such file."),
        ],
        vec![nhk()],
    )
    .expect("consistent")
    .to_html(&[])
    .expect("no stills");
    // The example fails some rule sets and names one item, the other report passes its only one
    // and names two.
    for (html, named) in [
        (
            html(),
            "some flashes on an object that moves across the picture",
        ),
        (
            passing,
            "some flashes on an object that moves across the picture and flashes between the two fields of an interlaced frame",
        ),
    ] {
        assert!(
            html.contains(&format!(
                "<p class=\"not-covered\">seizurecheck does not check {named} yet, so a pass says \
                 nothing about them. These are not the only cases a pass does not cover. The page \
                 <a href=\"{WHAT_A_PASS_DOES_NOT_COVER}\">what a pass does not cover</a> lists \
                 every known one.</p>"
            )),
            "{html}"
        );
    }
}

#[test]
fn links_what_a_pass_does_not_cover_when_seizurecheck_checks_everything() {
    let html = Report::new(
        "0.1.0",
        input(),
        video(),
        default_viewing_condition(),
        Vec::new(),
        vec![nhk()],
    )
    .expect("consistent")
    .to_html(&[])
    .expect("no stills");

    assert!(html.contains(&format!(
        "<p class=\"not-covered\">The page <a href=\"{WHAT_A_PASS_DOES_NOT_COVER}\">what a pass \
         does not cover</a> lists every known case a pass does not cover.</p>"
    )));
}

#[test]
fn names_a_pattern_failure_and_each_pattern_warning() {
    let report = Report::new(
        "0.1.0",
        input(),
        video(),
        default_viewing_condition(),
        Vec::new(),
        vec![itu_pattern()],
    )
    .expect("consistent");
    let html = report.to_html(&[]).expect("no stills");

    assert!(html.contains("Stationary pattern, 0:00.50 to 0:02.00"));
    assert!(html.contains("42 light-dark pairs of stripes (the limit is 6; 6 or more fails)"));
    assert!(html.contains("Pattern area: 44.2% of the frame"));
    assert!(html.contains("Patterns that add up, 0:02.10 to 0:02.50"));
    assert!(html.contains("Uncounted pattern, 0:02.60 to 0:03.20"));
    assert!(html.contains("Flowing pattern, 0:03.30 to 0:03.70"));
    assert!(html.contains("Short pattern, 0:03.80 to 0:04.10"));
    assert!(html.contains(
        "Stripe period: 9.9375 to 20 pixels, 2.83 to 5.69 cycles per degree from the nearest \
         viewing distance, 8.48 to 17.07 from the farthest"
    ));
    assert!(html.contains("Even stripes: 75% of the pattern area"));
    assert!(
        html.contains(
            "On screen from 0:00.00; a pattern counts once it has been on screen for 0.5 s"
        )
    );
    assert!(html.contains(
        "Of the frame, 25% had stripes that don&#39;t continue from one line to the next, and \
         10% stripes that cross like a checkerboard."
    ));
}

#[test]
fn gives_one_figure_in_cycles_per_degree_under_a_stated_viewing_condition() {
    let mut result = itu_pattern();
    let found = result.failures[0]
        .pattern
        .as_mut()
        .expect("a pattern failure");
    // From the stated 3.2 picture heights the periods of 9.9375 and 20 pixels are 6.07 and
    // 3.016 cycles per degree.
    found.shortest_period.cycles_per_degree = Number::new(6.07).expect("a number");
    found.longest_period.cycles_per_degree = Number::new(3.016).expect("a number");
    found.shortest_period.cycles_per_degree_at_coarse_end = None;
    found.longest_period.cycles_per_degree_at_coarse_end = None;
    let stated = ViewingCondition::Stated {
        screen: "480x270mm".to_owned(),
        screen_diagonal_mm: None,
        screen_width_mm: 480.into(),
        screen_height_mm: 270.into(),
        distance: "864mm".to_owned(),
        viewing_distance_mm: 864.into(),
        farthest_viewing_distance_mm: None,
    };
    let html = Report::new("0.1.0", input(), video(), stated, Vec::new(), vec![result])
        .expect("consistent")
        .to_html(&[])
        .expect("no stills");

    assert!(
        html.contains(
            "<li>Stripe period: 9.9375 to 20 pixels, 3.02 to 6.07 cycles per degree</li>"
        )
    );
}

/// A pattern failure of the 1920 by 1080 fixture rendered at a size shown at, with the figures
/// from the farthest distance of its shortest and its longest period.
fn pattern_failure_shown_at(width: u32, height: u32, farthest: [f64; 2]) -> String {
    let mut result = itu_pattern();
    let found = result.failures[0]
        .pattern
        .as_mut()
        .expect("a pattern failure");
    let [shortest, longest] = farthest.map(number);
    found.shortest_period.cycles_per_degree_at_coarse_end = Some(shortest);
    found.longest_period.cycles_per_degree_at_coarse_end = Some(longest);
    let shown_at = ViewingCondition::ShownAt {
        shown_width_css_px: NonZeroU32::new(width).expect("above 0"),
        shown_height_css_px: NonZeroU32::new(height).expect("above 0"),
        pattern_nearest_viewing_distance_css_px: 3240,
        pattern_farthest_viewing_distance_css_px: 9720,
    };
    Report::new(
        "0.1.0",
        input(),
        video(),
        shown_at,
        Vec::new(),
        vec![result],
    )
    .expect("consistent")
    .to_html(&[])
    .expect("no stills")
}

#[test]
fn calls_the_cycles_per_degree_of_a_stretched_picture_bounds() {
    // At 960 by 1080 CSS pixels the page draws a pixel of the 1920 by 1080 file half a CSS
    // pixel wide and one high: 2 pixels of the file per CSS pixel across and 1 down. The figure
    // from the nearest distance takes the smaller scale, the default's, and the one from the
    // farthest the larger, twice the default's. They only bound the figure of the stripes' own
    // direction.
    let stretched = pattern_failure_shown_at(960, 1080, [34.143, 16.965]);
    assert!(
        stretched.contains(
            "<li>Stripe period: 9.9375 to 20 pixels, 2.83 to 5.69 cycles per degree from the \
             nearest viewing distance, 16.96 to 34.14 from the farthest. The page stretches the \
             picture, so these figures are bounds: the stripes have at least the first ones and \
             at most the second, whatever their direction</li>"
        ),
        "{stretched}"
    );

    // At the file's own shape both scales are one, and the figures are exact.
    let own_shape = pattern_failure_shown_at(1920, 1080, [17.071, 8.482]);
    assert!(
        own_shape.contains(
            "<li>Stripe period: 9.9375 to 20 pixels, 2.83 to 5.69 cycles per degree from the \
             nearest viewing distance, 8.48 to 17.07 from the farthest</li>"
        ),
        "{own_shape}"
    );
    assert!(!own_shape.contains("these figures are bounds"));
}

#[test]
fn gives_one_stripe_period_once_from_both_default_distances() {
    let mut result = itu_pattern();
    let found = result.failures[0]
        .pattern
        .as_mut()
        .expect("a pattern failure");
    found.shortest_period = found.longest_period;
    let html = Report::new(
        "0.1.0",
        input(),
        video(),
        default_viewing_condition(),
        Vec::new(),
        vec![result],
    )
    .expect("consistent")
    .to_html(&[])
    .expect("no stills");

    assert!(html.contains(
        "<li>Stripe period: 20 pixels, 2.83 cycles per degree from the nearest viewing distance, \
         8.48 from the farthest</li>"
    ));
}

#[test]
fn says_when_a_text_has_no_pattern_rule() {
    let html = html();

    assert_eq!(
        html.matches("The text has no pattern rule, so this verdict says nothing about patterns.")
            .count(),
        2,
        "once in the summary and once in the section of WCAG 2.3.1"
    );
}

#[test]
fn says_that_wcag_2_3_1_is_level_a_and_which_criteria_are_not_checked() {
    let html = html();

    assert_eq!(
        html.matches("Success Criterion 2.3.1, Level A. 2.3.2 and 2.2.2 are not checked.")
            .count(),
        2,
        "once in the summary and once in the section of WCAG 2.3.1"
    );
}

#[test]
fn says_when_the_chart_shows_the_failures_only() {
    assert!(html().contains(
        "The chart shows the count during the failures only. Counts at or below the limit are \
         not recorded, so the line stays at zero there."
    ));
}

/// A width in metres and a height in millimetres, which only a caller of the core can give, are
/// not taken as millimetres both.
#[test]
fn a_screen_in_two_units_is_followed_by_its_millimetres() {
    let mixed = ViewingCondition::Stated {
        screen: "1mx500mm".to_owned(),
        screen_diagonal_mm: None,
        screen_width_mm: 1000.into(),
        screen_height_mm: 500.into(),
        distance: "2m".to_owned(),
        viewing_distance_mm: 2000.into(),
        farthest_viewing_distance_mm: None,
    };
    assert_eq!(
        mixed.in_words(),
        "a screen of 1mx500mm (1000×500 mm), seen from 2m (2000 mm)"
    );
}

#[test]
fn a_summary_can_print_values_in_the_words_of_the_report() {
    let failure = &itu().failures[1];

    assert_eq!(
        failure.measurements[0].in_words(),
        "at least 7 transitions in one second (the limit is 6; more than 6 fails)"
    );
    assert_eq!(
        failure.area.in_words(),
        "50% of the frame (the limit is 25%; more than 25% fails)"
    );
    assert_eq!(failure.start.in_words(), "0:05.00");
    assert_eq!(failure.kind.in_words(), "Red flashes");
    assert_eq!(failure.balanced_transitions_in_words(), None);
    assert_eq!(
        itu().failures[0].balanced_transitions_in_words().as_deref(),
        Some("61% of the transitions of this failure are balanced")
    );
    assert_eq!(wcag().failures[0].balanced_transitions_in_words(), None);
    let model = |curve, peak_cd_m2| {
        PhotometricModel {
            curve,
            peak_cd_m2,
            stated_gamma: None,
        }
        .in_words()
    };
    assert_eq!(
        model(Curve::Srgb, 200),
        "the sRGB curve, white at 200 cd/m2"
    );
    assert_eq!(
        model(Curve::Bt1886, 200),
        "a BT.1886 display, white at 200 cd/m2"
    );
    assert_eq!(
        model(Curve::OfcomTable, 200),
        "Ofcom's voltage table, white at 200 cd/m2"
    );
    assert_eq!(
        model(Curve::Gamma22, 200),
        "a display with a gamma of 2.2, white at 200 cd/m2"
    );
    assert_eq!(
        model(Curve::Pq, 10_000),
        "the PQ curve at the luminance it codes, up to 10,000 cd/m2"
    );
    assert_eq!(
        model(Curve::Hlg, 1_000),
        "an HLG reference display with its peak at 1,000 cd/m2"
    );
    let millimetres = ViewingCondition::Stated {
        screen: "509x286mm".to_owned(),
        screen_diagonal_mm: None,
        screen_width_mm: 509.into(),
        screen_height_mm: 286.into(),
        distance: "711mm".to_owned(),
        viewing_distance_mm: 711.into(),
        farthest_viewing_distance_mm: None,
    };
    assert_eq!(
        millimetres.in_words(),
        "a screen of 509x286mm, seen from 711mm"
    );
    assert_eq!(millimetres.assumption_in_words(true), None);
    // A diagonal and a distance in another unit are followed by their millimetres, to a tenth.
    let diagonal = ViewingCondition::Stated {
        screen: "23in".to_owned(),
        screen_diagonal_mm: Number::new(584.2),
        screen_width_mm: Number::new(509.175).expect("a number"),
        screen_height_mm: Number::new(286.411).expect("a number"),
        distance: "71cm".to_owned(),
        viewing_distance_mm: 710.into(),
        farthest_viewing_distance_mm: None,
    };
    assert_eq!(
        diagonal.in_words(),
        "a screen of 23in diagonal (509.2×286.4 mm), seen from 71cm (710 mm)"
    );
    assert_eq!(
        diagonal.in_brief_words(false),
        "23in diagonal (509.2×286.4 mm), seen from 71cm (710 mm), as you stated"
    );
    assert_eq!(
        default_viewing_condition()
            .assumption_in_words(true)
            .as_deref(),
        Some(
            "the video fills a 1920 x 1080 CSS-pixel display; patterns are seen from 3 to 9 \
             picture heights"
        )
    );
    assert_eq!(
        default_viewing_condition()
            .assumption_in_words(false)
            .as_deref(),
        Some("the video fills a 1920 x 1080 CSS-pixel display")
    );
    assert!(
        html().contains("at least 7 transitions in one second (the limit is 6; more than 6 fails)")
    );
}

#[test]
fn says_first_that_only_a_time_range_was_checked() {
    let mut video = video();
    video.duration = None;
    let html = Report::new(
        "0.1.0",
        input(),
        video,
        default_viewing_condition(),
        vec![],
        vec![itu(), wcag(), nhk()],
    )
    .expect("the example report is consistent")
    .of_time_range(one_to_seven_seconds())
    .expect("every span is inside the range")
    .to_html(&stills())
    .expect("the stills match failures");

    let note = "Only part of the file was checked: from 0:01.00 to 0:07.00. seizurecheck read from \
                0:00.00, so that the flashes and patterns just before the range count. Each \
                verdict covers this time range only and says nothing about the rest of the file. \
                A check of the whole file can give another result in this time range.";
    let header = &html[..html.find("</header>").expect("a header")];
    assert!(header.contains(note), "{header}");
    assert!(html.contains("<dt>Time range checked</dt>"));
    assert!(html.contains("0:01.00 to 0:07.00, read from 1.066 s before it to 0 s after it"));
    assert!(html.contains(
        "measured in the time range and its margins; the length of the file was not \
             measured, because decoding stopped after the time range"
    ));
    // The timeline is drawn over the range: the ITU-R failure from 2.23 s starts a fifth of
    // the way along, at 1.23 s from the range's start of 1 s over its 6 s.
    assert!(
        html.contains("x=\"205.6\""),
        "the failure bar starts at 205.6"
    );
}

#[test]
fn says_under_the_heading_which_slots_of_the_frame_rate_hold_no_frame() {
    let mut video = video();
    video.empty_frame_slots = Some(nine_empty_slots());
    let entries = video.not_covered(false);
    let html = Report::new(
        "0.1.0",
        input(),
        video,
        default_viewing_condition(),
        entries,
        vec![itu(), wcag(), nhk()],
    )
    .expect("the example report is consistent")
    .to_html(&stills())
    .expect("the stills match failures");

    let note = "The frames sit on the grid of 25 frames per second, and 9 slots of that grid \
                hold no frame, the first at 0:00.36 and the last at 0:00.68. Each such slot lost \
                its frame, or shows the frame before it for longer. A file can lose a frame and \
                still decode without an error, and a lost frame can be one that flashes, so a \
                pass says nothing about these slots.";
    let header = &html[..html.find("</header>").expect("a header")];
    assert!(header.contains(note), "{header}");
    assert!(!self::html().contains("slots of that grid"));
}

#[test]
fn says_under_the_heading_which_pictures_were_dropped_inside_the_video() {
    let header_of = |codec: &str, dropped| {
        let mut video = video();
        codec.clone_into(&mut video.codec);
        video.dropped_pictures = dropped;
        let entries = video.not_covered(false);
        let html = Report::new(
            "0.1.0",
            input(),
            video,
            default_viewing_condition(),
            entries,
            vec![itu(), wcag(), nhk()],
        )
        .expect("the example report is consistent")
        .to_html(&stills())
        .expect("the stills match failures");
        html[..html.find("</header>").expect("a header")].to_owned()
    };
    assert!(!header_of("hevc", None).contains("FFmpeg dropped"));
    for (count, places, words) in [
        (
            1,
            1,
            "Left out: 1 picture that FFmpeg dropped at 0:00.36, where the video goes on with a new \
             sequence, as a file has where it joins two recordings. It predicts from a picture \
             before that place or still waited to be shown when it came. A player may show it, and \
             the verdicts say nothing about it.",
        ),
        (
            3,
            1,
            "Left out: 3 pictures that FFmpeg dropped at 0:00.36, where the video goes on with a \
             new sequence, as a file has where it joins two recordings. They predict from pictures \
             before that place or still waited to be shown when it came. A player may show them, \
             and the verdicts say nothing about them.",
        ),
        (
            1200,
            2,
            "pictures that FFmpeg dropped at 2 places where the video goes on with a new sequence, \
             the first at 0:00.36 and the last at 0:00.72, as a file has where it joins two \
             recordings. They predict from pictures before such a place or still waited to be shown \
             when it came.",
        ),
    ] {
        let header = header_of("hevc", Some(dropped_pictures(count, places)));
        assert!(header.contains(words), "{header}");
        assert!(!header.contains("marks as not to be shown"), "{header}");
    }
    let header = header_of("vvc", Some(dropped_pictures(3, 1)));
    let words = "still waited to be shown when it came. The number can include pictures that the \
                 stream marks as not to be shown, a mark seizurecheck does not read. A player may \
                 show them, and the verdicts say nothing about them.";
    assert!(header.contains(words), "{header}");
}

#[test]
fn says_under_the_heading_that_the_start_of_the_video_was_left_out() {
    let header_of = |certain, length| {
        let mut video = video();
        video.start_left_out = Some(StartLeftOut { certain, length });
        let entries = video.not_covered(false);
        let html = Report::new(
            "0.1.0",
            input(),
            video,
            default_viewing_condition(),
            entries,
            vec![itu(), wcag(), nhk()],
        )
        .expect("the example report is consistent")
        .to_html(&stills())
        .expect("the stills match failures");
        html[..html.find("</header>").expect("a header")].to_owned()
    };
    let rest = "of the video, which predicts from pictures the file does not hold, as in a \
                recording cut out of a longer stream. The verdicts say nothing about it. They \
                cover only frames after it, and the times count from the first of those.";
    let length = Time::new(11, NonZeroU64::new(25).expect("above 0"));
    let header = header_of(true, Some(length));
    assert!(
        header.contains(&format!("Left out: the first 0:00.44 {rest}")),
        "{header}"
    );
    let header = header_of(true, None);
    assert!(
        header.contains(&format!("Left out: the start {rest}")),
        "{header}"
    );
    let header = header_of(false, None);
    assert!(
        header.contains(
            "Left out: possibly pictures at the start of the video. seizurecheck cannot tell \
             whether FFmpeg left some out. It leaves out pictures that predict from pictures the \
             file does not hold, as in a recording cut out of a longer stream. The verdicts say \
             nothing about such pictures."
        ),
        "{header}"
    );
    assert!(!html().contains("Left out:"));
}

#[test]
fn says_under_the_heading_that_the_video_length_is_unverified_and_what_a_hole_leaves_out() {
    let header_of = |missing_at_the_end| {
        let mut video = video();
        video.unstated_length = Some(UnstatedLength { missing_at_the_end });
        let entries = video.not_covered(false);
        let html = Report::new(
            "0.1.0",
            input(),
            video,
            default_viewing_condition(),
            entries,
            vec![itu(), wcag(), nhk()],
        )
        .expect("the example report is consistent")
        .to_html(&stills())
        .expect("the stills match failures");
        html[..html.find("</header>").expect("a header")].to_owned()
    };

    let note =
        "seizurecheck has no verified total length or frame count for the selected video stream.";
    let header = header_of(None);
    assert!(
        header.contains(&format!(
            "{note} A file cut at a frame boundary can look complete. A pass says nothing about \
             frames after its end."
        )),
        "{header}"
    );
    let header = header_of(Some(1));
    assert!(
        header.contains(&format!(
            "{note} The order its frames are shown in skips one frame near its end, so the file \
             was cut. A pass says nothing about the missing frames or any after them."
        )),
        "{header}"
    );
    assert!(header_of(Some(2)).contains("skips 2 frames near its end"));
    assert!(!html().contains(note));
}

#[test]
fn a_report_of_the_whole_file_says_nothing_about_a_time_range() {
    assert!(!html().contains("Only part of the file was checked"));
    assert!(!html().contains("Time range checked"));
}

fn nhk_failing_html() -> String {
    Report::new(
        "0.1.0",
        input(),
        video(),
        default_viewing_condition(),
        Vec::new(),
        vec![nhk_failing()],
    )
    .expect("consistent")
    .to_html(&[])
    .expect("no stills")
}

#[test]
fn names_the_limit_each_failure_of_the_relaxed_tier_breaks() {
    let html = nhk_failing_html();

    assert!(html.contains(
        "Limit: the strength of the relaxed tier, a run of more than 40 cd/m2, or from a darker \
         state of 160 cd/m2 on, a run of more than 1/4 of the darker state"
    ));
    assert!(html.contains("Area with a stronger run: 100% of the frame"));
    assert!(html.contains("Limit: the flashes of the relaxed tier"));
    assert!(
        html.contains(
            "at least 11 transitions in one second (the limit is 10; more than 10 fails)"
        )
    );
    assert!(
        html.contains("Limit: the duration of the relaxed tier, flashing from 0:00.50 to 0:02.75")
    );
    assert!(html.contains("lasted 2.25 s (the limit is 2 s; more than 2 s fails)"));
}

/// The count above which the relaxed tier applies fails nothing on its own, so under the tier's
/// strength or duration limit the measurement names it as that count, as the summary does, and
/// not as a limit that fails.
#[test]
fn names_the_count_that_starts_the_relaxed_tier_in_a_measurement() {
    let html = nhk_failing_html();

    // The summary row of the first failure, its details, and the duration failure's details.
    assert_eq!(
        html.matches("at least 7 transitions in one second (more than 6)")
            .count(),
        3
    );
    assert!(
        !html.contains("at least 7 transitions in one second (the limit is 6; more than 6 fails)")
    );
}

#[test]
fn names_the_limit_on_scene_changes_and_the_largest_scene_change() {
    let html = nhk_failing_html();

    // The measurement gives the limit, and 80% of the frame is what makes a frame a scene
    // change, not a limit of the failure.
    assert!(!html.contains("Limit: scene changes"));
    assert!(
        html.contains("at least 4 scene changes in one second (the limit is 3; more than 3 fails)")
    );
    assert!(html.contains(
        "Largest scene change: 100% of the frame (80% or more makes a frame a scene change)"
    ));
}

#[test]
fn gives_no_limit_line_for_the_flash_limit_or_a_pattern_area() {
    for failure in itu().failures.iter().chain(&itu_pattern().failures) {
        assert_eq!(failure.limit_in_words(), None, "{:?}", failure.kind);
    }
    assert!(!html().contains("Limit: "));
}

#[test]
fn says_when_the_clause_of_a_failure_is_a_recommendation() {
    let mut recommended = iso();
    recommended.verdict = seizurecheck_report::Verdict::Fail;
    recommended.verdict_under_lenient_readings = seizurecheck_report::Verdict::Fail;
    recommended.failures = itu_pattern().failures;
    recommended.failures[0].clause = "5.3".to_owned();
    recommended.failures[0].recommendation = true;
    recommended.pattern_rule = true;
    let html = Report::new(
        "0.1.0",
        input(),
        video(),
        default_viewing_condition(),
        Vec::new(),
        vec![recommended],
    )
    .expect("consistent")
    .to_html(&[])
    .expect("no stills");

    assert!(html.contains(
        "The clause is a recommendation; seizurecheck reports a pattern over its limits as a failure."
    ));
    assert!(!self::html().contains("The clause is a recommendation"));
}

#[test]
fn shows_the_area_of_a_warning_against_its_limit_without_saying_what_fails() {
    let warning = &nhk().warnings[0];

    assert!(
        warning
            .in_words()
            .ends_with("Area: 100% of the frame (the area limit is 25%).")
    );
    assert!(html().contains("Area: 100% of the frame (the area limit is 25%)."));
    assert!(!warning.in_words().contains("fails"));
}

#[test]
fn shows_the_area_of_extended_flashing_as_the_area_near_the_limit() {
    let warning = &iso().warnings[0];

    assert!(
        warning
            .in_words()
            .ends_with("Area near the limit: 100% of the frame (the area limit is 25%)."),
        "{}",
        warning.in_words()
    );
    assert!(!warning.in_words().contains("fails"));
}

#[test]
fn a_possible_flash_on_a_moving_object_says_that_it_cannot_be_judged() {
    let mut warning = iso().warnings[0].clone();
    warning.kind = WarningKind::MovingFlash;

    let words = warning.in_words();

    assert!(
        words.starts_with("Possible flash on a moving object, "),
        "{words}"
    );
    assert!(words.contains("overlap too little for seizurecheck to judge which"));
    assert!(words.contains("A video without this warning can still hold such a flash."));
    assert!(
        words.ends_with("Lit area that comes and goes: 100% of the frame (the area limit is 25%)."),
        "{words}"
    );
    assert!(!words.contains("fails"));
    assert_eq!(
        warning.in_brief_words(),
        "warning: possible flash on a moving object, on 100% of the frame (limit 25%); \
         seizurecheck can't judge it, so it changes no verdict"
    );
}

#[test]
fn a_large_flash_within_the_area_limit_says_how_much_of_the_view_it_covers() {
    let mut warning = iso().warnings[0].clone();
    warning.kind = WarningKind::LargeInView;
    warning.area = Area::whole_frame(207_360, frame_pixels(), number(0.25), Comparison::MoreThan);
    warning.solid_angle = Some(SolidAngle {
        steradians: number(0.019_754),
        limit_steradians: number(0.006),
    });

    let words = warning.in_words();

    assert!(
        words.starts_with("Large flash within the area limit, "),
        "{words}"
    );
    assert!(words.contains("it covers 0.02 sr of the view"), "{words}");
    assert!(words.contains("doesn't change the verdict"), "{words}");
    assert!(
        words.ends_with("Area: 10% of the frame (the area limit is 25%)."),
        "{words}"
    );
    assert_eq!(
        warning.in_brief_words(),
        "warning: large flash within the area limit, on 10% of the frame (limit 25%), 0.02 sr of \
         the view (over 0.006); changes no verdict"
    );
}

#[test]
fn crossing_the_start_of_the_relaxed_tier_does_not_mean_a_failure() {
    let html = Report::new(
        "0.1.0",
        input(),
        video(),
        default_viewing_condition(),
        Vec::new(),
        vec![nhk()],
    )
    .expect("consistent")
    .to_html(&[])
    .expect("no stills");

    assert!(html.contains("Highest count: 8 transitions in one second"));
    assert!(html.contains("relaxed tier for luminance flashes above 6"));
    assert!(!html.contains("The rule set fails above its limit line"));
}

#[test]
fn draws_the_count_above_which_the_relaxed_tier_applies() {
    let html = html();

    // The count that fails comes first, so that "more than 6 fails" is not read as said of the
    // relaxed tier, which allows more.
    assert!(html.contains(
        "Limit for red flashes: 6, more than 6 fails; relaxed tier for luminance flashes above 6"
    ));
    assert!(html.contains("Limit for luminance flashes: 10; more than 10 fails"));
    assert!(html.contains("Limit for scene changes: 3; more than 3 fails"));
}

#[test]
fn a_summary_can_list_the_failures_of_a_rule_set_from_the_earliest_start() {
    let mut rule_set = support::itu();
    let [luminance, red] = <[_; 2]>::try_from(rule_set.failures.clone()).expect("two failures");
    let mut at_the_same_time_as_red = luminance.clone();
    at_the_same_time_as_red.start = time(5, 1);
    rule_set.failures = vec![red, luminance, at_the_same_time_as_red];

    let starts: Vec<(FailureKind, String)> = rule_set
        .failures_in_time_order()
        .into_iter()
        .map(|failure| (failure.kind, failure.start.in_words()))
        .collect();

    assert_eq!(
        starts,
        [
            (FailureKind::LuminanceFlash, "0:02.23".to_owned()),
            (FailureKind::RedFlash, "0:05.00".to_owned()),
            (FailureKind::LuminanceFlash, "0:05.00".to_owned()),
        ]
    );
}

/// The part of `html` from the heading of the flash map of `rule_set` to its timeline, if it has
/// one.
fn map_part<'html>(html: &'html str, rule_set: &str) -> Option<&'html str> {
    let start = html
        .find(&format!("id=\"rule-set-{rule_set}\""))
        .expect("the rule set's details");
    let part = &html[start..];
    let part = &part[..part.find("<h3>Timeline</h3>").expect("a timeline")];
    part.find("<h3>Flash map</h3>").map(|start| &part[start..])
}

#[test]
fn shows_where_the_picture_flashed_for_each_rule_set_that_counted_transitions() {
    let html = html();
    let wcag = map_part(&html, "wcag-2-2-sc-2-3-1").expect("a map");
    let itu = map_part(&html, "itu-r-bt1702-3").expect("a map");

    assert_eq!(map_part(&html, "nhk-jba-2020"), None);
    assert_eq!(html.matches("<h3>Flash map</h3>").count(), 2);
    // The first map of the page holds the frame and the other one repeats it.
    assert_eq!(wcag.matches("data:image/png;base64,").count(), 1);
    assert_eq!(itu.matches("data:image/png;base64,").count(), 0);
    assert_eq!(itu.matches("<use href=\"#map-frame\"/>").count(), 1);
    // One square for each of the 113 cells within 6 of the centre of the disc.
    let squares = |part: &str| {
        let start = part.find("map-squares\" d=\"").expect("the squares");
        let part = &part[start..];
        part[..part.find("/>").expect("a closed path")]
            .matches('M')
            .count()
    };
    assert_eq!([squares(wcag), squares(itu)], [113, 113]);
    for part in [wcag, itu] {
        assert!(part.contains("113 of 576 parts have some."), "{part}");
        assert!(part.contains("not where the video fails"), "{part}");
        assert!(part.contains("over the darkened frame at"), "{part}");
    }
    // 9 luminance transitions per pixel at most, and 8 with 7 red ones.
    assert!(wcag.contains("up to 1.8 transitions per pixel"), "{wcag}");
    assert!(wcag.contains("7.2 to 9</li>"), "{wcag}");
    assert!(itu.contains("up to 3 transitions per pixel"), "{itu}");
    assert!(itu.contains("12 to 15</li>"), "{itu}");
}

#[test]
fn a_flash_map_without_a_frame_lies_on_black() {
    let html = example().to_html(&[]).expect("a report");
    let map = map_part(&html, "wcag-2-2-sc-2-3-1").expect("a map");

    assert!(!map.contains("<image"), "{map}");
    assert!(!map.contains("<use"), "{map}");
    assert!(map.contains("<rect class=\"map-ground\""), "{map}");
    assert!(!map.contains("darkened frame"), "{map}");
}

/// The squares are white. The shade over the frame keeps them 7 to 1 or more against it, so 4.5
/// to 1 too, whatever the frame shows.
#[test]
fn the_squares_of_a_flash_map_stand_out_from_every_frame() {
    let html = html();
    let opacity: f64 = html
        .split(".map-shade { fill: #000000; fill-opacity: ")
        .nth(1)
        .and_then(|rest| rest.split(';').next())
        .and_then(|value| value.parse().ok())
        .expect("the opacity of the shade");
    assert!(html.contains(".map-squares { fill: #ffffff; }"));

    let brightest = 1.0 - opacity;
    let luminance = ((brightest + 0.055) / 1.055).powf(2.4);
    let contrast = 1.05 / (luminance + 0.05);
    assert!(contrast >= 7.0, "{contrast}");
}
