//! The fingerprint of the input file, and the proof that the analysis read the bytes it names.
//!
//! Every byte is hashed before the analysis starts and once more after the last reading. Where the
//! file fits into the memory, the first hashing takes each block on its own, on several threads, and
//! the fingerprint of the whole file is taken beside the analysis. Why:
//! `docs/adr/0503-the-analysis-starts-beside-the-first-fingerprint.md`.

use std::fs::File;
use std::io::{self, Read as _, Seek as _};
use std::num::NonZeroUsize;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, OnceLock, PoisonError, mpsc};
use std::thread;

use seizurecheck_report::{InputFile, Sha3Digest};
use sha3::{Digest as _, Sha3_256};

use crate::no_verdict::NoVerdict;

/// What a run says of a file whose bytes changed under it.
const CHANGED: &str = "the file changed while seizurecheck read it. Check it again once no \
                       program writes to it";

/// The bytes read and hashed at once.
const BLOCK: usize = 1 << 20;

/// Up to this many bytes the whole file is hashed first. That takes a few hundredths of a second,
/// which the threads would not shorten.
const SMALL: u64 = 16 << 20;

/// The length of a file and the SHA3-256 digests of its blocks, in order.
#[derive(Debug, PartialEq, Eq)]
struct Blocks {
    size: u64,
    digests: Vec<[u8; 32]>,
}

/// What the bytes of the file were before the analysis read them.
#[derive(Debug, Clone)]
enum Before {
    Whole(u64, Sha3Digest),
    Blocks(Arc<Blocks>),
}

/// The fingerprint of the whole file, taken beside the analysis.
#[derive(Debug, Default)]
struct Beside {
    running: Mutex<Option<thread::JoinHandle<Result<Sha3Digest, String>>>>,
    cancel: Arc<AtomicBool>,
    taken: OnceLock<Result<Sha3Digest, String>>,
}

impl Beside {
    /// Takes the fingerprint of `file`, whose blocks were `before`, on a thread of its own, or at
    /// once where none can start.
    fn start(file: File, before: &Arc<Blocks>) -> Self {
        let beside = Self::default();
        let file = Arc::new(file);
        let (theirs, blocks, cancel) = (
            Arc::clone(&file),
            Arc::clone(before),
            Arc::clone(&beside.cancel),
        );
        let running = thread::Builder::new().spawn(move || of_blocks(&theirs, &blocks, &cancel));
        match running {
            Ok(running) => {
                *beside.running.lock().unwrap_or_else(PoisonError::into_inner) = Some(running);
            }
            Err(_) => {
                let digest = of_blocks(&file, before, &beside.cancel);
                beside.taken.get_or_init(|| digest);
            }
        }
        beside
    }

    /// Ends the thread, if it still runs, and gives what it found.
    fn join(&self) -> Option<Result<Sha3Digest, String>> {
        let running = self
            .running
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .take()?;
        Some(
            running
                .join()
                .unwrap_or_else(|panic| std::panic::resume_unwind(panic)),
        )
    }
}

impl Drop for Beside {
    fn drop(&mut self) {
        self.cancel.store(true, Ordering::Relaxed);
        if let Some(running) = self
            .running
            .get_mut()
            .unwrap_or_else(PoisonError::into_inner)
            .take()
        {
            let _ = running.join();
        }
    }
}

/// The input file as it was when the run started.
#[derive(Debug)]
pub(super) struct Input {
    name: String,
    before: Before,
    /// `None` where [`Before::Whole`] has the fingerprint.
    beside: Option<Beside>,
    threads: NonZeroUsize,
}

