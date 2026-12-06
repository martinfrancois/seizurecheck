//! The reader of Trace's definition format, on small files written by the tests.

use std::fs;
use std::path::{Path, PathBuf};

use seizurecheck_testgen::trace::format::{read_definition, read_pattern};
use seizurecheck_testgen::trace::{RuleSet, TraceMedia, TraceTest, Verdict};
use seizurecheck_testgen::{Rational, Samples};

/// A directory under the system's temporary directory, removed again when dropped.
struct Scratch(PathBuf);

impl Scratch {
    fn new(name: &str) -> Self {
        let path = std::env::temp_dir().join(format!(
            "seizurecheck-testgen-{name}-{}",
            std::process::id()
        ));
        if path.exists() {
            fs::remove_dir_all(&path).expect("an old scratch directory goes");
        }
        fs::create_dir_all(&path).expect("the scratch directory is created");
        Self(path)
    }

    fn write(&self, relative: &str, contents: &[u8]) {
        let path = self.0.join(relative);
        fs::create_dir_all(path.parent().expect("a parent")).expect("directories are created");
        fs::write(path, contents).expect("the file is written");
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// An RGBA PNG of 2 x 2 pixels with the given alpha values.
fn mask_png(alpha: [u8; 4]) -> Vec<u8> {
    let mut bytes = Vec::new();
    let mut encoder = png::Encoder::new(&mut bytes, 2, 2);
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);
    let mut writer = encoder.write_header().expect("a header");
    let data: Vec<u8> = alpha.iter().flat_map(|&a| [9, 8, 7, a]).collect();
    writer.write_image_data(&data).expect("pixels");
    writer.finish().expect("a PNG");
    bytes
}

const DEFINITION: &str = r#"{
    "framerate": 30,
    "colormodel": "sRGBA",
    "bgcolor": "(90,90,90,255)",
    "pattern": [
        {
            "spatial": "../../area_patterns/back.png",
            "temporal_color": "../../lum_flash_patterns/back.csv"
        },
        {
            "spatial": "../../area_patterns/front.png",
            "temporal_color": "../../lum_flash_patterns/front.csv"
        }
    ],
    "expected_result": {
        "trace24": "pass",
        "wcag2_2": "pass",
        "ofcom2017": "fail",
        "itu_r1702_4": "pass",
        "iso": "pass"
    }
}"#;

/// A media tree with one set, `broadcast_30fps_01`, holding one definition `t1` with two layers.
fn media_tree(name: &str, definition: &str) -> Scratch {
    let scratch = Scratch::new(name);
    scratch.write(
        "video_config.json",
        br#"{"codec": "FFV1", "video_extension": "avi", "padding": 1, "comment1": "x"}"#,
    );
    scratch.write(
        "video_creation/broadcast_30fps_01/broadcast_30fps_01.csv",
        b"filename,pass,dimension\nt1,FALSE,FAIL\n",
    );
    scratch.write(
        "video_creation/broadcast_30fps_01/t1.json",
        definition.as_bytes(),
    );
    // The back layer covers the top row; an anti-aliased alpha of 40 counts as covered.
    scratch.write("area_patterns/back.png", &mask_png([255, 40, 0, 0]));
    // The front layer covers the right column.
    scratch.write("area_patterns/front.png", &mask_png([0, 255, 0, 1]));
    scratch.write(
        "lum_flash_patterns/back.csv",
        b"sRGBA,r,g,b,a\n1,200,0,0,255\n2,1,1,1,255\n3,7,7,7,255\n",
    );
    // Trace adds a relative luminance column to some patterns. Alpha 0 leaves a layer undrawn.
    scratch.write(
        "lum_flash_patterns/front.csv",
        b"sRGBA,r,g,b,a,Y\n1,0,0,250,0,0.1\n2,0,250,0,255,0.2\n",
    );
    scratch
}

fn rgb(frame: &seizurecheck_testgen::Frame) -> Vec<u8> {
    let Samples::Eight(bytes) = &frame.samples else {
        panic!("8 bit");
    };
    bytes.clone()
}

#[test]
fn a_definition_renders_the_way_traces_generator_composites_it() {
    let tree = media_tree("composite", DEFINITION);
    let media = TraceMedia::open(&tree.0).expect("the tree loads");
    let test = media.test("broadcast_30fps_01", "t1").expect("exists");
    let definition = media.definition(test).expect("renders");

    assert_eq!((definition.width, definition.height), (2, 2));
    assert_eq!(definition.bit_depth, 8);
    assert_eq!(
        definition.frame_rate,
        Rational {
            numerator: 30,
            denominator: 1
        }
    );
    assert_eq!(definition.lead_in, 1);

    let frames: Vec<Vec<u8>> = definition
        .frames()
        .expect("valid")
        .map(|f| rgb(&f))
        .collect();
    let first = vec![200, 0, 0, 200, 0, 0, 90, 90, 90, 90, 90, 90];
    assert_eq!(
        frames,
        [
            first.clone(),
            first,
            vec![1, 1, 1, 0, 250, 0, 90, 90, 90, 0, 250, 0],
            vec![7, 7, 7, 7, 7, 7, 90, 90, 90, 90, 90, 90],
        ]
    );
}

