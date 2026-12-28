//! Where the pictures of the HTML report wait until the report is written: in a temporary file, so
//! that they take no memory, or in memory where the disk has no room for them.
//!
//! The file lies in the folder of the report, so it takes room the reports need. When a write
//! fails, to the file or to a report, the pictures leave the disk: they are read back into memory.
//! When they don't fit there, they move together in the file, and only when that is not enough
//! either, the report goes without them. While the video is read, the
//! oldest can be dropped first, and are read again later. Why:
//! `docs/adr/0605-the-pictures-of-the-report-leave-a-full-disk.md` and
//! `docs/adr/0674-pictures-on-the-disk-do-not-count-as-memory.md`.

use std::collections::HashMap;
use std::fmt;
use std::fs::File;
use std::io::{self, Seek, SeekFrom, Write};
use std::path::PathBuf;
use std::sync::{Arc, PoisonError, RwLock, RwLockReadGuard, RwLockWriteGuard};

use seizurecheck_report::{PngSource, StillData};

/// The temporary file, or what a test puts in its place.
trait PictureFile: Write + Seek + Send + Sync {
    /// Fills `buffer` with what starts at `offset`. Several threads can do so at once.
    fn read_at(&self, offset: u64, buffer: &mut [u8]) -> io::Result<()>;

    /// Cuts the file off after `length` bytes.
    fn shorten(&mut self, length: u64) -> io::Result<()>;
}

impl PictureFile for File {
    #[cfg(unix)]
    fn read_at(&self, offset: u64, buffer: &mut [u8]) -> io::Result<()> {
        std::os::unix::fs::FileExt::read_exact_at(self, buffer, offset)
    }

    /// This moves the place where the file is written next, so every write seeks first.
    #[cfg(windows)]
    fn read_at(&self, mut offset: u64, mut buffer: &mut [u8]) -> io::Result<()> {
        while !buffer.is_empty() {
            match std::os::windows::fs::FileExt::seek_read(self, buffer, offset) {
                Ok(0) => return Err(io::ErrorKind::UnexpectedEof.into()),
                Ok(read) => {
                    buffer = &mut buffer[read..];
                    offset += read as u64;
                }
                Err(error) if error.kind() == io::ErrorKind::Interrupted => {}
                Err(error) => return Err(error),
            }
        }
        Ok(())
    }

    fn shorten(&mut self, length: u64) -> io::Result<()> {
        self.set_len(length)
    }
}

/// Where one picture is.
#[derive(Debug, Clone)]
enum Place {
    File { offset: u64, length: usize },
    Memory(Arc<[u8]>),
}

/// The pictures of one check that wait for its report. Every clone is the same store.
///
/// The threads that write the report can read pictures at the same time. With one read at a time
/// they would wait for each other:
/// `docs/adr/0677-the-pictures-of-the-html-report-are-read-side-by-side.md`.
#[derive(Clone, Default)]
pub(super) struct WaitingPictures(Arc<RwLock<State>>);

#[derive(Default)]
struct State {
    /// The folder of the report, the first one asked to take the file.
    folder: Option<PathBuf>,
    /// Whether a file was asked for. A store that left the disk goes back to it only once the video
    /// is read: when a picture finds no room in memory, or when many are read again.
    asked_for_a_file: bool,
    file: Option<Box<dyn PictureFile>>,
    /// Whether the file takes memory, as in a `tmpfs`.
    file_is_memory: bool,
    /// How far the file is filled.
    end: u64,
    /// The parts of the file whose picture is no longer wanted, as offset and length.
    unused: Vec<(u64, usize)>,
    places: HashMap<u64, Place>,
    next: u64,
    in_memory: u64,
    /// The memory the pictures may take, or `None` when their number is limited elsewhere, as it is
    /// while the video is read.
    may_take: Option<u64>,
    gave_up: bool,
}

/// One picture, which leaves the store when nothing holds it any more.
struct Waiting {
    pictures: WaitingPictures,
    id: u64,
    length: usize,
}

impl fmt::Debug for WaitingPictures {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let state = self.state();
        f.debug_struct("WaitingPictures")
            .field("pictures", &state.places.len())
            .field("has_a_file", &state.file.is_some())
            .field("gave_up", &state.gave_up)
            .finish_non_exhaustive()
    }
}