impl Input {
    /// Hashes every byte of the file at `path`, on up to `threads` threads. `available` is the
    /// memory the system can give, in bytes, or `None` where that is not known.
    pub(super) fn read(
        path: &Path,
        threads: NonZeroUsize,
        available: Option<u64>,
    ) -> Result<Self, NoVerdict> {
        let (name, file) = open_input_file(path)?;
        let size = file.metadata().map_or(0, |metadata| metadata.len());
        let never = AtomicBool::new(false);
        let failed = |reason: String| NoVerdict::unfinished(path, reason);
        let (before, beside) = if in_blocks(size, threads, available) {
            let blocks = Arc::new(blocks(&file, threads, &never, |_| ()).map_err(failed)?);
            let beside = Beside::start(file, &blocks);
            (Before::Blocks(blocks), Some(beside))
        } else {
            let (size, digest) = whole(&file, &never).map_err(failed)?;
            (Before::Whole(size, digest), None)
        };
        Ok(Self {
            name,
            before,
            beside,
            threads,
        })
    }

    /// The name, the size and the fingerprint for the report. Waits for the fingerprint, and gives
    /// no verdict when it was taken of other bytes than the ones hashed before the analysis.
    pub(super) fn reported(&self, path: &Path) -> Result<InputFile, NoVerdict> {
        let (size_bytes, sha3_256) = match (&self.before, &self.beside) {
            (Before::Blocks(blocks), Some(beside)) => {
                let taken = beside
                    .taken
                    .get_or_init(|| beside.join().unwrap_or_else(|| Err(CHANGED.to_owned())));
                let digest = taken
                    .clone()
                    .map_err(|reason| NoVerdict::unfinished(path, reason))?;
                (blocks.size, digest)
            }
            (Before::Whole(size, digest), _) => (*size, *digest),
            (Before::Blocks(_), None) => unreachable!("blocks have a fingerprint beside them"),
        };
        Ok(InputFile {
            name: self.name.clone(),
            size_bytes,
            sha3_256,
        })
    }
}

/// Whether the blocks of a file of `size` bytes are hashed first, on `threads` threads, and the
/// whole file beside the analysis. The processors hash everything twice as often then, so that two
/// threads gain nothing. It reads the file once more, so the file has to stay in the memory the
/// system can give, with as much left for the analysis: a disk would have to read it again.
fn in_blocks(size: u64, threads: NonZeroUsize, available: Option<u64>) -> bool {
    threads.get() > 2 && size > SMALL && available.is_some_and(|available| size <= available / 2)
}

/// Hashes the file at `path` again and gives no verdict when its bytes are no longer the ones that
/// `before` was taken of: the analysis or the still frames may then have read another file.
fn look_again(
    path: &Path,
    before: &Before,
    threads: NonZeroUsize,
    cancel: &AtomicBool,
) -> Result<(), NoVerdict> {
    let (_, file) = open_input_file(path)?;
    let same = match before {
        Before::Whole(size, digest) => {
            whole(&file, cancel).map(|again| again == (*size, *digest))
        }
        Before::Blocks(before) => {
            blocks(&file, threads, cancel, |_| ()).map(|again| again == **before)
        }
    };
    match same {
        Ok(true) => Ok(()),
        Ok(false) => Err(NoVerdict::unfinished(path, CHANGED)),
        Err(reason) => Err(NoVerdict::unfinished(path, reason)),
    }
}

/// [`look_again`] on the calling thread, until it is done.
pub(super) fn unchanged(path: &Path, input: &Input) -> Result<(), NoVerdict> {
    look_again(path, &input.before, input.threads, &AtomicBool::new(false))
}

/// [`look_again`] in the background, once every read of the input file is over, beside the still
/// frames that are kept already and the writing of the reports.
pub(super) struct PendingUnchanged {
    cancel: Arc<AtomicBool>,
    handle: Option<thread::JoinHandle<Result<(), NoVerdict>>>,
    sync_result: Option<Result<(), NoVerdict>>,
}

impl PendingUnchanged {
    pub(super) fn start(path: &Path, input: &Input) -> Self {
        let cancel = Arc::new(AtomicBool::new(false));
        let (before, threads) = (input.before.clone(), input.threads);
        let (theirs, stop) = (path.to_path_buf(), Arc::clone(&cancel));
        let handle = thread::Builder::new()
            .spawn(move || look_again(&theirs, &before, threads, &stop))
            .ok();
        let sync_result = handle.is_none().then(|| unchanged(path, input));
        Self {
            cancel,
            handle,
            sync_result,
        }
    }

