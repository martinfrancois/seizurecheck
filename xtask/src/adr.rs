//! Shape check for the decision records in `docs/adr/`.
//!
//! A record that drifts from the MADR 4 shape loses the parts a later reader
//! needs most: the options that lost and how to confirm the decision. This
//! check keeps every record in that shape. Why the records use it is in
//! `docs/adr/0001-record-decisions-as-madr-4.md`.

use std::collections::BTreeMap;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::LazyLock;

use pulldown_cmark::{Event, HeadingLevel, Options, Parser, Tag, TagEnd};
use regex::Regex;
use yaml_rust2::{Yaml, YamlLoader};

/// Where the records live, from the repository root.
pub const DIRECTORY: &str = "docs/adr";

/// The page that lists every record, from the repository root. A record it does not link is one
/// a reader of the docs never finds.
pub const INDEX: &str = "docs/README.md";

/// The file every new record is copied from. It holds placeholders on purpose
/// and is not checked as a record.
pub const TEMPLATE: &str = "adr-template.md";

const FRONT_MATTER_KEYS: [&str; 5] = ["status", "date", "decision-makers", "consulted", "informed"];
/// An empty list here says that nobody gave input, which is a valid answer.
/// Nobody deciding and nobody informed are not.
const MAY_BE_EMPTY: &str = "consulted";

const CONSIDERED_OPTIONS: Heading = Heading::new(2, "Considered Options");
const DECISION_OUTCOME: Heading = Heading::new(2, "Decision Outcome");
const PROS_AND_CONS: Heading = Heading::new(2, "Pros and Cons of the Options");
const MORE_INFORMATION: Heading = Heading::new(2, "More Information");
/// The headings every record has, in this order.
const REQUIRED_HEADINGS: [Heading; 7] = [
    Heading::new(2, "Context and Problem Statement"),
    Heading::new(2, "Decision Drivers"),
    CONSIDERED_OPTIONS,
    DECISION_OUTCOME,
    Heading::new(3, "Consequences"),
    Heading::new(3, "Confirmation"),
    PROS_AND_CONS,
];
const TITLE_LEVEL: u8 = 1;
const SUBSECTION_LEVEL: u8 = 3;

const EM_DASH: char = '\u{2014}';

fn pattern(expression: &str) -> Regex {
    Regex::new(expression).expect("the pattern is a valid regular expression")
}

static FILE_NAME: LazyLock<Regex> =
    LazyLock::new(|| pattern(r"^(\d{4})-[a-z0-9]+(?:-[a-z0-9]+)*\.md$"));
static DATE: LazyLock<Regex> = LazyLock::new(|| pattern(r"^\d{4}-\d{2}-\d{2}$"));
static SUPERSEDED: LazyLock<Regex> =
    LazyLock::new(|| pattern(r"^superseded by \[ADR (\d{4})\]\(([^)]+\.md)\)$"));
