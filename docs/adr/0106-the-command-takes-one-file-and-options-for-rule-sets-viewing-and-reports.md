---
status: accepted
date: 2026-11-14
decision-makers: ["implementing coding agent, under martinfrancois's autonomy rule of 2026-11-13"]
consulted: []
informed: [martinfrancois, Future maintainers and coding agents working on this repository]
---

# The command takes one file and options for rule sets, viewing and reports

Narrowed by [ADR 0356](0356-a-run-writes-the-html-report-without-being-asked.md): without `--html` a run writes the HTML report in the working
directory or the temporary directory, and `--no-html` turns it off.

Narrowed by [ADR 0369](0369-a-screen-and-a-distance-are-stated-with-their-units.md): the viewing
condition is stated with `--screen` and `--distance`, each value with its unit.

Narrowed by [ADR 0370](0370-a-file-can-be-checked-at-the-size-a-web-page-shows-it.md): `--shown-at`
states the size in CSS pixels at which a web page shows the file, in place of a screen and a
distance.

Narrowed by [ADR 0521](0521-a-refused-file-and-an-unfinished-run-have-exit-codes-of-their-own.md): a
request the command can't carry out ends with code 3.

Narrowed by [ADR 0523](0523-an-identifier-of-a-rule-set-names-the-document-and-the-rule.md):
`--rule-set` selects the rule sets by their identifiers.

Narrowed by [ADR 0731](0731-an-identifier-of-a-rule-set-names-one-edition-and-never-moves.md): each
identifier names one edition, such as `ofcom-2017`.

## Context and Problem Statement

[ADR 0027](0027-command-defaults-exit-codes-and-report.md) fixed what the command does by
default: every rule set, exit codes 0, 1 and 2, a summary on standard output, reports on request.
It left open how a user names rule sets, states a screen, and asks for a report, and how the
options are parsed. A script will call the command with these options, so they are hard to change
once released. Which options does `seizurecheck` take, and how are they read?

## Decision Drivers

* A script must be able to name a rule set by a name that does not change between releases.
* A request the command can't carry out in full must end with exit code 2, never with 0.
* `--help` and `--version` must not hide a check: `seizurecheck --help video.mp4` must not look
  like a check that printed nothing.
* The list of rule sets in the help must follow the core, so a new rule set needs no change here.
* Parsing should come from an established library, not hand-written code.

## Considered Options

* clap with its own `--help` and `--version` switched off, identifiers from the core
* clap with its built-in `--help` and `--version`
* Hand-written parsing of the arguments

## Decision Outcome

Chosen option: "clap with its own `--help` and `--version` switched off, identifiers from the
core", because it is the only option that parses with a maintained library and still ends
`--help video.mp4` with code 2.

* One file per run. Two files, no file or an unknown option end the run with code 2 and the
  usage error on standard error.
* `--standard ID` selects rule sets by the identifier `RuleSetId::as_str` gives, for example
  `itu-r-bt1702-3` or `wcag-2-3-1`. It takes a comma-separated list and may be repeated. The
  selection is analysed in the order of `RULE_SETS`, each rule set once. An unknown identifier
  ends the run with code 2 before the file is read, and the message lists the identifiers.
* `--screen-mm WIDTHxHEIGHT` and `--viewing-distance-mm DISTANCE` state the viewing condition of
  [ADR 0070](0070-a-stated-viewing-condition-is-a-screen-in-millimetres-seen-head-on.md), in
  whole millimetres above 0. Each needs the other.
* `--json PATH` and `--html PATH` write the reports. `--json -` writes the JSON report to standard
  output in place of the summary. `--html -` is refused: an HTML page on standard output would
  mix with nothing a script reads.
* `--help` and `--version` work only alone. With any other argument they end the run with
  code 2 and say that they take no other argument.
* The help lists every rule set of `RULE_SETS` with its identifier, name and edition.

### Consequences

* Good, because a script names a rule set by an identifier pinned by a test in
  `crates/seizurecheck-core/tests/rule_set.rs`.
* Good, because a rule set added to the core appears in `--help` and in `--standard` with no
  change to the command.
* Bad, because the help text is put together by hand around clap's list of options, so its
  layout differs a little from clap's default.

### Confirmation

`crates/seizurecheck-cli/tests/cli.rs`: `help_with_a_file_checks_nothing`,
`version_flag_with_a_file_checks_nothing`, `an_unknown_rule_set_lists_the_known_identifiers`,
`a_screen_needs_a_distance_and_a_distance_a_screen`, and in
`crates/seizurecheck-cli/tests/reports.rs` `every_rule_set_is_reported_in_seizurecheck_s_order_once`.

## Pros and Cons of the Options

### clap with its own `--help` and `--version` switched off, identifiers from the core

clap 4.6.7 with the derive feature parses the options. `disable_help_flag` and
`disable_version_flag` remove its own flags, and two plain flags of the same names take their
place. The command answers `--help` or `--version` as the only argument itself and refuses either
one next to anything else.

* Good, because clap is maintained, has more than 15,000 stars and gives errors with the usage.
* Good, because the exit code of every path is decided by seizurecheck's code.
* Neutral, because clap's colour feature is off: errors and help are plain text.

### clap with its built-in `--help` and `--version`

clap prints help or the version and exits with 0 as soon as it sees the flag, whatever else the
command line holds.

* Good, because it needs no code.
* Bad, because `seizurecheck --help video.mp4` would exit with 0 having checked nothing, which a
  script could read as a pass.

### Hand-written parsing of the arguments

A loop over the arguments, as the skeleton had for `--version`.

* Good, because it adds no dependency.
* Bad, because `--option=value`, repeated options, value errors and the usage text would all be
  code to write and test, against the rule to prefer an established library.

## More Information

clap 4.6.7 was released on 2026-09-14. Its new entries in `Cargo.lock` are `clap_builder` 4.6.7,
`clap_derive` 4.6.7, `clap_lex` 1.1.1, `anstyle` 1.0.14 and `heck` 0.5.0, all older than seven
days. `syn` 3, which `clap_derive` needs, was in the lock file already.
