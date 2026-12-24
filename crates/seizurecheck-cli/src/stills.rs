//! The still frames of the HTML report: the first and the last frame of each failure, scaled
//! down to at most [`MAX_WIDTH`] pixels wide, with its window, flash area or pattern outlined.
//!
//! The report uses thumbnails captured during the analysis, of the first and the last frame of
//! flash failures and of pattern starts. A separate decode supplies any missing stills, such as
//! the last frame of a pattern. A frame of the second pass must have the timestamp the first pass
//! gave it, or the stills could show another picture than the one that failed. Why:
//! `docs/adr/0108-still-frames-come-from-a-second-pass-over-the-file.md`.

use std::collections::{BTreeMap, HashSet};
use std::fs::File;
use std::io::{Seek as _, SeekFrom, Write as _};
use std::num::{NonZeroU32, NonZeroUsize};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, mpsc};
use std::thread;

use seizurecheck_core::analysis::{Bounds, FrameTime};
use seizurecheck_core::colour::Range;
use seizurecheck_core::conversion::rgb_row;
use seizurecheck_core::frame::{BitDepth, Frame, PlanePool, Timestamp};
use seizurecheck_decode::{Options, Presentation, PresentationState, PresentedVideo};
use seizurecheck_report::{StillData, StillImage, Time, ValidatedPngDataUri, Window};

use crate::no_verdict::NoVerdict;
use crate::steps::Progress;

/// The widest a still frame is.
const MAX_WIDTH: u32 = 960;

/// Number of lightweight background thumbnail + PNG encoder workers during Pass 1 and replay.
const BACKGROUND_WORKERS: usize = 4;

/// Bounded queue depth for in-flight `Arc<Frame>` jobs handed to background thumbnail workers.
const BACKGROUND_QUEUE: usize = 16;

/// Append-only anonymous spill file holding raw PNG bytes for still frames on disk so large HTML
/// reports (thousands of stills) keep only 32-byte file-slice handles in RAM.
#[derive(Clone, Default)]
struct SpillStore {
    inner: Option<Arc<SpillInner>>,
}

struct SpillInner {
    file: Arc<Mutex<File>>,
    next_offset: Mutex<u64>,
}

impl SpillStore {
    /// Creates an anonymous spill file in `preferred_dir` (usually the HTML report's directory,
    /// avoiding RAM-backed `tmpfs` `/tmp`), falling back to `/var/tmp` on Unix and then
    /// `std::env::temp_dir()`. Returns an empty store (in-memory raw PNG fallback) if no writable
    /// temporary file can be created.
    fn open(preferred_dir: Option<&Path>) -> Self {
        let mut candidates: Vec<PathBuf> = Vec::new();
        if let Some(dir) = preferred_dir {
            candidates.push(dir.to_path_buf());
        }
        #[cfg(unix)]
        {
            candidates.push(PathBuf::from("/var/tmp"));
        }
        candidates.push(std::env::temp_dir());
        for dir in candidates {
            if let Ok(file) = tempfile::tempfile_in(&dir) {
                return Self {
                    inner: Some(Arc::new(SpillInner {
                        file: Arc::new(Mutex::new(file)),
                        next_offset: Mutex::new(0),
                    })),
                };
            }
        }
        Self { inner: None }
    }

    fn is_disk_backed(&self) -> bool {
        self.inner.is_some()
    }

    /// Stores `png_bytes` in the spill file when available, falling back to an in-memory raw PNG
    /// slice when no spill file is open or writing fails.
    fn store(&self, png_bytes: &[u8]) -> StillData {
        if let Some(inner) = &self.inner
            && let Ok(len) = u32::try_from(png_bytes.len())
        {
            let mut off_guard = inner
                .next_offset
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            let offset = *off_guard;
            let mut file_guard = inner
                .file
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            if file_guard.seek(SeekFrom::Start(offset)).is_ok()
                && file_guard.write_all(png_bytes).is_ok()
            {
                *off_guard = offset.saturating_add(u64::from(len));
                return StillData::from_png_file(Arc::clone(&inner.file), offset, len);
            }
        }
        StillData::from_png_bytes(Arc::from(png_bytes))
    }
}

/// The decoder threads of each reader of missing stills, where the file decodes on several.
pub const SEEKING_DECODER_THREADS: usize = 2;

/// The most readers that look for missing stills side by side in a check on `threads` threads.
pub fn seeking_workers(threads: usize) -> usize {
    (threads / 4).clamp(2, 8)
}

/// A still frame the report needs.
#[derive(Debug, Clone)]
pub struct Wanted {
    /// The identifier of the rule set.
    pub rule_set: String,
    /// The failure's position in the rule set's list.
    pub failure: usize,
    /// The frame to show.
    pub frame: FrameTime,
    /// When the frame is shown.
    pub time: Time,
    /// The part of the frame to outline.
    pub outline: Bounds,
}

/// A still frame already scaled and PNG-encoded as streaming [`StillData`].
#[derive(Debug, Clone)]
pub(super) struct EncodedStill {
    pub(super) rule_set: String,
    pub(super) failure: usize,
    pub(super) time: Time,
    pub(super) width: NonZeroU32,
    pub(super) height: NonZeroU32,
    pub(super) outline: Option<Window>,
    pub(super) data: StillData,
}

