//! Where the pictures of the HTML report wait until the report is written: in a temporary file, so
//! that they take no memory, or in memory where the disk has no room for them.
//!
//! The file lies in the folder of the report, so it takes room the reports need. When a write
//! fails, to the file or to a report, the pictures leave the disk: they are read back into memory,
//! and when they don't fit there either, the report goes without them. Why:
//! `docs/adr/0605-the-pictures-of-the-report-leave-a-full-disk.md`.

use std::collections::HashMap;
use std::fmt;
use std::io::{self, Read, Seek, SeekFrom, Write};
use std::path::PathBuf;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use seizurecheck_report::{PngSource, StillData};

/// The temporary file, or what a test puts in its place.
trait PictureFile: Read + Write + Seek + Send {}

impl<T: Read + Write + Seek + Send> PictureFile for T {}

/// Where one picture is.
#[derive(Debug, Clone)]
enum Place {
    File { offset: u64, length: usize },
    Memory(Arc<[u8]>),
}

/// The pictures of one check that wait for its report. Every clone is the same store.
#[derive(Clone, Default)]
pub(super) struct WaitingPictures(Arc<Mutex<State>>);

#[derive(Default)]
struct State {
    /// The folder of the report, the first one asked to take the file.
    folder: Option<PathBuf>,
    /// Whether a file was asked for. A store that left the disk does not go back to it.
    asked_for_a_file: bool,
    file: Option<Box<dyn PictureFile>>,
    /// How far the file is filled.
    end: u64,
    /// The parts of the file whose picture is no longer wanted, as offset and length.
    unused: Vec<(u64, usize)>,
    places: HashMap<u64, Place>,
    next: u64,
    in_memory: u64,
    /// The memory the pictures may take, or `None` when their number is limited elsewhere.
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
        Self(Arc::new(Mutex::new(State {
            folder,
            ..State::default()
        })))
    }

    fn state(&self) -> MutexGuard<'_, State> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Makes the file, once: in the folder of the report, which avoids a `/tmp` that is memory,
    /// then in `/var/tmp` on Unix, then in the folder for temporary files. Without one the pictures
    /// stay in memory. The system deletes the file when the process ends in any way.
    pub(super) fn use_a_file(&self) {
        self.state().use_a_file();
    }

    /// Lets the pictures take `bytes` of memory more than they do now. `None` sets no limit.
    pub(super) fn may_take(&self, bytes: Option<u64>) {
        let mut state = self.state();
        state.may_take = bytes.map(|bytes| state.in_memory.saturating_add(bytes));
    }

    /// Keeps the PNG file `png` until the report is written. `None` when neither the disk nor the
    /// memory has room, and from then on.
    pub(super) fn keep(&self, png: &[u8]) -> Option<StillData> {
        let mut state = self.state();
        if state.gave_up {
            return None;
        }
        let id = state.next;
        state.next += 1;
        let mut kept = state.write(id, png);
        if !kept && state.move_into_memory() {
            kept = state.remember(id, png);
            if !kept {
                // Few pictures wait in memory without a file. It may have no room even for them.
                state.use_a_file();
                kept = state.write(id, png);
            }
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
    /// the file.
    pub(super) fn move_into_memory(&self, bytes: Option<u64>) -> bool {
        let mut state = self.state();
        state.may_take = bytes.map(|bytes| state.in_memory.saturating_add(bytes));
        state.file.is_some() && state.move_into_memory()
    }

    /// The same, but pictures that need more memory than `bytes` are given up. Says whether there
    /// was a file.
    pub(super) fn leave_the_disk(&self, bytes: Option<u64>) -> bool {
        self.move_into_memory(bytes) || {
            let mut state = self.state();
            let had_a_file = state.file.is_some();
            if had_a_file {
                state.give_up();
            }
            had_a_file
        }
    }

    /// Frees the room and the memory of every picture. No report shows one afterwards.
    pub(super) fn give_up(&self) {
        self.state().give_up();
    }

    /// Whether the pictures were given up.
    pub(super) fn gave_up(&self) -> bool {
        self.state().gave_up
    }

    #[cfg(test)]
    pub(super) fn has_a_file(&self) -> bool {
        self.state().file.is_some()
    }
}

impl State {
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
            .map(|file| Box::new(file) as Box<dyn PictureFile>);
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
        let mut on_disk: Vec<(u64, usize, u64)> = self
            .places
            .iter()
            .filter_map(|(&id, place)| match place {
                Place::File { offset, length } => Some((*offset, *length, id)),
                Place::Memory(_) => None,
            })
            .collect();
        on_disk.sort_unstable();
        let bytes = on_disk.iter().map(|&(_, length, _)| length as u64).sum();
        if !self.fits_in_memory(bytes) {
            return false;
        }
        self.unused.clear();
        let Some(mut file) = self.file.take() else {
            return true;
        };
        for (offset, length, id) in on_disk {
            let mut png = vec![0; length];
            let read = file
                .seek(SeekFrom::Start(offset))
                .and_then(|_| file.read_exact(&mut png));
            if read.is_err() {
                self.give_up();
                return true;
            }
            self.places.insert(id, Place::Memory(Arc::from(png)));
        }
        self.in_memory += bytes;
        true
    }

    fn give_up(&mut self) {
        self.file = None;
        self.unused = Vec::new();
        self.places = HashMap::new();
        self.in_memory = 0;
        self.asked_for_a_file = true;
        self.gave_up = true;
    }
}