static PLACEHOLDER: LazyLock<Regex> = LazyLock::new(|| pattern(r"\{[^}\n]*\}"));
static CHOSEN_OPTION: LazyLock<Regex> = LazyLock::new(|| pattern(r#"Chosen option: "([^"]+)""#));
static VAGUE_LINK_TEXT: LazyLock<Regex> =
    LazyLock::new(|| pattern(r"(?i)^(?:#\d+|https?://\S+|(?:click )?here|(?:this )?link|this)$"));
static BARE_REFERENCE: LazyLock<Regex> =
    LazyLock::new(|| pattern(r"(?:^|[^\w./-])((?:[\w.-]+/[\w.-]+)?#\d+)\b"));
static INDEX_LINK: LazyLock<Regex> =
    LazyLock::new(|| pattern(r"\]\((?:\./)?adr/([^)\s#]+\.md)(?:#[^)\s]*)?\)"));
static BARE_GITHUB_URL: LazyLock<Regex> =
    LazyLock::new(|| pattern(r"https?://github\.com/\S+/(?:issues|pull)/\d+"));
/// A link from a record to another record in the same directory, with the number it names.
static RECORD_LINK: LazyLock<Regex> =
    LazyLock::new(|| pattern(r"^(?:\./)?(\d{4})-[a-z0-9]+(?:-[a-z0-9]+)*\.md(?:#\S*)?$"));
static INDEX_SUPERSEDED: LazyLock<Regex> =
    LazyLock::new(|| pattern(r"(?i)\bsuperseded by ADR (\d{4})"));
static INDEX_NARROWED: LazyLock<Regex> = LazyLock::new(|| pattern(r"(?i)\bnarrowed by (.*)$"));
static ADR_NUMBER: LazyLock<Regex> = LazyLock::new(|| pattern(r"\bADR (\d{4})\b"));

/// How a note under a record's title starts when a later record narrows the decision
/// (`docs/agents/specification-and-decision-records.md`).
const NARROWED_BY: &str = "Narrowed by";

/// One Markdown file of the records directory.
pub struct RecordFile {
    /// The file name without its directory.
    pub name: String,
    /// The whole file.
    pub text: String,
}

/// Reads `directory` and returns one line per problem, or nothing when every
/// record has the expected shape.
pub fn violations_in(directory: &Path) -> io::Result<Vec<String>> {
    let mut files = Vec::new();
    for (name, path) in markdown_files(directory)? {
        files.push(RecordFile {
            name,
            text: fs::read_to_string(path)?,
        });
    }
    Ok(violations(&files))
}

/// Reads the records directory and [`INDEX`] under `repository` and returns the problems
/// [`index_violations`] finds.
pub fn index_violations_in(repository: &Path) -> io::Result<Vec<String>> {
    let mut records = Vec::new();
    for (name, path) in markdown_files(&repository.join(DIRECTORY))? {
        if name != TEMPLATE {
            records.push(RecordFile {
                text: fs::read_to_string(path)?,
                name,
            });
        }
    }
    let index = fs::read_to_string(repository.join(INDEX))?;
    Ok(index_violations(&records, &index))
}

/// The name and path of each Markdown file in `directory`, sorted by name.
fn markdown_files(directory: &Path) -> io::Result<Vec<(String, PathBuf)>> {
    let mut files = Vec::new();
    for entry in fs::read_dir(directory)? {
        let path = entry?.path();
        let Some(name) = path.file_name().and_then(|name| name.to_str()) else {
            continue;
        };
        if path.is_file() && path.extension().is_some_and(|extension| extension == "md") {
            files.push((name.to_owned(), path.clone()));
        }
    }
    // read_dir order depends on the file system; the report must not.
    files.sort();
    Ok(files)
}

/// Returns one line per problem in `files`, the Markdown files of a records
/// directory including the template.
pub fn violations(files: &[RecordFile]) -> Vec<String> {
    let mut problems = Vec::new();
    if !files.iter().any(|file| file.name == TEMPLATE) {
        problems.push(format!(
            "{TEMPLATE} is missing; every new record is copied from it"
        ));
    }
    let records: Vec<&RecordFile> = files.iter().filter(|file| file.name != TEMPLATE).collect();
    let names: Vec<&str> = records.iter().map(|record| record.name.as_str()).collect();

    check_file_names(&names, &mut problems);
    for record in records {
        let mut findings = Findings {
            file: &record.name,
            problems: &mut problems,
        };
        check_record(&record.text, &names, &mut findings);
    }
    problems
}

/// Returns one line per record of `records`, the records directory without the template, that
/// `index`, the text of [`INDEX`], does not link, one per link of `index` to a record that is not
/// among them, and one per record whose entry in `index` does not say what its status and its
/// notes say: "superseded by ADR NNNN" for a superseded record, and "narrowed by" with every
/// record its "Narrowed by" notes link.
pub fn index_violations(records: &[RecordFile], index: &str) -> Vec<String> {
    let names: Vec<&str> = records.iter().map(|record| record.name.as_str()).collect();
    let linked: Vec<&str> = INDEX_LINK
        .captures_iter(index)
        .map(|captures| captures.extract::<1>().1[0])
        .collect();
    let unlinked = names
        .iter()
        .filter(|record| !linked.contains(record))
        .map(|record| format!("{record}: {INDEX} does not link this record"));
    let dangling = linked
        .iter()
        .filter(|link| !names.contains(link))
        .map(|link| format!("{INDEX} links adr/{link}, which does not exist"));
    let entries = index_entries(index);
    let disagreeing = records.iter().flat_map(|record| {
        entries
            .iter()
            .find(|(name, _)| *name == record.name)
            .map(|(_, entry)| entry_disagreements(record, entry))
            .unwrap_or_default()
    });
    unlinked.chain(dangling).chain(disagreeing).collect()
}

/// Each list item of `index` that starts with a link to a record, as the record's file name and
/// the item's text on one line.
fn index_entries(index: &str) -> Vec<(&str, String)> {
    let mut items: Vec<Vec<&str>> = Vec::new();
    for line in index.lines() {
        if line.starts_with("- ") {
            items.push(vec![line]);
        } else if line.starts_with(' ') && !line.trim().is_empty() {
            if let Some(item) = items.last_mut() {
                item.push(line);
            }
        } else {
            // A line that continues no list item ends the one before.
            items.push(Vec::new());
        }
    }
    items
        .into_iter()
        .filter_map(|lines| {
            let first = lines.first()?;
            let name = INDEX_LINK.captures(first)?.extract::<1>().1[0];
            Some((name, joined(lines)))
        })
        .collect()
}

/// The problems of `record` whose entry in the index reads `entry`.
fn entry_disagreements(record: &RecordFile, entry: &str) -> Vec<String> {
    let name = &record.name;
    let mut problems = Vec::new();
    let document = Document::parse(&record.text);
    let superseded_by = superseding_number(&document);
    let in_index = INDEX_SUPERSEDED
        .captures(entry)
        .map(|captures| captures[1].to_owned());
    match (&superseded_by, &in_index) {
        (Some(number), Some(listed)) if number == listed => {}
        (Some(number), _) => problems.push(format!(
            "{name}: superseded by ADR {number}, but its entry in {INDEX} does not say \
             \"superseded by ADR {number}\""
        )),
        (None, Some(_)) => problems.push(format!(
            "{name}: its entry in {INDEX} says superseded, but the record is accepted"
        )),
        (None, None) => {}
    }
    let narrowed_by = narrowing_numbers(&document);
    let listed: Vec<String> = INDEX_NARROWED
        .captures(entry)
        .map(|captures| {
            ADR_NUMBER
                .captures_iter(&captures[1])
                .map(|number| number[1].to_owned())
                .collect()
        })
        .unwrap_or_default();
    for number in narrowed_by.iter().filter(|number| !listed.contains(number)) {
        problems.push(format!(
            "{name}: a note under the title says ADR {number} narrows it, but its entry in \
             {INDEX} does not name ADR {number} after \"narrowed by\""
        ));
    }
    for number in listed.iter().filter(|number| !narrowed_by.contains(number)) {
        problems.push(format!(
            "{name}: its entry in {INDEX} says narrowed by ADR {number}, but no note under the \
             title starting \"{NARROWED_BY}\" links that record"
        ));
    }
    problems
}

/// The blocks between the title of `document` and its first section: the notes that point at
/// later records.
fn notes(document: &Document) -> &[Block] {
    let after_title = document
        .blocks
        .iter()
        .position(|block| block.heading_level == Some(TITLE_LEVEL))
        .map_or(document.blocks.len(), |title| title + 1);
    let rest = &document.blocks[after_title..];
    let end = rest
        .iter()
        .position(|block| block.heading_level.is_some())
        .unwrap_or(rest.len());
    &rest[..end]
}

/// The numbers of the records that the notes of `document` starting [`NARROWED_BY`] link, in
/// order and without repeats.
fn narrowing_numbers(document: &Document) -> Vec<String> {
    let mut numbers: Vec<String> = Vec::new();
    let links = notes(document)
        .iter()
        .filter(|note| note.text.starts_with(NARROWED_BY))
        .flat_map(|note| &note.links);
    for link in links {
        if let Some(captures) = RECORD_LINK.captures(link)
            && !numbers.iter().any(|number| *number == captures[1])
        {
            numbers.push(captures[1].to_owned());
        }
    }
    numbers
}

/// The number in a status of `document` that says it is superseded.
fn superseding_number(document: &Document) -> Option<String> {
    let front_matter = document.front_matter.as_deref()?;
    let metadata = YamlLoader::load_from_str(front_matter)
        .ok()?
        .into_iter()
        .next()?;
    let status = metadata["status"].as_str()?.to_owned();
    SUPERSEDED
        .captures(&status)
        .map(|captures| captures[1].to_owned())
}

fn check_file_names(names: &[&str], problems: &mut Vec<String>) {
    let mut by_number: BTreeMap<&str, Vec<&str>> = BTreeMap::new();
    for name in names {
        match FILE_NAME.captures(name) {
            Some(captures) => {
                let (_, [number]) = captures.extract();
                if number == "0000" {
                    problems.push(format!("{name}: record numbers start at 0001"));
                }
                by_number.entry(number).or_default().push(name);
            }
            None => problems.push(format!(
                "{name}: expected a file name like 0001-short-title.md"
            )),
        }
    }
    for (number, names) in by_number {
        if names.len() > 1 {
            problems.push(format!(
                "number {number} is used by several records: {}",
                names.join(", ")
            ));
        }
    }
}

/// Collects the problems of one record, each prefixed with its file name.
struct Findings<'a> {
    file: &'a str,
    problems: &'a mut Vec<String>,
}

impl Findings<'_> {
    fn add(&mut self, problem: impl AsRef<str>) {
        self.problems
            .push(format!("{}: {}", self.file, problem.as_ref()));
    }
}

