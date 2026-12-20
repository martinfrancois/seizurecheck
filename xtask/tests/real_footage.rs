//! An empty cache is an error in a complete check and a skip in a manual offline run.

use std::process::Command;

#[test]
fn only_a_run_that_allows_skips_accepts_an_empty_cache() {
    let cache = tempfile::tempdir().expect("an empty cache");
    let offline = || {
        let mut command = Command::new(env!("CARGO_BIN_EXE_xtask"));
        command
            .args(["real-footage", "--offline", "harmless"])
            .env("SEIZURECHECK_FOOTAGE", cache.path());
        command
    };
    let manual = offline().output().expect("the manual check runs");
    assert!(manual.status.success(), "{manual:?}");
    assert!(String::from_utf8_lossy(&manual.stdout).contains("skipped every clip"));
    let required = offline()
        .arg("--require-all")
        .output()
        .expect("the complete check runs");
    assert_eq!(required.status.code(), Some(1), "{required:?}");
    let message = String::from_utf8_lossy(&required.stderr);
    assert!(message.contains("manifest.json"), "{message}");
    assert!(
        message.contains(&cache.path().display().to_string()),
        "{message}"
    );
}