/// The frame the flash maps are drawn over when the report shows no still of a failure.
#[derive(Debug, Clone)]
pub(super) struct KeptFrame {
    pub(super) timestamp: Timestamp,
    pub(super) data_uri: ValidatedPngDataUri,
}

impl KeptFrame {
    pub(super) fn of(frame: &Frame) -> Self {
        Self {
            timestamp: frame.timestamp(),
            data_uri: encode_scaled(&scaled(frame), &mut Vec::new()).data_uri,
        }
    }
}

/// Reads the file again, with the options of the first reading, and gives a pre-encoded still
/// frame for each wanted one.
pub(super) fn read_encoded(
    path: &Path,
    options: &Options,
    progress: &dyn Progress,
    expected: Option<PresentationState>,
    wanted: &[Wanted],
    threads: NonZeroUsize,
) -> Result<Vec<EncodedStill>, NoVerdict> {
    read_encoded_with_cache(
        path,
        options,
        progress,
        expected,
        wanted,
        Pictures::default(),
        threads,
    )
}

#[derive(Default)]
struct PictureStore {
    remaining: u64,
    images: BTreeMap<u64, (Timestamp, StoredStill)>,
}

impl PictureStore {
    fn new(bytes: u64) -> Self {
        Self {
            remaining: bytes,
            images: BTreeMap::new(),
        }
    }

    fn insert(&mut self, position: u64, timestamp: Timestamp, encoded: StoredStill) {
        if self.images.contains_key(&position) {
            return;
        }
        let bytes = encoded.stored_bytes;
        // The fallback decoder stops at the last missing frame. Retaining
        // the newest positions minimizes that extra prefix even when replay
        // presents earlier pattern failures after the flash pass.
        while self.remaining < bytes
            && self
                .images
                .first_key_value()
                .is_some_and(|(&oldest, _)| position > oldest)
        {
            if let Some((_, (_, evicted))) = self.images.pop_first() {
                self.remaining = self.remaining.saturating_add(evicted.stored_bytes);
            }
        }
        if self.remaining >= bytes {
            self.images.insert(position, (timestamp, encoded));
            self.remaining -= bytes;
        }
    }
}

fn recycle_frame(frame: Arc<Frame>, pool: Option<&PlanePool>) {
    if let Some(pool) = pool
        && let Ok(owned) = Arc::try_unwrap(frame)
    {
        pool.put_frame(owned);
    }
}

type PictureJob = (u64, Arc<Frame>);
type SharedPictureRx = Arc<Mutex<mpsc::Receiver<PictureJob>>>;
type SeekChunkResult = Result<Option<Vec<(u64, StoredStill)>>, NoVerdict>;

fn drain_picture_queue(
    rx: &Mutex<mpsc::Receiver<PictureJob>>,
    store: &Mutex<PictureStore>,
    spill: &SpillStore,
    cancel: &AtomicBool,
    pool: Option<&PlanePool>,
) {
    let mut png_scratch = Vec::new();
    loop {
        let job = {
            let guard = rx.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
            guard.recv()
        };
        let Ok((position, frame)) = job else {
            break;
        };
        if cancel.load(Ordering::Relaxed) {
            recycle_frame(frame, pool);
            continue;
        }
        let timestamp = frame.timestamp();
        let scaled = scaled(&frame);
        recycle_frame(frame, pool);
        let encoded = encode_stored(&scaled, &mut png_scratch, spill);
        let mut guard = store
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        guard.insert(position, timestamp, encoded);
    }
}

/// Thread-safe handle into [`Pictures`] for capturing stills from parallel replay workers.
///
/// Must be dropped before [`Pictures::finish`] so the background worker channel closes cleanly.
pub(super) struct PictureCapture {
    seen: Arc<Mutex<HashSet<u64>>>,
    tx: Option<mpsc::SyncSender<PictureJob>>,
    store: Arc<Mutex<PictureStore>>,
    spill: SpillStore,
    pool: Option<PlanePool>,
}

impl PictureCapture {
    pub(super) fn capture_arc(&self, position: u64, frame: Arc<Frame>) {
        let inserted = {
            let mut guard = self
                .seen
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            guard.insert(position)
        };
        if !inserted {
            recycle_frame(frame, self.pool.as_ref());
            return;
        }
        if let Some(tx) = self.tx.as_ref() {
            if let Err(mpsc::SendError((_, returned))) = tx.send((position, frame)) {
                recycle_frame(returned, self.pool.as_ref());
            }
        } else {
            let timestamp = frame.timestamp();
            let scaled = scaled(&frame);
            recycle_frame(frame, self.pool.as_ref());
            let mut png_scratch = Vec::new();
            let encoded = encode_stored(&scaled, &mut png_scratch, &self.spill);
            let mut guard = self
                .store
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            guard.insert(position, timestamp, encoded);
        }
    }
}

/// One pre-encoded PNG thumbnail per source position, produced asynchronously by lightweight
/// background workers during Pass 1 and spilled to an anonymous temporary file so large reports
/// keep only compact file-slice handles in RAM. Keeps the source timestamp so the report can
/// reject a mismatched cache entry and read the frame again.
pub(super) struct Pictures {
    budget: u64,
    seen: Arc<Mutex<HashSet<u64>>>,
    pool: Option<PlanePool>,
    tx: Option<mpsc::SyncSender<PictureJob>>,
    rx: Option<SharedPictureRx>,
    store: Arc<Mutex<PictureStore>>,
    spill: SpillStore,
    spill_dir: Option<PathBuf>,
    cancel: Arc<AtomicBool>,
    workers: Vec<thread::JoinHandle<()>>,
    started: bool,
    sync_scratch: Vec<u8>,
    /// The position of the frame to keep for the flash maps, when the report shows any.
    pub(super) map_frame_at: Option<u64>,
}

