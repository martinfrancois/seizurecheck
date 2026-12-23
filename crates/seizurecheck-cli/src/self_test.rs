//! `--self-test`: whether this copy of seizurecheck gives the reference verdicts on this machine.
//!
//! The program holds a few short clips with a known verdict. Each is written to a temporary file
//! and checked by this same program in a second process, the way a user checks a file: the clip
//! goes through the decoder, the analysis, the report and the exit code. A verdict under one rule
//! set is one case. Why the clips are encoded files and not rendered here:
//! `docs/adr/0551-the-self-test-runs-the-program-on-encoded-reference-clips.md`.

mod clips;

use std::collections::BTreeMap;
use std::env;
use std::fmt::Write as _;
use std::fs;
use std::path::Path;
use std::process::{Command, Output, Stdio};

use serde_json::Value;

use crate::no_verdict::{EXIT_FAIL, EXIT_PASS, EXIT_REFUSED, EXIT_UNFINISHED};
use crate::progress::Progress;
use crate::terminal;

/// A clip with its reference verdicts.
struct Clip {
    /// `<set>-<test>` for a video of the Trace Center, `pattern-<id>` for a test of the pattern
    /// set. It names the clip's file too.
    name: &'static str,
    /// The encoded video.
    video: &'static [u8],
    /// The identifiers of the rule sets the clip passes.
    pass: &'static [&'static str],
    /// The identifiers of the rule sets the clip fails.
    fail: &'static [&'static str],
}

impl Clip {
    /// Each rule set the clip has a reference verdict for, with whether it passes.
    fn cases(&self) -> impl Iterator<Item = (&'static str, bool)> {
        let pass = self.pass.iter().map(|&rule_set| (rule_set, true));
        pass.chain(self.fail.iter().map(|&rule_set| (rule_set, false)))
    }
}

/// What the check of one clip gave.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Answer {
    /// Whether each rule set passes, by identifier.
    Verdicts(BTreeMap<String, bool>),
    /// The check ended without the verdicts it has to give: it refused the clip, or its output
    /// contradicts itself.
    Wrong(String),
    /// The clip could not be checked to the end, for example for want of memory.
    Unfinished(String),
}

/// What the self-test found.
#[derive(Debug, PartialEq, Eq)]
pub struct Outcome {
    /// The lines for standard output.
    pub text: String,
    /// 0 when every case gave the expected verdict, 1 when one did not, and 3 when a check could
    /// not finish and no other case went wrong.
    pub exit_code: u8,
}

/// Checks every clip, or says why the self-test can't run.
pub fn run(progress: &Progress) -> Result<Outcome, String> {
    let program = env::current_exe()
        .map_err(|error| format!("cannot find the program's own file: {error}"))?;
    let directory = tempfile::Builder::new()
        .prefix("seizurecheck-self-test-")
        .tempdir()
        .map_err(|error| {
            format!(
                "cannot create a directory for temporary files in {}: {error}",
                env::temp_dir().display()
            )
        })?;
    Ok(outcome_of(clips::CLIPS, |position, clip| {
        let percent = position * 100 / clips::CLIPS.len();
        progress.step(
            &format!("self-test, clip {} of {}", position + 1, clips::CLIPS.len()),
            u64::try_from(percent).unwrap_or(100),
        );
        let path = directory.path().join(format!("{}.mp4", clip.name));
        check(&program, clip, &path)
    }))
}

/// Writes the clip to `path` and checks it with the program at `program`.
fn check(program: &Path, clip: &Clip, path: &Path) -> Answer {
    if let Err(error) = fs::write(path, clip.video) {
        return Answer::Unfinished(format!("cannot write {}: {error}", path.display()));
    }
    let rule_sets: Vec<&str> = clip.cases().map(|(rule_set, _)| rule_set).collect();
    let output = Command::new(program)
        .args(["--rule-set", &rule_sets.join(","), "--json", "-", "--"])
        .arg(path)
        .stdin(Stdio::null())
        .output();
    // The directory goes at the end, so a clip that stays until then does no harm.
    let _ = fs::remove_file(path);
    match output {
        Ok(output) => answer(&output),
        Err(error) => Answer::Unfinished(format!("cannot start {}: {error}", program.display())),
    }
}

