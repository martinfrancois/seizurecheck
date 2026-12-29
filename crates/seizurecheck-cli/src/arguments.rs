//! The command line: what the user asked for, or why the request can't be run.
//!
//! clap parses the options. Its own `--help` and `--version` are switched off, because each of
//! them, like `--self-test`, must end the run with code 3 when another argument comes with it:
//! `seizurecheck --help video.mp4` must never look like a check that printed nothing. Why:
//! `docs/adr/0106-the-command-takes-one-file-and-options-for-rule-sets-viewing-and-reports.md`.

use std::ffi::OsString;
use std::fmt::Write as _;
use std::io::{self, IsTerminal as _};
use std::num::NonZeroUsize;
use std::path::PathBuf;

use clap::{CommandFactory as _, Parser};
use seizurecheck_core::rule_set::{RuleSet, RuleSetId};
use seizurecheck_core::viewing_condition::{
    DEFAULT_DISPLAY_HEIGHT, DEFAULT_DISPLAY_WIDTH, Distance, Screen, ViewingCondition,
};

use seizurecheck::time_range::Position;
use seizurecheck::{
    RequestedRange, SettingNames, offered_rule_sets, quantity, terminal, time_range,
};

/// The options that set the time range, as a message names them.
const TIME_RANGE: &str = "--from and --to";

/// The options that set what the library asks to change in a message.
pub const NAMES: SettingNames = SettingNames {
    time_range: Some(TIME_RANGE),
    memory: Some("--memory"),
    rule_sets: Some("--rule-set"),
};

/// What the command was asked to do.
#[derive(Debug)]
pub enum Request {
    /// Print the usage.
    Help,
    /// Print the name and version.
    Version,
    /// Check the reference clips built into the program.
    SelfTest,
    /// Check a file. Boxed, because on Windows a path is larger and the variant would make every
    /// `Request` over 200 bytes.
    Check(Box<Check>),
    /// The arguments can't be run. The message says why, ready for standard error.
    Refused(String),
}

/// A check of one file.
#[derive(Debug, Clone)]
pub struct Check {
    /// The file to check, as given.
    pub file: PathBuf,
    /// The selected rule sets, in seizurecheck's order, each once.
    pub rule_sets: Vec<RuleSet>,
    /// The viewing condition stated with the options, or the default.
    pub viewing_condition: ViewingCondition,
    /// Where the JSON report goes, if anywhere.
    pub json: Option<Destination>,
    /// Where the HTML report goes.
    pub html: Html,
    /// The part of the file to check.
    pub time_range: RequestedRange,
    /// How many threads analyse each frame.
    pub threads: NonZeroUsize,
    /// The bytes the analysis may hold, as `--memory` states them, or `None` for what the
    /// system has available.
    pub memory: Option<u64>,
    /// Whether the summary is coloured: on a terminal, or always, or never.
    pub colour: anstream::ColorChoice,
    /// Whether standard error says how far the shared pattern scans got in reading fewer
    /// lines.
    pub count_shared_pattern_scans: bool,
    /// Whether standard error says how many frames the detailed pattern reading took from memory.
    pub count_frames_read_from_memory: bool,
}

/// Where the HTML report is written.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Html {
    /// Beside the summary, without being asked: named after the file and placed in the working
    /// directory, or in the directory for temporary files when that one takes no file. Why:
    /// `docs/adr/0356-a-run-writes-the-html-report-without-being-asked.md`.
    Automatic,
    /// At the path `--html` gives.
    At(PathBuf),
    /// Nowhere, as `--no-html` asks.
    Off,
}

impl Html {
    /// The path `--html` gives, if it gives one.
    pub fn path(&self) -> Option<&PathBuf> {
        match self {
            Self::At(path) => Some(path),
            Self::Automatic | Self::Off => None,
        }
    }
}

/// Where a report is written.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Destination {
    /// Standard output, in place of the summary.
    StandardOutput,
    /// A file.
    File(PathBuf),
}

/// seizurecheck: find flashes in videos that can trigger seizures. Checks a video file or animated
/// image against published standards for photosensitive epilepsy, and gives a pass or a fail for
/// each.
#[derive(Debug, Parser)]
#[command(
    name = "seizurecheck",
    disable_help_flag = true,
    disable_version_flag = true
)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "each flag of the command line is a field of its own"
)]
struct Arguments {
    /// The video file or animated image to check.
    #[arg(value_name = "FILE")]
    file: PathBuf,