    pub(super) fn finish(mut self) -> Result<(), NoVerdict> {
        if let Some(handle) = self.handle.take() {
            handle
                .join()
                .unwrap_or_else(|panic| std::panic::resume_unwind(panic))
        } else {
            self.sync_result.take().unwrap_or(Ok(()))
        }
    }
}

impl Drop for PendingUnchanged {
    fn drop(&mut self) {
        if let Some(handle) = self.handle.take() {
            self.cancel.store(true, Ordering::Relaxed);
            let _ = handle.join();
        }
    }
}

fn open_input_file(path: &Path) -> Result<(String, File), NoVerdict> {
    // Opening a named pipe waits for a writer. Follow links here so /dev/stdin
    // still works when the shell redirected a regular file.
    let metadata = path.metadata().map_err(|error| {
        let reason = if error.kind() == io::ErrorKind::NotFound {
            "the file does not exist. Check its folder and its name".to_owned()
        } else {
            format!("cannot check the file type: {error}")
        };
        NoVerdict::unfinished(path, reason)
    })?;
    if !metadata.is_file() {
        return Err(NoVerdict::unfinished(
            path,
            "expected a regular file. seizurecheck reads the video several times and cannot \
             use a pipe or device. Save the video to a file and check that file",
        ));
    }
    let name = path
        .file_name()
        .ok_or_else(|| NoVerdict::unfinished(path, "the path names no file"))?
        .to_string_lossy()
        .into_owned();
    Ok((name, open_video(path)?))
}

fn open_video(path: &Path) -> Result<File, NoVerdict> {
    File::open(path)
        .map_err(|error| NoVerdict::unfinished(path, format!("cannot open the video: {error}")))
}

/// Reads `file` in order from its start and gives `take` each block with its place. `take` returns
/// the buffer for the next one. The last block can be shorter than the others.
fn read_in_order(
    mut file: &File,
    cancel: &AtomicBool,
    mut take: impl FnMut(usize, Vec<u8>) -> Vec<u8>,
) -> Result<u64, String> {
    file.rewind().map_err(|error| cannot_read(&error))?;
    let mut buffer = Vec::with_capacity(BLOCK);
    let mut size: u64 = 0;
    for place in 0.. {
        if cancel.load(Ordering::Relaxed) {
            return Err("input hashing cancelled".to_owned());
        }
        buffer.clear();
        let read = file
            .take(BLOCK as u64)
            .read_to_end(&mut buffer)
            .map_err(|error| cannot_read(&error))?;
        if read == 0 {
            break;
        }
        size += read as u64;
        buffer = take(place, buffer);
    }
    Ok(size)
}

fn cannot_read(error: &io::Error) -> String {
    format!("cannot read the video: {error}")
}

/// The size and the SHA3-256 digest of the whole `file`.
fn whole(file: &File, cancel: &AtomicBool) -> Result<(u64, Sha3Digest), String> {
    let mut hasher = Sha3_256::new();
    let size = read_in_order(file, cancel, |_, block| {
        hasher.update(&block);
        block
    })?;
    Ok((size, Sha3Digest(hasher.finalize().into())))
}

/// The SHA3-256 digest of the whole `file`, whose blocks must still be the ones of `before`. One
/// more thread hashes the blocks, or this one would take twice as long.
fn of_blocks(file: &File, before: &Blocks, cancel: &AtomicBool) -> Result<Sha3Digest, String> {
    let mut hasher = Sha3_256::new();
    let now = blocks(file, NonZeroUsize::MIN, cancel, |block| hasher.update(block))?;
    if now == *before {
        Ok(Sha3Digest(hasher.finalize().into()))
    } else {
        Err(CHANGED.to_owned())
    }
}

fn digest(block: &[u8]) -> [u8; 32] {
    Sha3_256::digest(block).into()
}