#[test]
fn the_list_gives_the_verdict_and_the_definition_disagreeing_is_reported() {
    let tree = media_tree("verdict", DEFINITION);
    let media = TraceMedia::open(&tree.0).expect("the tree loads");
    let test = media.test("broadcast_30fps_01", "t1").expect("exists");

    assert_eq!(test.verdict(RuleSet::Ofcom), Some(Verdict::Fail));
    let contradicted: Vec<RuleSet> = media
        .contradictions()
        .into_iter()
        .map(|contradiction| contradiction.rule_set)
        .collect();
    assert_eq!(contradicted, [RuleSet::ItuR, RuleSet::Iso]);
}

#[test]
fn an_unknown_field_in_a_definition_is_rejected() {
    let changed = DEFINITION.replace("\"framerate\": 30,", "\"framerate\": 30, \"padding\": 4,");
    let error = read_definition(&changed).expect_err("an unknown field");

    assert!(error.to_string().contains("padding"), "{error}");
}

#[test]
fn an_unknown_column_in_a_pattern_is_rejected() {
    let error = read_pattern(b"sRGBA,r,g,b,a,z\n1,1,2,3,255,0\n").expect_err("an unknown column");

    assert!(error.to_string().contains('z'), "{error}");
}

#[test]
fn a_pattern_alpha_between_0_and_255_is_rejected() {
    let error = read_pattern(b"sRGBA,r,g,b,a\n1,1,2,3,128\n").expect_err("partial alpha");

    assert!(error.to_string().contains("128"), "{error}");
}

#[test]
fn a_pattern_gives_one_colour_or_nothing_per_frame() {
    let colours = read_pattern(b"sRGBA,r,g,b,a\n1,1,2,3,255\n2,4,5,6,0\n").expect("valid");

    assert_eq!(colours, [Some([1, 2, 3]), None]);
}

#[test]
fn a_background_that_is_not_opaque_is_rejected() {
    let tree = media_tree(
        "background",
        &DEFINITION.replace("(90,90,90,255)", "(90,90,90,128)"),
    );
    let media = TraceMedia::open(&tree.0).expect("the tree loads");
    let test = media.test("broadcast_30fps_01", "t1").expect("exists");

    let error = media
        .definition(test)
        .expect_err("a translucent background");
    assert!(error.to_string().contains("(90,90,90,128)"), "{error}");
}

#[test]
fn a_set_trace_has_not_published_before_is_rejected() {
    let tree = media_tree("unknown-set", DEFINITION);
    tree.write(
        "video_creation/broadcast_60fps_01/broadcast_60fps_01.csv",
        b"filename,pass,dimension\n",
    );

    let error = TraceMedia::open(&tree.0).expect_err("an unknown set");
    assert!(error.to_string().contains("broadcast_60fps_01"), "{error}");
}

#[test]
fn a_list_and_its_definitions_must_name_the_same_tests() {
    let tree = media_tree("orphan", DEFINITION);
    tree.write(
        "video_creation/broadcast_30fps_01/t2.json",
        DEFINITION.as_bytes(),
    );

    let error = TraceMedia::open(&tree.0).expect_err("a definition the list lacks");
    assert!(error.to_string().contains("t2"), "{error}");
}

#[test]
fn the_vendored_tree_holds_exactly_the_files_the_definitions_use() {
    let media = TraceMedia::vendored().expect("the vendored media load");
    let root = media.root();
    let mut referenced: Vec<PathBuf> = media
        .tests()
        .flat_map(TraceTest::layer_files)
        .map(|path| path.strip_prefix(root).expect("inside the tree").to_owned())
        .collect();
    referenced.sort();
    referenced.dedup();

    let mut present = Vec::new();
    for directory in [
        "area_patterns",
        "combo_flash_patterns",
        "lum_flash_patterns",
        "red_flash_patterns",
    ] {
        collect_files(root, &root.join(directory), &mut present);
    }
    present.sort();

    assert_eq!(present, referenced);
    assert!(root.join("LICENSE").is_file());
}

fn collect_files(root: &Path, directory: &Path, files: &mut Vec<PathBuf>) {
    for entry in fs::read_dir(directory).expect("readable") {
        let path = entry.expect("an entry").path();
        if path.is_dir() {
            collect_files(root, &path, files);
        } else {
            files.push(path.strip_prefix(root).expect("inside").to_owned());
        }
    }
}
