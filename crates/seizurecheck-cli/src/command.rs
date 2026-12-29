//! One run of the command: read the arguments, have the library check the file, write the reports
//! and the summary, and give the exit code.
//!
//! No rule that decides whether a file gets a verdict is here:
//! `docs/adr/0582-one-library-function-checks-a-file.md`.
//!
//! Every output is built in memory or beside its destination first. The reports are placed only
//! once the whole file was analysed and every report was built, and a failure while writing removes
//! what this run wrote, so a run without a verdict leaves no report behind.

use std::ffi::OsString;
use std::fs::File;
use std::io::{self, BufWriter, IsTerminal as _, Seek as _, Write as _};
use std::path::{Path, PathBuf};
use std::thread;

use seizurecheck::{
    CheckOptions, Checked, EXIT_PASS, EXIT_UNFINISHED, NoVerdict, Progress as _, terminal,
};
use seizurecheck_core::analysis::SharedPatternScans;
use tempfile::NamedTempFile;

use crate::arguments::{self, Check, Destination, Html, Request};
use crate::progress::ProgressLine;
use crate::self_test;
use crate::summary::{self, FullReport};
use crate::summary_file;

/// Runs the command with the arguments that follow the program name and gives the exit code.
pub fn main(arguments: &[OsString]) -> u8 {
    match arguments::parse(arguments) {
        Request::Help => print(&arguments::help(&seizurecheck_decode::ffmpeg_version())),
        Request::Version => print(&format!(
            "{} {}\n",
            env!("CARGO_BIN_NAME"),
            env!("CARGO_PKG_VERSION")
        )),
        Request::SelfTest => self_test(),
        Request::Refused(message) => {
            let _ = io::stderr().write_all(message.as_bytes());
            EXIT_UNFINISHED
        }
        Request::Check(check) => match self::check(&check) {
            Ok(code) => code,
            Err(no_verdict) => {
                let _ = writeln!(io::stderr(), "seizurecheck: {no_verdict}");
                no_verdict.exit_code()
            }
        },
    }
}

/// Runs the self-test, prints what it found and gives its exit code.
fn self_test() -> u8 {
    let outcome = ProgressLine::during(|progress| {
        let outcome = self_test::run(progress);
        progress.clear();
        outcome
    });
    match outcome {
        Ok(outcome) => match print(&outcome.text) {
            EXIT_PASS => outcome.exit_code,
            unfinished => unfinished,
        },
        Err(reason) => {
            let _ = writeln!(
                io::stderr(),
                "seizurecheck: the self-test could not run: {}.",
                terminal::line(&reason)
            );
            EXIT_UNFINISHED
        }
    }
}

/// Writes `text` to `out`, standard output, all of it unless the reader stops early. A reader
/// that has gone, as `head` has once it printed its lines, took all it wanted, so that is no
/// failure. Windows reports it as the same kind of error. Why:
/// `docs/adr/0520-a-reader-that-stops-early-changes-nothing-about-the-run.md`.
fn write_out(out: &mut impl io::Write, text: &str) -> io::Result<()> {
    match out.write_all(text.as_bytes()).and_then(|()| out.flush()) {
        Err(error) if error.kind() == io::ErrorKind::BrokenPipe => Ok(()),
        written => written,
    }
}

/// Prints help, the version or the result of the self-test: exit code 0 once all of it is out or
/// its reader has gone, else 3.
fn print(text: &str) -> u8 {
    match write_out(&mut io::stdout().lock(), text) {
        Ok(()) => EXIT_PASS,
        Err(error) => {
            let _ = writeln!(
                io::stderr(),
                "seizurecheck: cannot write to standard output: {error}"
            );
            EXIT_UNFINISHED
        }
    }
}

/// Checks the file and gives exit code 0 or 1, or why there is no verdict.
fn check(check: &Check) -> Result<u8, NoVerdict> {
    ProgressLine::during(|progress| check_with_progress(check, progress))
}

/// What the library is told about the check. With it goes the function that tells the allocator of the
/// Linux programs when freed memory may wait.
fn options(check: &Check) -> CheckOptions {
    let mut options = CheckOptions::default();
    options.rule_sets = check.rule_sets.iter().map(|rule_set| rule_set.id).collect();
    options.viewing_condition = check.viewing_condition;
    options.time_range = check.time_range;
    options.threads = check.threads;
    options.memory = check.memory;
    options.pictures = writes_html(check);
    options.picture_cache_dir = check
        .html
        .path()
        .map(|html| directory_of(html).to_path_buf())
        .or_else(|| writes_automatic_html(check).then(|| PathBuf::from(".")));
    // The maps go into the reports alone, so a run that writes none spares their work.
    options.flash_maps = writes_html(check) || check.json.is_some();
    options.names = arguments::NAMES;
    #[cfg(target_env = "musl")]
    {
        options.give_back_at_once = Some(crate::allocator::give_back_at_once);
    }
    options
}

fn check_with_progress(check: &Check, progress: &ProgressLine) -> Result<u8, NoVerdict> {
    refuse_clashing_report_paths(check)?;
    refuse_unwritable_report_paths(check)?;
    let options = options(check);
    let built = seizurecheck::check_with(&check.file, &options, progress, |checked| {
        build_reports(check, checked, progress)
    })??;
    if built.html_without_stills {
        progress.warn(&format!(
            "{}: the HTML report has no still frames, as neither its disk nor the memory has room \
             for them.",
            check.file.display()
        ));
    }
    if !built.files.is_empty() || built.automatic.is_some() {
        progress.step("placing reports", 98);
    }
    let exit_code = built.checked.exit_code();
    let scans = built.checked.shared_pattern_scans();
    let from_memory = built.checked.frames_read_from_memory();
    let mut json = built.standard_output;
    let removed = write_everything(
        built.files,
        built.automatic,
        |automatic| {
            if io::stdout().is_terminal() {
                progress.clear();
            } else {
                progress.step("writing standard output", 99);
            }
            json.take().unwrap_or_else(|| {
                let full_report = match (&check.html, automatic) {
                    (Html::At(html), _) => FullReport::At(html.display().to_string()),
                    (Html::Automatic, Some(report)) => report,
                    // A summary always has an automatic report to name unless --no-html is given.
                    (Html::Off, _) | (Html::Automatic, None) => FullReport::Off,
                };
                summary::text(&built.checked, &full_report)
            })
        },
        || summary::report_line(&built.checked, &FullReport::Removed),
        check.colour,
    )?;
    if let Some(report) = removed {
        progress.warn(&format!(
            "{}: the HTML report was removed again, as its disk has no room for it and the summary.",
            report.display()
        ));
    }
    progress.step("complete", 100);
    if check.count_shared_pattern_scans {
        progress.clear();
        // The release check reads this line: xtask/src/footage.rs.
        let _ = writeln!(io::stderr(), "{}", counted(scans));
    }
    if check.count_frames_read_from_memory {
        progress.clear();
        // The check on many threads reads this line: tests/cli.rs.
        let _ = writeln!(io::stderr(), "frames read from memory: {from_memory}");
    }
    Ok(exit_code)
}

