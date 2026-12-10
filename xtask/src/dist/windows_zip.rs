//! Writes the portable Windows ZIP from the entries of the release tarball.

use std::fs::File;
use std::io::{self, Write as _};
use std::path::Path;

use flate2::read::GzDecoder;
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, DateTime, ZipWriter};

fn zip_time(mtime: u64) -> DateTime {
    // ZIP stores the years 1980 through 2107 and rounds down to even seconds.
    let seconds = i64::try_from(mtime)
        .unwrap_or(i64::MAX)
        .clamp(315_532_800, 4_354_819_198);
    let utc = time::UtcDateTime::from_unix_timestamp(seconds)
        .expect("the timestamp is in the ZIP date range");
    DateTime::try_from(utc.date().with_time(utc.time()))
        .expect("the timestamp is in the ZIP date range")
}

pub(super) fn write(from: &Path, to: &Path) -> io::Result<()> {
    let mut tar = tar::Archive::new(GzDecoder::new(File::open(from)?));
    let mut zip = ZipWriter::new(File::create(to)?);
    for entry in tar.entries()? {
        let mut entry = entry?;
        let path = entry.path_bytes();
        let name = str::from_utf8(&path).map_err(io::Error::other)?;
        let header = entry.header();
        // Mark the permissions as Unix modes even when the writer runs on Windows.
        let options = SimpleFileOptions::default()
            .system(zip::System::Unix)
            .last_modified_time(zip_time(header.mtime()?))
            .unix_permissions(header.mode()?);
        if header.entry_type().is_dir() {
            zip.add_directory(name, options)?;
        } else {
            zip.start_file(
                name,
                options.compression_method(CompressionMethod::Deflated),
            )?;
            io::copy(&mut entry, &mut zip)?;
        }
    }
    zip.finish()?.flush()
}