impl Default for Pictures {
    fn default() -> Self {
        Self::new(0)
    }
}

impl Pictures {
    pub(super) fn new(bytes: u64) -> Self {
        Self::with_spill_dir(bytes, None)
    }

    pub(super) fn with_spill_dir(bytes: u64, spill_dir: Option<PathBuf>) -> Self {
        Self {
            budget: bytes,
            seen: Arc::new(Mutex::new(HashSet::new())),
            pool: None,
            tx: None,
            rx: None,
            store: Arc::new(Mutex::new(PictureStore::new(bytes))),
            spill: SpillStore::default(),
            spill_dir,
            cancel: Arc::new(AtomicBool::new(false)),
            workers: Vec::new(),
            started: false,
            sync_scratch: Vec::new(),
            map_frame_at: None,
        }
    }

    pub(super) fn set_plane_pool(&mut self, pool: PlanePool) {
        self.pool = Some(pool);
    }

    /// Returns a `Send + Sync` capture handle for parallel replay workers, or `None` when
    /// thumbnail caching is disabled (`budget == 0`).
    pub(super) fn capture_handle(&mut self) -> Option<PictureCapture> {
        if self.budget == 0 {
            return None;
        }
        self.ensure_started();
        Some(PictureCapture {
            seen: Arc::clone(&self.seen),
            tx: self.tx.clone(),
            store: Arc::clone(&self.store),
            spill: self.spill.clone(),
            pool: self.pool.clone(),
        })
    }

    fn ensure_started(&mut self) {
        if self.started || self.budget == 0 {
            return;
        }
        self.started = true;
        if !self.spill.is_disk_backed() {
            self.spill = SpillStore::open(self.spill_dir.as_deref());
        }
        let (tx, rx) = mpsc::sync_channel::<(u64, Arc<Frame>)>(BACKGROUND_QUEUE);
        let rx = Arc::new(Mutex::new(rx));
        let mut workers = Vec::with_capacity(BACKGROUND_WORKERS);
        for _ in 0..BACKGROUND_WORKERS {
            let worker_rx = Arc::clone(&rx);
            let worker_store = Arc::clone(&self.store);
            let worker_spill = self.spill.clone();
            let worker_cancel = Arc::clone(&self.cancel);
            let worker_pool = self.pool.clone();
            if let Ok(handle) = thread::Builder::new().spawn(move || {
                drain_picture_queue(
                    &worker_rx,
                    &worker_store,
                    &worker_spill,
                    &worker_cancel,
                    worker_pool.as_ref(),
                );
            }) {
                workers.push(handle);
            }
        }
        if !workers.is_empty() {
            self.tx = Some(tx);
            self.rx = Some(rx);
            self.workers = workers;
        }
    }

    pub(super) fn capture_arc(&mut self, position: u64, frame: Arc<Frame>) {
        if self.budget == 0 {
            recycle_frame(frame, self.pool.as_ref());
            return;
        }
        let inserted = {
            let mut guard = self
                .seen
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            guard.insert(position)
        };
        if !inserted {
            recycle_frame(frame, self.pool.as_ref());
            return;
        }
        self.ensure_started();
        if let Some(tx) = self.tx.as_ref() {
            if let Err(mpsc::SendError((_, returned))) = tx.send((position, frame)) {
                recycle_frame(returned, self.pool.as_ref());
            }
        } else {
            let timestamp = frame.timestamp();
            let scaled = scaled(&frame);
            recycle_frame(frame, self.pool.as_ref());
            let encoded = encode_stored(&scaled, &mut self.sync_scratch, &self.spill);
            let mut guard = self
                .store
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            guard.insert(position, timestamp, encoded);
        }
    }

    /// Joins all background thumbnail encoder workers so `self.store` contains every captured
    /// still, then returns whether every wanted still is already cached with an exact matching
    /// timestamp (so [`read_encoded_with_cache`] is guaranteed not to reopen the input file).
    pub(super) fn finish_and_check_all(&mut self, wanted: &[Wanted]) -> bool {
        self.finish_background();
        if wanted.is_empty() {
            return true;
        }
        let store = self
            .store
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        wanted.iter().all(|still| {
            store
                .images
                .get(&still.frame.frame)
                .is_some_and(|(ts, _)| *ts == still.frame.timestamp)
        })
    }

    fn finish_background(&mut self) {
        self.tx = None;
        if let Some(rx) = self.rx.take() {
            drain_picture_queue(
                &rx,
                &self.store,
                &self.spill,
                &self.cancel,
                self.pool.as_ref(),
            );
        }
        for handle in self.workers.drain(..) {
            handle
                .join()
                .unwrap_or_else(|panic| std::panic::resume_unwind(panic));
        }
    }

    fn finish(
        mut self,
    ) -> (
        BTreeMap<u64, (Timestamp, StoredStill)>,
        SpillStore,
        Option<PathBuf>,
    ) {
        self.finish_background();
        let mut guard = self
            .store
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let images = std::mem::take(&mut guard.images);
        drop(guard);
        (images, self.spill.clone(), self.spill_dir.clone())
    }
}

