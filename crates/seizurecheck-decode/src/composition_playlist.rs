//! Whether a file no reader opens is the composition playlist of a package, which names the files
//! that hold the video. Why:
//! `docs/adr/0481-a-composition-playlist-is-refused-by-name.md`.

use std::fmt;
use std::fs::File;
use std::io::{self, BufReader};
use std::path::Path;

use crate::file_bytes::bytes_at;

/// The kinds of package a composition playlist belongs to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum Package {
    /// An Interoperable Master Format package, SMPTE ST 2067.
    Imf,
    /// A digital cinema package, whose pictures are X'Y'Z'.
    DigitalCinema,
}

/// The package in words, and what to check instead of its playlist.
impl fmt::Display for Package {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(match self {
            Self::Imf => {
                "an IMF package. It names the files that hold the video, and seizurecheck opens no \
                 file that nobody named. Export the whole composition as one video file and check \
                 that, or check each MXF video track file of the package. A flash across the join \
                 of two track files is only checked in an export"
            }
            Self::DigitalCinema => {
                "a digital cinema package. The pictures of the package are in CIE XYZ, which \
                 seizurecheck does not measure. Export a video file from the mastering tool and \
                 check that"
            }
        })
    }
}

/// How far into the file the first element of the playlist is looked for. A comment can come
/// before it.
const START: usize = 65_536;

/// The package a composition playlist at `path` belongs to, `None` when the file is no such
/// playlist or cannot be read.
pub(crate) fn package_of(path: &Path) -> Option<Package> {
    // A pipe would wait for a writer, and what FFmpeg read of it is gone.
    let read = |path: &Path| -> io::Result<Vec<u8>> {
        if !path.metadata()?.is_file() {
            return Ok(Vec::new());
        }
        bytes_at(&mut BufReader::new(File::open(path)?), 0, START)
    };
    package(&String::from_utf8_lossy(&read(path).ok()?))
}

fn package(text: &str) -> Option<Package> {
    let mut rest = text.trim_start_matches('\u{feff}').trim_start();
    // The XML declaration, other instructions and comments before the first element.
    loop {
        rest = if let Some(comment) = rest.strip_prefix("<!--") {
            comment.split_once("-->")?.1
        } else if let Some(instruction) = rest.strip_prefix("<?") {
            instruction.split_once("?>")?.1
        } else {
            break;
        }
        .trim_start();
    }
    let element = rest.strip_prefix('<')?.split_once('>')?.0;
    let name = element.split_whitespace().next()?;
    let (declaration, name) = name.split_once(':').map_or_else(
        || ("xmlns".to_owned(), name),
        |(prefix, local)| (format!("xmlns:{prefix}"), local),
    );
    if name != "CompositionPlaylist" {
        return None;
    }
    // The value follows the name and an equals sign, and spaces can stand between them.
    let namespace = element
        .match_indices(&declaration)
        .find_map(|(at, _)| {
            let value = element[at + declaration.len()..]
                .trim_start()
                .strip_prefix('=')?;
            value.split_whitespace().next()
        })
        .unwrap_or_default();
    // The namespaces of SMPTE ST 429-7 and of the format before it.
    let cinema = ["429-7", "PROTO-ASDCP-CPL"]
        .iter()
        .any(|cinema| namespace.contains(cinema));
    Some(if cinema {
        Package::DigitalCinema
    } else {
        Package::Imf
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_first_element_names_a_composition_playlist() {
        let imf = "http://www.smpte-ra.org/schemas/2067-3/2016";
        for (text, expected) in [
            (
                format!("<CompositionPlaylist xmlns=\"{imf}\">"),
                Package::Imf,
            ),
            (
                format!(
                    "\u{feff}<?xml version=\"1.0\"?>\r\n<!-- <a> -->\n<!--b--><cpl:CompositionPlaylist\n \
                     xmlns:cpl=\"{imf}\">"
                ),
                Package::Imf,
            ),
            (
                "<CompositionPlaylist xmlns=\"http://www.smpte-ra.org/schemas/429-7/2006/CPL\">"
                    .to_owned(),
                Package::DigitalCinema,
            ),
            (
                "<CompositionPlaylist xmlns = 'http://www.smpte-ra.org/schemas/429-7/2006/CPL'>"
                    .to_owned(),
                Package::DigitalCinema,
            ),
            (
                format!("<c:CompositionPlaylist xmlns:d=\"urn:429-7\" xmlns:c=\"{imf}\">"),
                Package::Imf,
            ),
            (
                "<CompositionPlaylist xmlns=\"http://www.digicine.com/PROTO-ASDCP-CPL-20040511#\">"
                    .to_owned(),
                Package::DigitalCinema,
            ),
        ] {
            assert_eq!(package(&text), Some(expected), "{text}");
        }
    }

    #[test]
    fn another_text_is_no_composition_playlist() {
        for text in [
            "",
            "CompositionPlaylist",
            "<AssetMap><CompositionPlaylist>",
            "<!-- <CompositionPlaylist>",
            "<?xml version=\"1.0\"?>",
            "<CompositionPlaylistOfAnotherKind>",
            "<CompositionPlaylist",
        ] {
            assert_eq!(package(text), None, "{text}");
        }
    }
}