impl WaitingPictures {
    /// A store whose file goes into `folder` when that takes one.
    pub(super) fn beside(folder: Option<PathBuf>) -> Self {
        Self(Arc::new(RwLock::new(State {
            folder,
            ..State::default()
        })))
    }

    fn state(&self) -> RwLockReadGuard<'_, State> {
        self.0.read().unwrap_or_else(PoisonError::into_inner)
    }

    fn state_to_change(&self) -> RwLockWriteGuard<'_, State> {
        self.0.write().unwrap_or_else(PoisonError::into_inner)
    }

    /// Makes the file, once: in the folder of the report, which avoids a `/tmp` that is memory,
    /// then in `/var/tmp` on Unix, then in the folder for temporary files. Without one the pictures
    /// stay in memory. The system deletes the file when the process ends in any way.
    pub(super) fn use_a_file(&self) {
        self.state_to_change().use_a_file();
    }

    /// Lets the pictures take `bytes` of memory more than they do now, once the video is read. `None`
    /// sets no limit. Pictures that left a full disk before can get a file again when they need more.
    pub(super) fn may_take(&self, bytes: Option<u64>) {
        let mut state = self.state_to_change();
        state.allow(bytes);
        // The disk may have been full of pictures that are gone now.
        state.asked_for_a_file = state.file.is_some() || state.gave_up;
    }

    /// Keeps the PNG file `png` until the report is written. `None` when neither the disk nor the
    /// memory has room, and from then on.
    ///
    /// When the disk is full, `make_room` can drop pictures before the others move into memory. It
    /// runs without the lock of this store.
    pub(super) fn keep(&self, png: &[u8], make_room: impl FnOnce()) -> Option<StillData> {
        let mut state = self.state_to_change();
        if state.gave_up {
            return None;
        }
        let id = state.next;
        state.next += 1;
        let mut kept = state.write(id, png);
        if !kept && state.file.is_some() {
            drop(state);
            make_room();
            state = self.state_to_change();
        }
        if !kept && state.move_into_memory() {
            kept = state.remember(id, png);
            if !kept {
                // Few pictures wait in memory without a file. It may have no room even for them.
                state.use_a_file();
                kept = state.write(id, png);
            }
        }
        if !kept {
            // Gaps side by side can have the room that none of them has alone.
            state.close_the_gaps();
            // The memory can have room for this one, though not for all those on the disk.
            kept = state.write(id, png) || state.remember(id, png);
        }
        if !kept {
            state.give_up();
            return None;
        }
        drop(state);
        Some(StillData::from_png_source(Arc::new(Waiting {
            pictures: self.clone(),
            id,
            length: png.len(),
        })))
    }

    /// Moves the pictures from the file into up to `bytes` of memory, for a report that did not fit
    /// on the disk, and says whether that gave room back. When they need more memory, they stay in
    /// the file, without the gaps that dropped pictures left.
    pub(super) fn move_into_memory(&self, bytes: Option<u64>) -> bool {
        let mut state = self.state_to_change();
        state.allow(bytes);
        state.file.is_some() && (state.move_into_memory() || state.close_the_gaps())
    }

    /// Takes the pictures off the disk. Those that need more memory than `bytes` are given up. Says
    /// whether there was a file.
    pub(super) fn leave_the_disk(&self, bytes: Option<u64>) -> bool {
        let mut state = self.state_to_change();
        state.allow(bytes);
        let had_a_file = state.file.is_some();
        if had_a_file && !state.move_into_memory() {
            state.give_up();
        }
        had_a_file
    }

    /// Frees the room and the memory of every picture. No report shows one afterwards.
    pub(super) fn give_up(&self) {
        self.state_to_change().give_up();
    }

    /// Whether the pictures were given up.
    pub(super) fn gave_up(&self) -> bool {
        self.state().gave_up
    }

    #[cfg(test)]
    pub(super) fn in_memory(&self) -> u64 {
        self.state().in_memory
    }

    /// Makes the file if none was asked for yet, and says whether the pictures wait in one. Only those
    /// that don't are limited by [`Self::may_take`].
    pub(super) fn wait_in_a_file(&self) -> bool {
        let mut state = self.state_to_change();
        state.use_a_file();
        state.file.is_some()
    }

    /// Whether the pictures wait outside the memory.
    pub(super) fn take_no_memory(&self) -> bool {
        let state = self.state();
        state.file.is_some() && !state.file_is_memory
    }

    #[cfg(test)]
    pub(super) fn has_a_file(&self) -> bool {
        self.state().file.is_some()
    }
}