/// The size and the digests of the blocks of `file`. This thread reads them in order and shows each
/// to `see`, and up to `threads` others hash them.
fn blocks(
    file: &File,
    threads: NonZeroUsize,
    cancel: &AtomicBool,
    mut see: impl FnMut(&[u8]),
) -> Result<Blocks, String> {
    let (to_hash, waiting) = mpsc::channel::<(usize, Vec<u8>)>();
    let (free, buffers) = mpsc::channel();
    let waiting = Mutex::new(waiting);
    thread::scope(|scope| {
        let workers: Vec<_> = (0..threads.get())
            .map_while(|_| {
                let (free, waiting) = (free.clone(), &waiting);
                let hash = move || {
                    let mut digests = Vec::new();
                    loop {
                        let next = waiting
                            .lock()
                            .unwrap_or_else(PoisonError::into_inner)
                            .recv();
                        let Ok((place, block)) = next else {
                            return digests;
                        };
                        digests.push((place, digest(&block)));
                        // The reader has gone when it needs no more buffers.
                        let _ = free.send(block);
                    }
                };
                thread::Builder::new().spawn_scoped(scope, hash).ok()
            })
            .collect();
        // One block for each worker, one that waits, and the one being read.
        for _ in 0..=workers.len() {
            let _ = free.send(Vec::with_capacity(BLOCK));
        }
        drop(free);
        let mut digests = Vec::new();
        let size = read_in_order(file, cancel, |place, block| {
            see(&block);
            if workers.is_empty() {
                digests.push((place, digest(&block)));
                return block;
            }
            // Both fail only when every worker has panicked, which the join below passes on.
            let _ = to_hash.send((place, block));
            buffers.recv().unwrap_or_default()
        });
        drop(to_hash);
        for worker in workers {
            digests.extend(
                worker
                    .join()
                    .unwrap_or_else(|panic| std::panic::resume_unwind(panic)),
            );
        }
        digests.sort_unstable_by_key(|&(place, _)| place);
        Ok(Blocks {
            size: size?,
            digests: digests.into_iter().map(|(_, digest)| digest).collect(),
        })
    })
}

#[cfg(test)]
mod tests {
    use std::fs::{self, OpenOptions};
    use std::io::Write as _;
    use std::path::PathBuf;

    use super::*;

    const THREADS: NonZeroUsize = NonZeroUsize::new(4).unwrap();

    /// Three whole blocks and a short one.
    const LENGTH: usize = 3 * BLOCK + 77;

    fn bytes(length: usize) -> Vec<u8> {
        (0..length)
            .map(|at| (at % 241 + at / BLOCK) as u8)
            .collect()
    }

    fn written(test: &str, bytes: &[u8]) -> PathBuf {
        let directory = std::env::temp_dir()
            .join("seizurecheck-cli-unit")
            .join(test);
        fs::create_dir_all(&directory).expect("the scratch directory is created");
        let path = directory.join("video");
        fs::write(&path, bytes).expect("written");
        path
    }

    fn open(path: &Path) -> File {
        File::open(path).expect("opened")
    }

    fn blocks_of(path: &Path, threads: NonZeroUsize) -> Blocks {
        blocks(&open(path), threads, &AtomicBool::new(false), |_| ()).expect("read")
    }

    /// The input at `path` whose blocks were `before`, with its fingerprint taken now.
    fn input(path: &Path, before: Blocks) -> Input {
        let blocks = Arc::new(before);
        Input {
            name: "video".to_owned(),
            beside: Some(Beside::start(open(path), &blocks)),
            before: Before::Blocks(blocks),
            threads: THREADS,
        }
    }