impl Drop for Pictures {
    fn drop(&mut self) {
        if !self.workers.is_empty() {
            self.cancel.store(true, Ordering::Relaxed);
            self.tx = None;
            self.rx = None;
            for handle in self.workers.drain(..) {
                let _ = handle.join();
            }
        }
    }
}

fn read_seek_chunk(
    path: &Path,
    options: &Options,
    presentation: Presentation,
    chunk: &[(u64, Timestamp)],
    spill: &SpillStore,
    progress: &dyn Progress,
) -> Result<Option<Vec<(u64, StoredStill)>>, NoVerdict> {
    const SEEK_THRESHOLD: u64 = 250;
    let mut video = PresentedVideo::open_with(path, options, presentation)
        .map_err(|error| NoVerdict::unfinished(path, error))?;
    let mut position = 0_u64;
    let mut png_scratch = Vec::new();
    let mut out = Vec::with_capacity(chunk.len());
    for &(target_index, timestamp) in chunk {
        if target_index.saturating_sub(position) >= SEEK_THRESHOLD {
            if let Some(frame) = video.seek_replay_to(timestamp) {
                if frame.timestamp() != timestamp {
                    return Err(NoVerdict::unfinished(
                        path,
                        "the second reading of the file, for the still frames, gave another frame \
                         at a failure than the analysis read",
                    ));
                }
                out.push((
                    target_index,
                    encode_stored(&scaled(&frame), &mut png_scratch, spill),
                ));
                progress.frame();
                position = target_index + 1;
                continue;
            }
            return Ok(None);
        }
        while position < target_index {
            if !video.skip_replay_picture() {
                return Ok(None);
            }
            position += 1;
        }
        if position != target_index {
            return Ok(Some(out));
        }
        let Some(frame) = video.next() else {
            return Ok(Some(out));
        };
        let frame = frame.map_err(|error| NoVerdict::unfinished(path, error))?;
        if frame.timestamp() != timestamp {
            return Err(NoVerdict::unfinished(
                path,
                "the second reading of the file, for the still frames, gave another frame at a \
                 failure than the analysis read",
            ));
        }
        out.push((
            target_index,
            encode_stored(&scaled(&frame), &mut png_scratch, spill),
        ));
        progress.frame();
        position += 1;
    }
    Ok(Some(out))
}

fn encode_decoded_missing(
    decoded: Vec<(u64, Frame)>,
    threads: NonZeroUsize,
    spill: &SpillStore,
    images: &mut BTreeMap<u64, StoredStill>,
) {
    if decoded.is_empty() {
        return;
    }
    let workers = threads.get().min(decoded.len()).max(1);
    if workers == 1 {
        let mut png_scratch = Vec::new();
        for (index, frame) in decoded {
            images.insert(
                index,
                encode_stored(&scaled(&frame), &mut png_scratch, spill),
            );
        }
        return;
    }
    let next = std::sync::atomic::AtomicUsize::new(0);
    let run_worker = || {
        let mut png_scratch = Vec::new();
        let mut local = Vec::new();
        loop {
            let idx = next.fetch_add(1, Ordering::Relaxed);
            let Some((position, frame)) = decoded.get(idx) else {
                break;
            };
            local.push((
                *position,
                encode_stored(&scaled(frame), &mut png_scratch, spill),
            ));
        }
        local
    };
    thread::scope(|scope| {
        let handles: Vec<_> = (1..workers)
            .filter_map(|_| thread::Builder::new().spawn_scoped(scope, run_worker).ok())
            .collect();
        for (position, encoded) in run_worker() {
            images.insert(position, encoded);
        }
        for handle in handles {
            for (position, encoded) in handle
                .join()
                .unwrap_or_else(|panic| std::panic::resume_unwind(panic))
            {
                images.insert(position, encoded);
            }
        }
    });
}