/// The line that `--count-shared-pattern-scans` adds to standard error.
fn counted(scans: SharedPatternScans) -> String {
    let SharedPatternScans {
        part_of_the_lines_first,
        unchanged_lines_known,
        unchanged_lines_left_out,
        lines_compared,
    } = scans;
    format!(
        "shared pattern scan: part of the lines first {part_of_the_lines_first}, \
         unchanged lines known {unchanged_lines_known}, left out {unchanged_lines_left_out}, \
         lines of two rule sets compared {lines_compared}"
    )
}

/// Whether the run writes the HTML report without being asked. It comes with the summary, whose
/// last line says where it is. A run whose standard output is the JSON report writes no file it
/// was not asked for.
fn writes_automatic_html(check: &Check) -> bool {
    check.html == Html::Automatic && check.json != Some(Destination::StandardOutput)
}

/// Whether the run writes an HTML report.
fn writes_html(check: &Check) -> bool {
    check.html.path().is_some() || writes_automatic_html(check)
}

/// The results with every report built, in files beside their destinations.
struct Built<'a> {
    checked: Checked,
    /// The reports asked for, by their paths.
    files: Vec<(PathBuf, OutputContent)>,
    automatic: Option<Automatic<'a>>,
    /// Whether the HTML report lacks the still frames it should have.
    html_without_stills: bool,
    /// The JSON report, when it goes to standard output in place of the summary.
    standard_output: Option<String>,
}

/// Builds the reports `check` asks for, the JSON report and the HTML report at the same time.
fn build_reports<'a>(
    check: &'a Check,
    checked: Checked,
    progress: &ProgressLine,
) -> Result<Built<'a>, NoVerdict> {
    let build_json = || {
        check.json.as_ref().map(|destination| {
            let text = checked.report.to_json();
            match destination {
                Destination::StandardOutput => JsonPrepared::Stdout(text),
                Destination::File(path) => {
                    JsonPrepared::File(path.clone(), written_beside(path, &text))
                }
            }
        })
    };
    let mut files = Vec::new();
    let mut automatic = None;
    let mut html_without_stills = false;
    let json = if writes_html(check) {
        progress.step("rendering and writing reports", 96);
        let (mut json, html) = thread::scope(|scope| {
            let json = check.json.is_some().then(|| scope.spawn(build_json));
            let html = build_html(check, &checked);
            let json = json.and_then(|json| {
                json.join()
                    .unwrap_or_else(|panic| std::panic::resume_unwind(panic))
            });
            (json, html)
        });
        let mut html = html?;
        html_without_stills = html.is_complete() && checked.lacks_pictures();
        if is_unwritten(json.as_ref()) {
            // Neither the pictures nor a report nobody asked for may take the room of this one.
            let unasked = matches!(html, BuiltHtml::Automatic(_));
            if unasked {
                let _ = checked.take_pictures_off_the_disk();
            } else {
                checked.give_up_pictures();
            }
            json = build_json();
            if unasked && is_unwritten(json.as_ref()) {
                drop(html);
                json = build_json();
                html = build_html(check, &checked)?;
                html_without_stills = html.is_complete() && checked.lacks_pictures();
            }
        }
        checked.give_up_pictures();
        match html {
            BuiltHtml::At(path, prepared) => {
                files.push((path.clone(), OutputContent::Prepared(prepared)));
            }
            BuiltHtml::Automatic(report) => automatic = Some(report),
        }
        json
    } else {
        progress.step("preparing output and verifying input", 96);
        build_json()
    };
    let mut standard_output = None;
    match json {
        Some(JsonPrepared::Stdout(text)) => standard_output = Some(text),
        Some(JsonPrepared::File(path, prepared)) => {
            files.insert(0, (path, OutputContent::Prepared(prepared)));
        }
        None => {}
    }
    Ok(Built {
        checked,
        files,
        automatic,
        html_without_stills,
        standard_output,
    })
}

/// Whether the JSON report was to go to a file and could not be written.
fn is_unwritten(json: Option<&JsonPrepared>) -> bool {
    matches!(json, Some(JsonPrepared::File(_, Err(_))))
}

/// An HTML report on its way to its path.
enum BuiltHtml<'a> {
    /// The report at the path `--html` gives.
    At(&'a PathBuf, Result<NamedTempFile, NoVerdict>),
    /// The report the run writes without being asked.
    Automatic(Automatic<'a>),
}

impl BuiltHtml<'_> {
    /// Whether the report is written in full to a file beside one of its paths.
    fn is_complete(&self) -> bool {
        match self {
            Self::At(_, prepared) => prepared.is_ok(),
            Self::Automatic(report) => [&report.in_working_directory, &report.in_temporary]
                .into_iter()
                .any(|prepared| matches!(prepared, Some(Ok(_)))),
        }
    }
}

fn build_html<'a>(check: &'a Check, checked: &Checked) -> Result<BuiltHtml<'a>, NoVerdict> {
    if let Some(path) = check.html.path() {
        names_a_file(path)?;
        let written = html_beside_the_first(checked, &[(path.clone(), false)])?
            .pop()
            .expect("one place gives one result")
            .map_err(|error| cannot_write(path, &error));
        return Ok(BuiltHtml::At(path, written));
    }
    let name = automatic_name(&check.file);
    let clashes = same_file(&name, &check.file)
        || matches!(&check.json, Some(Destination::File(json)) if same_file(&name, json));
    // The temporary directory is often shared, and the report shows stills of the video, so
    // there it is readable by its owner alone.
    let mut places = vec![(std::env::temp_dir().join(&name), true)];
    if !clashes {
        places.insert(0, (name.clone(), false));
    }
    let mut results = html_beside_the_first(checked, &places)?.into_iter();
    let in_working_directory = if clashes { None } else { results.next() };
    let in_temporary = results.next();
    Ok(BuiltHtml::Automatic(Automatic {
        name,
        in_working_directory,
        in_temporary,
        input: &check.file,
    }))
}