impl State {
    /// Lets the pictures take `bytes` of memory more than they do now.
    fn allow(&mut self, bytes: Option<u64>) {
        self.may_take = bytes.map(|bytes| self.in_memory.saturating_add(bytes));
    }

    fn use_a_file(&mut self) {
        if std::mem::replace(&mut self.asked_for_a_file, true) {
            return;
        }
        let mut folders: Vec<PathBuf> = self.folder.iter().cloned().collect();
        #[cfg(unix)]
        folders.push(PathBuf::from("/var/tmp"));
        folders.push(std::env::temp_dir());
        self.file = folders
            .iter()
            .find_map(|folder| tempfile::tempfile_in(folder).ok())
            .map(|file| {
                self.file_is_memory = is_in_memory(&file);
                Box::new(file) as Box<dyn PictureFile>
            });
    }

    /// Moves the pictures to the start of the file, over the gaps, and cuts the rest off. Says
    /// whether that gave room back. When a picture can't be written again, it stays in memory and
    /// those after it stay where they are, so none is lost.
    fn close_the_gaps(&mut self) -> bool {
        if self.unused.is_empty() {
            return false;
        }
        let Some(mut file) = self.file.take() else {
            return false;
        };
        let mut end = 0;
        for (from, length, id) in self.on_disk() {
            if from != end {
                let mut png = vec![0; length];
                if file.read_at(from, &mut png).is_err() {
                    break;
                }
                let written = file
                    .seek(SeekFrom::Start(end))
                    .and_then(|_| file.write_all(&png));
                if written.is_err() {
                    // Part of it may lie over its old place.
                    self.in_memory += length as u64;
                    self.places.insert(id, Place::Memory(Arc::from(png)));
                    break;
                }
                let moved = Place::File {
                    offset: end,
                    length,
                };
                self.places.insert(id, moved);
            }
            end += length as u64;
        }
        let before = self.end;
        self.find_the_gaps();
        let shorter = self.end < before && file.shorten(self.end).is_ok();
        self.file = Some(file);
        shorter
    }

    /// Finds the end of the last picture in the file and the gaps before it.
    fn find_the_gaps(&mut self) {
        self.unused.clear();
        self.end = 0;
        for (offset, length, _) in self.on_disk() {
            if offset > self.end {
                let gap = usize::try_from(offset - self.end).unwrap_or(usize::MAX);
                self.unused.push((self.end, gap));
            }
            self.end = offset + length as u64;
        }
    }

    /// The offset, the length and the number of each picture in the file, in the order of the file.
    fn on_disk(&self) -> Vec<(u64, usize, u64)> {
        let mut on_disk: Vec<_> = self
            .places
            .iter()
            .filter_map(|(&id, place)| match place {
                Place::File { offset, length } => Some((*offset, *length, id)),
                Place::Memory(_) => None,
            })
            .collect();
        on_disk.sort_unstable();
        on_disk
    }

    /// Takes the file, so that another one begins at its start.
    fn take_file(&mut self) -> Option<Box<dyn PictureFile>> {
        self.unused.clear();
        self.end = 0;
        self.file.take()
    }

    /// Writes a picture to the file. Whether that worked: not without a file or on a full disk.
    fn write(&mut self, id: u64, png: &[u8]) -> bool {
        let Some(file) = self.file.as_mut() else {
            return false;
        };
        let length = png.len();
        let reused = self.unused.iter().position(|&(_, room)| room >= length);
        let offset = reused.map_or(self.end, |at| self.unused[at].0);
        let written = file
            .seek(SeekFrom::Start(offset))
            .and_then(|_| file.write_all(png));
        if written.is_err() {
            return false;
        }
        if let Some(at) = reused {
            let (start, room) = self.unused.swap_remove(at);
            if room > length {
                self.unused.push((start + length as u64, room - length));
            }
        } else {
            self.end += length as u64;
        }
        self.places.insert(id, Place::File { offset, length });
        true
    }

    /// Keeps a picture in memory, when that has room for it.
    fn remember(&mut self, id: u64, png: &[u8]) -> bool {
        let bytes = png.len() as u64;
        let fits = !self.gave_up && self.fits_in_memory(bytes);
        if fits {
            self.in_memory += bytes;
            self.places.insert(id, Place::Memory(Arc::from(png)));
        }
        fits
    }