    /// Check only these rule sets, by the identifiers listed below, in upper or lower case.
    /// Separate several with commas, or give the option more than once.
    #[arg(long, value_name = "ID", value_delimiter = ',')]
    rule_set: Vec<String>,

    /// The screen: its diagonal, such as 27in, or the width and height of its picture, such as
    /// 509x286mm or 50.9x28.6cm. Units: mm, cm, m or in, written right after the number. A
    /// diagonal is taken as a screen of the video's own shape, the largest picture a screen of
    /// that diagonal shows, and for coarse stripes also as a 16:9 screen of that diagonal turned
    /// the other way from the video; state the width and height for the exact picture. Needs
    /// --distance.
    #[arg(long, value_name = "SIZE", value_parser = quantity::screen)]
    screen: Option<Screen>,

    /// The distance from the viewer's eyes to the screen, such as 70cm, 0.7m or 28in, or the
    /// nearest and the farthest distance of several viewers, such as 50cm..150cm. A range checks
    /// patterns from every distance in it, and the flash windows of WCAG and the Trace proposal
    /// from its two ends. The other rule sets warn of a flash that is large in the view from the
    /// nearest. Needs --screen.
    #[arg(long, value_name = "LENGTH", value_parser = quantity::distance)]
    distance: Option<Distance>,

    /// The size in CSS pixels at which a web page draws the file's picture, for content of a page:
    /// 300x200px for a GIF in an img element shown at 300 by 200, 640x360px for a banner video
    /// with no full-screen control. For a video with a full-screen control, the size of its
    /// picture full screen on the largest screen it can fill, in CSS pixels at 100% zoom, such as
    /// 2560x1440px. Whole CSS pixels with the unit px. At a browser zoom: the drawn size at that
    /// zoom times the zoom; check each zoom the page allows. For a picture
    /// letterboxed or cropped in its element, the picture's own size. Not with --screen or
    /// --distance.
    #[arg(long, value_name = "SIZE", value_parser = quantity::shown_at)]
    shown_at: Option<ViewingCondition>,

    /// Write the JSON report to PATH, or to standard output in place of the summary when PATH
    /// is -.
    #[arg(long, value_name = "PATH")]
    json: Option<PathBuf>,

    /// Write the HTML report to PATH. Without it, a run that prints the summary writes the HTML
    /// report to FILE's name with .seizurecheck.html added, in the working directory, or in the
    /// directory for temporary files when the working directory takes no file.
    #[arg(long, value_name = "PATH")]
    html: Option<PathBuf>,

    /// Write no HTML report. Can't be given with --html.
    #[arg(long, conflicts_with = "html")]
    no_html: bool,

    /// Check only the part of the file from TIME on, counted from the first frame: seconds,
    /// such as 90 or 90.5, minutes and seconds, such as 1:30.5, or hours, minutes and seconds,
    /// such as 1:01:30. TIME can also be a timecode, such as 10:00:03:19, or 00:01:00;02 in drop
    /// frame, counted from the timecode the file states for its first frame, or a frame number
    /// counted from 0, such as 94f; both need a constant frame rate. Under most rule sets
    /// seizurecheck still analyses the file from its start, so a flash in the part counts as it
    /// does in a check of the whole file. Only the Trace
    /// Center 2024 proposal on its own reads a margin of a few seconds before the part. Each
    /// verdict then covers that part only and is not the file's verdict. A warning at an edge
    /// of the part can differ from the whole file's.
    #[arg(long, value_name = "TIME", value_parser = time_range::position)]
    from: Option<Position>,

    /// Check only the part of the file up to TIME, written as for --from. The frame shown at
    /// TIME is checked. A TIME after the end of the file checks to the end.
    #[arg(long, value_name = "TIME", value_parser = time_range::position)]
    to: Option<Position>,

    /// Analyse each frame on N threads, a whole number above 0. Without it, the analysis takes
    /// one thread per processor the system offers. The verdicts are the same for every N.
    #[arg(long, value_name = "N", value_parser = threads)]
    threads: Option<NonZeroUsize>,