/// Writes the HTML report to a side file of the first of `places` that takes it, readable by its
/// user alone where the place is private. Gives the result of each place it tried.
///
/// Only when no place took the report with its pictures, and these are still on the disk, are they
/// given up and the places tried again
/// (`docs/adr/0605-the-pictures-of-the-report-leave-a-full-disk.md`).
fn html_beside_the_first(
    checked: &Checked,
    places: &[(PathBuf, bool)],
) -> Result<Vec<io::Result<NamedTempFile>>, NoVerdict> {
    let try_all = || {
        let mut results = Vec::with_capacity(places.len());
        for (path, private) in places {
            let result = html_beside(checked, path, *private)?;
            let took_it = result.is_ok();
            results.push(result);
            if took_it {
                break;
            }
        }
        Ok(results)
    };
    let results = try_all()?;
    let room_would_help = results.iter().all(|result| result.as_ref().is_err())
        && results
            .iter()
            .any(|result| matches!(result, Err(error) if !takes_no_file(error)));
    if room_would_help && checked.take_pictures_off_the_disk() {
        return try_all();
    }
    Ok(results)
}

/// Writes the HTML report to a side file of `path`. When that fails with the pictures of the
/// report on the disk and the memory has room for them, it tries again without them there.
fn html_beside(
    checked: &Checked,
    path: &Path,
    private: bool,
) -> Result<io::Result<NamedTempFile>, NoVerdict> {
    let write = || {
        let writer = checked
            .html()
            .map_err(|error| NoVerdict::run(format!("the HTML report can't be built: {error}")))?;
        Ok(side_file_stream(path, private, &*writer))
    };
    match write()? {
        Err(error) if !takes_no_file(&error) && checked.move_pictures_into_memory() => write(),
        written => Ok(written),
    }
}

/// Whether the error says that a directory takes no file at all, however much room its disk has.
fn takes_no_file(error: &io::Error) -> bool {
    matches!(
        error.kind(),
        io::ErrorKind::NotFound
            | io::ErrorKind::NotADirectory
            | io::ErrorKind::PermissionDenied
            | io::ErrorKind::ReadOnlyFilesystem
    )
}

/// The name of the automatic HTML report of `file`: its own name with `.seizurecheck.html` added,
/// so the reports of several videos in one directory do not replace each other.
fn automatic_name(file: &Path) -> PathBuf {
    let mut name = file.file_name().unwrap_or(file.as_os_str()).to_os_string();
    name.push(".seizurecheck.html");
    PathBuf::from(name)
}

/// What a report file holds before it is persisted into place.
enum OutputContent {
    #[cfg(all(test, unix))]
    Text(String),
    Prepared(Result<NamedTempFile, NoVerdict>),
}

/// The JSON report: for standard output, or in the side file of its path.
enum JsonPrepared {
    Stdout(String),
    File(PathBuf, Result<NamedTempFile, NoVerdict>),
}

/// The HTML report a run writes without being asked.
struct Automatic<'a> {
    /// The report's file name, placed in the working directory or the one for temporary files.
    name: PathBuf,
    /// The complete report beside its place in the working directory, or why it isn't there. `None`
    /// when another file has that place.
    in_working_directory: Option<io::Result<NamedTempFile>>,
    /// The same in the directory for temporary files, when the working directory took none.
    in_temporary: Option<io::Result<NamedTempFile>>,
    /// The file checked, which the report must never replace.
    input: &'a Path,
}

/// A report written over the input file, or both reports into one file, would destroy what the
/// user has, so the run refuses it before it reads anything.
fn refuse_clashing_report_paths(check: &Check) -> Result<(), NoVerdict> {
    let json = match &check.json {
        Some(Destination::File(path)) => Some(path),
        _ => None,
    };
    for report in json.into_iter().chain(check.html.path()) {
        if same_file(report, &check.file) {
            return Err(NoVerdict::run(format!(
                "{}: a report would be written over the file to check",
                report.display()
            )));
        }
    }
    if let (Some(json), Some(html)) = (json, check.html.path())
        && (json == html || same_file(json, html))
    {
        return Err(reports_in_one_file(html));
    }
    Ok(())
}

fn reports_in_one_file(path: &Path) -> NoVerdict {
    NoVerdict::run(format!(
        "{}: the JSON and the HTML report would be written to one file",
        path.display()
    ))
}

/// A report path whose directory takes no file ends the run before the file to check is read,
/// so an hour of analysis is not thrown away for a path that was wrong from the start. The
/// probe creates the side file the final write makes, in the report's directory, and drops it,
/// which removes it. The report the run writes without being asked is not probed: it falls
/// back to the directory for temporary files already
/// (`docs/adr/0356-a-run-writes-the-html-report-without-being-asked.md`).
/// `docs/adr/0413-a-report-path-is-checked-before-the-file-is-read.md` records why the probe
/// makes a side file and not the report itself.
fn refuse_unwritable_report_paths(check: &Check) -> Result<(), NoVerdict> {
    let json = match &check.json {
        Some(Destination::File(path)) => Some(("--json", path)),
        _ => None,
    };
    for (option, report) in json
        .into_iter()
        .chain(check.html.path().map(|path| ("--html", path)))
    {
        if report.file_name().is_none() {
            return Err(NoVerdict::before_checking(format!(
                "{option} {}: the path names no file for a report",
                report.display()
            )));
        }
        // Dropping the side file removes it, as an unplaced side file is removed.
        let probe = side_file(report, "", false).map_err(|error| {
            NoVerdict::before_checking(format!(
                "{option} {}: {}",
                report.display(),
                report_reason(report, &error)
            ))
        })?;
        drop(probe);
    }
    Ok(())
}

/// Why a file beside `path` could not be created or moved to `path`, in words that name the
/// report's directory and not the side file the write made: `tempfile` puts that file's path in
/// its error, and the user never asked for it.
fn report_reason(path: &Path, error: &io::Error) -> String {
    let directory = directory_of(path);
    match error.kind() {
        // Windows says a path under a regular file does not exist, where Unix says it is not a
        // directory. The regular file is named in both, so the words are the same.
        io::ErrorKind::NotFound if matches!(directory.metadata(), Ok(entry) if !entry.is_dir()) => {
            format!(
                "cannot create a file in {}: not a directory",
                directory.display()
            )
        }
        io::ErrorKind::NotFound => {
            format!("the directory {} does not exist", directory.display())
        }
        io::ErrorKind::PermissionDenied => {
            format!(
                "cannot create a file in {}: permission denied",
                directory.display()
            )
        }
        io::ErrorKind::NotADirectory => {
            format!(
                "cannot create a file in {}: not a directory",
                directory.display()
            )
        }
        _ => format!(
            "cannot save the report in {}: {}",
            directory.display(),
            error_words(error)
        ),
    }
}

/// The words of `error` without the path `tempfile` adds for the side file it tried to make.
fn error_words(error: &io::Error) -> String {
    error
        .to_string()
        .split(" at path \"")
        .next()
        .unwrap_or_default()
        .to_owned()
}

