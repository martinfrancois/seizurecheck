//! `cargo xtask release-notes`, run through the built command.

use std::fs;
use std::path::Path;
use std::process::Command;

#[test]
fn release_notes_writes_the_ffmpeg_paragraph_of_the_pin() {
    // The release the pin names, read here without the code under test.
    let pin_file =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../crates/seizurecheck-decode/ffmpeg-pin.toml");
    let pin: toml::Table =
        toml::from_str(&fs::read_to_string(pin_file).expect("the pin file")).expect("TOML");
    let release = pin["release"].as_str().expect("a release");
    let out = std::env::temp_dir().join(format!(
        "seizurecheck-release-notes-command-{}.md",
        std::process::id()
    ));
    let status = Command::new(env!("CARGO_BIN_EXE_xtask"))
        .args(["release-notes"])
        .arg(&out)
        .status()
        .expect("the command runs");
    let text = fs::read_to_string(&out);
    let _ = fs::remove_file(&out);
    assert!(status.success(), "{status}");
    assert_eq!(
        text.expect("the command wrote the file"),
        format!(
            "This software uses code of [FFmpeg](https://ffmpeg.org) licensed under the \
             [LGPLv2.1](https://www.gnu.org/licenses/old-licenses/lgpl-2.1.html) and its source \
             can be downloaded from [the release page of the FFmpeg build]\
             (https://github.com/martinfrancois/ffmpeg-decode-static/releases/tag/{release}), with \
             the changes made to it. The `README.txt` of each archive says how to build \
             seizurecheck with a changed FFmpeg.\n"
        )
    );
}
