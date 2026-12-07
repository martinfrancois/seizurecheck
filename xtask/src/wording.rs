//! Keeps "the owner" out of the repository's text.
//!
//! The docs name martinfrancois where they record what he decided or said, and say "the
//! maintainer" in a rule for whoever has that role. A doc that says "the owner" leaves the reader
//! to guess which of the two it means. Why: `docs/adr/0361-the-docs-name-martinfrancois-for-his-decisions-and-the-maintainer-for-role-rules.md`.

use std::fs;
use std::io;
use std::path::Path;
use std::sync::LazyLock;

use regex::Regex;

/// Paths from the repository root whose wording is not this project's: licence texts, vendored
/// files, and this check with its tests.
const SKIPPED: [&str; 4] = [
    "LICENSE",
    "release/THIRD-PARTY.txt",
    "crates/seizurecheck-testgen/vendor/pse-test-media",
    "xtask/src/wording.rs",
];

/// Directories that hold build output or the state of a tool, wherever they are.
const UNCHECKED_DIRECTORIES: [&str; 6] =
    [".git", "target", "dist", "corpus", "artifacts", "coverage"];

fn pattern(expression: &str) -> Regex {
    Regex::new(expression).expect("the pattern is a valid regular expression")
}

static WORD: LazyLock<Regex> = LazyLock::new(|| pattern(r"(?i)\bowners?\b"));

/// Uses of the word for something other than a person. A match inside one of these is fine.
static OTHER_MEANINGS: LazyLock<Vec<Regex>> = LazyLock::new(|| {
    [
        // The word quoted, as in the rule that forbids it, also inside a Rust string.
        r#"\\?"(?:the )?owner\\?""#,
        // GitHub's GraphQL argument and a shell variable that holds the account.
        r#"[(,]\s*owner: ["$]"#,
        r"\bowner=",
        // The user that owns a file.
        r"\bowner 0\b",
        r"\bhas the same owner\b",
        r"\bowner of the checkout\b",
        r"\bdirectory's owner\b",
        r"\breadable by its owner\b",
        // The tile that owns an edge in the pattern detector (ADR 0175).
        r"\bthe owner is the tile\b",
        r"\btests the owner\.",
        r"\bthe owner taken as the first neighbour\b",
        r"^\s*owner\s+=",
    ]
    .into_iter()
    .map(pattern)
    .collect()
});

/// Reads every text file under `repository` and returns the lines [`violations`] reports.
pub fn violations_in(repository: &Path) -> io::Result<Vec<String>> {
    let mut problems = Vec::new();
    visit(repository, "", &mut problems)?;
    Ok(problems)
}

fn visit(directory: &Path, relative: &str, problems: &mut Vec<String>) -> io::Result<()> {
    let mut entries = fs::read_dir(directory)?.collect::<Result<Vec<_>, _>>()?;
    entries.sort_by_key(fs::DirEntry::file_name);
    for entry in entries {
        let name = entry.file_name().to_string_lossy().into_owned();
        let path = if relative.is_empty() {
            name.clone()
        } else {
            format!("{relative}/{name}")
        };
        if SKIPPED.contains(&path.as_str()) {
            continue;
        }
        if entry.file_type()?.is_dir() {
            if !UNCHECKED_DIRECTORIES.contains(&name.as_str()) {
                visit(&entry.path(), &path, problems)?;
            }
        } else if let Ok(text) = fs::read_to_string(entry.path()) {
            problems.extend(violations(&path, &text));
        }
    }
    Ok(())
}

/// One line per use of "owner", "owners" or "owner's" in `text` that does not name a file owner,
/// a tile or an identifier. In Rust source only comments and string literals are read.
pub fn violations(path: &str, text: &str) -> Vec<String> {
    let rust = Path::new(path)
        .extension()
        .is_some_and(|extension| extension.eq_ignore_ascii_case("rs"));
    text.lines()
        .enumerate()
        .filter(|(_, line)| {
            if rust {
                names_a_person(&rust_prose(line))
            } else {
                names_a_person(line)
            }
        })
        .map(|(index, _)| {
            format!(
                "{path}:{}: says \"owner\". Name martinfrancois for what he decided or said, or \
                 say \"the maintainer\" in a rule for whoever has the role \
                 (docs/agents/documentation-and-writing.md)",
                index + 1
            )
        })
        .collect()
}