    fn fits_in_memory(&self, bytes: u64) -> bool {
        self.may_take
            .is_none_or(|limit| self.in_memory.saturating_add(bytes) <= limit)
    }

    /// Reads the pictures back into memory and drops the file, which frees its room. Without room in
    /// memory for all of them nothing changes, and it gives `false`. Pictures that can't be read back
    /// are given up.
    fn move_into_memory(&mut self) -> bool {
        let on_disk = self.on_disk();
        let bytes = on_disk.iter().map(|&(_, length, _)| length as u64).sum();
        if !self.fits_in_memory(bytes) {
            return false;
        }
        let Some(file) = self.take_file() else {
            return true;
        };
        // Once the video is read, the room this frees may take the next picture.
        self.asked_for_a_file = self.may_take.is_none();
        for (offset, length, id) in on_disk {
            let mut png = vec![0; length];
            if file.read_at(offset, &mut png).is_err() {
                self.give_up();
                return true;
            }
            self.places.insert(id, Place::Memory(Arc::from(png)));
        }
        self.in_memory += bytes;
        true
    }

    fn give_up(&mut self) {
        drop(self.take_file());
        self.places = HashMap::new();
        self.in_memory = 0;
        self.asked_for_a_file = true;
        self.gave_up = true;
    }
}

/// Whether the file system of `file` keeps its files in memory.
#[cfg(target_os = "linux")]
fn is_in_memory(file: &File) -> bool {
    // `TMPFS_MAGIC` and `RAMFS_MAGIC` of `linux/magic.h`.
    const IN_MEMORY: [u32; 2] = [0x0102_1994, 0x8584_58f6];
    rustix::fs::fstatfs(file).is_ok_and(|system| {
        u32::try_from(system.f_type).is_ok_and(|kind| IN_MEMORY.contains(&kind))
    })
}

/// Other systems have no folder for temporary files in memory by default.
#[cfg(not(target_os = "linux"))]
fn is_in_memory(_: &File) -> bool {
    false
}

impl PngSource for Waiting {
    fn length(&self) -> usize {
        self.length
    }

    fn read_at(&self, offset: usize, buffer: &mut [u8]) -> io::Result<()> {
        let state = self.pictures.state();
        match state.places.get(&self.id) {
            Some(Place::Memory(png)) => {
                buffer.copy_from_slice(&png[offset..offset + buffer.len()]);
                Ok(())
            }
            Some(Place::File { offset: start, .. }) => {
                let file = state.file.as_ref().ok_or(io::ErrorKind::NotFound)?;
                file.read_at(start + offset as u64, buffer)
            }
            None => Err(io::Error::other("the picture was given up")),
        }
    }
}

impl Drop for Waiting {
    fn drop(&mut self) {
        let mut state = self.pictures.state_to_change();
        match state.places.remove(&self.id) {
            Some(Place::File { offset, length }) => state.unused.push((offset, length)),
            Some(Place::Memory(png)) => state.in_memory -= png.len() as u64,
            None => {}
        }
    }
}

#[cfg(test)]
pub(super) mod tests {
    use std::io::{self, Cursor, Seek, SeekFrom, Write};
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::{Arc, Condvar, Mutex};
    use std::time::Duration;

    use seizurecheck_report::StillData;

    use super::{State, WaitingPictures};

    /// The room of a disk that several files share.
    pub(crate) type Room = Arc<AtomicUsize>;

    /// A file that takes the room it grows by, writes as much as fits before it fails, as a real
    /// one does, and gives the room back when it goes.
    struct FileOnFullDisk {
        bytes: Cursor<Vec<u8>>,
        room: Room,
        readable: bool,
        /// Whether bytes written over others take new room, as on btrfs and ZFS.
        copies_on_write: bool,
        /// When it is there, a read ends only once another one has begun.
        reads: Option<Meeting>,
    }

    /// Where two reads wait for each other.
    #[derive(Default)]
    struct Meeting {
        begun: Mutex<usize>,
        changed: Condvar,
    }

    impl Meeting {
        /// Whether another read began before this one gave up.
        fn is_joined(&self) -> bool {
            let mut begun = self.begun.lock().expect("no panic");
            *begun += 1;
            self.changed.notify_all();
            let waited = self
                .changed
                .wait_timeout_while(begun, Duration::from_secs(60), |begun| *begun < 2)
                .expect("no panic");
            !waited.1.timed_out()
        }
    }