#[expect(
    clippy::too_many_lines,
    reason = "reads uncached stills via keyframe seeking with verified sequential fallback"
)]
pub(super) fn read_encoded_with_cache(
    path: &Path,
    options: &Options,
    progress: &dyn Progress,
    expected: Option<PresentationState>,
    wanted: &[Wanted],
    saved: Pictures,
    threads: NonZeroUsize,
) -> Result<Vec<EncodedStill>, NoVerdict> {
    const SEEK_THRESHOLD: u64 = 250;
    const SEQUENTIAL_ENCODE_BATCH: usize = 16;
    let presentation = if expected.is_some() {
        Presentation::SpatialBobRepeat
    } else {
        Presentation::StoredPictures
    };
    let (mut saved_images, mut spill, spill_dir) = saved.finish();
    let mut images: BTreeMap<u64, StoredStill> = BTreeMap::new();
    for still in wanted {
        if let Some((timestamp, image)) = saved_images.remove(&still.frame.frame)
            && timestamp == still.frame.timestamp
        {
            images.insert(still.frame.frame, image);
        }
    }
    drop(saved_images);
    let mut missing = BTreeMap::new();
    for still in wanted {
        if !images.contains_key(&still.frame.frame) {
            missing
                .entry(still.frame.frame)
                .or_insert(still.frame.timestamp);
        }
    }
    if let Some((&last, _)) = missing.last_key_value() {
        if !spill.is_disk_backed() && missing.len() >= 8 {
            spill = SpillStore::open(spill_dir.as_deref());
        }
        if expected.is_none() {
            progress.pass(
                "reading missing stills",
                u64::try_from(missing.len()).ok(),
                95,
            );
            let missing_list: Vec<(u64, Timestamp)> =
                missing.iter().map(|(&k, &v)| (k, v)).collect();
            let mut fell_back = false;
            if threads.get() >= 4 && missing_list.len() >= 4 && last >= SEEK_THRESHOLD * 2 {
                let workers = seeking_workers(threads.get()).min(missing_list.len());
                let chunk_len = missing_list.len().div_ceil(workers);
                let mut worker_options = options.clone();
                worker_options.decode_threads =
                    SEEKING_DECODER_THREADS.min(options.decode_threads.max(1));
                let spill_ref = &spill;
                let results: Vec<SeekChunkResult> = thread::scope(|scope| {
                    let handles: Vec<_> = missing_list
                        .chunks(chunk_len)
                        .map(|chunk| {
                            let opts = &worker_options;
                            scope.spawn(move || {
                                read_seek_chunk(
                                    path,
                                    opts,
                                    presentation,
                                    chunk,
                                    spill_ref,
                                    progress,
                                )
                            })
                        })
                        .collect();
                    handles
                        .into_iter()
                        .map(|handle| {
                            handle
                                .join()
                                .unwrap_or_else(|panic| std::panic::resume_unwind(panic))
                        })
                        .collect()
                });
                for result in results {
                    match result? {
                        Some(entries) => {
                            for (pos, encoded) in entries {
                                images.entry(pos).or_insert(encoded);
                            }
                        }
                        None => {
                            fell_back = true;
                        }
                    }
                }
            } else {
                match read_seek_chunk(path, options, presentation, &missing_list, &spill, progress)?
                {
                    Some(entries) => {
                        for (pos, encoded) in entries {
                            images.entry(pos).or_insert(encoded);
                        }
                    }
                    None => {
                        fell_back = true;
                    }
                }
            }
            if fell_back {
                progress.pass("rereading for stills", last.checked_add(1), 95);
                let mut video = PresentedVideo::open_with(path, options, presentation)
                    .map_err(|error| NoVerdict::unfinished(path, error))?;
                let mut decoded = Vec::with_capacity(SEQUENTIAL_ENCODE_BATCH);
                for index in 0..=last {
                    let Some(frame) = video.next() else {
                        break;
                    };
                    let frame = frame.map_err(|error| NoVerdict::unfinished(path, error))?;
                    progress.frame();
                    if let Some(&timestamp) = missing.get(&index) {
                        if frame.timestamp() != timestamp {
                            return Err(NoVerdict::unfinished(
                                path,
                                "the second reading of the file, for the still frames, gave \
                                 another frame at a failure than the analysis read",
                            ));
                        }
                        if !images.contains_key(&index) {
                            decoded.push((index, frame));
                            if decoded.len() >= SEQUENTIAL_ENCODE_BATCH {
                                encode_decoded_missing(
                                    std::mem::take(&mut decoded),
                                    threads,
                                    &spill,
                                    &mut images,
                                );
                            }
                        }
                    }
                }
                if !decoded.is_empty() {
                    encode_decoded_missing(decoded, threads, &spill, &mut images);
                }
            }
        } else {
            progress.pass("reading field stills", last.checked_add(1), 95);
            let mut video = PresentedVideo::open_with(path, options, presentation)
                .map_err(|error| NoVerdict::unfinished(path, error))?;
            let mut decoded = Vec::with_capacity(SEQUENTIAL_ENCODE_BATCH);
            for index in 0..=last {
                let Some(frame) = video.next() else {
                    break;
                };
                let frame = frame.map_err(|error| NoVerdict::unfinished(path, error))?;
                progress.frame();
                if let Some(&timestamp) = missing.get(&index) {
                    if frame.timestamp() != timestamp
                        || expected.and_then(|state| state.source_at(index))
                            != video.state().and_then(|state| state.source_at(index))
                    {
                        return Err(NoVerdict::unfinished(
                            path,
                            "the second reading of the file, for the still frames, gave another \
                             frame at a failure than the analysis read",
                        ));
                    }
                    decoded.push((index, frame));
                    if decoded.len() >= SEQUENTIAL_ENCODE_BATCH {
                        encode_decoded_missing(
                            std::mem::take(&mut decoded),
                            threads,
                            &spill,
                            &mut images,
                        );
                    }
                }
            }
            if !decoded.is_empty() {
                encode_decoded_missing(decoded, threads, &spill, &mut images);
            }
        }
    }
    wanted
        .iter()
        .map(|still| {
            let frame = still.frame.frame;
            let image = images.get(&frame).ok_or_else(|| {
                NoVerdict::unfinished(
                    path,
                    "the second reading of the file, for the still frames, ended before a \
                     failure",
                )
            })?;
            Ok(EncodedStill {
                rule_set: still.rule_set.clone(),
                failure: still.failure,
                time: still.time,
                width: image.width,
                height: image.height,
                outline: outline_for(still.outline, image.width, image.height, image.factor),
                data: image.data.clone(),
            })
        })
        .collect()
}