fn check_record(text: &str, names: &[&str], findings: &mut Findings) {
    check_dashes(text, findings);
    let document = Document::parse(text);
    let Some(front_matter) = &document.front_matter else {
        findings.add("expected YAML front matter between two --- lines at the top");
        return;
    };
    check_front_matter(front_matter, names, findings);
    check_notes(&document, findings);
    check_headings(&document, findings);
    check_sections(&document, findings);
    check_decision_outcome(&document, findings);
    check_options(&document, findings);
    check_prose(&document, findings);
}

fn check_dashes(text: &str, findings: &mut Findings) {
    if let Some(line) = text.lines().position(|line| line.contains(EM_DASH)) {
        findings.add(format!(
            "line {} holds an em dash; use a comma or a full stop",
            line + 1
        ));
    }
}

fn check_front_matter(front_matter: &str, names: &[&str], findings: &mut Findings) {
    if PLACEHOLDER.is_match(front_matter) {
        findings.add("front matter still holds a template placeholder");
        return;
    }
    let metadata = match YamlLoader::load_from_str(front_matter) {
        Ok(documents) => documents.into_iter().next().unwrap_or(Yaml::Null),
        Err(error) => {
            findings.add(format!("front matter is not valid YAML: {error}"));
            return;
        }
    };
    for key in FRONT_MATTER_KEYS {
        let texts = scalar_texts(&metadata[key]);
        let filled = match &metadata[key] {
            Yaml::Array(items) => !items.is_empty() || key == MAY_BE_EMPTY,
            _ => texts.iter().any(|text| !text.trim().is_empty()),
        };
        if !filled {
            findings.add(format!("expected filled front matter key {key}"));
        }
        // A value may cite an issue or a pull request, so it follows the same
        // link rules as the body.
        for text in texts {
            check_references(&Document::parse(&text), findings);
        }
    }
    if let Some(status) = metadata["status"].as_str() {
        check_status(status, names, findings);
    }
    if let Some(date) = scalar_texts(&metadata["date"]).first()
        && !DATE.is_match(date)
    {
        findings.add(format!("expected date as YYYY-MM-DD, found {date}"));
    }
}

/// The scalar values of a front matter entry as text: the value itself, or
/// each item of a list.
fn scalar_texts(value: &Yaml) -> Vec<String> {
    match value {
        Yaml::String(text) | Yaml::Real(text) => vec![text.clone()],
        Yaml::Integer(number) => vec![number.to_string()],
        Yaml::Boolean(flag) => vec![flag.to_string()],
        Yaml::Array(items) => items.iter().flat_map(scalar_texts).collect(),
        _ => Vec::new(),
    }
}

fn check_status(status: &str, names: &[&str], findings: &mut Findings) {
    if status == "accepted" {
        return;
    }
    let Some(captures) = SUPERSEDED.captures(status) else {
        findings.add(format!(
            "expected status accepted or superseded by [ADR NNNN](NNNN-short-title.md), found {status}"
        ));
        return;
    };
    let (number, target) = (&captures[1], &captures[2]);
    if !names.contains(&target) {
        findings.add(format!("superseding record does not exist: {target}"));
    } else if !target.starts_with(number) {
        findings.add(format!("status names ADR {number} but links to {target}"));
    }
}

/// A superseded record's note names the record that replaces it. Every note of an accepted
/// record starts [`NARROWED_BY`], so the index can say which records narrow it.
fn check_notes(document: &Document, findings: &mut Findings) {
    let notes = notes(document);
    match superseding_number(document) {
        Some(number) => {
            let named = notes.iter().flat_map(|note| &note.links).any(|link| {
                RECORD_LINK
                    .captures(link)
                    .is_some_and(|captures| captures[1] == number)
            });
            if !named {
                findings.add(format!(
                    "a note under the title must link ADR {number}, which supersedes this record"
                ));
            }
        }
        None => {
            for note in notes
                .iter()
                .filter(|note| !note.text.starts_with(NARROWED_BY))
            {
                findings.add(format!(
                    "a note under the title of an accepted record must start \"{NARROWED_BY}\" \
                     and link the later record, found: {}",
                    note.text
                ));
            }
        }
    }
}

fn check_headings(document: &Document, findings: &mut Findings) {
    let titles = document
        .blocks
        .iter()
        .filter(|block| block.heading_level == Some(TITLE_LEVEL));
    let titles = titles.count();
    if titles != 1 {
        findings.add(format!(
            "expected exactly one title heading, found {titles}"
        ));
    }
    let mut positions = Vec::new();
    for heading in REQUIRED_HEADINGS {
        match document.position(heading) {
            Some(position) => positions.push(position),
            None => findings.add(format!("expected heading {heading}")),
        }
    }
    positions.extend(document.position(MORE_INFORMATION));
    if !positions.is_sorted() {
        let expected: Vec<String> = REQUIRED_HEADINGS.iter().map(Heading::to_string).collect();
        findings.add(format!(
            "headings are out of order; expected {}, then {MORE_INFORMATION} if the record has one",
            expected.join(", ")
        ));
    }
}

