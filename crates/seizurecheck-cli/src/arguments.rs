//! The command line: what the user asked for, or why the request can't be run.
//!
//! clap parses the options. Its own `--help` and `--version` are switched off, because each of
//! them must end the run with code 2 when another argument comes with it: `seizurecheck --help
//! video.mp4` must never look like a check that printed nothing. Why:
//! `docs/adr/0106-the-command-takes-one-file-and-options-for-rule-sets-viewing-and-reports.md`.

use std::ffi::OsString;
use std::fmt::Write as _;
use std::num::NonZeroUsize;
use std::path::PathBuf;

use clap::{CommandFactory as _, Parser};
use seizurecheck_core::rule_set::RuleSet;
use seizurecheck_core::time_range::{Seconds, TimeRange};
use seizurecheck_core::viewing_condition::{
    DEFAULT_DISPLAY_HEIGHT, DEFAULT_DISPLAY_WIDTH, ViewingCondition,
};

use crate::{mapping, memory, terminal, time_range};

/// What the command was asked to do.
#[derive(Debug)]
pub enum Request {
    /// Print the usage.
    Help,
    /// Print the name and version.
    Version,
    /// Check a file.
    Check(Check),
    /// The arguments can't be run. The message says why, ready for standard error.
    Refused(String),
}

/// A check of one file.
#[derive(Debug)]
pub struct Check {
    /// The explicitly selected presentation, or stored pictures by default.
    pub presentation: seizurecheck_decode::Presentation,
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
    /// The part of the file to check, or `None` for the whole file.
    pub time_range: Option<TimeRange>,
    /// How many threads analyse each frame.
    pub threads: NonZeroUsize,
    /// The bytes the analysis may hold, as `--memory-mb` states them, or `None` for what the
    /// system has available.
    pub memory: Option<u64>,
    /// Whether the summary is coloured: on a terminal, or always, or never.
    pub colour: anstream::ColorChoice,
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
    disable_version_flag = true,
    max_term_width = 100
)]
struct Arguments {
    /// Measure a declared field reconstruction instead of stored pictures. This does not
    /// identify the presentation used by an unknown player.
    #[arg(long, value_name = "MODEL", value_parser = ["spatial-bob-repeat"])]
    presentation: Option<String>,
    /// The video file or animated image to check.
    #[arg(value_name = "FILE")]
    file: PathBuf,

    /// Check only these rule sets, by the identifiers listed below. Separate several with
    /// commas, or give the option more than once.
    #[arg(long, value_name = "ID", value_delimiter = ',')]
    standard: Vec<String>,

    /// The width and height of the screen's picture in whole millimetres, for example 509x286.
    /// Needs --viewing-distance-mm.
    #[arg(
        long,
        value_name = "WIDTHxHEIGHT",
        value_parser = screen,
        requires = "viewing_distance_mm"
    )]
    screen_mm: Option<(u32, u32)>,

    /// The distance from the viewer's eyes to the screen in whole millimetres. Needs
    /// --screen-mm.
    #[arg(
        long,
        value_name = "DISTANCE",
        value_parser = millimetres,
        requires = "screen_mm"
    )]
    viewing_distance_mm: Option<u32>,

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
    /// such as 1:01:30. The part is checked as if the
    /// file began a few seconds before it, far enough back that a flash in the part counts as
    /// it does in a check of the whole file. Each verdict then covers that part only and is not
    /// the file's verdict. A warning at an edge of the part can differ from the whole file's.
    #[arg(long, value_name = "TIME", value_parser = time_range::time)]
    from: Option<Seconds>,

    /// Check only the part of the file up to TIME, written as for --from. The frame shown at
    /// TIME is checked.
    #[arg(long, value_name = "TIME", value_parser = time_range::time)]
    to: Option<Seconds>,

    /// Analyse each frame on N threads, a whole number above 0. Without it, the analysis takes
    /// one thread per processor the system offers. The verdicts are the same for every N.
    #[arg(long, value_name = "N", value_parser = threads)]
    threads: Option<NonZeroUsize>,

    /// The memory the analysis may take, in megabytes of 1,000,000 bytes, a whole number from 1
    /// to 18446744073709. Without it, the memory the system has available. A file whose analysis
    /// needs more by the command's estimate gets no verdict before the analysis starts.
    #[arg(long, value_name = "MEGABYTES", value_parser = megabytes)]
    memory_mb: Option<u64>,

    /// When to colour the summary: auto colours it when standard output is a terminal and the
    /// environment variable `NO_COLOR` is unset or empty; always and never decide it for any
    /// output. A verdict is a symbol and a word in every case.
    #[arg(long, value_name = "WHEN", value_enum, default_value_t = clap::ColorChoice::Auto)]
    color: clap::ColorChoice,

    /// Print this help. Takes no other argument.
    #[arg(long)]
    help: bool,

    /// Print the name and version. Takes no other argument.
    #[arg(long)]
    version: bool,
}

