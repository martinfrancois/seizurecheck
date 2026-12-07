//! The list of real broadcasts with a documented outcome, read from
//! `docs/reference-set/broadcasts.toml` in the repository.
//!
//! The files themselves are copyrighted and stay on the maintainer's storage, as
//! `docs/adr/0031-reference-set-storage.md` decides. The list says what each clip is, who judged
//! it and with what result, and the digest of the maintainer's file where that digest may be
//! public. [`Broadcasts::pinned`] adds the digests of a pins file kept beside the files. The
//! rebuilds of [`crate::documented`] take their citation from here, so a finding is cited in one
//! place.
//! `docs/adr/0104-the-list-of-real-broadcasts-is-a-toml-file-and-their-files-are-found-by-id.md`
//! says why the list is a TOML file that this crate reads.

use std::collections::{BTreeMap, BTreeSet};
use std::error::Error;
use std::fmt;

use serde::Deserialize;

use crate::trace::{RuleSet, Verdict};

/// The list as the repository holds it.
const LISTED: &str = include_str!("../../../docs/reference-set/broadcasts.toml");

/// How well a finding's published numbers predict a verdict.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Deserialize)]
pub enum Precision {
    /// The finding states a flash rate and a duration: the case can be rebuilt.
    A,
    /// The finding states durations or counts of failing sequences, but no rate.
    B,
    /// The finding says only that the clip failed.
    C,
}

/// The kind of flash a finding describes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Kind {
    /// Changes of luminance.
    Luminance,
    /// Changes to and from a saturated red.
    Red,
}

/// Where an entry's account of the finding comes from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Checked {
    /// Read in the finding itself.
    Finding,
    /// No primary text was read; the entry rests on the secondary sources it names.
    Secondary,
    /// Taken from the research summary; the finding itself has not been read yet.
    Report,
}

/// Who judged a broadcast, where, and what they found.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Finding {
    /// The regulator or body that judged it.
    pub by: String,
    /// The bulletin, ruling or report, with pages.
    pub reference: String,
    /// When the finding was published, as `YYYY-MM-DD` where the day is known.
    pub date: String,
    /// Where the finding is published.
    pub url: String,
    /// The decision, in the finding's terms.
    pub outcome: String,
    /// What the finding says failed, restated, with short quotes.
    pub states: String,
    /// Where this account comes from.
    pub checked: Checked,
}

/// One broadcast of the list.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Broadcast {
    /// The name of the maintainer's file without its extension, and the name the tests print.
    pub id: String,
    /// What the clip is.
    pub title: String,
    /// The channel that showed it.
    pub broadcaster: String,
    /// The date and time of the broadcast, as the finding gives them.
    pub shown: String,
    /// How well the finding predicts a verdict.
    pub precision: Precision,
    /// Whether the broadcast is documented to pass rather than to fail.
    pub pass: bool,
    /// Where in the broadcast the finding places the flashing.
    pub time_range: String,
    /// The kind of flash the finding describes, if it names one.
    pub kind: Option<Kind>,
    /// The verdict per rule set that the finding supports.
    pub expected: BTreeMap<RuleSet, Verdict>,
    /// The names of the rebuilds in [`crate::documented`] made from this finding.
    pub rebuilds: Vec<String>,
    /// How someone could lawfully obtain the clip, where a source says.
    pub obtain: String,
    /// The SHA3-256 digest of the maintainer's file as 64 lowercase hexadecimal digits, from the
    /// list or from a pins file.
    pub sha3_256: Option<String>,
    /// Who judged it and what they found.
    pub finding: Finding,
}

/// The list of broadcasts.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Broadcasts {
    broadcasts: Vec<Broadcast>,
}

impl Broadcasts {
    /// The list `docs/reference-set/broadcasts.toml` that this crate was built with.
    ///
    /// # Errors
    ///
    /// As for [`Self::parse`].
    pub fn listed() -> Result<Self, ListError> {
        Self::parse(LISTED)
    }

    /// Reads a list in the format of `docs/reference-set/broadcasts.toml`.
    ///
    /// # Errors
    ///
    /// A [`ListError`] when the text is not such a list: a TOML error, an unknown field, an id
    /// used twice, a rule set, verdict or kind the list format does not know, or a digest that is
    /// not 64 lowercase hexadecimal digits.
    pub fn parse(text: &str) -> Result<Self, ListError> {
        let file: ListFile =
            toml::from_str(text).map_err(|error| ListError(format!("not a list: {error}")))?;
        let mut ids = BTreeSet::new();
        let broadcasts = file
            .broadcast
            .into_iter()
            .map(|raw| {
                if !ids.insert(raw.id.clone()) {
                    return Err(ListError(format!("{} is listed twice", raw.id)));
                }
                raw.into_broadcast()
            })
            .collect::<Result<Vec<_>, _>>()?;
        Ok(Self { broadcasts })
    }

    /// Every broadcast, in the order of the list.
    #[must_use]
    pub fn all(&self) -> &[Broadcast] {
        &self.broadcasts
    }