    /// The memory the analysis may take, such as 4GB or 1500MB. Units: MB for 1,000,000 bytes or
    /// GB for 1,000,000,000 bytes, written right after the number. Without it, the memory the
    /// system has available. A file whose analysis needs more by the command's estimate gets no
    /// verdict before the analysis starts.
    #[arg(long, value_name = "SIZE", value_parser = quantity::memory)]
    memory: Option<u64>,

    /// When to colour the summary: auto colours it when standard output is a terminal and the
    /// environment variable `NO_COLOR` is unset or empty; always and never decide it for any
    /// output. A verdict is a symbol and a word in every case.
    #[arg(long, value_name = "WHEN", value_enum, default_value_t = clap::ColorChoice::Auto)]
    color: clap::ColorChoice,

    /// Say on standard error how far the scans that serve two rule sets at once got in reading
    /// fewer lines.
    /// For the release check of the project, so the help leaves it out. Why:
    /// docs/adr/0497-the-release-check-sees-the-shared-pattern-scan-run.md.
    #[arg(long, hide = true)]
    count_shared_pattern_scans: bool,

    /// Say on standard error how many frames the detailed pattern reading took from the latest
    /// frames in memory.
    /// For the checks of the project, so the help leaves it out. Why:
    /// docs/adr/0501-a-check-runs-the-command-on-more-threads-than-the-runner-has.md.
    #[arg(long, hide = true)]
    count_frames_read_from_memory: bool,

    /// Print this help. Takes no other argument.
    #[arg(short = 'h', long, exclusive = true)]
    help: bool,

    /// Print the name and version. Takes no other argument.
    #[arg(short = 'V', long, exclusive = true)]
    version: bool,

    /// Check the short reference clips built into this program and say whether it gives the
    /// expected verdicts on this machine. Exits with 0 when all match, 1 when one does not and 3
    /// when the self-test could not finish. It says nothing about any other video. Takes no other
    /// argument.
    #[arg(long, exclusive = true)]
    self_test: bool,
}

/// Reads the arguments that follow the program name.
pub fn parse(arguments: &[OsString]) -> Request {
    // Refuse a mixed request before clap asks for a file that the flag forbids.
    // After the separator even a flag is a file name.
    let mut options = arguments.iter().take_while(|arg| *arg != "--");
    if options.clone().any(|arg| arg == "--version" || arg == "-V") {
        return if arguments.len() == 1 {
            Request::Version
        } else {
            refused("--version takes no other argument, so nothing was checked")
        };
    }
    if options.clone().any(|arg| arg == "--help" || arg == "-h") {
        return if arguments.len() == 1 {
            Request::Help
        } else {
            refused("--help takes no other argument, so nothing was checked")
        };
    }
    if options.any(|arg| arg == "--self-test") {
        return if arguments.len() == 1 {
            Request::SelfTest
        } else {
            refused("--self-test takes no other argument, so nothing was checked")
        };
    }
    let parsed = match Arguments::try_parse_from(
        std::iter::once(OsString::from("seizurecheck")).chain(arguments.iter().cloned()),
    ) {
        Ok(parsed) => parsed,
        Err(error) => return Request::Refused(clap_refusal(arguments, error)),
    };
    let rule_sets = match selected(&parsed.rule_set) {
        Ok(rule_sets) => rule_sets,
        Err(message) => return refused(&message),
    };
    let viewing_condition = match viewing_condition(parsed.screen, parsed.distance, parsed.shown_at)
    {
        Ok(condition) => condition,
        Err(message) => return refused(&message),
    };
    let time_range = match time_range::range(parsed.from, parsed.to) {
        Ok(range) => range,
        Err(reason) => return refused(&format!("{TIME_RANGE}: {reason}")),
    };
    if parsed
        .html
        .as_deref()
        .is_some_and(|path| path.as_os_str() == "-")
    {
        return refused("--html writes to a file: give a path, not -");
    }
    let json = parsed.json.map(|path| {
        if path.as_os_str() == "-" {
            Destination::StandardOutput
        } else {
            Destination::File(path)
        }
    });
    Request::Check(Box::new(Check {
        file: parsed.file,
        rule_sets,
        viewing_condition,
        json,
        html: match (parsed.html, parsed.no_html) {
            (Some(path), _) => Html::At(path),
            // clap refuses --no-html next to --html.
            (None, true) => Html::Off,
            (None, false) => Html::Automatic,
        },
        time_range,
        // The work of a frame splits over the threads with the same result on any number, so
        // the default can follow the machine. See
        // docs/adr/0125-the-command-analyses-on-one-thread-per-processor-and-the-core-on-one.md
        threads: parsed
            .threads
            .unwrap_or_else(|| std::thread::available_parallelism().unwrap_or(NonZeroUsize::MIN)),
        memory: parsed.memory,
        colour: match parsed.color {
            clap::ColorChoice::Auto => anstream::ColorChoice::Auto,
            clap::ColorChoice::Always => anstream::ColorChoice::Always,
            clap::ColorChoice::Never => anstream::ColorChoice::Never,
        },
        count_shared_pattern_scans: parsed.count_shared_pattern_scans,
        count_frames_read_from_memory: parsed.count_frames_read_from_memory,
    }))
}