fn same_file(one: &Path, other: &Path) -> bool {
    match (resolved(one), resolved(other)) {
        (Some(one), Some(other)) => one == other,
        _ => false,
    }
}

/// The canonical form of `path`, or for a file that does not exist yet, of its directory with
/// its name. `None` when neither exists.
fn resolved(path: &Path) -> Option<PathBuf> {
    if let Ok(canonical) = path.canonicalize() {
        return Some(canonical);
    }
    Some(
        directory_of(path)
            .canonicalize()
            .ok()?
            .join(path.file_name()?),
    )
}

/// The directory `path` names its file in: the current one for a bare name.
fn directory_of(path: &Path) -> &Path {
    match path.parent() {
        Some(parent) if !parent.as_os_str().is_empty() => parent,
        _ => Path::new("."),
    }
}

/// Where the automatic HTML report went, or why it went nowhere.
type AutomaticPlaced = Result<PathBuf, String>;

/// Writes the report files, then the automatic HTML report, then what `standard_output` makes of
/// where that report went, the summary or the JSON report, to standard output. Each file is
/// written beside its destination first and moved into place once every file asked for is
/// complete. When any of it fails, the files this run wrote are removed, so a run without a
/// verdict leaves no report. The automatic report was not asked for, so a directory that takes no
/// file costs the run its report but never its verdict
/// (`docs/adr/0356-a-run-writes-the-html-report-without-being-asked.md`). When it took the room the
/// summary needs, it is removed and the rest of the summary says so. When what was already written
/// tells of the report, `report_removed` gives the line that follows the summary, and the path of
/// the removed report is returned
/// (`docs/adr/0606-the-report-nobody-asked-for-leaves-the-summary-its-room.md`).
fn write_everything(
    files: Vec<(PathBuf, OutputContent)>,
    mut automatic: Option<Automatic<'_>>,
    mut standard_output: impl FnMut(Option<FullReport>) -> String,
    report_removed: impl FnOnce() -> String,
    colour: anstream::ColorChoice,
) -> Result<Option<PathBuf>, NoVerdict> {
    let mut placed: Vec<(PathBuf, File)> = Vec::new();
    let result = (|| {
        // A side file that is not moved into place is removed when it is dropped.
        let mut beside: Vec<(PathBuf, NamedTempFile)> = Vec::with_capacity(files.len());
        for (path, content) in files {
            let file = match content {
                #[cfg(all(test, unix))]
                OutputContent::Text(text) => written_beside(&path, &text)?,
                OutputContent::Prepared(prepared) => prepared?,
            };
            beside.push((path, file));
        }
        for (path, file) in beside {
            if names_a_placed_report(&path, &placed).map_err(|error| cannot_write(&path, &error))? {
                return Err(reports_in_one_file(&path));
            }
            let report = persist(file, &path).map_err(|error| cannot_write(&path, &error.error))?;
            placed.push((path, report));
        }
        let automatic = automatic
            .as_mut()
            .map(|automatic| place_automatic(automatic, &mut placed));
        let may_make_room = matches!(automatic, Some(Ok(_)));
        let text = standard_output(automatic.map(|placed| match placed {
            Ok(path) => FullReport::At(path.display().to_string()),
            Err(reason) => FullReport::NotWritten(reason),
        }));
        // anstream keeps the summary's styles for a terminal that shows them, with NO_COLOR
        // unset, and strips them otherwise; on Windows it turns the console's colours on. auto
        // colours a terminal only, so CLICOLOR_FORCE colours no pipe.
        let stdout = io::stdout().lock();
        let colour = if colour == anstream::ColorChoice::Auto && !stdout.is_terminal() {
            anstream::ColorChoice::Never
        } else {
            colour
        };
        let unwritten =
            |error: io::Error| NoVerdict::run(format!("cannot write to standard output: {error}"));
        if may_make_room && let Some(mut file) = summary_file::on_standard_output() {
            let first = shown(&text, colour);
            let written = summary_file::write_what_fits(&mut file, &first).map_err(unwritten)?;
            if written == first.len() {
                return Ok(None);
            }
            let (path, report) = placed.pop().expect("the automatic report is placed last");
            // An open file keeps its room when its name is removed.
            drop(report);
            match std::fs::remove_file(&path) {
                Err(error) if error.kind() != io::ErrorKind::NotFound => {
                    return Err(NoVerdict::leaving_a_report(format!(
                        "cannot write to standard output: its disk is full, and the report {} \
                         can't be removed to make room: {error}",
                        path.display()
                    )));
                }
                _ => {}
            }
            let without_it = shown(&standard_output(Some(FullReport::Removed)), colour);
            // What is out stays, as other programs may write to the file too.
            if let Some(rest) = without_it.strip_prefix(&first[..written]) {
                file.write_all(rest).map_err(unwritten)?;
                return Ok(None);
            }
            let mut rest = first[written..].to_vec();
            rest.extend(shown(&report_removed(), colour));
            file.write_all(&rest).map_err(unwritten)?;
            return Ok(Some(path));
        }
        let mut out = anstream::AutoStream::new(stdout, colour);
        write_out(&mut out, &text).map_err(unwritten)?;
        Ok(None)
    })();
    if result.is_err() {
        for (path, _) in placed {
            let _ = std::fs::remove_file(path);
        }
    }
    result
}

/// The bytes standard output gets for `text`, whose styles `colour` keeps or strips.
fn shown(text: &str, colour: anstream::ColorChoice) -> Vec<u8> {
    let mut out = anstream::AutoStream::new(Vec::with_capacity(text.len()), colour);
    out.write_all(text.as_bytes())
        .expect("a vector takes every byte");
    out.into_inner()
}

/// Places the automatic report in the working directory, or in the directory for temporary files
/// when the working directory takes no file, and adds it to `placed`. Gives where it went, or why
/// neither directory took it. A directory whose entry of that name is the file checked or a report
/// this run placed is passed over, so the report never replaces either.
fn place_automatic(
    automatic: &mut Automatic<'_>,
    placed: &mut Vec<(PathBuf, File)>,
) -> AutomaticPlaced {
    let mut reasons = Vec::new();
    let mut copy: Option<NamedTempFile> = None;
    let candidates = [
        (
            automatic.name.clone(),
            automatic.in_working_directory.take(),
        ),
        (
            std::env::temp_dir().join(&automatic.name),
            automatic.in_temporary.take(),
        ),
    ];
    for (path, prepared) in candidates {
        match place_one(&path, prepared, &mut copy, automatic.input, placed) {
            Ok(report) => {
                placed.push((path.clone(), report));
                return Ok(path);
            }
            Err(reason) => reasons.push(reason),
        }
    }
    Err(reasons.join("; "))
}