/// Reads the arguments that follow the program name.
pub fn parse(arguments: &[OsString]) -> Request {
    match arguments {
        [only] if only == "--help" => return Request::Help,
        [only] if only == "--version" => return Request::Version,
        _ => {}
    }
    let parsed = match Arguments::try_parse_from(
        std::iter::once(OsString::from("seizurecheck")).chain(arguments.iter().cloned()),
    ) {
        Ok(parsed) => parsed,
        Err(error) => return Request::Refused(clap_refusal(arguments, &error)),
    };
    if parsed.help {
        return refused("--help takes no other argument, so nothing was checked");
    }
    if parsed.version {
        return refused("--version takes no other argument, so nothing was checked");
    }
    let rule_sets = match selected(&parsed.standard) {
        Ok(rule_sets) => rule_sets,
        Err(message) => return refused(&message),
    };
    let viewing_condition = match (parsed.screen_mm, parsed.viewing_distance_mm) {
        (Some((width, height)), Some(distance)) => {
            match ViewingCondition::stated(width, height, distance) {
                Ok(condition) => condition,
                Err(error) => return refused(&error.to_string()),
            }
        }
        // clap refuses one of the two without the other.
        _ => ViewingCondition::Default,
    };
    let time_range = match time_range::range(parsed.from, parsed.to) {
        Ok(range) => range,
        Err(message) => return refused(&message),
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
    Request::Check(Check {
        presentation: if parsed.presentation.is_some() {
            seizurecheck_decode::Presentation::SpatialBobRepeat
        } else {
            seizurecheck_decode::Presentation::StoredPictures
        },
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
        memory: parsed
            .memory_mb
            .map(|megabytes| megabytes * memory::MEGABYTE),
        colour: match parsed.color {
            clap::ColorChoice::Auto => anstream::ColorChoice::Auto,
            clap::ColorChoice::Always => anstream::ColorChoice::Always,
            clap::ColorChoice::Never => anstream::ColorChoice::Never,
        },
    })
}

/// The refusal `message`, which can quote an argument, on one line.
fn refused(message: &str) -> Request {
    Request::Refused(format!("seizurecheck: {}\n", terminal::line(message)))
}

/// clap's refusal of `arguments`. clap quotes an argument in text of several lines, where a line
/// feed of the argument could not be told from clap's own. When an argument holds a control
/// character, the whole refusal is printed on one line with every control character escaped.
fn clap_refusal(arguments: &[OsString], error: &clap::Error) -> String {
    let text = error.render().to_string();
    if arguments
        .iter()
        .any(|argument| argument.to_string_lossy().chars().any(char::is_control))
    {
        format!(
            "{}\n",
            terminal::line(text.strip_suffix('\n').unwrap_or(&text))
        )
    } else {
        text
    }
}

/// The rule sets the identifiers name, in seizurecheck's order and each once. No identifier selects
/// every rule set the command offers.
fn selected(identifiers: &[String]) -> Result<Vec<RuleSet>, String> {
    let offered = mapping::offered_rule_sets();
    if identifiers.is_empty() {
        return Ok(offered);
    }
    for identifier in identifiers {
        if !offered
            .iter()
            .any(|rule_set| rule_set.id.as_str() == identifier)
        {
            let known: Vec<&str> = offered
                .iter()
                .map(|rule_set| rule_set.id.as_str())
                .collect();
            return Err(format!(
                "--standard {identifier}: the command offers no rule set with this identifier. \
                 The identifiers are: {}",
                known.join(", ")
            ));
        }
    }
    Ok(offered
        .into_iter()
        .filter(|rule_set| identifiers.iter().any(|id| id == rule_set.id.as_str()))
        .collect())
}

/// A whole number of millimetres above 0.
fn millimetres(text: &str) -> Result<u32, String> {
    match text.parse::<u32>() {
        Ok(0) | Err(_) => Err(format!(
            "{text} is not a whole number of millimetres above 0"
        )),
        Ok(value) => Ok(value),
    }
}

/// A number of threads above 0.
fn threads(text: &str) -> Result<NonZeroUsize, String> {
    text.parse::<NonZeroUsize>()
        .map_err(|_| format!("{text} is not a whole number of threads above 0"))
}

/// A whole number of megabytes from 1 to the most whose bytes fit in 64 bits.
fn megabytes(text: &str) -> Result<u64, String> {
    let most = u64::MAX / memory::MEGABYTE;
    text.parse::<u64>()
        .ok()
        .filter(|megabytes| (1..=most).contains(megabytes))
        .ok_or_else(|| format!("{text} is not a whole number of megabytes from 1 to {most}"))
}

/// A screen size as `WIDTHxHEIGHT`, each a whole number of millimetres above 0.
fn screen(text: &str) -> Result<(u32, u32), String> {
    let (width, height) = text
        .split_once('x')
        .ok_or_else(|| format!("{text} is not WIDTHxHEIGHT, for example 509x286"))?;
    Ok((millimetres(width)?, millimetres(height)?))
}

/// The usage, with the rule sets the command knows and the FFmpeg it decodes with.
pub fn help(ffmpeg_version: &str) -> String {
    let mut after = String::from("Rule sets, each checked unless --standard selects some:\n");
    let offered = mapping::offered_rule_sets();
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
    let _ = write!(
        after,
        "\nWithout --screen-mm and --viewing-distance-mm, the rule sets that limit flashes to a \
         part of the field of view assume the video fills a display of {DEFAULT_DISPLAY_WIDTH} by \
         {DEFAULT_DISPLAY_HEIGHT} CSS pixels.\n\
         \n\
         Exit codes: 0 when every checked rule set passes, 1 when at least one fails, and 2 when \
         there is no verdict, for example because the file could not be read in full or the time \
         range lies outside it. With --from or --to, the codes speak of the time range only, not of \
         the file.\n\
         \n\
         Decoding uses FFmpeg {ffmpeg_version}, built into this program. FFmpeg is free software \
         under the GNU Lesser General Public License (LGPL), version 2.1 or later: \
         https://ffmpeg.org/legal.html\n"
    );
    Arguments::command()
        .after_help(after)
        .render_help()
        .to_string()
}