const HELP_HINT: &str = "Run seizurecheck --help for the options.";

/// The refusal `message`, which can quote an argument, on one line.
fn refused(message: &str) -> Request {
    Request::Refused(format!(
        "seizurecheck: {}. {HELP_HINT}\n",
        terminal::line(message)
    ))
}

/// clap's refusal of `arguments`. clap quotes an argument in text of several lines, where a line
/// feed of the argument could not be told from clap's own. When an argument holds a control
/// character, the whole refusal is printed on one line with every control character escaped.
fn clap_refusal(arguments: &[OsString], mut error: clap::Error) -> String {
    use clap::error::{ContextKind, ContextValue};

    // clap builds usage from the options seen so far, even when they conflict
    // with the suggestion or omit a required companion such as --distance.
    if let Some(ContextValue::String(flag)) = error.get(ContextKind::SuggestedArg) {
        let usage = match flag.as_str() {
            "--help" | "--version" | "--self-test" => format!("Usage: seizurecheck {flag}").into(),
            _ => Arguments::command().render_usage(),
        };
        error.insert(ContextKind::Usage, ContextValue::StyledStr(usage));
    }
    // For an unknown option clap advises passing it after "--", which would name it as the file.
    if error.kind() == clap::error::ErrorKind::UnknownArgument {
        error.remove(ContextKind::Suggested);
    }
    let text = error.render().to_string();
    let message = text.strip_prefix("error: ").unwrap_or(&text);
    let message = message.strip_suffix('\n').unwrap_or(message);
    if arguments
        .iter()
        .any(|argument| argument.to_string_lossy().chars().any(char::is_control))
    {
        format!("seizurecheck: {}. {HELP_HINT}\n", terminal::line(message))
    } else {
        format!("seizurecheck: {message}\n\n{HELP_HINT}\n")
    }
}

/// The rule sets the identifiers name, in seizurecheck's order and each once. No identifier selects
/// every rule set the command offers.
fn selected(identifiers: &[String]) -> Result<Vec<RuleSet>, String> {
    let offered = offered_rule_sets();
    if identifiers.is_empty() {
        return Ok(offered);
    }
    let known: Vec<&str> = offered
        .iter()
        .map(|rule_set| rule_set.id.as_str())
        .collect();
    for identifier in identifiers {
        if known.iter().any(|id| id.eq_ignore_ascii_case(identifier)) {
            continue;
        }
        let listed = format!("The identifiers are: {}", known.join(", "));
        if identifier.is_empty() {
            return Err(format!(
                "--rule-set: an identifier is empty, for example because a comma has nothing \
                 before or after it. {listed}"
            ));
        }
        let hint = meant(identifier, &offered)
            .map_or_else(String::new, |id| format!("Did you mean {id}? "));
        return Err(format!(
            "--rule-set {identifier}: no rule set has this identifier. {hint}{listed}"
        ));
    }
    Ok(offered
        .into_iter()
        .filter(|rule_set| {
            identifiers
                .iter()
                .any(|id| id.eq_ignore_ascii_case(rule_set.id.as_str()))
        })
        .collect())
}

/// Names of the rule set for WCAG that neither its identifier nor its full name holds: the success
/// criterion without an edition, and the other two editions the rule set stands for.
const OTHER_WCAG_NAMES: [&str; 3] = ["wcag-2-3-1", "wcag-2-0-sc-2-3-1", "wcag-2-1-sc-2-3-1"];

