//! Writes the summary to a file whose disk may have no room for all of it, so that the run can make
//! room and write the rest.
//!
//! Why: `docs/adr/0606-the-report-nobody-asked-for-leaves-the-summary-its-room.md`.

use std::fs::File;
use std::io::{self, IsTerminal as _, Write};

/// The regular file that standard output goes to, or `None` for a terminal, a pipe or a device. On
/// Windows it can also be a pipe, as the standard library doesn't tell the two apart there.
/// Standard output itself doesn't say how much of a text it wrote before it failed.
pub fn on_standard_output() -> Option<File> {
    if io::stdout().is_terminal() {
        return None;
    }
    #[cfg(unix)]
    let handle = {
        use std::os::fd::AsFd as _;
        io::stdout().as_fd().try_clone_to_owned()
    };
    #[cfg(windows)]
    let handle = {
        use std::os::windows::io::AsHandle as _;
        io::stdout().as_handle().try_clone_to_owned()
    };
    let file = File::from(handle.ok()?);
    file.metadata().ok()?.is_file().then_some(file)
}

/// Writes `text` to `out` until all of it is there or the disk, or the user's share of it, has no
/// room left. Gives how many bytes are there. A reader that has gone took all it wanted
/// (`docs/adr/0520-a-reader-that-stops-early-changes-nothing-about-the-run.md`).
pub fn write_what_fits(out: &mut impl Write, text: &[u8]) -> io::Result<usize> {
    let mut written = 0;
    while written < text.len() {
        match out.write(&text[written..]) {
            Ok(0) => return Err(io::ErrorKind::WriteZero.into()),
            Ok(more) => written += more,
            Err(error) => match error.kind() {
                io::ErrorKind::Interrupted => {}
                io::ErrorKind::StorageFull | io::ErrorKind::QuotaExceeded => break,
                io::ErrorKind::BrokenPipe => return Ok(text.len()),
                _ => return Err(error),
            },
        }
    }
    Ok(written)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Takes `room` bytes, no more than 4 at a time, and then fails with `error`.
    struct Disk {
        held: Vec<u8>,
        room: usize,
        error: io::ErrorKind,
    }

    impl Write for Disk {
        fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
            let taken = bytes.len().min(self.room - self.held.len()).min(4);
            if taken == 0 {
                return Err(self.error.into());
            }
            self.held.extend(&bytes[..taken]);
            Ok(taken)
        }

        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }

    #[test]
    fn a_full_disk_gives_the_bytes_it_took_and_another_failure_is_an_error() {
        for (room, error, expected) in [
            (10, io::ErrorKind::StorageFull, Some(10)),
            (9, io::ErrorKind::StorageFull, Some(9)),
            (9, io::ErrorKind::QuotaExceeded, Some(9)),
            (0, io::ErrorKind::StorageFull, Some(0)),
            (9, io::ErrorKind::BrokenPipe, Some(10)),
            (9, io::ErrorKind::PermissionDenied, None),
        ] {
            let mut disk = Disk {
                held: Vec::new(),
                room,
                error,
            };
            let written = write_what_fits(&mut disk, b"ten bytes.");
            assert_eq!(written.ok(), expected, "{room} bytes of room, {error}");
            assert_eq!(disk.held, b"ten bytes."[..room]);
        }
    }
}