    /// Every way in which another program can change a file of [`LENGTH`] bytes.
    fn changes() -> Vec<(&'static str, Vec<u8>)> {
        let other = |at: usize| {
            let mut bytes = bytes(LENGTH);
            bytes[at] ^= 1;
            bytes
        };
        vec![
            ("the first byte", other(0)),
            ("the last byte of a block", other(BLOCK - 1)),
            ("a byte in the middle", other(BLOCK + 5)),
            ("the last byte", other(LENGTH - 1)),
            ("a byte more", bytes(LENGTH + 1)),
            ("a block more", bytes(LENGTH + BLOCK)),
            ("a byte less", bytes(LENGTH - 1)),
            ("whole blocks alone", bytes(3 * BLOCK)),
            ("nothing", Vec::new()),
        ]
    }

    fn assert_changed<T: std::fmt::Debug>(result: Result<T, NoVerdict>, change: &str) {
        let error = result.expect_err(change);
        assert_eq!(error.exit_code(), 3, "{change}");
        assert!(error.to_string().contains(CHANGED), "{change}: {error}");
    }

    #[test]
    fn the_blocks_are_the_same_on_any_number_of_threads() {
        for length in [0, 1, BLOCK - 1, BLOCK, BLOCK + 1, 2 * BLOCK, LENGTH] {
            let bytes = bytes(length);
            let path = written("the_blocks_are_the_same", &bytes);
            let expected = Blocks {
                size: length as u64,
                digests: bytes.chunks(BLOCK).map(digest).collect(),
            };
            for threads in [1, 2, 3, 24] {
                let threads = NonZeroUsize::new(threads).expect("positive");
                assert_eq!(blocks_of(&path, threads), expected, "{length} on {threads}");
            }
        }
    }

    #[test]
    fn the_fingerprint_is_that_of_the_whole_file_in_either_order() {
        let bytes = bytes(usize::try_from(SMALL).expect("fits") + 1);
        let path = written("the_fingerprint_is_that_of_the_whole_file", &bytes);
        for available in [None, Some(u64::MAX)] {
            let input = Input::read(&path, THREADS, available).expect("read");
            assert_eq!(input.beside.is_some(), available.is_some());
            let expected = InputFile {
                name: "video".to_owned(),
                size_bytes: bytes.len() as u64,
                sha3_256: Sha3Digest(Sha3_256::digest(&bytes).into()),
            };
            assert_eq!(input.reported(&path).expect("unchanged"), expected);
            // An interlaced file asks for it once, but nothing keeps a caller from asking again.
            assert_eq!(input.reported(&path).expect("unchanged"), expected);
            unchanged(&path, &input).expect("unchanged");
            PendingUnchanged::start(&path, &input)
                .finish()
                .expect("unchanged");
        }
    }

    #[test]
    fn only_a_long_file_that_fits_twice_into_the_memory_is_hashed_in_blocks() {
        let gigabyte = 1_000_000_000;
        for (size, threads, available, expected) in [
            (SMALL + 1, 3, Some(2 * SMALL + 2), true),
            (SMALL + 1, 3, Some(2 * SMALL + 1), false),
            (SMALL, 24, Some(u64::MAX), false),
            (5 * gigabyte, 24, Some(10 * gigabyte), true),
            (5 * gigabyte, 2, Some(10 * gigabyte), false),
            (5 * gigabyte, 24, None, false),
            (55 * gigabyte, 24, Some(64 * gigabyte), false),
        ] {
            let threads = NonZeroUsize::new(threads).expect("positive");
            assert_eq!(
                in_blocks(size, threads, available),
                expected,
                "{size} bytes on {threads} with {available:?}"
            );
        }
    }

    #[test]
    fn a_change_before_the_fingerprint_reads_the_block_is_noticed() {
        for (change, after) in changes() {
            let path = written("a_change_before_the_fingerprint", &bytes(LENGTH));
            let before = blocks_of(&path, THREADS);
            fs::write(&path, after).expect("written");
            assert_changed(input(&path, before).reported(&path), change);
        }
    }