/// Moves the automatic report to `path`, or says why it can't. A report that another directory did
/// not take is left in `copy` for the next one.
fn place_one(
    path: &Path,
    prepared: Option<io::Result<NamedTempFile>>,
    copy: &mut Option<NamedTempFile>,
    input: &Path,
    placed: &[(PathBuf, File)],
) -> Result<File, String> {
    let taken = || {
        format!(
            "{}: names the file checked or another report",
            path.display()
        )
    };
    if same_file(path, input)
        || names_a_placed_report(path, placed).map_err(|error| reason(path, &error))?
    {
        if let Some(Ok(file)) = prepared {
            *copy = Some(file);
        }
        return Err(taken());
    }
    let file = match (prepared, copy.as_mut()) {
        (Some(prepared), _) => prepared,
        (None, Some(report)) => side_file_stream(path, true, |writer| {
            report.as_file_mut().seek(io::SeekFrom::Start(0))?;
            io::copy(report.as_file_mut(), writer)?;
            Ok(())
        }),
        (None, None) => return Err(taken()),
    };
    match persist(file.map_err(|error| reason(path, &error))?, path) {
        Ok(persisted) => Ok(persisted),
        Err(persist_err) => {
            let msg = reason(path, &persist_err.error);
            if copy.is_none() {
                *copy = Some(persist_err.file);
            }
            Err(msg)
        }
    }
}

fn reason(path: &Path, error: &io::Error) -> String {
    format!("{}: {}", path.display(), report_reason(path, error))
}

/// Whether `path` names a report this run already placed, as two paths that differ only in case
/// do on a file system that ignores case. Before the first report is in place neither path names
/// a file, so the check before reading cannot see it
/// (`docs/adr/0336-the-report-is-written-to-a-new-temporary-file-beside-its-destination.md`).
/// A link at `path` is not followed, since the rename replaces the link itself. An error other
/// than a missing `path` is returned, so the second report is not placed unchecked.
fn names_a_placed_report(path: &Path, placed: &[(PathBuf, File)]) -> io::Result<bool> {
    if placed.is_empty() {
        return Ok(false);
    }
    let entry = match std::fs::symlink_metadata(path) {
        Ok(entry) => entry,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(false),
        Err(error) => return Err(error),
    };
    if entry.file_type().is_symlink() {
        return Ok(false);
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt as _;
        for (_, report) in placed {
            let report = report.metadata()?;
            if (report.dev(), report.ino()) == (entry.dev(), entry.ino()) {
                return Ok(true);
            }
        }
        Ok(false)
    }
    // Standard Rust gives no file identity on Windows, so there the canonical paths are compared.
    #[cfg(not(unix))]
    {
        let canonical = path.canonicalize()?;
        for (earlier, _) in placed {
            if earlier.canonicalize()? == canonical {
                return Ok(true);
            }
        }
        Ok(false)
    }
}

/// Writes `content` to a file beside `path`, to be moved there. The file is created new under a
/// name no file had, so a file or a link that is already in the directory is never written
/// through. Its name, `.` and six random characters before `.seizurecheck-partial`, does not
/// depend on the report's, so a report name as long as the file system allows still fits
/// (`docs/adr/0336-the-report-is-written-to-a-new-temporary-file-beside-its-destination.md`).
fn written_beside(path: &Path, content: &str) -> Result<NamedTempFile, NoVerdict> {
    names_a_file(path)?;
    side_file(path, content, false).map_err(|error| cannot_write(path, &error))
}

fn names_a_file(path: &Path) -> Result<(), NoVerdict> {
    if path.file_name().is_none() {
        return Err(NoVerdict::run(format!(
            "{}: the path names no file for a report",
            path.display()
        )));
    }
    Ok(())
}

/// The side file of [`written_beside`], for a `path` that names a file. A `private` one is
/// readable by its owner alone.
fn side_file(path: &Path, content: &str, private: bool) -> io::Result<NamedTempFile> {
    side_file_stream(path, private, |writer| writer.write_all(content.as_bytes()))
}

/// Streams a report into a new temporary file beside `path` via an 8 MiB [`BufWriter`].
fn side_file_stream(
    path: &Path,
    private: bool,
    write: impl FnOnce(&mut dyn io::Write) -> io::Result<()>,
) -> io::Result<NamedTempFile> {
    let mut builder = tempfile::Builder::new();
    builder.prefix(".").suffix(".seizurecheck-partial");
    // The report gets the permissions any new file gets under the user's umask, as from
    // `std::fs::write`, not the owner-only ones tempfile gives a temporary file.
    #[cfg(unix)]
    if !private {
        builder.permissions(std::os::unix::fs::PermissionsExt::from_mode(0o666));
    }
    // Windows gives a new file the permissions of its directory.
    #[cfg(not(unix))]
    let _ = private;
    let file = builder.tempfile_in(verbatim(directory_of(path))?)?;
    let mut writer = BufWriter::with_capacity(8 << 20, file);
    write(&mut writer)?;
    writer.flush()?;
    writer.into_inner().map_err(io::IntoInnerError::into_error)
}

/// Moves the side file `file` onto `path`, replacing a file or link there, and gives the file
/// now at `path`. On Windows the destination is the verbatim form of `path`: tempfile 3.27.0's
/// `persist` clears the temporary attribute and calls `MoveFileExW` with the paths as given,
/// without the `\\?\` prefix `std::fs::rename` adds, so a destination over 260 UTF-16 code
/// units would fail there (`docs/adr/0336-the-report-is-written-to-a-new-temporary-file-beside-its-destination.md`).
fn persist(file: NamedTempFile, path: &Path) -> Result<File, tempfile::PersistError<File>> {
    match verbatim(path) {
        Ok(destination) => file.persist(destination),
        Err(error) => Err(tempfile::PersistError { error, file }),
    }
}

/// `path` in the form tempfile's paths need on Windows: absolute, with the `\\?\` verbatim
/// prefix `std` adds before its own file operations, so `persist`'s `MoveFileExW` and its
/// clearing of the temporary attribute reach past the 260-code-unit limit. The side file is
/// created in the verbatim directory for the same reason, because `persist` names it too.
/// Elsewhere `path` itself.
#[cfg(windows)]
fn verbatim(path: &Path) -> io::Result<PathBuf> {
    use std::os::windows::ffi::{OsStrExt as _, OsStringExt as _};

    let absolute = std::path::absolute(path)?;
    let wide: Vec<u16> = absolute.as_os_str().encode_wide().collect();
    Ok(PathBuf::from(std::ffi::OsString::from_wide(
        &with_verbatim_prefix(&wide),
    )))
}