fn check_sections(document: &Document, findings: &mut Findings) {
    for heading in REQUIRED_HEADINGS {
        let empty = document
            .section(heading, heading.level)
            .is_some_and(|section| section.iter().all(|block| block.text.trim().is_empty()));
        if empty {
            findings.add(format!("section {heading} is empty"));
        }
    }
}

fn check_decision_outcome(document: &Document, findings: &mut Findings) {
    // Up to the first subsection: the sentence that names the chosen option
    // comes before Consequences and Confirmation.
    let Some(outcome) = document.section(DECISION_OUTCOME, SUBSECTION_LEVEL) else {
        return;
    };
    let outcome = joined(outcome.iter().map(|block| block.text.as_str()));
    let Some(chosen) = CHOSEN_OPTION
        .captures(&outcome)
        .map(|captures| captures[1].to_owned())
    else {
        findings.add("Decision Outcome must state the chosen option as Chosen option: \"...\"");
        return;
    };
    let considered = document.section(CONSIDERED_OPTIONS, CONSIDERED_OPTIONS.level);
    let considered = top_level_items(considered.unwrap_or_default());
    if !considered.contains(&chosen) {
        findings.add(format!(
            "chosen option \"{chosen}\" is not one of the Considered Options"
        ));
    }
}

fn check_options(document: &Document, findings: &mut Findings) {
    let Some(section) = document.section(PROS_AND_CONS, PROS_AND_CONS.level) else {
        return;
    };
    let options: Vec<usize> = (0..section.len())
        .filter(|&index| section[index].heading_level == Some(SUBSECTION_LEVEL))
        .collect();
    if options.is_empty() {
        findings.add("Pros and Cons of the Options has no option subsection");
    }
    for index in options {
        // Bullets judge an option. A reader needs a sentence first that says
        // what the option is.
        let opens_with_sentence = section
            .get(index + 1)
            .is_some_and(|next| next.heading_level.is_none() && next.list_item.is_none());
        if !opens_with_sentence {
            findings.add(format!(
                "option \"{}\" must open with a sentence saying what it is",
                section[index].text
            ));
        }
    }
}

fn check_prose(document: &Document, findings: &mut Findings) {
    let placeholder = document
        .blocks
        .iter()
        .map(|block| block.prose.as_str())
        .chain([document.link_prose.as_str()])
        .find_map(|text| PLACEHOLDER.find(text));
    if let Some(placeholder) = placeholder {
        findings.add(format!(
            "still holds a template placeholder: {}",
            placeholder.as_str()
        ));
    }
    check_references(document, findings);
}

/// Issues and pull requests are cited as links whose text says what they point
/// to, so a record stays readable outside GitHub.
fn check_references(document: &Document, findings: &mut Findings) {
    for link_text in &document.link_texts {
        if VAGUE_LINK_TEXT.is_match(link_text.trim()) {
            findings.add(format!(
                "link text must say what it points to, not [{link_text}]"
            ));
        }
    }
    for block in &document.blocks {
        if let Some(captures) = BARE_REFERENCE.captures(&block.prose) {
            findings.add(format!(
                "cite issues and pull requests as full Markdown links, not {}",
                &captures[1]
            ));
            return;
        }
        if BARE_GITHUB_URL.is_match(&block.prose) {
            findings.add("cite issues and pull requests as full Markdown links, not a bare URL");
            return;
        }
    }
}

/// A heading of the record shape: its depth and its exact text.
#[derive(Clone, Copy)]
struct Heading {
    level: u8,
    text: &'static str,
}

impl Heading {
    const fn new(level: u8, text: &'static str) -> Self {
        Self { level, text }
    }
}

impl std::fmt::Display for Heading {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            formatter,
            "{} {}",
            "#".repeat(usize::from(self.level)),
            self.text
        )
    }
}

/// A heading, a paragraph, a code block or the text of a list item.
#[derive(Default)]
struct Block {
    /// 1 to 6 for a heading, nothing for any other block.
    heading_level: Option<u8>,
    /// The number of the outermost list item this block sits in, counted over
    /// the document. Blocks of one item share it.
    list_item: Option<usize>,
    /// Whether the block sits in a list inside a list item.
    nested: bool,
    /// Everything a reader sees, code included.
    text: String,
    /// The text outside code and outside link texts: where a placeholder or a
    /// bare reference would be a mistake.
    prose: String,
    /// The destination of each link in the block.
    links: Vec<String>,
}

/// A record as the checks need it: the front matter and a flat run of blocks.
#[derive(Default)]
struct Document {
    front_matter: Option<String>,
    blocks: Vec<Block>,
    link_texts: Vec<String>,
    /// The link texts without their code, one per line: a placeholder there
    /// is a mistake too.
    link_prose: String,
}

impl Document {
    fn parse(markdown: &str) -> Self {
        let mut reader = Reader::default();
        for event in Parser::new_ext(markdown, Options::ENABLE_YAML_STYLE_METADATA_BLOCKS) {
            reader.read(event);
        }
        reader.close_block();
        reader.document
    }

    fn position(&self, heading: Heading) -> Option<usize> {
        self.blocks.iter().position(|block| {
            block.heading_level == Some(heading.level) && block.text == heading.text
        })
    }

    /// The blocks after `heading` up to the next heading of depth `until` or
    /// above, or nothing when the record lacks the heading.
    fn section(&self, heading: Heading, until: u8) -> Option<&[Block]> {
        let rest = &self.blocks[self.position(heading)? + 1..];
        let end = rest
            .iter()
            .position(|block| block.heading_level.is_some_and(|level| level <= until))
            .unwrap_or(rest.len());
        Some(&rest[..end])
    }
}

/// Turns the parser's events into the blocks of a [`Document`].
#[derive(Default)]
struct Reader {
    document: Document,
    open: Option<Block>,
    in_front_matter: bool,
    in_code_block: bool,
    link_text: Option<String>,
    list_depth: usize,
    items_seen: usize,
}