impl PngSource for Waiting {
    fn length(&self) -> usize {
        self.length
    }

    fn read_at(&self, offset: usize, buffer: &mut [u8]) -> io::Result<()> {
        let mut state = self.pictures.state();
        match state.places.get(&self.id).cloned() {
            Some(Place::Memory(png)) => {
                drop(state);
                buffer.copy_from_slice(&png[offset..offset + buffer.len()]);
                Ok(())
            }
            Some(Place::File { offset: start, .. }) => {
                let file = state.file.as_mut().ok_or(io::ErrorKind::NotFound)?;
                file.seek(SeekFrom::Start(start + offset as u64))?;
                file.read_exact(buffer)
            }
            None => Err(io::Error::other("the picture was given up")),
        }
    }
}

impl Drop for Waiting {
    fn drop(&mut self) {
        let mut state = self.pictures.state();
        match state.places.remove(&self.id) {
            Some(Place::File { offset, length }) => state.unused.push((offset, length)),
            Some(Place::Memory(png)) => state.in_memory -= png.len() as u64,
            None => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use std::io::{self, Cursor, Read, Seek, SeekFrom, Write};
    use std::sync::Arc;
    use std::sync::atomic::{AtomicUsize, Ordering};

    use seizurecheck_report::StillData;

    use super::{State, WaitingPictures};

    /// The room of a disk that several files share.
    type Room = Arc<AtomicUsize>;

    /// A file that takes the room it grows by, writes as much as fits before it fails, as a real
    /// one does, and gives the room back when it goes.
    struct FileOnFullDisk {
        bytes: Cursor<Vec<u8>>,
        room: Room,
        readable: bool,
    }

    impl Write for FileOnFullDisk {
        fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
            let at = usize::try_from(self.bytes.position()).expect("a small file");
            let there = self.bytes.get_ref().len().saturating_sub(at);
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

    impl Read for FileOnFullDisk {
        fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
            if !self.readable {
                return Err(io::Error::other("the disk is gone"));
            }
            self.bytes.read(buffer)
        }
    }

    impl Seek for FileOnFullDisk {
        fn seek(&mut self, to: SeekFrom) -> io::Result<u64> {
            self.bytes.seek(to)
        }
    }

    impl Drop for FileOnFullDisk {
        fn drop(&mut self) {
            self.room
                .fetch_add(self.bytes.get_ref().len(), Ordering::SeqCst);
        }
    }

    /// Pictures that wait in a file on a disk with room for `room` bytes.
    fn on_a_disk(room: usize, readable: bool) -> (WaitingPictures, Room) {
        let room = Arc::new(AtomicUsize::new(room));
        let pictures = WaitingPictures::default();
        *pictures.state() = State {
            asked_for_a_file: true,
            file: Some(Box::new(FileOnFullDisk {
                bytes: Cursor::default(),
                room: Arc::clone(&room),
                readable,
            })),
            ..State::default()
        };
        (pictures, room)
    }

    /// Ten bytes that differ from picture to picture.
    fn png(picture: u8) -> [u8; 10] {
        std::array::from_fn(|at| picture * 16 + u8::try_from(at).expect("below 10"))
    }

    fn keep(pictures: &WaitingPictures, numbers: std::ops::Range<u8>) -> Vec<StillData> {
        numbers
            .map(|number| pictures.keep(&png(number)).expect("room for the picture"))
            .collect()
    }

    /// Whether `kept` still gives the pictures numbered from 0.
    fn assert_unchanged(kept: &[StillData]) {
        for (number, still) in (0..).zip(kept) {
            let in_memory = WaitingPictures::default();
            let expected = in_memory.keep(&png(number)).expect("no limit");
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
        assert!(pictures.keep(&png(3)).is_none());

        // The same while the pictures are still coming.
        let (pictures, room) = on_a_disk(35, true);
        pictures.may_take(Some(40));
        let _kept = keep(&pictures, 0..4);
        assert!(!pictures.gave_up());
        assert!(pictures.keep(&png(4)).is_none());
        assert!(pictures.gave_up());
        assert_eq!(room.load(Ordering::SeqCst), 35);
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
        kept.insert(1, pictures.keep(&png(1)).expect("room"));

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