#[cfg(not(windows))]
#[expect(
    clippy::unnecessary_wraps,
    reason = "off Windows the path is its own verbatim form, and the signature matches the Windows one"
)]
fn verbatim(path: &Path) -> io::Result<PathBuf> {
    Ok(path.to_path_buf())
}

/// The verbatim form of an absolute Windows path in UTF-16 code units, as `std` makes it for
/// its file operations: `\\?\` before a drive path, `\\?\UNC\` before a UNC path, a device
/// path `\\.\` with the `\\?\` prefix in its place, and a path that already has a verbatim
/// prefix unchanged. A path with none of these prefixes is unchanged.
#[cfg(any(windows, test))]
fn with_verbatim_prefix(absolute: &[u16]) -> Vec<u16> {
    const SEPARATOR: u16 = b'\\' as u16;
    const QUERY: u16 = b'?' as u16;
    const DOT: u16 = b'.' as u16;
    const COLON: u16 = b':' as u16;
    const VERBATIM: &[u16] = &[SEPARATOR, SEPARATOR, QUERY, SEPARATOR];
    const NT: &[u16] = &[SEPARATOR, QUERY, QUERY, SEPARATOR];
    const DEVICE: &[u16] = &[SEPARATOR, SEPARATOR, DOT, SEPARATOR];
    const UNC: &[u16] = &[SEPARATOR, SEPARATOR];
    const UNC_VERBATIM: &[u16] = &[
        SEPARATOR,
        SEPARATOR,
        QUERY,
        SEPARATOR,
        b'U' as u16,
        b'N' as u16,
        b'C' as u16,
        SEPARATOR,
    ];
    if absolute.starts_with(VERBATIM) || absolute.starts_with(NT) {
        return absolute.to_vec();
    }
    if absolute.starts_with(DEVICE) {
        let mut verbatim = VERBATIM.to_vec();
        verbatim.extend_from_slice(&absolute[DEVICE.len()..]);
        return verbatim;
    }
    if absolute.starts_with(UNC) {
        let mut verbatim = UNC_VERBATIM.to_vec();
        verbatim.extend_from_slice(&absolute[UNC.len()..]);
        return verbatim;
    }
    if matches!(absolute, [_, COLON, SEPARATOR, ..]) {
        let mut verbatim = VERBATIM.to_vec();
        verbatim.extend_from_slice(absolute);
        return verbatim;
    }
    absolute.to_vec()
}

fn cannot_write(path: &Path, error: &io::Error) -> NoVerdict {
    NoVerdict::run(format!(
        "cannot write the report {}: {}",
        path.display(),
        report_reason(path, error)
    ))
}

#[cfg(test)]
mod tests {
    use std::ffi::OsString;
    use std::path::{Path, PathBuf};

    use super::{
        Check, OutputContent, ProgressLine, Request, SharedPatternScans, arguments, build_reports,
        counted, html_beside_the_first, report_reason, same_file,
    };
    #[cfg(unix)]
    use super::{names_a_placed_report, write_everything};

    /// Without the function, freed memory would also wait in the replay, and no report would show it.
    #[cfg(target_env = "musl")]
    #[test]
    fn the_check_gets_the_switch_of_the_program_s_allocator() {
        let Request::Check(check) = arguments::parse(&["video.mp4".into()]) else {
            panic!("a file is checked");
        };
        // What the function does is tested in `tests/release_allocator.rs`, alone in its process.
        assert!(super::options(&check).give_back_at_once.is_some());
    }

    #[test]
    fn the_line_of_the_shared_pattern_scan_names_each_count() {
        let scans = SharedPatternScans {
            part_of_the_lines_first: 12,
            unchanged_lines_known: 8,
            unchanged_lines_left_out: 5,
            lines_compared: 3,
        };
        assert_eq!(
            counted(scans),
            "shared pattern scan: part of the lines first 12, unchanged lines known 8, left out 5, \
             lines of two rule sets compared 3"
        );
    }

    /// An empty directory for one test. Unit tests get no `CARGO_TARGET_TMPDIR`, which the
    /// helper of the end-to-end tests uses, so this one is under the system's directory for
    /// temporary files.
    fn scratch(test: &str) -> PathBuf {
        let directory = std::env::temp_dir()
            .join("seizurecheck-cli-unit")
            .join(test);
        if directory.exists() {
            std::fs::remove_dir_all(&directory).expect("the old scratch directory is removed");
        }
        std::fs::create_dir_all(&directory).expect("the scratch directory is created");
        directory
    }

    /// Two paths that come to name one file once the first report is in place, here through a
    /// link to the directory, as two paths that differ only in case do on a file system that
    /// ignores case: the second report is not placed and the first is removed.
    #[cfg(unix)]
    #[test]
    fn a_report_whose_path_names_one_already_placed_gives_no_verdict() {
        let directory = scratch("a_report_whose_path_names_one_already_placed");
        let alias = directory.join("alias");
        std::os::unix::fs::symlink(&directory, &alias).expect("the link is made");
        let json = directory.join("report");
        let html = alias.join("report");

        let result = write_everything(
            vec![
                (json.clone(), super::OutputContent::Text("{}".to_owned())),
                (
                    html.clone(),
                    super::OutputContent::Text("<html>".to_owned()),
                ),
            ],
            None,
            |_| String::new(),
            String::new,
            anstream::ColorChoice::Never,
        );

        assert_eq!(
            result.expect_err("no verdict").to_string(),
            format!(
                "{}: the JSON and the HTML report would be written to one file. There is no \
                 verdict, and no report was written.",
                html.display()
            )
        );
        let left: Vec<_> = std::fs::read_dir(&directory)
            .expect("the directory is read")
            .map(|entry| entry.expect("an entry").file_name())
            .collect();
        assert_eq!(left, ["alias"]);
    }

    /// The bytes one block of the small disk holds.
    const BLOCK: u64 = 4096;

    /// The blocks a file of `bytes` takes.
    fn blocks(bytes: usize) -> u64 {
        (bytes as u64).div_ceil(BLOCK)
    }

