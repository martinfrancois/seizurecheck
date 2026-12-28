//! The fingerprint of the input file, and the proof that the analysis read the bytes it names.
//!
//! Every byte is hashed before the analysis starts and once more after the last reading. Where the
//! file fits into the memory, the first hashing takes each block on its own, on several threads,
//! and the fingerprint of the whole file is taken beside the analysis. Why:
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

/// The most threads that hash the blocks. One thread reads for all of them, so more threads were no
/// faster: `docs/performance.md`, "The fingerprint beside the analysis".
const MOST_WORKERS: usize = 8;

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
    /// The fingerprint of the whole file follows beside the analysis.
    Blocks(Arc<Blocks>, Arc<Beside>),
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
        if let Ok(running) = running {
            *beside
                .running
                .lock()
                .unwrap_or_else(PoisonError::into_inner) = Some(running);
        } else {
            let digest = of_blocks(&file, before, &beside.cancel);
            beside.taken.get_or_init(|| digest);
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
        let before = if in_blocks(size, threads, available) {
            let blocks = Arc::new(blocks(&file, threads, &never, |_| ()).map_err(failed)?);
            let beside = Beside::start(file, &blocks);
            Before::Blocks(blocks, Arc::new(beside))
        } else {
            let (size, digest) = whole(&file, &never).map_err(failed)?;
            Before::Whole(size, digest)
        };
        Ok(Self {
            name,
            before,
            threads,
        })
    }

    /// The name, the size and the fingerprint for the report. Waits for the fingerprint, and gives
    /// no verdict when it was taken of other bytes than the ones hashed before the analysis.
    pub(super) fn reported(&self, path: &Path) -> Result<InputFile, NoVerdict> {
        let (size_bytes, sha3_256) = match &self.before {
            Before::Whole(size, digest) => (*size, *digest),
            Before::Blocks(blocks, beside) => {
                let taken = beside
                    .taken
                    .get_or_init(|| beside.join().unwrap_or_else(|| Err(CHANGED.to_owned())));
                let digest = taken
                    .clone()
                    .map_err(|reason| NoVerdict::unfinished(path, reason))?;
                (blocks.size, digest)
            }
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
        Before::Whole(size, digest) => whole(&file, cancel).map(|again| again == (*size, *digest)),
        Before::Blocks(before, _) => {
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

/// Runs what `last_reads` holds, once.
fn read_for_the_last_time<F: FnOnce(&AtomicBool)>(
    last_reads: &Mutex<Option<F>>,
    stop: &AtomicBool,
) {
    let last_reads = last_reads
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .take();
    if let Some(last_reads) = last_reads {
        last_reads(stop);
    }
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
        Self::start_after(path, input, |_| ())
    }

    /// The same once `last_reads` is over, which still reads the input file. It gets a flag that asks
    /// it to give up.
    pub(super) fn start_after(
        path: &Path,
        input: &Input,
        last_reads: impl FnOnce(&AtomicBool) + Send + 'static,
    ) -> Self {
        let cancel = Arc::new(AtomicBool::new(false));
        let (before, threads) = (input.before.clone(), input.threads);
        let (theirs, stop) = (path.to_path_buf(), Arc::clone(&cancel));
        // A thread that can't start drops its work, and then this one does it.
        let last_reads = Arc::new(Mutex::new(Some(last_reads)));
        let of_the_thread = Arc::clone(&last_reads);
        let handle = thread::Builder::new()
            .spawn(move || {
                read_for_the_last_time(&of_the_thread, &stop);
                look_again(&theirs, &before, threads, &stop)
            })
            .ok();
        let sync_result = handle.is_none().then(|| {
            read_for_the_last_time(&last_reads, &cancel);
            unchanged(path, input)
        });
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
/// the buffer for the next one, or `None` to stop. The last block can be shorter than the others.
/// No other thread may read through the same open file, because all of them move its place.
fn read_in_order(
    mut file: &File,
    cancel: &AtomicBool,
    mut take: impl FnMut(usize, Vec<u8>) -> Option<Vec<u8>>,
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
        let Some(next) = take(place, buffer) else {
            break;
        };
        buffer = next;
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
        Some(block)
    })?;
    Ok((size, Sha3Digest(hasher.finalize().into())))
}

/// The SHA3-256 digest of the whole `file`, whose blocks must still be the ones of `before`. One
/// more thread hashes the blocks, or this one would take twice as long.
fn of_blocks(file: &File, before: &Blocks, cancel: &AtomicBool) -> Result<Sha3Digest, String> {
    let mut hasher = Sha3_256::new();
    let now = blocks(file, NonZeroUsize::MIN, cancel, |block| {
        hasher.update(block);
    })?;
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
/// to `see`, and up to `threads` others hash them, but no more than [`MOST_WORKERS`].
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
        let workers: Vec<_> = (0..threads.get().min(MOST_WORKERS))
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
                        // Never fails: the reader keeps its end until the last worker is done.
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
                return Some(block);
            }
            // Never fails: the other end is not the workers' own.
            let _ = to_hash.send((place, block));
            // Fails when every worker has panicked. The join below passes that on.
            buffers.recv().ok()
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
    use std::fs;
    use std::path::PathBuf;

    use super::*;

    const THREADS: NonZeroUsize = NonZeroUsize::new(4).unwrap();

    /// Three whole blocks and a short one.
    const LENGTH: usize = 3 * BLOCK + 77;

    fn bytes(length: usize) -> Vec<u8> {
        (0..length)
            .map(|at| u8::try_from((at + at / BLOCK) % 241).expect("the remainder fits"))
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
        let before = Arc::new(before);
        let beside = Arc::new(Beside::start(open(path), &before));
        Input {
            name: "video".to_owned(),
            before: Before::Blocks(before, beside),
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
            let in_blocks = matches!(input.before, Before::Blocks(..));
            assert_eq!(in_blocks, available.is_some());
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

    #[test]
    fn an_input_and_a_last_look_that_nobody_waits_for_are_cancelled() {
        let path = written("nobody_waits", &bytes(LENGTH));
        let input = input(&path, blocks_of(&path, THREADS));
        let Before::Blocks(_, beside) = &input.before else {
            unreachable!("the input was hashed in blocks")
        };
        let pending = PendingUnchanged::start(&path, &input);
        let cancels = [Arc::clone(&beside.cancel), Arc::clone(&pending.cancel)];
        drop(pending);
        drop(input);
        for cancel in cancels {
            assert!(cancel.load(Ordering::Relaxed));
        }
    }

    #[test]
    fn a_change_during_the_last_reads_is_noticed_at_the_last_look() {
        let path = written("a_change_during_the_last_reads", &bytes(LENGTH));
        let input = Input::read(&path, THREADS, None).expect("read");
        PendingUnchanged::start_after(&path, &input, |_| ())
            .finish()
            .expect("unchanged");
        let theirs = path.clone();
        let pending = PendingUnchanged::start_after(&path, &input, move |_| {
            // A last look that did not wait would be over by then.
            thread::sleep(std::time::Duration::from_millis(200));
            fs::write(theirs, bytes(LENGTH - 1)).expect("written");
        });
        assert_changed(pending.finish(), "a byte less");
    }

    #[test]
    fn last_reads_that_nobody_waits_for_are_asked_to_give_up() {
        let path = written("last_reads_nobody_waits_for", &bytes(LENGTH));
        let input = Input::read(&path, THREADS, None).expect("read");
        let (gave_up, given_up) = mpsc::channel();
        let pending = PendingUnchanged::start_after(&path, &input, move |stop| {
            while !stop.load(Ordering::Relaxed) {
                thread::yield_now();
            }
            gave_up.send(()).expect("the test looks at it");
        });
        drop(pending);
        given_up
            .try_recv()
            .expect("dropping it waits for the last reads");
    }

    #[test]
    fn a_cancelled_reading_ends_before_the_first_block() {
        let path = written("a_cancelled_reading", &bytes(LENGTH));
        let cancelled = AtomicBool::new(true);
        assert!(whole(&open(&path), &cancelled).is_err());
        let seen = |_: &[u8]| panic!("a cancelled reading goes on");
        assert!(blocks(&open(&path), THREADS, &cancelled, seen).is_err());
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
