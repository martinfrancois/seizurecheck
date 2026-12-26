//! The list of what a pass does not cover: what [`Report::new`] refuses, the entry a time range
//! adds, and the identifiers on the page and in the schema.

#[expect(
    dead_code,
    reason = "the shared fixtures also serve tests in other files"
)]
mod support;

use seizurecheck_report::{
    NotCovered, NotCoveredId, Report, ReportError, Scan, StartLeftOut, UnstatedLength, Video,
};
use support::{
    default_viewing_condition, dropped_pictures, input, nhk, nine_empty_slots, not_covered,
    one_to_seven_seconds, time, video,
};

fn report(video: Video, entries: Vec<NotCovered>) -> Result<Report, ReportError> {
    Report::new(
        "0.1.0",
        input(),
        video,
        default_viewing_condition(),
        entries,
        vec![nhk()],
    )
}

fn entry(id: NotCoveredId) -> NotCovered {
    NotCovered::new(id, "words")
}

/// The identifier the report was refused for.
fn refused(result: Result<Report, ReportError>) -> NotCoveredId {
    match result {
        Err(ReportError::NotCovered { id, .. }) => id,
        other => panic!("not refused for its list: {other:?}"),
    }
}

/// A video with one of the fields that name a part left out, and the identifier of its entry.
fn videos_with_a_part_left_out() -> [(NotCoveredId, Video); 4] {
    let start = StartLeftOut {
        certain: false,
        length: None,
    };
    let unstated = UnstatedLength {
        missing_at_the_end: None,
    };
    [
        (
            NotCoveredId::StartLeftOut,
            Video {
                start_left_out: Some(start),
                ..video()
            },
        ),
        (
            NotCoveredId::DroppedPictures,
            Video {
                dropped_pictures: Some(dropped_pictures(3, 1)),
                ..video()
            },
        ),
        (
            NotCoveredId::EmptyFrameSlots,
            Video {
                empty_frame_slots: Some(nine_empty_slots()),
                ..video()
            },
        ),
        (
            NotCoveredId::UnstatedLength,
            Video {
                unstated_length: Some(unstated),
                ..video()
            },
        ),
    ]
}

#[test]
fn refuses_a_video_field_that_names_a_part_left_out_without_its_entry() {
    for (id, video) in videos_with_a_part_left_out() {
        assert_eq!(refused(report(video.clone(), not_covered())), id);
        let entries = video.not_covered(false);
        assert_eq!(
            entries.iter().map(NotCovered::id).collect::<Vec<_>>(),
            [id],
            "the video asks for its own entry alone"
        );
        report(video, entries).expect("the entry is there");
    }
}

#[test]
fn refuses_an_entry_for_a_part_the_video_does_not_leave_out() {
    for (id, _) in videos_with_a_part_left_out() {
        assert_eq!(refused(report(video(), vec![entry(id)])), id);
    }
}

#[test]
fn refuses_an_interlaced_video_whose_unmeasured_fields_have_no_entry() {
    let between = NotCoveredId::FlashesBetweenFields;
    for scan in [
        Scan::TopFieldFirst,
        Scan::BottomFieldFirst,
        Scan::Interlaced,
        Scan::Mixed,
    ] {
        let interlaced = Video { scan, ..video() };
        assert_eq!(refused(report(interlaced.clone(), not_covered())), between);
        report(interlaced, vec![entry(between)]).expect("the entry is there");
    }
    // A stream can say that it is interlaced while its first pictures are progressive.
    report(video(), vec![entry(between)]).expect("a progressive picture proves nothing");
}

#[test]
fn refuses_an_entry_twice_and_one_without_words() {
    let moving = NotCoveredId::MovingFlashes;
    assert_eq!(
        refused(report(video(), vec![entry(moving), entry(moving)])),
        moving
    );
    for wordless in [
        NotCovered::new(moving, " "),
        NotCovered::new(moving, "words").because(""),
    ] {
        assert_eq!(refused(report(video(), vec![wordless])), moving);
    }
}

#[test]
fn a_time_range_adds_the_rest_of_the_file() {
    let outside = NotCoveredId::OutsideTheTimeRange;
    let of_range = report(video(), not_covered())
        .and_then(|report| report.of_time_range(one_to_seven_seconds()))
        .expect("every span is inside the range");
    let last = of_range.not_covered().last().expect("an entry");
    assert_eq!(last.id(), outside);
    assert_eq!(
        last.text(),
        "the file outside the time range that was checked, 0:01.00 to 0:07.00"
    );

    let mut whole = one_to_seven_seconds();
    whole.from = time(0, 1);
    whole.ends_at_the_file_end = true;
    let of_the_whole_file = report(video(), not_covered())
        .and_then(|report| report.of_time_range(whole))
        .expect("every span is inside the range");
    assert_eq!(of_the_whole_file.not_covered(), not_covered());

    assert_eq!(refused(report(video(), vec![entry(outside)])), outside);
}

#[test]
fn a_reason_ends_the_text_and_stays_out_of_the_words_for_not_checked() {
    let between = NotCovered::new(NotCoveredId::FlashesBetweenFields, "flashes between fields")
        .because("The fields were not measured: no clock.");
    assert_eq!(
        between.text(),
        "flashes between fields. The fields were not measured: no clock."
    );
    let interlaced = Video {
        scan: Scan::TopFieldFirst,
        start_left_out: Some(StartLeftOut {
            certain: true,
            length: None,
        }),
        ..video()
    };
    let mut entries = not_covered();
    entries.push(between);
    entries.extend(interlaced.not_covered(false));
    let report = report(interlaced, entries).expect("consistent");
    // What was left out of the analysis is no kind of flashing.
    assert_eq!(
        report.not_checked(),
        [
            "some flashes on an object that moves across the picture",
            "flashes between fields"
        ]
    );
    let html = report.to_html(&[]).expect("no stills");
    assert!(html.contains("The fields were not measured: no clock."));
    assert!(html.contains("across the picture and flashes between fields yet"));
}

/// The known identifiers, as the report writes them.
fn known() -> Vec<&'static str> {
    NotCoveredId::ALL.iter().map(|id| id.as_str()).collect()
}

#[test]
fn the_page_explains_every_id_and_no_other() {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .join(seizurecheck_report::WHAT_A_PASS_DOES_NOT_COVER);
    let page = std::fs::read_to_string(path).expect("the page is readable");
    let (_, after) = page
        .split_once("\n## What the report says about your file\n")
        .expect("the page has the section");
    let section = after.split("\n## ").next().expect("the section");
    let explained: Vec<&str> = section
        .lines()
        .filter_map(|line| line.strip_prefix("- `")?.split('`').next())
        .collect();
    assert_eq!(explained, known());
}

#[test]
fn the_schema_names_every_id_and_allows_a_later_one() {
    let schema: serde_json::Value =
        serde_json::from_str(&seizurecheck_report::json_schema()).expect("the schema is JSON");
    let id = &schema["$defs"]["NotCoveredId"];
    assert_eq!(id["examples"], serde_json::json!(known()));
    assert_eq!(id["type"], "string");
    assert!(id.get("enum").is_none(), "{id}");
    let description = id["description"].as_str().expect("a description");
    assert!(
        description.contains("A person should look at a pass that holds an identifier the reader"),
        "{description}"
    );
}