/// A frame scaled down by a whole factor.
#[derive(Debug, Clone)]
pub(super) struct Scaled {
    pub(super) image: StillImage,
    pub(super) factor: u32,
}

/// A scaled frame already encoded as a validated PNG `data:` URI (used for single images such as
/// marked pictures and the fallback flash-map frame).
#[derive(Debug, Clone)]
pub(super) struct EncodedScaled {
    pub(super) data_uri: ValidatedPngDataUri,
}

pub(super) fn encode_scaled(scaled: &Scaled, png_scratch: &mut Vec<u8>) -> EncodedScaled {
    let data_uri = scaled
        .image
        .encode_validated_png_data_uri_with_scratch(png_scratch);
    EncodedScaled { data_uri }
}

/// A scaled frame stored as raw PNG bytes (spilled to disk when available) for low-RAM streaming.
#[derive(Debug, Clone)]
struct StoredStill {
    width: NonZeroU32,
    height: NonZeroU32,
    factor: u32,
    stored_bytes: u64,
    data: StillData,
}

fn encode_stored(scaled: &Scaled, png_scratch: &mut Vec<u8>, spill: &SpillStore) -> StoredStill {
    scaled.image.encode_png_into(png_scratch);
    let stored_bytes = u64::try_from(png_scratch.len()).unwrap_or(u64::MAX);
    let data = spill.store(png_scratch);
    StoredStill {
        width: scaled.image.width,
        height: scaled.image.height,
        factor: scaled.factor,
        stored_bytes,
        data,
    }
}

/// The frame as 8-bit R'G'B', each block of `factor` by `factor` pixels averaged into one, with
/// the smallest factor that makes it at most [`MAX_WIDTH`] wide. A block at the right or bottom
/// edge can be smaller and is averaged over the pixels it has.
pub(super) fn scaled(frame: &Frame) -> Scaled {
    let format = frame.format();
    if format.width.div_ceil(MAX_WIDTH) == 2
        && format.bit_depth.bits() == 8
        && format.width.is_multiple_of(2)
        && format.height.is_multiple_of(2)
    {
        return half_size(frame);
    }
    scaled_blocks(frame)
}

/// Convert before averaging, with the same rounding as the general scaler.
/// Two source rows are enough for whole two-by-two blocks.
fn half_size(frame: &Frame) -> Scaled {
    let format = *frame.format();
    let convert = EightBits::new(format.colour.range, format.bit_depth);
    let levels: [u16; 256] = std::array::from_fn(|i| {
        u16::from(convert.convert(u16::try_from(i).expect("an 8-bit value")))
    });
    let width = format.width / 2;
    let height = format.height / 2;
    let mut above = Vec::new();
    let mut below = Vec::new();
    let mut rgb = Vec::with_capacity(width as usize * height as usize * 3);
    for y in 0..height as usize {
        rgb_row(frame, 2 * y, &mut above);
        rgb_row(frame, 2 * y + 1, &mut below);
        for (a, b) in above
            .as_chunks::<2>()
            .0
            .iter()
            .zip(below.as_chunks::<2>().0)
        {
            for c in 0..3 {
                let sum = levels[usize::from(a[0][c])]
                    + levels[usize::from(a[1][c])]
                    + levels[usize::from(b[0][c])]
                    + levels[usize::from(b[1][c])];
                rgb.push(u8::try_from((sum + 2) / 4).expect("average of four bytes"));
            }
        }
    }
    Scaled {
        image: StillImage {
            width: NonZeroU32::new(width).expect("a frame has columns"),
            height: NonZeroU32::new(height).expect("a frame has rows"),
            rgb,
        },
        factor: 2,
    }
}

fn scaled_blocks(frame: &Frame) -> Scaled {
    let format = *frame.format();
    let factor = format.width.div_ceil(MAX_WIDTH).max(1);
    let width = format.width.div_ceil(factor);
    let height = format.height.div_ceil(factor);
    let columns = usize::try_from(width).expect("a still fits in memory");
    let rows = usize::try_from(height).expect("a still fits in memory");
    let mut sums = vec![[0u32; 3]; columns * rows];
    let mut counts = vec![0u32; columns * rows];
    let to_eight_bits = EightBits::new(format.colour.range, format.bit_depth);
    let block = usize::try_from(factor).expect("a small factor");
    let mut row = Vec::new();
    for y in 0..usize::try_from(format.height).expect("a frame fits in memory") {
        rgb_row(frame, y, &mut row);
        let base = (y / block) * columns;
        for (x, pixel) in row.iter().enumerate() {
            let at = base + x / block;
            for (sum, &value) in sums[at].iter_mut().zip(pixel) {
                *sum += u32::from(to_eight_bits.convert(value));
            }
            counts[at] += 1;
        }
    }
    let rgb = sums
        .iter()
        .zip(&counts)
        .flat_map(|(sum, &count)| {
            sum.map(|total| {
                u8::try_from((total + count / 2) / count).expect("an average of bytes is a byte")
            })
        })
        .collect();
    Scaled {
        image: StillImage {
            width: NonZeroU32::new(width).expect("a frame has columns"),
            height: NonZeroU32::new(height).expect("a frame has rows"),
            rgb,
        },
        factor,
    }
}

/// Code values of any range and depth as 8-bit full-range values for display.
#[derive(Debug, Clone, Copy)]
struct EightBits {
    black: u32,
    span: u32,
}