/// The identifier of the one rule set that `typed` names, such as `ofcom-2017` for `ofcom`, or `None`
/// when it names none or several. Text with a letter names a rule set when it is whole words and
/// numbers of the identifier that follow each other, when the full name or one of
/// [`OTHER_WCAG_NAMES`] begins with it, or when it holds the identifier. So a name without the edition
/// gets the edition there is, and one with an edition that no rule set stands for gets none. A message
/// suggests the identifier, and no run selects by it: `wcag` would mean two rule sets once a second
/// criterion is checked.
fn meant(typed: &str, offered: &[RuleSet]) -> Option<&'static str> {
    let typed = pieces(typed);
    if !typed
        .iter()
        .any(|piece| piece.starts_with(|first: char| first.is_ascii_alphabetic()))
    {
        return None;
    }
    let mut named = offered.iter().filter(|rule_set| {
        let others: &[&str] = match rule_set.id {
            RuleSetId::Wcag2_3_1 => &OTHER_WCAG_NAMES,
            _ => &[],
        };
        let id = pieces(rule_set.id.as_str());
        holds(&id, &typed)
            || holds(&typed, &id)
            || [rule_set.standard]
                .iter()
                .chain(others)
                .any(|name| begins(&pieces(name), &typed))
    });
    match (named.next(), named.next()) {
        (Some(rule_set), None) => Some(rule_set.id.as_str()),
        _ => None,
    }
}

/// The words and the numbers of `text` in lower case, such as `bt` and `1702` for `BT.1702`.
fn pieces(text: &str) -> Vec<String> {
    let mut pieces: Vec<String> = Vec::new();
    let mut before = None;
    for character in text.chars() {
        let kind = character
            .is_ascii_alphanumeric()
            .then(|| character.is_ascii_digit());
        if kind.is_some() {
            if kind != before {
                pieces.push(String::new());
            }
            if let Some(piece) = pieces.last_mut() {
                piece.push(character.to_ascii_lowercase());
            }
        }
        before = kind;
    }
    pieces
}

/// Whether some pieces of `whole` that follow each other read like `part`, whatever separates them:
/// `nhkjba` is in `nhk-jba-2020`, and `iso-9241-39` is not in `iso-9241-391-2016`.
fn holds(whole: &[String], part: &[String]) -> bool {
    (0..whole.len()).any(|first| begins(&whole[first..], part))
}

/// Whether the first pieces of `whole` read like `part`, whatever separates them.
fn begins(whole: &[String], part: &[String]) -> bool {
    let part = part.concat();
    (1..=whole.len()).any(|count| whole[..count].concat() == part)
}

/// The viewing condition `--screen` and `--distance` state, which come together, the size
/// `--shown-at` states, which takes neither, or the default when none is given.
fn viewing_condition(
    screen: Option<Screen>,
    distance: Option<Distance>,
    shown_at: Option<ViewingCondition>,
) -> Result<ViewingCondition, String> {
    if let Some(shown_at) = shown_at {
        return if screen.is_some() || distance.is_some() {
            Err(
                "--shown-at is the size a web page shows the file at, and --screen and \
                 --distance describe a screen seen from a distance: give one or the other"
                    .to_owned(),
            )
        } else {
            Ok(shown_at)
        };
    }
    match (screen, distance) {
        (Some(screen), Some(distance)) => {
            ViewingCondition::stated(screen, distance).map_err(|error| error.to_string())
        }
        (Some(_), None) => Err(
            "--screen needs --distance, the distance from the viewer's eyes \
                                to the screen, such as --distance 70cm"
                .to_owned(),
        ),
        (None, Some(_)) => Err("--distance needs --screen, the screen's diagonal or its \
                                picture's width and height, such as --screen 27in"
            .to_owned()),
        (None, None) => Ok(ViewingCondition::Default),
    }
}

/// A number of threads above 0.
fn threads(text: &str) -> Result<NonZeroUsize, String> {
    text.parse::<NonZeroUsize>()
        .map_err(|_| format!("{text} is not a whole number of threads above 0"))
}