    /// The broadcast with this id.
    #[must_use]
    pub fn get(&self, id: &str) -> Option<&Broadcast> {
        self.broadcasts.iter().find(|broadcast| broadcast.id == id)
    }

    /// The list with the digests of a pins file added to its entries.
    ///
    /// A pins file lies beside the maintainer's recordings and holds one table, `[sha3_256]`, that
    /// maps an entry's id to the digest of the maintainer's file. It pins recordings whose identity
    /// stays out of the repository, as
    /// `docs/adr/0286-privately-held-recordings-are-pinned-beside-the-files.md` decides.
    ///
    /// # Errors
    ///
    /// A [`ListError`] when the text is not a pins file, when it pins an id the list does not
    /// have or an entry the list pins already, or when a digest is not 64 lowercase hexadecimal
    /// digits.
    pub fn pinned(mut self, pins: &str) -> Result<Self, ListError> {
        let file: PinsFile =
            toml::from_str(pins).map_err(|error| ListError(format!("not a pins file: {error}")))?;
        for (id, digest) in file.sha3_256 {
            let entry = self
                .broadcasts
                .iter_mut()
                .find(|broadcast| broadcast.id == id)
                .ok_or_else(|| ListError(format!("{id} is pinned but not listed")))?;
            if entry.sha3_256.is_some() {
                return Err(ListError(format!(
                    "{id} has a digest in the list and in the pins file"
                )));
            }
            entry.sha3_256 = Some(parse_digest(&id, &digest)?);
        }
        Ok(self)
    }
}

/// Why a list can't be read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ListError(String);

impl fmt::Display for ListError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.0)
    }
}

impl Error for ListError {}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ListFile {
    broadcast: Vec<RawBroadcast>,
}

/// An entry as the file holds it, before its names are checked.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawBroadcast {
    id: String,
    title: String,
    broadcaster: String,
    shown: String,
    precision: Precision,
    pass: bool,
    time_range: String,
    kind: String,
    expected: BTreeMap<String, String>,
    rebuilds: Vec<String>,
    obtain: String,
    sha3_256: String,
    finding: Finding,
}

/// A pins file as it is written, before its ids and digests are checked.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct PinsFile {
    #[serde(default)]
    sha3_256: BTreeMap<String, String>,
}

/// The length of a SHA3-256 digest in hexadecimal digits.
const DIGEST_DIGITS: usize = 64;

/// Whether a byte is a lowercase hexadecimal digit.
const fn is_lowercase_hex(byte: u8) -> bool {
    byte.is_ascii_digit() || matches!(byte, b'a'..=b'f')
}

/// The digest `text` gives for the entry `id`, which must be 64 lowercase hexadecimal digits.
fn parse_digest(id: &str, text: &str) -> Result<String, ListError> {
    if text.len() == DIGEST_DIGITS && text.bytes().all(is_lowercase_hex) {
        Ok(text.to_owned())
    } else {
        Err(ListError(format!(
            "{id}: the digest {text:?} is not {DIGEST_DIGITS} lowercase hexadecimal digits"
        )))
    }
}

impl RawBroadcast {
    fn into_broadcast(self) -> Result<Broadcast, ListError> {
        let id = self.id;
        let error = |what: String| ListError(format!("{id}: {what}"));
        let kind = match self.kind.as_str() {
            "" => None,
            "luminance" => Some(Kind::Luminance),
            "red" => Some(Kind::Red),
            other => return Err(error(format!("unknown kind {other:?}"))),
        };
        let mut expected = BTreeMap::new();
        for (name, verdict) in &self.expected {
            let rule_set =
                rule_set(name).ok_or_else(|| error(format!("unknown rule set {name:?}")))?;
            let verdict = match verdict.as_str() {
                "pass" => Verdict::Pass,
                "fail" => Verdict::Fail,
                other => return Err(error(format!("unknown verdict {other:?}"))),
            };
            expected.insert(rule_set, verdict);
        }
        // An empty digest in the list means the list pins no file for this entry.
        let sha3_256 = match self.sha3_256.as_str() {
            "" => None,
            digest => Some(parse_digest(&id, digest)?),
        };
        Ok(Broadcast {
            id,
            title: self.title,
            broadcaster: self.broadcaster,
            shown: self.shown,
            precision: self.precision,
            pass: self.pass,
            time_range: self.time_range,
            kind,
            expected,
            rebuilds: self.rebuilds,
            obtain: self.obtain,
            sha3_256,
            finding: self.finding,
        })
    }
}

/// The rule set a key of `expected` names.
fn rule_set(name: &str) -> Option<RuleSet> {
    Some(match name {
        "itu-r" => RuleSet::ItuR,
        "ofcom" => RuleSet::Ofcom,
        "iso" => RuleSet::Iso,
        "wcag" => RuleSet::Wcag,
        "trace-2024" => RuleSet::Trace2024,
        "nhk-jba" => RuleSet::NhkJba,
        _ => return None,
    })
}