    impl Write for FileOnFullDisk {
        fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
            let at = usize::try_from(self.bytes.position()).expect("a small file");
            let there = if self.copies_on_write {
                0
            } else {
                self.bytes.get_ref().len().saturating_sub(at)
            };
            let left = self.room.load(Ordering::SeqCst);
            let taken = bytes.len().min(there + left);
            if taken == 0 && !bytes.is_empty() {
                return Err(io::ErrorKind::StorageFull.into());
            }
            self.room
                .fetch_sub(taken.saturating_sub(there), Ordering::SeqCst);
            self.bytes.write(&bytes[..taken])
        }

        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }

    impl Seek for FileOnFullDisk {
        fn seek(&mut self, to: SeekFrom) -> io::Result<u64> {
            self.bytes.seek(to)
        }
    }

    impl super::PictureFile for FileOnFullDisk {
        fn read_at(&self, offset: u64, buffer: &mut [u8]) -> io::Result<()> {
            if !self.readable {
                return Err(io::Error::other("the disk is gone"));
            }
            if self.reads.as_ref().is_some_and(|reads| !reads.is_joined()) {
                return Err(io::Error::other("no other read began"));
            }
            let start = usize::try_from(offset).expect("a small file");
            let bytes = self.bytes.get_ref().get(start..start + buffer.len());
            buffer.copy_from_slice(bytes.ok_or(io::ErrorKind::UnexpectedEof)?);
            Ok(())
        }

        fn shorten(&mut self, length: u64) -> io::Result<()> {
            let length = usize::try_from(length).expect("a small file");
            let bytes = self.bytes.get_mut();
            self.room.fetch_add(bytes.len() - length, Ordering::SeqCst);
            bytes.truncate(length);
            Ok(())
        }
    }

    impl Drop for FileOnFullDisk {
        fn drop(&mut self) {
            self.room
                .fetch_add(self.bytes.get_ref().len(), Ordering::SeqCst);
        }
    }

    /// Pictures that wait in a file on a disk with room for `room` bytes.
    pub(crate) fn on_a_disk(room: usize, readable: bool) -> (WaitingPictures, Room) {
        on_a_disk_that(room, readable, false)
    }

    fn on_a_disk_that(
        room: usize,
        readable: bool,
        copies_on_write: bool,
    ) -> (WaitingPictures, Room) {
        let room = Arc::new(AtomicUsize::new(room));
        let file = FileOnFullDisk {
            bytes: Cursor::default(),
            room: Arc::clone(&room),
            readable,
            copies_on_write,
            reads: None,
        };
        (in_the_file(file), room)
    }

    fn in_the_file(file: FileOnFullDisk) -> WaitingPictures {
        let pictures = WaitingPictures::default();
        *pictures.state_to_change() = State {
            asked_for_a_file: true,
            file: Some(Box::new(file)),
            ..State::default()
        };
        pictures
    }

    /// Ten bytes that differ from picture to picture.
    fn png(picture: u8) -> [u8; 10] {
        std::array::from_fn(|at| picture * 16 + u8::try_from(at).expect("below 10"))
    }

    fn keep(pictures: &WaitingPictures, numbers: std::ops::Range<u8>) -> Vec<StillData> {
        numbers
            .map(|number| {
                pictures
                    .keep(&png(number), || ())
                    .expect("room for the picture")
            })
            .collect()
    }

    /// Whether `kept` still gives the pictures numbered from 0.
    fn assert_unchanged(kept: &[StillData]) {
        assert_numbered_from(0, kept);
    }

    fn assert_numbered_from(first: u8, kept: &[StillData]) {
        for (number, still) in (first..).zip(kept) {
            let in_memory = WaitingPictures::default();
            let expected = in_memory.keep(&png(number), || ()).expect("no limit");
            assert_eq!(still.to_string(), expected.to_string(), "picture {number}");
        }
    }

    #[test]
    fn a_full_disk_sends_every_picture_to_memory_and_gets_its_room_back() {
        let (pictures, room) = on_a_disk(35, true);

        let mut kept = keep(&pictures, 0..3);
        assert_eq!(room.load(Ordering::SeqCst), 5, "three pictures on the disk");
        kept.extend(keep(&pictures, 3..5));

        assert_eq!(room.load(Ordering::SeqCst), 35);
        assert!(!pictures.has_a_file() && !pictures.gave_up());
        assert_unchanged(&kept);
        // It does not go back to a disk that was full.
        pictures.use_a_file();
        assert!(!pictures.has_a_file());
    }

    #[test]
    fn a_report_without_room_gets_the_room_of_the_pictures() {
        let (pictures, room) = on_a_disk(35, true);
        let kept = keep(&pictures, 0..3);

        assert!(!pictures.move_into_memory(Some(29)), "too little memory");
        assert_eq!(room.load(Ordering::SeqCst), 5);
        assert_unchanged(&kept);

        assert!(pictures.move_into_memory(Some(30)));
        assert_eq!(room.load(Ordering::SeqCst), 35);
        assert!(!pictures.gave_up());
        assert_unchanged(&kept);
        assert!(!pictures.leave_the_disk(Some(30)), "nothing left to free");
    }

    #[test]
    fn without_room_and_memory_the_pictures_are_given_up() {
        let (pictures, room) = on_a_disk(35, true);
        let kept = keep(&pictures, 0..3);
        assert!(pictures.leave_the_disk(Some(29)));
        assert_eq!(room.load(Ordering::SeqCst), 35);
        assert!(pictures.gave_up());
        assert!(kept[0].to_validated_uri().is_err());
        assert!(pictures.keep(&png(3), || ()).is_none());

        // The same while the pictures are still coming.
        let (pictures, room) = on_a_disk(35, true);
        pictures.may_take(Some(9));
        let _kept = keep(&pictures, 0..3);
        assert!(!pictures.gave_up());
        assert!(pictures.keep(&png(3), || ()).is_none());
        assert!(pictures.gave_up());
        assert_eq!(room.load(Ordering::SeqCst), 35);
    }

    #[test]
    fn a_picture_without_room_on_the_disk_waits_in_memory_beside_the_file() {
        let (pictures, _) = on_a_disk(35, true);
        pictures.may_take(Some(10));

        let kept = keep(&pictures, 0..4);

        assert!(pictures.has_a_file() && !pictures.gave_up());
        assert_eq!(pictures.in_memory(), 10);
        assert_unchanged(&kept);
        assert!(pictures.keep(&png(4), || ()).is_none(), "no room is left");
    }

    /// Memory for three pictures, three on the disk and one more. One dropped in time lets the others move.
    #[test]
    fn pictures_dropped_on_a_full_disk_make_room_in_memory_before_the_others_move() {
        let (pictures, _) = on_a_disk(35, true);
        pictures.may_take(Some(30));
        let mut kept = keep(&pictures, 0..3);

        let last = pictures.keep(&png(3), || drop(kept.remove(0)));

        kept.push(last.expect("room in memory"));
        assert!(!pictures.has_a_file() && !pictures.gave_up());
        assert_numbered_from(1, &kept);
    }

    /// The pictures needed after the video was read don't fit in memory, but on the disk they do
    /// without those that were dropped.
    #[test]
    fn pictures_that_left_a_full_disk_get_a_file_again_after_the_analysis() {
        let folder = tempfile::tempdir().expect("a folder");
        let (pictures, _) = on_a_disk(35, true);
        pictures.state_to_change().folder = Some(folder.path().to_path_buf());
        let mut kept = keep(&pictures, 0..4);
        assert!(!pictures.has_a_file());

        pictures.may_take(Some(5));
        kept.extend(keep(&pictures, 4..6));

        assert!(pictures.has_a_file() && !pictures.gave_up());
        assert_eq!(pictures.state().end, 20, "the new file begins at its start");
        assert_unchanged(&kept);
    }

    /// The pictures of the fields come after the analysis. One of them is larger than each gap that
    /// a dropped picture left, and smaller than two of them. Whatever room the memory has, the disk
    /// has enough for all.
    #[test]
    fn pictures_that_come_after_the_analysis_use_all_the_room_there_is() {
        let folder = tempfile::tempdir().expect("a folder");
        for memory in 0..60 {
            let (pictures, _) = on_a_disk(45, true);
            pictures.state_to_change().folder = Some(folder.path().to_path_buf());
            let mut kept = keep(&pictures, 0..4);
            drop((kept.remove(2), kept.remove(1)));
            pictures.may_take(Some(memory));

            let larger = pictures.keep(&[7; 15], || ());
            let last = pictures.keep(&png(4), || ());

            assert!(!pictures.gave_up(), "{memory} bytes of memory");
            assert!(pictures.in_memory() <= memory);
            kept.push(last.expect("room for the last picture"));
            assert_numbered_from(0, &kept[..1]);
            assert_numbered_from(3, &kept[1..]);
            let expected = WaitingPictures::default().keep(&[7; 15], || ());
            assert_eq!(
                larger.expect("room for the larger one").to_string(),
                expected.expect("no limit").to_string()
            );
        }
    }

    /// A full disk that copies on write takes no byte over another, so the gaps stay. No picture is
    /// lost by that.
    #[test]
    fn a_picture_that_cannot_be_moved_is_kept() {
        let (pictures, room) = on_a_disk_that(44, true, true);
        let mut kept = keep(&pictures, 0..4);
        drop(kept.remove(1));

        assert!(!pictures.move_into_memory(Some(0)));

        assert_eq!(pictures.in_memory(), 10, "the picture after the gap");
        assert!(pictures.has_a_file() && !pictures.gave_up());
        assert_numbered_from(0, &kept[..1]);
        assert_numbered_from(2, &kept[1..]);
        // With room again the last picture moves too.
        room.store(40, Ordering::SeqCst);
        assert!(pictures.move_into_memory(Some(0)));
        assert_numbered_from(0, &kept[..1]);
        assert_numbered_from(2, &kept[1..]);
    }

    /// Two reports find no room. The first gets the room of dropped pictures, the second finds none.
    #[test]
    fn a_report_gets_the_room_of_dropped_pictures_when_the_memory_has_none() {
        let (pictures, room) = on_a_disk(65, true);
        let mut kept = keep(&pictures, 0..6);
        drop((kept.remove(4), kept.remove(0)));
        assert_eq!(room.load(Ordering::SeqCst), 5);

        assert!(pictures.move_into_memory(Some(0)));

        assert_eq!(room.load(Ordering::SeqCst), 25);
        assert!(pictures.has_a_file() && !pictures.gave_up());
        assert_numbered_from(1, &kept[..3]);
        assert_numbered_from(5, &kept[3..]);
        assert!(!pictures.move_into_memory(Some(0)), "no gap is left");
        kept.push(pictures.keep(&png(6), || ()).expect("room"));
        assert_numbered_from(5, &kept[3..]);

        // A report that must be written gets all of the room.
        drop(kept.remove(0));
        assert!(pictures.leave_the_disk(Some(0)));
        assert!(pictures.gave_up());
        assert_eq!(room.load(Ordering::SeqCst), 65);
    }

    /// Two workers find the disk full at once.
    #[test]
    fn two_workers_that_cannot_write_keep_every_picture() {
        let (pictures, room) = on_a_disk(35, true);
        let mut kept = keep(&pictures, 0..3);
        let both = std::sync::Barrier::new(2);
        let last = std::thread::scope(|scope| {
            [3, 4]
                .map(|number| {
                    let (pictures, both) = (&pictures, &both);
                    let wait_for_the_other = move || {
                        both.wait();
                    };
                    scope.spawn(move || pictures.keep(&png(number), wait_for_the_other))
                })
                .map(|worker| worker.join().expect("no panic").expect("room in memory"))
        });
        kept.extend(last);

        assert!(!pictures.has_a_file() && !pictures.gave_up());
        assert_eq!(room.load(Ordering::SeqCst), 35);
        assert_unchanged(&kept);
    }

    /// Each read waits for the other, so one after the other they would not end well.
    #[test]
    fn two_pictures_are_read_from_the_file_side_by_side() {
        let pictures = in_the_file(FileOnFullDisk {
            bytes: Cursor::default(),
            room: Arc::new(AtomicUsize::new(35)),
            readable: true,
            copies_on_write: false,
            reads: Some(Meeting::default()),
        });
        let kept = keep(&pictures, 0..2);

        let read = std::thread::scope(|scope| {
            [&kept[0], &kept[1]]
                .map(|still| scope.spawn(|| still.to_validated_uri()))
                .map(|reader| reader.join().expect("no panic"))
        });

        assert!(read.iter().all(Result::is_ok), "{read:?}");
        assert_unchanged(&kept);
    }

    /// On Windows a read moves the place where the file is written next.
    #[test]
    fn a_picture_written_after_a_read_lands_behind_the_others() {
        let folder = tempfile::tempdir().expect("a folder");
        let pictures = WaitingPictures::beside(Some(folder.path().to_path_buf()));
        pictures.use_a_file();
        let mut kept = keep(&pictures, 0..3);
        assert_unchanged(&kept[..1]);

        kept.extend(keep(&pictures, 3..5));

        assert!(pictures.has_a_file());
        assert_unchanged(&kept);
    }

    #[test]
    fn a_picture_that_the_file_does_not_hold_in_full_is_an_error() {
        let mut file = tempfile::tempfile().expect("a file");
        file.write_all(&png(0)).expect("room");
        let mut read = [0; 6];
        super::PictureFile::read_at(&file, 4, &mut read).expect("the last six bytes");
        assert_eq!(read, png(0)[4..]);
        assert!(super::PictureFile::read_at(&file, 5, &mut read).is_err());
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn a_file_in_a_memory_file_system_counts_as_memory() {
        let open = |path| std::fs::File::open(path).expect("Linux has it");
        assert!(super::is_in_memory(&open("/dev/shm")));
        assert!(!super::is_in_memory(&open("/proc/self/status")));

        let (pictures, _) = on_a_disk(35, true);
        assert!(pictures.take_no_memory());
        // A container can have a /dev/shm that takes no file.
        if tempfile::tempfile_in("/dev/shm").is_ok() {
            let pictures = WaitingPictures::beside(Some("/dev/shm".into()));
            pictures.use_a_file();
            assert!(pictures.has_a_file() && !pictures.take_no_memory());
            // No limit in memory holds for them, so the marked pixels can be counted beside the report.
            assert!(pictures.wait_in_a_file());
        }
    }

    /// The marked pixels are counted beside the report only when the pictures don't need what the count
    /// takes of the limit in memory.
    #[test]
    fn pictures_that_left_a_full_disk_do_not_wait_in_a_file() {
        let folder = tempfile::tempdir().expect("a folder");
        let few = WaitingPictures::beside(Some(folder.path().to_path_buf()));
        assert!(!few.has_a_file());
        assert!(few.wait_in_a_file() && few.has_a_file());

        let (pictures, _) = on_a_disk(35, true);
        let kept = keep(&pictures, 0..3);
        assert!(pictures.wait_in_a_file());
        let more = keep(&pictures, 3..4);
        assert!(!pictures.wait_in_a_file());
        assert_unchanged(&kept);
        drop(more);
    }

    /// Few pictures wait in memory without a file, until that has no room for them.
    #[test]
    fn pictures_without_a_file_get_one_before_they_are_given_up() {
        let folder = tempfile::tempdir().expect("a folder");
        let pictures = WaitingPictures::beside(Some(folder.path().to_path_buf()));
        pictures.may_take(Some(15));

        let mut kept = keep(&pictures, 0..1);
        assert!(!pictures.has_a_file());
        kept.extend(keep(&pictures, 1..3));

        assert!(pictures.has_a_file() && !pictures.gave_up());
        assert_unchanged(&kept);
    }

    #[test]
    fn pictures_that_cannot_be_read_back_are_given_up() {
        let (pictures, room) = on_a_disk(35, false);
        let _kept = keep(&pictures, 0..3);

        assert!(pictures.leave_the_disk(None));

        assert!(pictures.gave_up());
        assert_eq!(room.load(Ordering::SeqCst), 35);
    }

    #[test]
    fn the_room_of_a_picture_no_longer_wanted_is_used_again() {
        let (pictures, room) = on_a_disk(35, true);
        let mut kept = keep(&pictures, 0..3);

        drop(kept.remove(1));
        kept.insert(1, pictures.keep(&png(1), || ()).expect("room"));

        assert_eq!(room.load(Ordering::SeqCst), 5);
        assert!(pictures.has_a_file());
        assert_unchanged(&kept);
        drop(kept);
        assert!(pictures.leave_the_disk(Some(0)), "no picture needs memory");
        assert!(!pictures.gave_up());
    }

    #[test]
    fn the_file_has_no_name_a_run_could_leave_behind() {
        let folder = tempfile::tempdir().expect("a folder");
        let pictures = WaitingPictures::beside(Some(folder.path().to_path_buf()));
        pictures.use_a_file();
        let kept = keep(&pictures, 0..3);

        assert!(pictures.has_a_file());
        #[cfg(unix)]
        assert_eq!(folder.path().read_dir().expect("the folder").count(), 0);
        assert_unchanged(&kept);
        pictures.give_up();
        assert_eq!(folder.path().read_dir().expect("the folder").count(), 0);
    }
}