impl EightBits {
    fn new(range: Range, bit_depth: BitDepth) -> Self {
        let black = range.black(bit_depth);
        Self {
            black: u32::from(black),
            span: u32::from(range.white(bit_depth) - black),
        }
    }

    fn convert(self, value: u16) -> u8 {
        let above_black = u32::from(value).saturating_sub(self.black).min(self.span);
        u8::try_from((above_black * 255 + self.span / 2) / self.span)
            .expect("a value at most the span scales to at most 255")
    }
}

/// The outline in the still's pixels: the blocks the bounds touch.
pub(super) fn outline_for(
    bounds: Bounds,
    width: NonZeroU32,
    height: NonZeroU32,
    factor: u32,
) -> Option<Window> {
    let left = bounds.left / factor;
    let top = bounds.top / factor;
    let right = bounds.right.div_ceil(factor).min(width.get());
    let bottom = bounds.bottom.div_ceil(factor).min(height.get());
    Some(Window {
        x: left,
        y: top,
        width: NonZeroU32::new(right.checked_sub(left)?)?,
        height: NonZeroU32::new(bottom.checked_sub(top)?)?,
    })
}

#[cfg(test)]
mod tests {
    use super::EightBits;
    use seizurecheck_core::colour::Range;
    use seizurecheck_core::frame::BitDepth;

    fn depth(bits: u8) -> BitDepth {
        BitDepth::new(bits).expect("a depth from 8 to 16 bits")
    }

    #[test]
    fn narrow_range_black_and_white_become_0_and_255() {
        let eight = EightBits::new(Range::Narrow, depth(8));
        assert_eq!(eight.convert(16), 0);
        assert_eq!(eight.convert(235), 255);
        assert_eq!(eight.convert(0), 0);
        assert_eq!(eight.convert(255), 255);
        let ten = EightBits::new(Range::Narrow, depth(10));
        assert_eq!(ten.convert(64), 0);
        assert_eq!(ten.convert(940), 255);
    }

    #[test]
    fn full_range_keeps_8_bits_and_scales_deeper_samples() {
        let eight = EightBits::new(Range::Full, depth(8));
        assert_eq!(eight.convert(128), 128);
        let sixteen = EightBits::new(Range::Full, depth(16));
        assert_eq!(sixteen.convert(65535), 255);
        assert_eq!(sixteen.convert(32896), 128);
    }

    #[test]
    fn picture_capture_handle_deduplicates_across_threads_and_serves_cache() {
        use std::num::NonZeroUsize;
        use std::path::PathBuf;
        use std::sync::Arc;
        use std::thread;

        use seizurecheck_core::analysis::{Bounds, FrameTime};
        use seizurecheck_decode::{Options, Presentation, PresentedVideo};
        use seizurecheck_report::Time;

        let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../seizurecheck-decode/tests/fixtures/media/apng-delays-of-a-thirtieth.apng");
        let options = Options::default();
        let mut video = PresentedVideo::open_with(&path, &options, Presentation::StoredPictures)
            .expect("open fixture");
        let mut frames = Vec::new();
        while let Some(Ok(frame)) = video.next() {
            frames.push(Arc::new(frame));
        }
        assert!(frames.len() >= 2, "fixture must have multiple frames");

        let mut pictures = super::Pictures::new(1 << 24);
        let handle = Arc::new(pictures.capture_handle().expect("cache enabled"));
        thread::scope(|scope| {
            for _ in 0..4 {
                let cap = Arc::clone(&handle);
                let frames_ref = &frames;
                scope.spawn(move || {
                    for (idx, frame) in frames_ref.iter().enumerate() {
                        cap.capture_arc(idx as u64, Arc::clone(frame));
                    }
                });
            }
        });
        drop(handle);

        let last_idx = frames.len() - 1;
        let wanted = vec![
            super::Wanted {
                rule_set: "rule".to_owned(),
                failure: 0,
                frame: FrameTime {
                    frame: 0,
                    timestamp: frames[0].timestamp(),
                },
                time: Time::new(0, std::num::NonZeroU64::new(1).expect("nz")),
                outline: Bounds {
                    left: 0,
                    top: 0,
                    right: frames[0].format().width,
                    bottom: frames[0].format().height,
                },
            },
            super::Wanted {
                rule_set: "rule".to_owned(),
                failure: 1,
                frame: FrameTime {
                    frame: last_idx as u64,
                    timestamp: frames[last_idx].timestamp(),
                },
                time: Time::new(1, std::num::NonZeroU64::new(30).expect("nz")),
                outline: Bounds {
                    left: 0,
                    top: 0,
                    right: frames[last_idx].format().width,
                    bottom: frames[last_idx].format().height,
                },
            },
        ];

        let threads = NonZeroUsize::new(2).expect("nz");
        let cached = super::read_encoded_with_cache(
            &path,
            &options,
            &crate::steps::Silent,
            None,
            &wanted,
            pictures,
            threads,
        )
        .expect("cached read succeeds");
        let uncached = super::read_encoded(
            &path,
            &options,
            &crate::steps::Silent,
            None,
            &wanted,
            threads,
        )
        .expect("uncached seek-chunk read succeeds");
        assert_eq!(cached.len(), uncached.len());
        for (a, b) in cached.iter().zip(&uncached) {
            assert_eq!(a.width, b.width);
            assert_eq!(a.height, b.height);
            assert_eq!(a.outline, b.outline);
            assert_eq!(a.data.to_string(), b.data.to_string());
        }
    }