/// The usage, with the rule sets the command knows and the FFmpeg it decodes with.
pub fn help(ffmpeg_version: &str) -> String {
    // Probe stdout alone. clap also considers stderr when stdout is a pipe.
    let columns = if io::stdout().is_terminal() {
        terminal_size::terminal_size_of(io::stdout())
            .map_or(100, |(width, _)| usize::from(width.0).min(100))
    } else {
        0
    };
    help_at_width(ffmpeg_version, columns)
}

fn help_at_width(ffmpeg_version: &str, columns: usize) -> String {
    let mut after = String::from("Rule sets, each checked unless --rule-set selects some:\n");
    let offered = offered_rule_sets();
    let width = offered
        .iter()
        .map(|rule_set| rule_set.id.as_str().len())
        .max()
        .unwrap_or(0);
    for rule_set in &offered {
        // The short name, as the summary gives it, then the full name where it says more.
        let full = if rule_set.standard == rule_set.short_name {
            rule_set.edition.to_owned()
        } else {
            format!("{}, {}", rule_set.standard, rule_set.edition)
        };
        let _ = writeln!(
            after,
            "  {:width$}  {}: {full}",
            rule_set.id.as_str(),
            rule_set.short_name,
        );
    }
    let guide = seizurecheck_report::reading_the_output_url();
    let recording = seizurecheck_report::recording_web_content_url();
    let _ = write!(
        after,
        "\nWithout --shown-at, --screen and --distance, every rule set assumes the video fills a \
         display of {DEFAULT_DISPLAY_WIDTH} by {DEFAULT_DISPLAY_HEIGHT} CSS pixels: WCAG and \
         the Trace proposal for their flash windows, and the four rule sets with a pattern rule \
         for the band of stripe widths they count, seen from 3 to 9 picture heights. For web \
         content, whose viewers' screens are unknown, measure in CSS pixels, where WCAG's \
         window is WCAG's own estimate: keep this default, or give --shown-at for the size a \
         page shows the file at, or for a full-screen viewport larger than the default, which \
         makes the WCAG limit smaller. --shown-at, or a stated screen and distance, moves both \
         the flash windows and the band of stripe widths the pattern rules count. A stated \
         screen and distance can allow a larger WCAG flash area, for example 2.5 times as \
         large for a 14-inch laptop at 500 mm and 6.5 times for a phone at 300 mm. State a \
         screen for a known display only, from the closest distance a viewer can be, or from \
         the closest to the farthest.\n\
         \n\
         Exit codes: 0 when every checked rule set passes, 1 when at least one fails, 2 when the \
         file is refused, for example because it is damaged or seizurecheck does not read its \
         format, and 3 when the run could not finish, for example because of a wrong option, a \
         missing file, too little memory or a report that can't be written. With 2 and 3 there \
         is no verdict. With --from or --to, the codes speak of the time range only, not of the \
         file.\n\
         \n\
         Reading the output\n\
         {guide}\n\
         \n\
         Recording what a web page draws\n\
         {recording}\n\
         \n\
         Decoding uses FFmpeg {ffmpeg_version}, built into this program. FFmpeg is free software \
         under the GNU Lesser General Public License (LGPL), version 2.1 or later: \
         https://ffmpeg.org/legal.html\n"
    );
    let mut command = Arguments::command().after_help(after).term_width(columns);
    // When the option column itself exceeds the width, clap has no space
    // left for descriptions. It also leaves usage and option labels unwrapped.
    if columns != 0 && columns < "Usage: seizurecheck [OPTIONS] <FILE>".len() {
        let help = command.next_line_help(true).render_help().to_string();
        let mut narrow = String::new();
        for line in help.lines() {
            if line.chars().count() > columns {
                narrow.push_str(&crate::summary::wrap_line(line, columns));
            } else {
                narrow.push_str(line);
            }
            narrow.push('\n');
        }
        narrow
    } else {
        command.render_help().to_string()
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn narrow_help_keeps_the_usage_and_descriptions_inside_the_terminal() {
        for columns in [24, 30, 36, 80] {
            let help = super::help_at_width("8.1.4", columns);
            assert!(help.contains("--memory <SIZE>"));
            for line in help.lines() {
                assert!(
                    line.chars().count() <= columns || line.trim().starts_with("https://"),
                    "{columns} columns: {line:?}"
                );
            }
        }
    }
}