impl Reader {
    fn read(&mut self, event: Event) {
        match event {
            Event::Start(Tag::MetadataBlock(_)) => self.in_front_matter = true,
            Event::End(TagEnd::MetadataBlock(_)) => self.in_front_matter = false,
            Event::Text(text) if self.in_front_matter => {
                self.document
                    .front_matter
                    .get_or_insert_default()
                    .push_str(&text);
            }
            Event::Start(Tag::Heading { level, .. }) => {
                self.open_block().heading_level = Some(depth(level));
            }
            Event::Start(Tag::Paragraph) => {
                self.open_block();
            }
            Event::Start(Tag::CodeBlock(_)) => {
                self.open_block();
                self.in_code_block = true;
            }
            Event::End(TagEnd::CodeBlock) => {
                self.in_code_block = false;
                self.close_block();
            }
            Event::Start(Tag::List(_)) => {
                self.close_block();
                self.list_depth += 1;
            }
            Event::End(TagEnd::List(_)) => {
                self.close_block();
                self.list_depth -= 1;
            }
            Event::Start(Tag::Item) => {
                self.close_block();
                if self.list_depth == 1 {
                    self.items_seen += 1;
                }
            }
            Event::End(TagEnd::Heading(_) | TagEnd::Paragraph | TagEnd::Item) => self.close_block(),
            Event::Start(Tag::Link { dest_url, .. }) => {
                let block = match &mut self.open {
                    Some(block) => block,
                    None => self.open_block(),
                };
                block.links.push(dest_url.into_string());
                self.link_text = Some(String::new());
            }
            Event::End(TagEnd::Link) => {
                self.document.link_texts.extend(self.link_text.take());
                self.document.link_prose.push('\n');
            }
            Event::Text(text) => self.push(&text, !self.in_code_block),
            Event::Code(code) => self.push(&code, false),
            Event::SoftBreak | Event::HardBreak => self.push(" ", true),
            // Comments and other raw HTML show the reader nothing.
            _ => {}
        }
    }

    /// Closes the open block, if any, and starts a new one.
    fn open_block(&mut self) -> &mut Block {
        if self.open.is_some() {
            self.close_block();
        }
        self.open.insert(Block {
            list_item: (self.list_depth > 0).then_some(self.items_seen),
            nested: self.list_depth > 1,
            ..Block::default()
        })
    }

    fn close_block(&mut self) {
        self.document.blocks.extend(self.open.take());
    }

    fn push(&mut self, text: &str, is_prose: bool) {
        let in_link = match &mut self.link_text {
            Some(link_text) => {
                link_text.push_str(text);
                if is_prose {
                    self.document.link_prose.push_str(text);
                }
                true
            }
            None => false,
        };
        // Text can arrive with no block open: a list item whose text is not
        // wrapped in a paragraph starts its block here.
        let block = match &mut self.open {
            Some(block) => block,
            None => self.open_block(),
        };
        block.text.push_str(text);
        if is_prose && !in_link {
            block.prose.push_str(text);
        }
    }
}

fn depth(level: HeadingLevel) -> u8 {
    match level {
        HeadingLevel::H1 => 1,
        HeadingLevel::H2 => 2,
        HeadingLevel::H3 => 3,
        HeadingLevel::H4 => 4,
        HeadingLevel::H5 => 5,
        HeadingLevel::H6 => 6,
    }
}

/// The text of each outermost list item in `blocks`, on one line.
fn top_level_items(blocks: &[Block]) -> Vec<String> {
    let mut items: BTreeMap<usize, Vec<&str>> = BTreeMap::new();
    for block in blocks.iter().filter(|block| !block.nested) {
        if let Some(item) = block.list_item {
            items.entry(item).or_default().push(&block.text);
        }
    }
    items.into_values().map(joined).collect()
}

/// `parts` as one line with single spaces, so a wrapped sentence compares
/// equal to the same sentence on one line.
fn joined<'a>(parts: impl IntoIterator<Item = &'a str>) -> String {
    let words: Vec<&str> = parts.into_iter().flat_map(str::split_whitespace).collect();
    words.join(" ")
}

#[cfg(test)]
mod tests {
    use super::{RecordFile, TEMPLATE, index_violations, violations};