static STRING_LITERAL: LazyLock<Regex> = LazyLock::new(|| pattern(r#""((?:[^"\\]|\\.)*)""#));

/// The contents of the string literals of a line of Rust source and its comment, apart. A `//`
/// inside a string, as in a URL, starts no comment.
fn rust_prose(line: &str) -> String {
    // The strings become blanks of the same length, so a position in it is one in `line`.
    let without_strings = STRING_LITERAL.replace_all(line, |literal: &regex::Captures| {
        " ".repeat(literal[0].len())
    });
    let (code, comment) = without_strings
        .find("//")
        .map_or((line, ""), |start| (&line[..start], &line[start + 2..]));
    STRING_LITERAL
        .captures_iter(code)
        .map(|literal| literal[1].to_owned())
        .chain([comment.to_owned()])
        .collect::<Vec<_>>()
        .join("\n")
}

fn names_a_person(line: &str) -> bool {
    let exempt: Vec<(usize, usize)> = OTHER_MEANINGS
        .iter()
        .flat_map(|meaning| meaning.find_iter(line))
        .map(|found| (found.start(), found.end()))
        .collect();
    WORD.find_iter(line).any(|word| {
        let before = line[..word.start()].chars().next_back();
        let after = line[word.end()..].chars().next();
        let in_a_name = matches!(before, Some('-' | '_' | '$'))
            || matches!(after, Some('-' | '_'))
            || (before == Some('{') && after == Some('}'));
        let other_meaning = exempt
            .iter()
            .any(|&(start, end)| start <= word.start() && word.end() <= end);
        !in_a_name && !other_meaning
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn assert_reported(path: &str, text: &str) {
        assert_eq!(
            violations(path, text).len(),
            1,
            "expected one problem in {text:?}"
        );
    }

    fn assert_accepted(path: &str, text: &str) {
        assert_eq!(violations(path, text), Vec::<String>::new());
    }

    #[test]
    fn reports_the_word_for_the_person_in_any_form() {
        assert_reported("README.md", "The owner checks the recordings.\n");
        assert_reported("docs/a.md", "a rule\nthe owner's decision\n");
        assert_reported("docs/a.md", "## Owner feedback\n");
        assert_reported("docs/a.md", "The same owner message\n");
        assert_reported("docs/a.md", "for the owners of the project\n");
        assert_reported(".github/workflows/a.yml", "# Ask the owner.\n");
        assert_reported("docs/a.md", "Ask the owner: \"Can we merge?\"\n");
    }

    #[test]
    fn names_the_file_and_line() {
        let problems = violations("docs/a.md", "first\nsecond, by the owner\n");
        assert!(
            problems[0].starts_with("docs/a.md:2: says \"owner\""),
            "{problems:?}"
        );
    }

    #[test]
    fn accepts_a_file_name_a_flag_and_a_variable() {
        assert_accepted(
            "docs/a.md",
            "[ADR 0038](adr/0038-agent-choices-under-the-owners-autonomy-rule.md)\n",
        );
        assert_accepted("docs/a.md", "not the owner-only ones\n");
        assert_accepted("xtask/src/a.rs", "        .args([\"--no-same-owner\"])\n");
        assert_accepted("ci/a.sh", "owner=${repo%/*}\nquery($owner: String!) {\n");
        assert_accepted("ci/a.sh", "gh api graphql -f owner=\"$owner\"\n");
        assert_accepted(
            "docs/a.md",
            "{repository(owner: \"martinfrancois\", name: \"x\") {\n",
        );
        assert_accepted("ci/a.sh", "repository(name: $name, owner: $owner) {\n");
    }

    #[test]
    fn accepts_a_file_owner_and_the_tile_that_owns_an_edge() {
        assert_accepted(
            "docs/a.md",
            "carry the commit time, owner 0 and a fixed mode\n",
        );
        assert_accepted("docs/a.md", "or to the directory's owner. It does not\n");
        assert_accepted(
            "docs/a.md",
            "report is readable by its owner alone: that directory\n",
        );
        assert_accepted(
            "xtask/src/a.rs",
            "/// an archive in which every entry has the same owner,\n",
        );
        assert_accepted(
            "docs/a.md",
            "which is why the owner is the tile its lines continue.\n",
        );
        assert_accepted("docs/a.md", "    owner     = of the tiles n that qualify\n");
    }

    #[test]
    fn accepts_the_word_quoted() {
        assert_accepted("docs/a.md", "Never write \"the owner\" for him.\n");
        assert_accepted(
            "xtask/src/a.rs",
            "println!(\"no text says \\\"the owner\\\"\");\n",
        );
    }

    #[test]
    fn reads_only_the_comments_and_strings_of_rust_source() {
        assert_accepted("crates/a/src/b.rs", "for owner in owners {\n");
        assert_accepted(
            "crates/a/src/b.rs",
            "panic!(\"the core's {owner} has other fields\", owner = x);\n",
        );
        assert_reported("crates/a/src/b.rs", "println!(\"Ask the owner.\");\n");
        assert_reported(
            "crates/a/src/b.rs",
            "println!(\"Ask the owner at https://example.org\");\n",
        );
        assert_reported("crates/a/src/b.rs", "format!(\"{{the owner}}\");\n");
        assert_accepted("crates/a/src/b.rs", "/// Never write \"the owner\" here.\n");
        assert_reported(
            "crates/a/src/b.rs",
            "//! the owner's decision in ADR 0027.\n",
        );
        assert_reported("crates/a/src/b.rs", "let x = 1; // ask the owner\n");
    }

    #[test]
    fn the_skipped_paths_exist() {
        let repository = Path::new(env!("CARGO_MANIFEST_DIR"))
            .parent()
            .expect("the xtask crate sits one level below the repository root");
        for path in SKIPPED {
            assert!(repository.join(path).exists(), "{path} does not exist");
        }
    }
}