/// What a check that ended with `output` answers.
fn answer(output: &Output) -> Answer {
    let code = output.status.code();
    let code = match code.and_then(|code| u8::try_from(code).ok()) {
        Some(code @ (EXIT_PASS | EXIT_FAIL)) => code,
        Some(EXIT_REFUSED) => return Answer::Wrong(message(&output.stderr)),
        Some(EXIT_UNFINISHED) => return Answer::Unfinished(message(&output.stderr)),
        _ => {
            let end = format!("the check ended with {}. ", output.status);
            let reason = end + &message(&output.stderr);
            return Answer::Unfinished(reason.trim_end().to_owned());
        }
    };
    let Some(verdicts) = verdicts(&output.stdout) else {
        return Answer::Wrong("the check gave no readable report".to_owned());
    };
    let all_pass = verdicts.values().all(|&passes| passes);
    if all_pass == (code == EXIT_PASS) {
        Answer::Verdicts(verdicts)
    } else {
        Answer::Wrong(format!(
            "the exit code {code} contradicts the verdicts in the report"
        ))
    }
}

/// The verdict of each rule set in a JSON report, or `None` when it has none that can be read.
fn verdicts(report: &[u8]) -> Option<BTreeMap<String, bool>> {
    let report: Value = serde_json::from_slice(report).ok()?;
    let rule_sets = report.get("rule_sets")?.as_array()?;
    rule_sets
        .iter()
        .map(|rule_set| {
            let passes = match rule_set.get("verdict")?.as_str()? {
                "pass" => true,
                "fail" => false,
                _ => return None,
            };
            Some((rule_set.get("id")?.as_str()?.to_owned(), passes))
        })
        .collect()
}

/// A message on standard error, on one line.
fn message(standard_error: &[u8]) -> String {
    terminal::line(String::from_utf8_lossy(standard_error).trim()).into_owned()
}

/// Compares the answer `check` gives for each clip with the reference verdicts.
fn outcome_of(clips: &[Clip], mut check: impl FnMut(usize, &Clip) -> Answer) -> Outcome {
    let (mut cases, mut expected) = (0_usize, 0_usize);
    let (mut wrong, mut unfinished) = (false, false);
    let mut list = String::new();
    for (position, clip) in clips.iter().enumerate() {
        cases += clip.cases().count();
        match check(position, clip) {
            Answer::Verdicts(verdicts) => {
                for (rule_set, passes) in clip.cases() {
                    let verdict = verdicts.get(rule_set).copied();
                    if verdict == Some(passes) {
                        expected += 1;
                    } else {
                        wrong = true;
                        let _ = writeln!(
                            list,
                            "  {} under {rule_set}: expected {}, got {}",
                            clip.name,
                            word(Some(passes)),
                            word(verdict)
                        );
                    }
                }
            }
            Answer::Wrong(reason) => {
                wrong = true;
                let _ = writeln!(list, "  {}: no verdict. {reason}", clip.name);
            }
            Answer::Unfinished(reason) => {
                unfinished = true;
                let _ = writeln!(list, "  {}: not checked. {reason}", clip.name);
            }
        }
    }
    let mut text = format!("Self-test: {expected} of {cases} cases gave the expected verdict.\n");
    text.push_str(&list);
    let exit_code = if wrong {
        text.push_str(
            "This copy of seizurecheck does not give the reference verdicts on this machine, so do \
             not rely on its verdicts here. Please report it:\n",
        );
        text.push_str(concat!(env!("CARGO_PKG_REPOSITORY"), "/issues\n"));
        EXIT_FAIL
    } else if unfinished {
        text.push_str(
            "The self-test could not finish, so it does not show that this copy gives the \
             reference verdicts on this machine.\n",
        );
        EXIT_UNFINISHED
    } else {
        EXIT_PASS
    };
    Outcome { text, exit_code }
}

/// The word for a verdict.
fn word(verdict: Option<bool>) -> &'static str {
    match verdict {
        Some(true) => "pass",
        Some(false) => "fail",
        None => "no verdict",
    }
}

#[cfg(test)]
mod tests;