    const VALID: &str = "\
---
status: accepted
date: 2026-11-13
decision-makers: [martinfrancois]
consulted: [Maintainers]
informed: [Future maintainers]
---

# Keep the sample decision

## Context and Problem Statement

A sample problem that needs a decision.

## Decision Drivers

* A sample driver.

## Considered Options

* Keep the sample
* Drop the sample

## Decision Outcome

Chosen option: \"Keep the sample\", because it is the sample.

### Consequences

* Good, because the sample exists.

### Confirmation

Run the sample test.

## Pros and Cons of the Options

### Keep the sample

Keeping means the sample file stays in the repository.

* Good, because it is simple.

### Drop the sample

Dropping means the sample file is deleted.

* Bad, because nothing is left.

## More Information

See [GitHub issue 1](https://github.com/example/project/issues/1).
";

    const NAME: &str = "0001-keep-the-sample.md";

    fn file(name: &str, text: &str) -> RecordFile {
        RecordFile {
            name: name.to_owned(),
            text: text.to_owned(),
        }
    }

    fn template() -> RecordFile {
        file(TEMPLATE, "# {short title}\n")
    }

    /// The problems of a directory that holds the template and one record.
    fn problems(record: &str) -> Vec<String> {
        violations(&[file(NAME, record), template()])
    }

    fn assert_accepted(record: &str) {
        assert_eq!(problems(record), Vec::<String>::new());
    }

    fn assert_reported(record: &str, fragment: &str) {
        let problems = problems(record);
        assert!(
            problems.iter().any(|problem| problem.contains(fragment)),
            "expected a problem containing {fragment:?}, found {problems:?}"
        );
    }

    /// `VALID` with the first occurrence of `from` replaced, failing loudly
    /// when `from` is missing so a test cannot pass on an unchanged sample.
    fn valid_with(from: &str, to: &str) -> String {
        assert!(VALID.contains(from), "the sample holds no {from:?}");
        VALID.replacen(from, to, 1)
    }

    const INDEX_TEXT: &str = "\
## Decision records

- [ADR 0001](adr/0001-keep-the-sample.md): keep the sample
- [ADR 0002](adr/0002-drop-the-other.md): drop the
  other
";

    /// Accepted records without notes, named `names`.
    fn accepted(names: &[&str]) -> Vec<RecordFile> {
        names.iter().map(|name| file(name, VALID)).collect()
    }

    /// `VALID` with `note` under its title.
    fn with_note(note: &str) -> String {
        valid_with(
            "# Keep the sample decision\n",
            &format!("# Keep the sample decision\n\n{note}\n"),
        )
    }

    const NARROWED_BY_0002: &str =
        "Narrowed by [ADR 0002](0002-drop-the-other.md): the sample is kept on Mondays only.";

    /// The index problems of the sample record, with `record` as its text and `entry` as its
    /// entry, next to an accepted record 0002.
    fn index_problems(record: &str, entry: &str) -> Vec<String> {
        let records = [file(NAME, record), file("0002-drop-the-other.md", VALID)];
        let index = format!(
            "- [ADR 0001](adr/0001-keep-the-sample.md): {entry}\n\
             - [ADR 0002](adr/0002-drop-the-other.md): drop the other\n"
        );
        index_violations(&records, &index)
    }

    #[test]
    fn accepts_an_index_that_links_every_record() {
        let records = accepted(&[NAME, "0002-drop-the-other.md"]);
        assert_eq!(index_violations(&records, INDEX_TEXT), Vec::<String>::new());
    }

    #[test]
    fn reports_a_record_the_index_does_not_link() {
        let records = accepted(&[NAME, "0002-drop-the-other.md", "0004-add-a-third.md"]);
        assert_eq!(
            index_violations(&records, INDEX_TEXT),
            ["0004-add-a-third.md: docs/README.md does not link this record"]
        );
    }

    #[test]
    fn counts_a_link_to_a_section_of_a_record_and_a_link_from_the_current_directory() {
        let index = "- [ADR 0001](./adr/0001-keep-the-sample.md#context): keep\n\
                     - [ADR 0002](adr/0002-drop-the-other.md#decision-outcome): drop\n";
        assert_eq!(
            index_violations(&accepted(&[NAME, "0002-drop-the-other.md"]), index),
            Vec::<String>::new()
        );
    }

    #[test]
    fn reports_an_index_link_to_a_record_that_does_not_exist() {
        assert_eq!(
            index_violations(&accepted(&[NAME]), INDEX_TEXT),
            ["docs/README.md links adr/0002-drop-the-other.md, which does not exist"]
        );
    }

    #[test]
    fn accepts_a_superseded_record_whose_entry_says_so() {
        let record = valid_with(
            "status: accepted",
            "status: superseded by [ADR 0002](0002-drop-the-other.md)",
        );
        assert_eq!(
            index_problems(&record, "keep the sample, superseded by ADR 0002"),
            Vec::<String>::new()
        );
    }

    #[test]
    fn reports_a_superseded_record_whose_entry_does_not_say_so() {
        let record = valid_with(
            "status: accepted",
            "status: superseded by [ADR 0002](0002-drop-the-other.md)",
        );
        assert_eq!(
            index_problems(&record, "keep the sample, narrowed by ADR 0002"),
            [
                "0001-keep-the-sample.md: superseded by ADR 0002, but its entry in docs/README.md \
                 does not say \"superseded by ADR 0002\"",
                "0001-keep-the-sample.md: its entry in docs/README.md says narrowed by ADR 0002, \
                 but no note under the title starting \"Narrowed by\" links that record"
            ]
        );
    }

    #[test]
    fn reports_an_accepted_record_whose_entry_says_superseded() {
        assert_eq!(
            index_problems(VALID, "keep the sample, superseded by ADR 0002"),
            [
                "0001-keep-the-sample.md: its entry in docs/README.md says superseded, but the \
              record is accepted"
            ]
        );
    }

    #[test]
    fn accepts_a_narrowed_record_whose_entry_names_every_narrowing_record() {
        let record = with_note(&format!(
            "{NARROWED_BY_0002}\n\nNarrowed by [ADR 0003](0003-add-a-third.md) and\n\
             [ADR 0004](./0004-add-a-fourth.md#decision-outcome): on Tuesdays too."
        ));
        assert_eq!(
            index_problems(
                &record,
                "keep the\n  sample, narrowed by ADR 0002, ADR 0003 and\n  ADR 0004"
            ),
            Vec::<String>::new()
        );
    }

    #[test]
    fn reports_a_narrowed_record_whose_entry_does_not_name_the_narrowing_record() {
        assert_eq!(
            index_problems(&with_note(NARROWED_BY_0002), "keep the sample"),
            [
                "0001-keep-the-sample.md: a note under the title says ADR 0002 narrows it, but its \
              entry in docs/README.md does not name ADR 0002 after \"narrowed by\""
            ]
        );
    }

    #[test]
    fn reports_an_entry_that_names_a_record_no_note_links() {
        assert_eq!(
            index_problems(VALID, "keep the sample, narrowed by ADR 0002"),
            [
                "0001-keep-the-sample.md: its entry in docs/README.md says narrowed by ADR 0002, \
              but no note under the title starting \"Narrowed by\" links that record"
            ]
        );
    }

    #[test]
    fn reads_only_the_entry_of_each_record() {
        // The entry of 0002 says narrowed, the sample's does not, and the sample has no note.
        let records = accepted(&[NAME, "0002-drop-the-other.md"]);
        let index = "- [ADR 0001](adr/0001-keep-the-sample.md): keep the sample\n\
                     - [ADR 0002](adr/0002-drop-the-other.md): drop the other, narrowed by ADR \
                     0001\n";
        assert_eq!(
            index_violations(&records, index),
            [
                "0002-drop-the-other.md: its entry in docs/README.md says narrowed by ADR 0001, but \
              no note under the title starting \"Narrowed by\" links that record"
            ]
        );
    }

    #[test]
    fn accepts_a_note_that_starts_narrowed_by() {
        assert_accepted(&with_note(NARROWED_BY_0002));
    }

    #[test]
    fn reports_a_note_of_an_accepted_record_that_does_not_start_narrowed_by() {
        let record =
            with_note("[ADR 0002](0002-drop-the-other.md) keeps the sample on Mondays only.");
        assert_reported(
            &record,
            "a note under the title of an accepted record must start \"Narrowed by\"",
        );
    }

    #[test]
    fn reports_a_superseded_record_whose_note_does_not_link_its_successor() {
        let record = with_note("A later record replaces this decision.").replacen(
            "status: accepted",
            "status: superseded by [ADR 0002](0002-drop-the-sample.md)",
            1,
        );
        let problems = violations(&[
            file(NAME, &record),
            file("0002-drop-the-sample.md", VALID),
            template(),
        ]);
        assert_eq!(
            problems,
            [
                "0001-keep-the-sample.md: a note under the title must link ADR 0002, which \
              supersedes this record"
            ]
        );
    }

    #[test]
    fn accepts_the_sample_record_and_skips_the_template() {
        assert_accepted(VALID);
    }

    #[test]
    fn reports_a_missing_template() {
        let problems = violations(&[file(NAME, VALID)]);
        assert!(
            problems
                .iter()
                .any(|problem| problem.contains("adr-template.md is missing"))
        );
    }

    #[test]
    fn names_the_file_of_each_problem() {
        let record = valid_with("status: accepted", "status: proposed");
        assert_reported(&record, "0001-keep-the-sample.md: ");
    }

    #[test]
    fn reports_missing_front_matter() {
        let body = VALID
            .split_once("---\n\n")
            .expect("the sample has front matter")
            .1;
        assert_reported(body, "expected YAML front matter");
    }

    #[test]
    fn reports_front_matter_that_is_not_yaml() {
        let record = valid_with("status: accepted", "status: [accepted");
        assert_reported(&record, "front matter is not valid YAML");
    }

    #[test]
    fn reports_a_missing_front_matter_key() {
        let record = valid_with("informed: [Future maintainers]\n", "");
        assert_reported(&record, "expected filled front matter key informed");
    }

    #[test]
    fn reports_an_empty_decision_makers_list() {
        let record = valid_with("decision-makers: [martinfrancois]", "decision-makers: []");
        assert_reported(&record, "expected filled front matter key decision-makers");
    }

    #[test]
    fn reports_an_empty_informed_list() {
        let record = valid_with("informed: [Future maintainers]", "informed: []");
        assert_reported(&record, "expected filled front matter key informed");
    }

    #[test]
    fn accepts_an_empty_consulted_list() {
        assert_accepted(&valid_with("consulted: [Maintainers]", "consulted: []"));
    }

    #[test]
    fn reports_a_placeholder_in_the_front_matter() {
        let record = valid_with(
            "decision-makers: [martinfrancois]",
            "decision-makers: {list everyone involved in the decision}",
        );
        assert_reported(&record, "front matter still holds a template placeholder");
    }

    #[test]
    fn reports_an_unknown_status() {
        let record = valid_with("status: accepted", "status: proposed");
        assert_reported(&record, "expected status accepted or superseded by");
    }

    #[test]
    fn reports_a_superseding_record_that_does_not_exist() {
        let record = valid_with(
            "status: accepted",
            "status: superseded by [ADR 0002](0002-missing.md)",
        );
        assert_reported(
            &record,
            "superseding record does not exist: 0002-missing.md",
        );
    }

    #[test]
    fn reports_a_superseding_link_whose_number_differs_from_its_file() {
        let record = valid_with(
            "status: accepted",
            "status: superseded by [ADR 0003](0002-drop-the-sample.md)",
        );
        let problems = violations(&[
            file(NAME, &record),
            file("0002-drop-the-sample.md", VALID),
            template(),
        ]);
        assert!(
            problems
                .iter()
                .any(|problem| problem.contains("names ADR 0003 but links to")),
            "found {problems:?}"
        );
    }

    #[test]
    fn accepts_a_superseding_record_that_exists() {
        let record = with_note("[ADR 0002](0002-drop-the-sample.md) replaces this decision.")
            .replacen(
                "status: accepted",
                "status: superseded by [ADR 0002](0002-drop-the-sample.md)",
                1,
            );
        let problems = violations(&[
            file(NAME, &record),
            file("0002-drop-the-sample.md", VALID),
            template(),
        ]);
        assert_eq!(problems, Vec::<String>::new());
    }

    #[test]
    fn reports_a_malformed_date() {
        let record = valid_with("date: 2026-11-13", "date: November 2026");
        assert_reported(&record, "expected date as YYYY-MM-DD");
    }

    #[test]
    fn reports_a_second_title() {
        let record = valid_with(
            "## More Information",
            "# Another title\n\n## More Information",
        );
        assert_reported(&record, "expected exactly one title heading, found 2");
    }

    #[test]
    fn reports_a_missing_heading() {
        let record = valid_with("### Confirmation\n\nRun the sample test.\n\n", "");
        assert_reported(&record, "expected heading ### Confirmation");
    }

    #[test]
    fn reports_a_heading_out_of_order() {
        let record = valid_with("## Decision Drivers\n\n* A sample driver.\n\n", "").replacen(
            "## Pros and Cons of the Options",
            "## Decision Drivers\n\n* A sample driver.\n\n## Pros and Cons of the Options",
            1,
        );
        assert_reported(
            &record,
            "headings are out of order; expected ## Context and Problem Statement, ## Decision Drivers,",
        );
    }

    #[test]
    fn reports_more_information_before_a_required_heading() {
        let record = valid_with("## More Information\n\nSee [GitHub issue 1](https://github.com/example/project/issues/1).\n", "")
            .replacen(
                "## Pros and Cons of the Options",
                "## More Information\n\nMore.\n\n## Pros and Cons of the Options",
                1,
            );
        assert_reported(&record, "then ## More Information if the record has one");
    }

    #[test]
    fn reports_an_empty_section() {
        let record = valid_with(
            "### Confirmation\n\nRun the sample test.\n",
            "### Confirmation\n",
        );
        assert_reported(&record, "section ### Confirmation is empty");
    }

    #[test]
    fn reports_a_section_that_holds_only_a_comment() {
        let record = valid_with("* A sample driver.", "<!-- drivers go here -->");
        assert_reported(&record, "section ## Decision Drivers is empty");
    }

    #[test]
    fn reports_an_outcome_without_a_chosen_option() {
        let record = valid_with(
            "Chosen option: \"Keep the sample\", because it is the sample.",
            "We keep the sample.",
        );
        assert_reported(&record, "Decision Outcome must state the chosen option");
    }

    #[test]
    fn reports_a_chosen_option_that_is_not_a_considered_option() {
        let record = valid_with(
            "Chosen option: \"Keep the sample\"",
            "Chosen option: \"Keep a sample\"",
        );
        assert_reported(
            &record,
            "chosen option \"Keep a sample\" is not one of the Considered Options",
        );
    }

    #[test]
    fn accepts_a_chosen_option_wrapped_over_two_lines() {
        let record = valid_with("* Keep the sample\n", "* Keep the sample,\n  for good\n")
            .replacen(
                "Chosen option: \"Keep the sample\"",
                "Chosen option: \"Keep the sample,\nfor good\"",
                1,
            );
        assert_accepted(&record);
    }

    #[test]
    fn accepts_a_chosen_option_that_holds_inline_code() {
        let record = valid_with("* Keep the sample\n", "* Keep the sample in `docs/adr/`\n")
            .replacen(
                "Chosen option: \"Keep the sample\"",
                "Chosen option: \"Keep the sample in `docs/adr/`\"",
                1,
            );
        assert_accepted(&record);
    }

    #[test]
    fn reports_pros_and_cons_without_an_option() {
        let start = VALID
            .find("### Keep the sample")
            .expect("the sample has options");
        let end = VALID
            .find("## More Information")
            .expect("the sample has more information");
        let record = format!("{}Both are fine.\n\n{}", &VALID[..start], &VALID[end..]);
        assert_reported(
            &record,
            "Pros and Cons of the Options has no option subsection",
        );
    }

    #[test]
    fn reports_an_option_that_opens_with_a_bullet() {
        let record = valid_with(
            "Keeping means the sample file stays in the repository.\n\n",
            "",
        );
        assert_reported(
            &record,
            "option \"Keep the sample\" must open with a sentence saying what it is",
        );
    }

    #[test]
    fn reports_a_template_placeholder() {
        let record = valid_with(
            "\"Keep the sample\", because it is the sample.",
            "\"Keep the sample\", because {justification}.",
        );
        assert_reported(
            &record,
            "still holds a template placeholder: {justification}",
        );
    }

    #[test]
    fn reports_a_template_placeholder_as_link_text() {
        let record = valid_with("[GitHub issue 1]", "[{title of the issue}]");
        assert_reported(
            &record,
            "still holds a template placeholder: {title of the issue}",
        );
    }

    #[test]
    fn accepts_braces_in_inline_code() {
        let record = valid_with(
            "Run the sample test.",
            "Run it with `${{ github.token }}` and an empty `{}`.",
        );
        assert_accepted(&record);
    }

    #[test]
    fn accepts_braces_in_inline_code_of_a_link_text() {
        assert_accepted(&valid_with("[GitHub issue 1]", "[the `{}` case]"));
    }

    #[test]
    fn ignores_headings_and_braces_in_a_fenced_code_block() {
        let record = valid_with(
            "Run the sample test.\n",
            "Run the sample test:\n\n```bash\n# {not a title}\ncargo test\n```\n",
        );
        assert_accepted(&record);
    }

    #[test]
    fn reports_a_bare_issue_number() {
        let record = valid_with("A sample driver.", "Asked for in #1.");
        assert_reported(
            &record,
            "cite issues and pull requests as full Markdown links, not #1",
        );
    }

    #[test]
    fn reports_a_bare_issue_number_of_another_repository() {
        let record = valid_with("A sample driver.", "Asked for in example/project#12.");
        assert_reported(
            &record,
            "cite issues and pull requests as full Markdown links, not example/project#12",
        );
    }

    #[test]
    fn reports_a_bare_issue_number_in_the_front_matter() {
        let record = valid_with("consulted: [Maintainers]", "consulted: [\"issue #12\"]");
        assert_reported(
            &record,
            "cite issues and pull requests as full Markdown links, not #12",
        );
    }

    #[test]
    fn accepts_a_full_link_in_the_front_matter() {
        let record = valid_with(
            "consulted: [Maintainers]",
            "consulted: [\"[GitHub issue #12](https://github.com/example/project/issues/12)\"]",
        );
        assert_accepted(&record);
    }

    #[test]
    fn accepts_a_url_whose_fragment_is_a_number() {
        let record = valid_with("A sample driver.", "See https://example.com/page#1 first.");
        assert_accepted(&record);
    }

    #[test]
    fn reports_a_bare_github_url() {
        let record = valid_with(
            "A sample driver.",
            "See https://github.com/example/project/pull/2 first.",
        );
        assert_reported(&record, "not a bare URL");
    }

    #[test]
    fn reports_an_issue_number_as_link_text() {
        let record = valid_with("[GitHub issue 1]", "[#1]");
        assert_reported(&record, "link text must say what it points to, not [#1]");
    }

    #[test]
    fn reports_a_url_as_link_text() {
        let record = valid_with(
            "[GitHub issue 1]",
            "[https://github.com/example/project/issues/1]",
        );
        assert_reported(&record, "link text must say what it points to");
    }

    #[test]
    fn reports_here_as_link_text() {
        let record = valid_with("[GitHub issue 1]", "[here]");
        assert_reported(&record, "link text must say what it points to, not [here]");
    }

    #[test]
    fn reports_an_em_dash() {
        let record = valid_with("A sample driver.", "A sample driver \u{2014} with a dash.");
        assert_reported(&record, "holds an em dash");
    }

    #[test]
    fn reports_a_number_used_twice() {
        let problems = violations(&[
            file("0001-keep-another-sample.md", VALID),
            file(NAME, VALID),
            template(),
        ]);
        assert!(
            problems.iter().any(|problem| problem.contains(
                "number 0001 is used by several records: 0001-keep-another-sample.md, 0001-keep-the-sample.md"
            )),
            "found {problems:?}"
        );
    }

    #[test]
    fn reports_a_bad_file_name() {
        let problems = violations(&[file("1-Keep Sample.md", VALID), template()]);
        assert!(
            problems
                .iter()
                .any(|problem| problem.contains("expected a file name like 0001-short-title.md")),
            "found {problems:?}"
        );
    }

    #[test]
    fn reports_the_number_zero() {
        let problems = violations(&[file("0000-keep-the-sample.md", VALID), template()]);
        assert!(
            problems
                .iter()
                .any(|problem| problem.contains("record numbers start at 0001")),
            "found {problems:?}"
        );
    }
}