    /// A flashing video of five failures, so that the ten pictures of its report wait in a file. The
    /// noise keeps each of them larger than a block of the disk.
    fn flashing_noise(path: &Path) {
        let mut state = 1_u64;
        let mut noise = |level: u8| -> Vec<u8> {
            std::iter::repeat_with(|| {
                state ^= state << 13;
                state ^= state >> 7;
                state ^= state << 17;
                level + u8::try_from(state % 40).expect("below 40")
            })
            .take(120 * 68 * 3)
            .collect()
        };
        let (dark, bright) = (noise(0), noise(215));
        let file = std::fs::File::create(path).expect("the video is created");
        let mut encoder = png::Encoder::new(std::io::BufWriter::new(file), 120, 68);
        encoder.set_color(png::ColorType::Rgb);
        encoder.set_source_srgb(png::SrgbRenderingIntent::Perceptual);
        encoder.set_animated(5 * 80, 0).expect("an animation");
        encoder.set_frame_delay(1, 20).expect("a delay");
        let mut writer = encoder.write_header().expect("the header");
        for frame in 0..5 * 80 {
            // 3 s of the dark picture, then 1 s of flashing.
            let picture = if frame % 80 >= 60 && frame % 2 == 1 {
                &bright
            } else {
                &dark
            };
            writer.write_image_data(picture).expect("a frame");
        }
        writer.finish().expect("the end");
    }

    /// A check whose pictures wait in `folder` and find no room in memory.
    fn checked_without_memory(video: &Path, folder: &Path) -> seizurecheck::Checked {
        let mut options = seizurecheck::CheckOptions::default();
        options.rule_sets = vec![seizurecheck::RuleSetId::ItuRBt1702];
        options.picture_cache_dir = Some(folder.to_path_buf());
        let mut checked = seizurecheck::check(video, &options).expect("a verdict");
        checked.hold_at_most(0);
        checked
    }

    /// Fills the disk of `folder` until `free` blocks are left.
    fn leave_blocks(folder: &Path, free: u64) {
        let mut ballast = std::fs::File::create(folder.join("ballast")).expect("a file");
        let block = vec![1; usize::try_from(BLOCK).expect("small")];
        let mut filled = 0;
        while std::io::Write::write_all(&mut ballast, &block).is_ok() {
            filled += 1;
        }
        ballast
            .set_len((filled - free) * BLOCK)
            .expect("the ballast shrinks");
    }

    /// Without room in memory, the pictures stay on the disk until every place for the report was
    /// tried, and a report that has them is not said to lack them. It needs the small disk that
    /// `ci/run` provides (`docs/adr/0605-the-pictures-of-the-report-leave-a-full-disk.md`).
    #[test]
    fn pictures_without_room_in_memory_are_given_up_only_when_no_place_takes_the_report() {
        let Some(disk) = std::env::var_os("SEIZURECHECK_SMALL_DISK").map(PathBuf::from) else {
            return;
        };
        let roomy = scratch("pictures_without_room_in_memory");
        let video = roomy.join("video.png");
        flashing_noise(&video);
        let small = || tempfile::tempdir_in(&disk).expect("a folder on the small disk");
        let has_stills = |file: &tempfile::NamedTempFile| {
            let html = std::fs::read_to_string(file.path()).expect("the report");
            html.contains("First frame at")
        };
        let checked = checked_without_memory(&video, &roomy);
        let json = checked.report.to_json().len();
        let mut html = Vec::new();
        checked.html().expect("a report")(&mut html).expect("written");
        let too_little = blocks(html.len()) - 1;

        // The JSON report finds no room after the HTML report was written elsewhere.
        {
            let folder = small();
            let folder = folder.path();
            let checked = checked_without_memory(&video, folder);
            leave_blocks(folder, blocks(json) - 1);
            let (html, json) = (roomy.join("r.html"), folder.join("r.json"));
            let check = asked(&[
                video.as_ref(),
                "--html".as_ref(),
                html.as_ref(),
                "--json".as_ref(),
                json.as_ref(),
            ]);
            let built = ProgressLine::during(|progress| build_reports(&check, checked, progress))
                .expect("reports");
            assert!(!built.html_without_stills);
            for (path, content) in built.files {
                let OutputContent::Prepared(Ok(file)) = content else {
                    panic!("{} is not written", path.display());
                };
                assert!(path.ends_with("r.json") || has_stills(&file));
            }
        }

        // Another place has room for the report with its pictures.
        {
            let folder = small();
            let folder = folder.path();
            let checked = checked_without_memory(&video, folder);
            leave_blocks(folder, too_little);
            let places = [(folder.join("r.html"), false), (roomy.join("r.html"), true)];
            let results = html_beside_the_first(&checked, &places).expect("a report");
            let [Err(_), Ok(file)] = results.as_slice() else {
                panic!("the second place takes the report: {results:?}");
            };
            assert!(has_stills(file) && !checked.lacks_pictures());
            drop((results, checked));
        }

        // The only place has room once the file of the pictures is shorter by one that no failure
        // needed.
        {
            let folder = small();
            let folder = folder.path();
            let checked = checked_without_memory(&video, folder);
            checked.drop_a_picture(8 * usize::try_from(BLOCK).expect("small"));
            leave_blocks(folder, blocks(html.len()) - 4);
            let places = [(folder.join("r.html"), false)];
            let results = html_beside_the_first(&checked, &places).expect("a report");
            let [Ok(file)] = results.as_slice() else {
                panic!("the place takes the report: {results:?}");
            };
            assert!(has_stills(file) && !checked.lacks_pictures());
            drop((results, checked));
        }

        // No place has.
        {
            let folder = small();
            let folder = folder.path();
            let checked = checked_without_memory(&video, folder);
            leave_blocks(folder, too_little);
            let html = folder.join("r.html");
            let check = asked(&[video.as_ref(), "--html".as_ref(), html.as_ref()]);
            let mut built =
                ProgressLine::during(|progress| build_reports(&check, checked, progress))
                    .expect("a report");
            assert!(built.html_without_stills);
            let Some((_, OutputContent::Prepared(Ok(file)))) = built.files.pop() else {
                panic!("the report is written without its still frames");
            };
            assert!(!has_stills(&file));
            drop((file, built));
        }
    }

    /// What the command is asked to do with `arguments`.
    fn asked(arguments: &[&std::ffi::OsStr]) -> Box<Check> {
        let arguments: Vec<OsString> = arguments.iter().map(OsString::from).collect();
        match arguments::parse(&arguments) {
            Request::Check(check) => check,
            other => panic!("{other:?} is no check"),
        }
    }

    /// A path that cannot be looked up, here because a file stands where a directory should be,
    /// is an error, not a path that names no placed report.
    #[cfg(unix)]
    #[test]
    fn a_report_path_that_cannot_be_looked_up_is_an_error() {
        let directory = scratch("a_report_path_that_cannot_be_looked_up");
        let json = directory.join("report.json");
        std::fs::write(&json, "{}").expect("the report is written");
        let placed = [(json.clone(), std::fs::File::open(&json).expect("opened"))];

        let error = names_a_placed_report(&json.join("report.html"), &placed)
            .expect_err("a file is not a directory");

        assert_eq!(error.kind(), std::io::ErrorKind::NotADirectory);
    }