    #[test]
    fn finish_and_check_all_joins_background_workers_and_tolerates_unrelated_eviction() {
        use std::path::PathBuf;
        use std::sync::Arc;

        use seizurecheck_core::analysis::{Bounds, FrameTime};
        use seizurecheck_core::frame::Frame;
        use seizurecheck_decode::{Options, Presentation, PresentedVideo};
        use seizurecheck_report::Time;

        let fixture = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../seizurecheck-decode/tests/fixtures/media/apng-delays-of-a-thirtieth.apng");
        let options = Options {
            decode_threads: 1,
            ..Options::default()
        };
        let mut video = PresentedVideo::open_with(&fixture, &options, Presentation::StoredPictures)
            .expect("open apng");
        let frames: Vec<Arc<Frame>> = std::iter::from_fn(|| video.next())
            .take(3)
            .map(|r| Arc::new(r.expect("frame")))
            .collect();
        assert!(frames.len() >= 2);

        let make_wanted = |idx: usize| super::Wanted {
            rule_set: "rule".to_owned(),
            failure: idx,
            frame: FrameTime {
                frame: idx as u64,
                timestamp: frames[idx].timestamp(),
            },
            time: Time::new(idx as u64, std::num::NonZeroU64::new(30).expect("nz")),
            outline: Bounds {
                left: 0,
                top: 0,
                right: frames[idx].format().width,
                bottom: frames[idx].format().height,
            },
        };

        // 1. Calling `finish_and_check_all` immediately joins in-flight background workers.
        let mut pics = super::Pictures::new(16 << 20);
        pics.capture_arc(0, Arc::clone(&frames[0]));
        pics.capture_arc(1, Arc::clone(&frames[1]));
        assert!(pics.finish_and_check_all(&[make_wanted(0), make_wanted(1)]));
        assert!(!pics.finish_and_check_all(&[make_wanted(0), make_wanted(2)]));

        // 2. When an unrelated still was evicted (so `store.images.len() < seen.len()`),
        //    `finish_and_check_all` still returns `true` for retained wanted stills and `false`
        //    if any wanted still is missing.
        let mut pics_evict = super::Pictures::new(16 << 20);
        pics_evict.capture_arc(0, Arc::clone(&frames[0]));
        pics_evict.capture_arc(1, Arc::clone(&frames[1]));
        pics_evict.finish_background();
        {
            let mut store = pics_evict
                .store
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            assert_eq!(store.images.len(), 2);
            // Simulate eviction of unrelated frame 0 while frame 1 remains cached.
            store.images.remove(&0);
            assert_eq!(store.images.len(), 1);
        }
        assert!(
            pics_evict.finish_and_check_all(&[make_wanted(1)]),
            "retained wanted still must succeed even when an unrelated still was evicted"
        );
        assert!(
            !pics_evict.finish_and_check_all(&[make_wanted(0)]),
            "evicted wanted still must report false"
        );
    }

    #[test]
    fn pictures_with_spill_dir_stores_pngs_on_disk_and_streams_identical_data_uri() {
        use std::path::PathBuf;
        use std::sync::Arc;

        use seizurecheck_core::analysis::{Bounds, FrameTime};
        use seizurecheck_decode::{Options, Presentation, PresentedVideo};
        use seizurecheck_report::Time;

        let fixture = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../seizurecheck-decode/tests/fixtures/media/apng-delays-of-a-thirtieth.apng");
        let options = Options {
            decode_threads: 1,
            ..Options::default()
        };
        let mut video = PresentedVideo::open_with(&fixture, &options, Presentation::StoredPictures)
            .expect("open apng");
        let frame = Arc::new(video.next().expect("frame").expect("decoded"));
        let wanted = vec![super::Wanted {
            rule_set: "rule".to_owned(),
            failure: 0,
            frame: FrameTime {
                frame: 0,
                timestamp: frame.timestamp(),
            },
            time: Time::new(0, std::num::NonZeroU64::new(30).expect("nz")),
            outline: Bounds {
                left: 0,
                top: 0,
                right: frame.format().width,
                bottom: frame.format().height,
            },
        }];

        let spill_dir = tempfile::tempdir().expect("spill dir");
        let mut pics =
            super::Pictures::with_spill_dir(16 << 20, Some(spill_dir.path().to_path_buf()));
        pics.capture_arc(0, Arc::clone(&frame));
        assert!(pics.finish_and_check_all(&wanted));
        let encoded = super::read_encoded_with_cache(
            &fixture,
            &options,
            &crate::Silent,
            None,
            &wanted,
            pics,
            std::num::NonZeroUsize::MIN,
        )
        .expect("cached read");
        assert_eq!(encoded.len(), 1);
        assert!(
            encoded[0].data.is_spilled(),
            "stills must spill to disk when a writable spill directory is provided"
        );
        let expected_uri = super::encode_scaled(&super::scaled(&frame), &mut Vec::new()).data_uri;
        assert_eq!(encoded[0].data.to_string(), expected_uri.as_str());
        assert_eq!(
            encoded[0]
                .data
                .to_validated_uri()
                .expect("spilled URI")
                .as_str(),
            expected_uri.as_str()
        );
    }
}