    #[test]
    fn a_change_after_the_fingerprint_is_noticed_at_the_last_look() {
        for (change, after) in changes() {
            for in_blocks in [true, false] {
                let path = written("a_change_after_the_fingerprint", &bytes(LENGTH));
                let input = if in_blocks {
                    input(&path, blocks_of(&path, THREADS))
                } else {
                    Input::read(&path, THREADS, None).expect("read")
                };
                input.reported(&path).expect("unchanged until now");
                fs::write(&path, &after).expect("written");
                assert_changed(unchanged(&path, &input), change);
                assert_changed(PendingUnchanged::start(&path, &input).finish(), change);
            }
        }
    }

    /// Bytes added while the blocks are read are in the blocks or are noticed by the fingerprint.
    #[test]
    fn a_file_that_grows_after_its_blocks_were_read_is_noticed() {
        let path = written("a_file_that_grows", &bytes(LENGTH));
        let before = blocks_of(&path, THREADS);
        OpenOptions::new()
            .append(true)
            .open(&path)
            .and_then(|mut file| file.write_all(b"more"))
            .expect("appended");
        assert_changed(input(&path, before).reported(&path), "four bytes more");
    }

    #[test]
    fn an_input_and_a_last_look_that_nobody_waits_for_end_early() {
        let path = written("nobody_waits", &bytes(LENGTH));
        let input = input(&path, blocks_of(&path, THREADS));
        drop(PendingUnchanged::start(&path, &input));
        drop(input);
        let cancelled = AtomicBool::new(true);
        assert!(whole(&open(&path), &cancelled).is_err());
        assert!(blocks(&open(&path), THREADS, &cancelled, |_| ()).is_err());
    }

    #[test]
    fn opening_a_file_removed_after_the_type_check_names_the_failed_operation() {
        let path = std::env::temp_dir().join("seizurecheck-no-such-video.mp4");
        let reason = std::fs::File::open(&path).expect_err("no such video");
        assert_eq!(
            open_video(&path).expect_err("opening fails").to_string(),
            format!(
                "{}: cannot open the video: {reason}. There is no verdict.",
                path.display()
            )
        );
    }

    #[test]
    fn a_read_failure_keeps_the_system_reason() {
        let path = written("a_read_failure", b"");
        let file = File::create(&path).expect("create a write-only file");
        for error in [
            whole(&file, &AtomicBool::new(false)).map(|_| ()),
            blocks(&file, THREADS, &AtomicBool::new(false), |_| ()).map(|_| ()),
        ] {
            let error = error.expect_err("reading a write-only file fails");
            assert!(error.starts_with("cannot read the video: "), "{error}");
        }
    }
}

#[cfg(test)]
mod zz_times {
    use super::*;
    use std::io::Write as _;
    use std::time::Instant;

    #[test]
    #[ignore = "measurement"]
    fn times() {
        let path = std::env::temp_dir().join("zz-times.bin");
        if !path.exists() {
            let mut state = 1_u64;
            let mut file = File::create(&path).unwrap();
            let mut block = vec![0_u8; BLOCK];
            for _ in 0..1500 {
                for word in block.chunks_exact_mut(8) {
                    state ^= state << 13;
                    state ^= state >> 7;
                    state ^= state << 17;
                    word.copy_from_slice(&state.to_le_bytes());
                }
                file.write_all(&block).unwrap();
            }
            file.sync_all().unwrap();
        }
        let never = AtomicBool::new(false);
        let time = |name: &str| {
            let file = File::open(&path).unwrap();
            let start = Instant::now();
            match name {
                "whole" => drop(whole(&file, &never).unwrap()),
                "beside" => {
                    let of = Blocks { size: 0, digests: Vec::new() };
                    drop(of_blocks(&file, &of, &never).unwrap_err());
                }
                n => drop(blocks(&file, n.parse().unwrap(), &never, |_| ()).unwrap()),
            }
            println!("ZZ {name:>6} {:.2} s", start.elapsed().as_secs_f64());
        };
        println!("ZZ threads {:?}", thread::available_parallelism());
        match std::env::var("ZZ_ONE") {
            Ok(one) => time(&one),
            Err(_) => {
                for _ in 0..3 {
                    ["whole", "beside", "1", "2", "3", "4", "8"].map(&time);
                }
            }
        }
    }
}