    #[test]
    fn a_report_error_names_the_directory_and_keeps_the_system_reason() {
        let path = PathBuf::from("reports").join("index.html");
        let error = std::io::Error::other(r#"disk full at path "reports/temporary""#);
        assert_eq!(
            report_reason(&path, &error),
            "cannot save the report in reports: disk full"
        );
    }

    /// A path under a regular file takes no file, and the words say so: Windows reports that
    /// path as missing, where Unix reports it as not a directory.
    #[test]
    fn a_report_under_a_regular_file_says_that_no_file_can_be_created() {
        let directory = scratch("a_report_under_a_regular_file_says_that_no_file_can_be_created");
        let regular_file = directory.join("file.txt");
        std::fs::write(&regular_file, "kept\n").expect("the regular file is written");

        assert_eq!(
            report_reason(
                &regular_file.join("report.json"),
                &std::io::Error::from(std::io::ErrorKind::NotFound)
            ),
            format!(
                "cannot create a file in {}: not a directory",
                regular_file.display()
            )
        );

        let missing = directory.join("missing");
        assert_eq!(
            report_reason(
                &missing.join("report.json"),
                &std::io::Error::from(std::io::ErrorKind::NotFound)
            ),
            format!("the directory {} does not exist", missing.display())
        );
    }

    #[test]
    fn two_spellings_of_a_path_that_does_not_exist_yet_are_one_file() {
        let directory = scratch("two_spellings_of_a_path_that_does_not_exist_yet");
        std::fs::create_dir(directory.join("sub")).expect("the directory is created");

        assert!(same_file(
            &directory.join("report"),
            &directory.join("sub").join("..").join("report")
        ));
        assert!(!same_file(
            &directory.join("report"),
            &directory.join("other")
        ));
    }

    #[test]
    fn three_way_parallel_finalize_writes_both_reports_and_cleans_up_on_unchanged_error() {
        let directory = scratch("three_way_parallel_finalize");
        let fixture = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../seizurecheck-decode/tests/fixtures/media/apng-delays-of-a-thirtieth.apng");
        let video = directory.join("clip.apng");
        std::fs::copy(&fixture, &video).expect("fixture copied");
        let json_path = directory.join("out.json");
        let html_path = directory.join("out.html");

        let args = [
            std::ffi::OsString::from("--json"),
            json_path.as_os_str().to_os_string(),
            std::ffi::OsString::from("--html"),
            html_path.as_os_str().to_os_string(),
            video.as_os_str().to_os_string(),
        ];
        let crate::arguments::Request::Check(check) = crate::arguments::parse(&args) else {
            panic!("expected Check request");
        };
        let code = super::check(&check).expect("check succeeds");
        assert!(
            code == 0 || code == 1,
            "expected verdict exit code, got {code}"
        );
        let json_text = std::fs::read_to_string(&json_path).expect("json report written");
        let html_text = std::fs::read_to_string(&html_path).expect("html report written");
        assert!(json_text.contains("\"sha3_256\""));
        assert!(html_text.contains("<!DOCTYPE html>") || html_text.contains("<!doctype html>"));

        // Ensure no partial temp files remain in the output directory.
        let partials: Vec<_> = std::fs::read_dir(&directory)
            .expect("read_dir")
            .filter_map(Result::ok)
            .filter(|e| {
                e.file_name()
                    .to_string_lossy()
                    .contains(".seizurecheck-partial")
            })
            .collect();
        assert!(partials.is_empty(), "leftover partial files: {partials:?}");
    }

    /// The `\\?\` form of a Windows absolute path, as wide units in and out, so the cases run on
    /// every platform.
    fn verbatim_of(absolute: &str) -> String {
        let wide: Vec<u16> = absolute.encode_utf16().collect();
        String::from_utf16(&super::with_verbatim_prefix(&wide)).expect("the path is text")
    }

    #[test]
    fn a_windows_drive_path_gets_the_verbatim_prefix() {
        assert_eq!(
            verbatim_of(r"C:\some\report.json"),
            r"\\?\C:\some\report.json"
        );
    }

    #[test]
    fn a_windows_unc_path_gets_the_unc_verbatim_prefix() {
        assert_eq!(
            verbatim_of(r"\\server\share\report.json"),
            r"\\?\UNC\server\share\report.json"
        );
    }

    #[test]
    fn a_windows_device_path_gets_the_verbatim_prefix() {
        assert_eq!(verbatim_of(r"\\.\C:\report.json"), r"\\?\C:\report.json");
    }

    #[test]
    fn an_already_verbatim_windows_path_is_unchanged() {
        assert_eq!(verbatim_of(r"\\?\C:\report.json"), r"\\?\C:\report.json");
        assert_eq!(verbatim_of(r"\??\C:\report.json"), r"\??\C:\report.json");
    }

    #[test]
    fn a_windows_path_without_a_recognised_prefix_is_unchanged() {
        assert_eq!(verbatim_of(r"\report.json"), r"\report.json");
        assert_eq!(verbatim_of("report.json"), "report.json");
    }

    /// The JSON report is the same whether the run also writes an HTML report or not.
    #[test]
    fn the_json_report_does_not_depend_on_the_html_report() {
        let directory = scratch("the_json_report_does_not_depend_on_the_html_report");
        let video_path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../seizurecheck-decode/tests/fixtures/media/apng-delays-of-a-thirtieth.apng");
        let json_html = directory.join("with_html.json");
        let html_out = directory.join("with_html.html");
        let json_no_html = directory.join("no_html.json");
        let args_html = [
            std::ffi::OsString::from("--json"),
            json_html.as_os_str().to_os_string(),
            std::ffi::OsString::from("--html"),
            html_out.as_os_str().to_os_string(),
            video_path.as_os_str().to_os_string(),
        ];
        let crate::arguments::Request::Check(check_html) = crate::arguments::parse(&args_html)
        else {
            panic!("expected Check request");
        };
        let code_html = super::check(&check_html).expect("check with html succeeds");

        let args_no_html = [
            std::ffi::OsString::from("--no-html"),
            std::ffi::OsString::from("--json"),
            json_no_html.as_os_str().to_os_string(),
            video_path.as_os_str().to_os_string(),
        ];
        let crate::arguments::Request::Check(check_no_html) =
            crate::arguments::parse(&args_no_html)
        else {
            panic!("expected Check request");
        };
        let code_no_html = super::check(&check_no_html).expect("check without html succeeds");
        assert_eq!(code_html, code_no_html);
        assert_eq!(
            std::fs::read_to_string(&json_html).expect("read json_html"),
            std::fs::read_to_string(&json_no_html).expect("read json_no_html"),
            "JSON output must be bit-identical across HTML and no-HTML paths"
        );
    }
}
