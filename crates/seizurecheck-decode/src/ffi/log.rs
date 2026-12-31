//! Catches what FFmpeg logs as an error, and the start codes its MPEG video decoder logs.
//!
//! Several kinds of damage reach a caller of FFmpeg only as a log line: a slice whose checksum
//! is wrong, a file that ends inside a frame, compressed data that stops making sense. The
//! functions involved still report success. FFmpeg defines its error level as "something went
//! wrong and cannot losslessly be recovered", so a message at that level or a worse one ends the
//! decoding of the file it belongs to.
//!
//! FFmpeg has one log callback per process. The callback finds the file a message belongs to
//! in two ways. A decoder context carries a pointer to the file's [`Sink`] in its `opaque`
//! field, which FFmpeg copies to the contexts of its worker threads. Any other message goes
//! to the sink that [`Sink::within`] sets for the calling thread. This covers the demuxer,
//! which runs on that thread. If neither route finds a sink, the callback counts a stray.
//! Every open file treats a new stray as its own damage. Refusing an undamaged file is the
//! smaller harm.
//!
//! One kind of message belongs to no file's damage: one from a decoder context of FFmpeg's own
//! for an audio, a subtitle or an attached stream, which FFmpeg opens while it looks at a file.
//! seizurecheck never analyses such a stream, so the message is dropped. Every other message about
//! a stream, the video's included, ends the decoding. Why:
//! `docs/adr/0191-an-error-about-a-stream-seizurecheck-does-not-analyse-does-not-end-the-decoding.md`.
//!
//! The MPEG-1 and MPEG-2 video decoder logs each start code it finds, at the debug level, when
//! seizurecheck asks it to. Those lines go to the sink too, apart from the errors. Why:
//! `crate::mpeg_start_codes`.
//!
//! A decoder that meets a feature FFmpeg does not implement, such as H.264 data partitioning,
//! logs it as a warning and decodes on without that part of the stream. Such a line from a
//! decoder for a video stream goes to the sink as an error too. Why:
//! `docs/adr/0319-lengths-and-names-that-contradict-the-file-are-refused.md`.

use std::cell::{Cell, RefCell};
use std::ffi::{CStr, c_char, c_int, c_void};
use std::mem;
use std::ptr;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Mutex, Once, PoisonError};

use ffmpeg_sys_next as sys;

use crate::mpeg_start_codes::{LOG_FORMAT, Logged, StartCode};
use crate::vvc;

/// The error messages of one file, the start codes its MPEG video decoder logged, whether its H.264
/// decoder dropped or misplaced a picture, and the order count its VVC decoder logged last.
#[derive(Debug, Default)]
pub(crate) struct Sink {
    messages: Mutex<Vec<Message>>,
    misplaced: AtomicBool,
    order_count: Mutex<Option<i64>>,
    start_codes: Mutex<Logged>,
}

/// An error message of one file, or a trace of its H.264 decoder.
#[derive(Debug)]
struct Message {
    text: String,
    /// Whether one of FFmpeg's own decoders for a video stream logged it. They decode the first
    /// pictures while a file opens, to learn the size of the video.
    read_ahead: bool,
    kind: Kind,
}

/// What a message of a [`Sink`] is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    /// An error.
    Error,
    /// An error that an H.264 or HEVC stream that starts inside a longer one gives at its start, see
    /// [`is_unstarted`].
    Unstarted,
    /// One of the lines of [`REFERENCE_TRACES`], which is no error.
    Trace,
    /// The error of a picture with more pixels than the decoder may take, see [`too_large`].
    TooLarge(TooLarge),
}

/// The width and height in pixels of a picture with more pixels than the decoder may take.
pub(crate) type TooLarge = (u32, u32);

/// How the lines start and go on that FFmpeg and dav1d log where a picture has more pixels than the
/// option `max_pixels` allows (`av_image_check_size2` in `libavutil/imgutils.c` and
/// `dav1d_parse_obus` in dav1d's `src/obu.c`). The width and the height stand in between.
const TOO_LARGE: [(&str, &str); 2] = [
    ("Picture size ", " exceeds specified max pixel count "),
    ("Frame size ", " exceeds limit "),
];

/// Whether an error FFmpeg logged as `text` says that a picture has more pixels than the decoder may
/// take.
fn too_large(text: &str) -> Option<TooLarge> {
    TOO_LARGE.iter().find_map(|(start, end)| {
        let (size, _) = text.strip_prefix(start)?.split_once(end)?;
        let (width, height) = size.split_once('x')?;
        Some((width.parse().ok()?, height.parse().ok()?))
    })
}

/// The errors FFmpeg's H.264 parser and decoder log for a packet whose picture parameter set they
/// do not hold, and the decoder for a packet that gave it no picture (`h264_parser.c`,
/// `h264_slice.c` and `h264dec.c` in `libavcodec`), and those the decoder logs for a picture that
/// names a reference picture from before the start (`h264_refs.c`). The decoder seizurecheck opens
/// logs these again, and [`crate::stream_start::StartReferences`] judges them there.
const H264_UNSTARTED: [&CStr; 5] = [
    c"non-existing PPS %u referenced\n",
    c"no frame!\n",
    c"mmco: unref short failure\n",
    c"Missing reference picture, default is %d\n",
    c"number of reference frames (%d+%d) exceeds max (%d; probably corrupt input), discarding one\n",
];

/// The error FFmpeg's HEVC parser and decoder log for a slice whose picture parameter set they do
/// not hold (`hevc/parser.c` and `hevc/hevcdec.c` in `libavcodec`). Its reader of picture
/// parameter sets logs it too, for a set whose number is 64 or more (`hevc/ps.c`), which no
/// stream may have (ITU-T H.265 7.4.3.3).
const HEVC_PPS_OUT_OF_RANGE: &CStr = c"PPS id out of range: %d\n";

/// How many picture parameter sets an HEVC stream may number.
const HEVC_PICTURE_SETS: u32 = 64;

/// Whether an error FFmpeg logged in the format `format` as `text` is one that the start of a
/// stream that starts inside a longer one gives, while FFmpeg reads ahead to open the file: that a
/// packet names a picture parameter set the parser or the decoder does not hold, by a number a
/// stream may have, that it gave no picture, or that an H.264 picture names a reference picture the
/// decoder does not hold. The decoder seizurecheck opened logs each of them again, in the same
/// words, for a packet it gets.
/// Why: `docs/adr/0443-an-h264-or-hevc-recording-that-starts-inside-a-stream-is-analysed-from-its-first-random-access-picture.md`.
fn is_unstarted(format: &CStr, text: &str) -> bool {
    if format == HEVC_PPS_OUT_OF_RANGE {
        return text
            .strip_prefix("PPS id out of range: ")
            .and_then(|number| number.parse::<u32>().ok())
            .is_some_and(|number| number < HEVC_PICTURE_SETS);
    }
    H264_UNSTARTED.contains(&format)
}

/// The lines FFmpeg's H.264 decoder logs, with its debug flags `FF_DEBUG_PICT_INFO` and
/// `FF_DEBUG_MMCO`, about each slice and about the reference pictures it marks and drops
/// (`h264_field_start` in `libavcodec/h264_slice.c`, `ff_h264_execute_ref_pic_marking` and
/// `remove_short` in `libavcodec/h264_refs.c`). seizurecheck sets the flags only while it reads
/// the start of a stream that begins at a recovery point. Why:
/// `docs/adr/0443-an-h264-or-hevc-recording-that-starts-inside-a-stream-is-analysed-from-its-first-random-access-picture.md`.
const REFERENCE_TRACES: [&CStr; 5] = [
    c"slice:%d %c mb:%d %c%s%s frame:%d poc:%d/%d ref:%d/%d qp:%d loop:%d:%d:%d weight:%d%s %s\n",
    c"no mmco here\n",
    c"mmco:%d %d %d\n",
    c"short term list:\n",
    c"remove short %d count %d\n",
];

/// The line FFmpeg's H.264 decoder logs at the level for debugging where a picture it was given gives
/// no frame, either because it waits or, with [`OUT_OF_ORDER`], because the decoder dropped one that
/// belongs before a frame it returned (`h264_select_output_frame` in `libavcodec/h264_slice.c`).
const NO_PICTURE: &CStr = c"no picture %s\n";
const OUT_OF_ORDER: &str = "no picture ooo";

/// The line FFmpeg's H.264 decoder logs at the verbose level where a picture belongs before the last
/// 16 it was given, so that it starts a new order at that picture and returns it after them (the same
/// function).
const TOO_LATE: &CStr = c"Invalid POC %d<%d\n";

thread_local! {
    /// The sink of the file this thread is calling FFmpeg for, or null.
    static ENTERED: Cell<*const Sink> = const { Cell::new(ptr::null()) };
    /// The last warning FFmpeg logged on this thread, which names the feature that the line
    /// [`MISSING_FEATURE`] says is not implemented.
    static LAST_WARNING: RefCell<String> = const { RefCell::new(String::new()) };
}

/// The format of the line FFmpeg logs right after the name of a feature it does not implement,
/// on the same thread (`missing_feature_sample` in `libavutil/log.c`).
const MISSING_FEATURE: &CStr = c" is not implemented. Update your FFmpeg version to the newest \
    one from Git. If the problem still occurs, it means that your file has a feature which has \
    not been implemented.\n";

#[cfg(test)]
thread_local! {
    /// Every line FFmpeg logs on this thread while [`traced`] runs, and whether it is an error,
    /// for the differential test of the H.264 frame-number reader.
    static TRACE: std::cell::RefCell<Option<Vec<(bool, String)>>> =
        const { std::cell::RefCell::new(None) };
}

/// Runs `run` and gives every line FFmpeg logged on this thread meanwhile, at any level, and
/// whether it is an error.
#[cfg(test)]
pub(crate) fn traced<T>(run: impl FnOnce() -> T) -> (T, Vec<(bool, String)>) {
    TRACE.set(Some(Vec::new()));
    let outcome = run();
    (outcome, TRACE.take().unwrap_or_default())
}

/// Puts `line` into the lines [`traced`] gathers, among FFmpeg's, as an error or not.
#[cfg(test)]
pub(crate) fn trace(is_error: bool, line: &str) {
    TRACE.with_borrow_mut(|lines| {
        if let Some(lines) = lines {
            lines.push((is_error, line.to_owned()));
        }
    });
}

/// Whether [`traced`] runs on this thread.
fn tracing() -> bool {
    #[cfg(test)]
    {
        TRACE.with_borrow(Option::is_some)
    }
    #[cfg(not(test))]
    {
        false
    }
}

/// How many error messages belonged to no file.
static STRAYS: AtomicU64 = AtomicU64::new(0);
/// The newest of those messages.
static LAST_STRAY: Mutex<String> = Mutex::new(String::new());

impl Sink {
    /// Sends the messages FFmpeg logs on this thread to this sink while `run` executes.
    pub(crate) fn within<T>(&self, run: impl FnOnce() -> T) -> T {
        struct Restore(*const Sink);

        impl Drop for Restore {
            fn drop(&mut self) {
                ENTERED.set(self.0);
            }
        }

        let _restore = Restore(ENTERED.replace(ptr::from_ref(self)));
        run()
    }

    /// The pointer a decoder context carries so that its messages find this sink.
    pub(crate) fn as_opaque(&self) -> *mut c_void {
        ptr::from_ref(self).cast_mut().cast()
    }

    /// Removes the messages and returns them as one text, or `None` when there are none.
    /// Traces go with them and count for nothing.
    pub(crate) fn take(&self) -> Option<String> {
        let mut messages = self.messages.lock().unwrap_or_else(PoisonError::into_inner);
        let texts: Vec<String> = messages
            .drain(..)
            .filter(|message| message.kind != Kind::Trace)
            .map(|message| message.text)
            .collect();
        (!texts.is_empty()).then(|| texts.join("; "))
    }

    /// Removes the messages where every one of them is `text` and `harmless` holds, which is
    /// asked only then.
    pub(crate) fn forgive(&self, text: &str, harmless: impl FnOnce() -> bool) {
        let mut messages = self.messages.lock().unwrap_or_else(PoisonError::into_inner);
        let mut errors = messages
            .iter()
            .filter(|message| message.kind != Kind::Trace)
            .peekable();
        if errors.peek().is_some() && errors.all(|message| message.text == text) && harmless() {
            messages.clear();
        }
    }

    /// The size of the picture an error is about that has more pixels than the decoder may take, or
    /// `None` when no such error waits.
    pub(crate) fn too_large(&self) -> Option<TooLarge> {
        let messages = self.messages.lock().unwrap_or_else(PoisonError::into_inner);
        messages.iter().find_map(|message| match message.kind {
            Kind::TooLarge(size) => Some(size),
            Kind::Error | Kind::Unstarted | Kind::Trace => None,
        })
    }

    /// Whether messages wait and FFmpeg's own video decoders logged every one of them.
    pub(crate) fn holds_only_reading_ahead(&self) -> bool {
        self.holds_only(|message| message.read_ahead)
    }

    /// Whether messages wait and FFmpeg's own video decoders logged every one of them, each an
    /// error of [`Kind::Unstarted`].
    pub(crate) fn holds_only_unstarted_reading_ahead(&self) -> bool {
        self.holds_only(|message| message.read_ahead && message.kind == Kind::Unstarted)
    }

    /// Whether errors wait and `holds` holds for every one of them.
    fn holds_only(&self, holds: impl Fn(&Message) -> bool) -> bool {
        let messages = self.messages.lock().unwrap_or_else(PoisonError::into_inner);
        let mut errors = messages
            .iter()
            .filter(|message| message.kind != Kind::Trace)
            .peekable();
        errors.peek().is_some() && errors.all(holds)
    }

    /// Gives the messages that wait, in the order FFmpeg logged them, each with whether it is a
    /// trace, to `stays`, which answers for each whether it stays. The others go, and so does
    /// every trace.
    pub(crate) fn sift(&self, stays: impl FnOnce(&[(&str, bool)]) -> Vec<bool>) {
        let mut messages = self.messages.lock().unwrap_or_else(PoisonError::into_inner);
        if messages.is_empty() {
            return;
        }
        let lines: Vec<(&str, bool)> = messages
            .iter()
            .map(|message| (message.text.as_str(), message.kind == Kind::Trace))
            .collect();
        let mut answers = stays(&lines).into_iter();
        messages.retain(|message| answers.next().unwrap_or(true) && message.kind != Kind::Trace);
    }

    /// Whether the H.264 decoder dropped or misplaced a picture since the last call.
    pub(crate) fn take_misplaced(&self) -> bool {
        self.misplaced.swap(false, Ordering::SeqCst)
    }

    /// Removes and returns the picture order count of the picture the VVC decoder returned last, where it
    /// logged one since the last call.
    pub(crate) fn take_order_count(&self) -> Option<i64> {
        self.order_count
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .take()
    }

    fn push(&self, text: String, read_ahead: bool, kind: Kind) {
        self.messages
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push(Message {
                text,
                read_ahead,
                kind,
            });
    }

    /// Removes and returns the start codes the decoder logged, packet by packet.
    pub(crate) fn take_start_codes(&self) -> Vec<Vec<StartCode>> {
        self.start_codes
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .take()
    }

    /// Takes in a line the decoder logged for a start code. A line that names none is an
    /// error: the check that rests on these lines must not pass without them.
    fn log_start_code(&self, line: &str) {
        match StartCode::logged(line) {
            Some(start_code) => self
                .start_codes
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .log(start_code),
            None => self.push(
                format!("FFmpeg logged a start code in words seizurecheck does not read: {line}"),
                false,
                Kind::Error,
            ),
        }
    }
}

/// How many stray messages there have been. A file remembers the count when it opens.
pub(crate) fn strays() -> u64 {
    STRAYS.load(Ordering::SeqCst)
}

/// The newest stray message.
pub(crate) fn last_stray() -> String {
    LAST_STRAY
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .clone()
}

/// Replaces FFmpeg's log callback, which prints to the standard error stream, once per process.
pub(crate) fn install() {
    static INSTALLED: Once = Once::new();
    // SAFETY: `callback` has the signature `av_log_set_callback` asks for, because the compiler
    // takes the type of its last parameter from that very declaration. It is safe to call from
    // any thread: it touches only a thread-local, two statics behind a lock or an atomic, and
    // sinks, which are locked.
    INSTALLED.call_once(|| unsafe { sys::av_log_set_callback(Some(callback)) });
}

/// How many contexts up a message is followed to find a decoder context. FFmpeg's own
/// contexts are two deep at most.
const PARENT_LIMIT: usize = 4;

/// The longest message kept. FFmpeg cuts a longer one.
const LINE_BYTES: usize = 1024;

/// The type of `av_log_format_line2` with C's `va_list` left open, see [`callback`].
type FormatLine<V> = unsafe extern "C" fn(
    *mut c_void,
    c_int,
    *const c_char,
    V,
    *mut c_char,
    c_int,
    *mut c_int,
) -> c_int;

/// Gives `note` the sink of the decoder with `context`, where seizurecheck opened it. The decoders that
/// FFmpeg opens itself hold back too few pictures while they learn how many a stream needs.
///
/// # Safety
///
/// `context` is null or points to a struct that starts with a pointer to its `AVClass`.
unsafe fn note(context: *mut c_void, note: impl FnOnce(&Sink)) {
    // SAFETY: `context` is what this function's contract asks for.
    let Destination::Decoder(sink) = (unsafe { destination_of(context) }) else {
        return;
    };
    // SAFETY: a pointer from a decoder context outlives the context, because the file that owns both
    // drops the decoder first.
    if let Some(sink) = unsafe { sink.as_ref() } {
        note(sink);
    }
}

/// Notes what a line says about the order of the pictures: a picture that the H.264 decoder dropped, or
/// the order count of the one the VVC decoder returns.
///
/// # Safety
///
/// `context` is as [`note`] asks for.
unsafe fn note_order(context: *mut c_void, text: &str) {
    // SAFETY: `context` is what this function's contract asks for.
    unsafe {
        note(context, |sink| {
            if text == OUT_OF_ORDER {
                sink.misplaced.store(true, Ordering::SeqCst);
            }
            if let Some(count) = vvc::logged_count(text) {
                let mut last = sink
                    .order_count
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner);
                *last = Some(count);
            }
        });
    }
}

/// Notes a misplaced picture where the line with `level` and `format` is [`TOO_LATE`].
///
/// # Safety
///
/// `format` is a C string, and `context` is as [`note`] asks for.
unsafe fn note_too_late(context: *mut c_void, level: c_int, format: *const c_char) {
    // SAFETY: `format` is a C string, see the function's contract.
    if (level & 0xff) == sys::AV_LOG_VERBOSE && unsafe { CStr::from_ptr(format) } == TOO_LATE {
        // SAFETY: `context` is what this function's contract asks for.
        unsafe { note(context, |sink| sink.misplaced.store(true, Ordering::SeqCst)) };
    }
}

/// FFmpeg's log callback.
///
/// `V` is C's `va_list`. Its Rust type differs from one platform to the next, so the function
/// leaves it open and [`install`] fixes it to what the bindings of the platform declare.
///
/// # Safety
///
/// FFmpeg must be the caller: `context` is null or points to a struct that starts with a
/// pointer to its `AVClass`, `format` is a C format string, and `arguments` holds what it asks
/// for.
unsafe extern "C" fn callback<V>(
    context: *mut c_void,
    level: c_int,
    format: *const c_char,
    arguments: V,
) {
    // The bits above the low byte choose a colour for a terminal.
    let is_error = level >= 0 && (level & 0xff) <= sys::AV_LOG_ERROR;
    // SAFETY: `format` is a C string, see the function's contract.
    let debug_format =
        ((level & 0xff) == sys::AV_LOG_DEBUG).then(|| unsafe { CStr::from_ptr(format) });
    let is_start_code = debug_format == Some(LOG_FORMAT);
    let is_reference_trace = debug_format.is_some_and(|format| REFERENCE_TRACES.contains(&format));
    let is_about_order =
        debug_format.is_some_and(|format| [NO_PICTURE, vvc::LOG_FORMAT].contains(&format));
    // SAFETY: `context` and `format` are what FFmpeg passed, see the function's contract.
    unsafe { note_too_late(context, level, format) };
    let is_warning = level >= 0 && (level & 0xff) == sys::AV_LOG_WARNING;
    let traced = tracing();
    if !is_error
        && !is_start_code
        && !is_reference_trace
        && !is_about_order
        && !is_warning
        && !traced
    {
        return;
    }
    // SAFETY: `av_log_format_line2` takes these parameters, with the same C `va_list` in the
    // fourth place that the log callback gets in its last. Both Rust types come from one run of
    // the binding generator, so `V` is the type the function is declared with.
    let format_line: FormatLine<V> =
        unsafe { mem::transmute(sys::av_log_format_line2 as *const ()) };
    let mut line: [c_char; LINE_BYTES] = [0; LINE_BYTES];
    // 0 leaves out the "[name @ address]" prefix: an address differs from run to run.
    let mut print_prefix: c_int = 0;
    // SAFETY: the first four arguments are the ones FFmpeg passed. `line` is writable for the
    // length given, and FFmpeg ends what it writes with a zero byte within that length.
    let text = unsafe {
        format_line(
            context,
            level,
            format,
            arguments,
            line.as_mut_ptr(),
            c_int::try_from(LINE_BYTES).unwrap_or(c_int::MAX),
            &raw mut print_prefix,
        );
        CStr::from_ptr(line.as_ptr()).to_string_lossy()
    };
    let text = text.trim();
    #[cfg(test)]
    if traced {
        TRACE.with_borrow_mut(|lines| {
            lines
                .get_or_insert_default()
                .push((is_error, text.to_owned()));
        });
    }
    // SAFETY: `format` is a C string, see the function's contract.
    let missing = is_warning && unsafe { CStr::from_ptr(format) } == MISSING_FEATURE;
    let feature = if is_warning {
        LAST_WARNING.replace(text.to_owned())
    } else {
        String::new()
    };
    if is_about_order {
        // SAFETY: `context` is what FFmpeg passed, see the function's contract.
        unsafe { note_order(context, text) };
        return;
    }
    if text.is_empty() || (!is_error && !is_start_code && !is_reference_trace && !missing) {
        return;
    }
    // SAFETY: `context` is what FFmpeg passed, see the function's contract.
    let (sink, read_ahead) = match unsafe { destination_of(context) } {
        // A missing feature counts only where a decoder for the video logged it, and so does a
        // trace, which only the decoder seizurecheck opened is asked for.
        Destination::Sink(_) | Destination::ReadAhead(_) | Destination::Dropped
            if is_reference_trace =>
        {
            return;
        }
        Destination::Sink(_) if missing => return,
        Destination::Decoder(sink) | Destination::Sink(sink) => (sink, false),
        Destination::ReadAhead(sink) => (sink, true),
        Destination::Dropped => return,
    };
    if is_start_code {
        // SAFETY: a pointer from a decoder context outlives the context, as below. Only a
        // decoder that seizurecheck opened logs these lines, because only it has the option that
        // asks for them.
        if let Some(sink) = unsafe { sink.as_ref() } {
            sink.log_start_code(text);
        }
        return;
    }
    // SAFETY: `context` is what FFmpeg passed, see the function's contract.
    let name = unsafe { name_of(context) };
    let text = if missing {
        format!("{feature} is not implemented")
    } else {
        text.to_owned()
    };
    // SAFETY: `format` is a C string, see the function's contract.
    let format = unsafe { CStr::from_ptr(format) };
    let kind = if is_reference_trace {
        Kind::Trace
    } else if is_unstarted(format, &text) {
        Kind::Unstarted
    } else {
        too_large(&text).map_or(Kind::Error, Kind::TooLarge)
    };
    let message = match name {
        Some(name) => format!("{name}: {text}"),
        None => text,
    };
    // SAFETY: a pointer from a decoder context outlives the context, because the file that owns
    // both drops the decoder first. `Sink::within` borrows the sink while its pointer is in
    // `ENTERED`. Only that call holds `Restore`, so nested calls restore the previous pointer
    // in reverse order on return or unwind, before each borrow ends.
    if let Some(sink) = unsafe { sink.as_ref() } {
        sink.push(message, read_ahead, kind);
    } else if is_reference_trace {
        // A trace is no error, whichever context logged it.
    } else {
        *LAST_STRAY.lock().unwrap_or_else(PoisonError::into_inner) = message;
        STRAYS.fetch_add(1, Ordering::SeqCst);
    }
}

/// The `AVClass` of a log context.
///
/// # Safety
///
/// `context` is null or points to a struct that starts with a pointer to its `AVClass`.
unsafe fn class_of(context: *mut c_void) -> *const sys::AVClass {
    if context.is_null() {
        return ptr::null();
    }
    // SAFETY: the struct starts with the pointer, see the function's contract.
    unsafe { context.cast::<*const sys::AVClass>().read() }
}

/// What a log context calls itself, for example `h264` or `matroska,webm`.
///
/// # Safety
///
/// As for [`class_of`].
unsafe fn name_of(context: *mut c_void) -> Option<String> {
    // SAFETY: the caller's contract is the one of `class_of`. A class and its `item_name`
    // function live as long as the process, and the function returns a C string for the context
    // of its class.
    unsafe {
        let item_name = class_of(context).as_ref()?.item_name?;
        let name = item_name(context);
        if name.is_null() {
            return None;
        }
        Some(CStr::from_ptr(name).to_string_lossy().into_owned())
    }
}

/// Where a message goes.
enum Destination {
    /// The sink of the file whose video the decoder seizurecheck opened decodes.
    Decoder(*const Sink),
    /// The sink of a file, or null for a stray, for a message from outside a decoder.
    Sink(*const Sink),
    /// The same, for a message of one of FFmpeg's own decoders for a video stream.
    ReadAhead(*const Sink),
    /// Nowhere: the message is about a stream seizurecheck never analyses.
    Dropped,
}

/// The kinds of stream that are never the video, so that what FFmpeg's own decoders for them
/// log is no damage to the video. A stream of data is not among them, as FFmpeg may find out
/// that it holds a video.
const NEVER_VIDEO: [sys::AVMediaType; 3] = [
    sys::AVMediaType::AVMEDIA_TYPE_AUDIO,
    sys::AVMediaType::AVMEDIA_TYPE_SUBTITLE,
    sys::AVMediaType::AVMEDIA_TYPE_ATTACHMENT,
];

/// Whether a decoder context of this kind of stream decodes a stream that is never the video.
/// FFmpeg's own decoder context for a stream decodes that stream alone. The kind is read as the
/// integer FFmpeg stores, which may be one the bindings lack.
fn is_never_video(kind: c_int) -> bool {
    NEVER_VIDEO.iter().any(|&never| never as c_int == kind)
}

/// Where a message from `context` goes.
///
/// # Safety
///
/// As for [`class_of`].
unsafe fn destination_of(context: *mut c_void) -> Destination {
    // SAFETY: `avcodec_get_class` has no preconditions.
    let decoder_class = unsafe { sys::avcodec_get_class() };
    let mut current = context;
    for _ in 0..PARENT_LIMIT {
        // SAFETY: `current` is the context FFmpeg passed or a parent FFmpeg linked from it.
        let class = unsafe { class_of(current) };
        if class.is_null() {
            break;
        }
        if class == decoder_class {
            let decoder = current.cast::<sys::AVCodecContext>();
            // SAFETY: a context of this class is an `AVCodecContext`. `codec_type` is a C enum
            // that the bindings declare as a Rust enum, so it is read as the integer it is
            // stored as.
            let (opaque, kind) = unsafe {
                (
                    (*decoder).opaque,
                    (&raw const (*decoder).codec_type).cast::<c_int>().read(),
                )
            };
            // Only `Source::open` sets the field in this process. FFmpeg's own contexts, which
            // read ahead while a file opens, leave it null.
            if !opaque.is_null() {
                return Destination::Decoder(opaque.cast_const().cast());
            }
            if is_never_video(kind) {
                return Destination::Dropped;
            }
            if kind == sys::AVMediaType::AVMEDIA_TYPE_VIDEO as c_int {
                return Destination::ReadAhead(ENTERED.get());
            }
            break;
        }
        // SAFETY: a class lives as long as the process.
        let offset = unsafe { (*class).parent_log_context_offset };
        let Ok(offset) = usize::try_from(offset) else {
            break;
        };
        if offset == 0 {
            break;
        }
        // SAFETY: a class with this offset promises a pointer to the parent context that many
        // bytes into the struct. That is how FFmpeg's own callback finds the parent.
        // The read does not rely on the alignment, which the compiler cannot see here.
        current = unsafe {
            current
                .cast::<u8>()
                .add(offset)
                .cast::<*mut c_void>()
                .read_unaligned()
        };
    }
    Destination::Sink(ENTERED.get())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_nested_call_restores_the_calling_threads_sink_on_return() {
        let outer = Sink::default();
        let inner = Sink::default();
        outer.within(|| {
            assert_eq!(ENTERED.get(), ptr::from_ref(&outer));
            assert_eq!(inner.within(|| ENTERED.get()), ptr::from_ref(&inner));
            assert_eq!(ENTERED.get(), ptr::from_ref(&outer));
        });
        assert!(ENTERED.get().is_null());
    }

    #[test]
    fn a_nested_call_restores_the_calling_threads_sink_on_unwind() {
        let outer = Sink::default();
        let inner = Sink::default();
        outer.within(|| {
            let result = std::panic::catch_unwind(|| inner.within(|| panic!("stop decoding")));
            assert!(result.is_err());
            assert_eq!(ENTERED.get(), ptr::from_ref(&outer));
        });
        assert!(ENTERED.get().is_null());
    }

    #[test]
    fn messages_of_audio_subtitle_and_attachment_decoders_are_not_about_the_video() {
        for kind in [
            sys::AVMediaType::AVMEDIA_TYPE_AUDIO,
            sys::AVMediaType::AVMEDIA_TYPE_SUBTITLE,
            sys::AVMediaType::AVMEDIA_TYPE_ATTACHMENT,
        ] {
            assert!(is_never_video(kind as c_int), "{kind:?}");
        }
    }

    #[test]
    fn messages_of_every_other_decoder_stay_with_the_file() {
        // A stream of data or of an unknown kind may turn out to be a video.
        for kind in [
            sys::AVMediaType::AVMEDIA_TYPE_VIDEO,
            sys::AVMediaType::AVMEDIA_TYPE_DATA,
            sys::AVMediaType::AVMEDIA_TYPE_UNKNOWN,
        ] {
            assert!(!is_never_video(kind as c_int), "{kind:?}");
        }
        // A number the bindings have no kind for.
        assert!(!is_never_video(99));
    }

    #[test]
    fn a_sink_says_when_only_ffmpegs_own_video_decoders_logged() {
        let sink = Sink::default();
        assert!(!sink.holds_only_reading_ahead());
        sink.push(
            "mpeg2video: Invalid frame dimensions 0x0.".to_owned(),
            true,
            Kind::Error,
        );
        assert!(sink.holds_only_reading_ahead());
        sink.push("mpegts: Packet corrupt".to_owned(), false, Kind::Error);
        assert!(!sink.holds_only_reading_ahead());
        assert_eq!(
            sink.take().as_deref(),
            Some("mpeg2video: Invalid frame dimensions 0x0.; mpegts: Packet corrupt")
        );
        assert!(!sink.holds_only_reading_ahead());
    }

    #[test]
    fn an_error_about_a_picture_parameter_set_not_held_is_one_a_start_inside_a_stream_gives() {
        assert!(is_unstarted(
            c"non-existing PPS %u referenced\n",
            "non-existing PPS 0 referenced"
        ));
        assert!(is_unstarted(c"no frame!\n", "no frame!"));
        assert!(is_unstarted(
            c"mmco: unref short failure\n",
            "mmco: unref short failure"
        ));
        assert!(is_unstarted(
            HEVC_PPS_OUT_OF_RANGE,
            "PPS id out of range: 63"
        ));
        // No stream may number a picture parameter set 64, so no cut explains it.
        assert!(!is_unstarted(
            HEVC_PPS_OUT_OF_RANGE,
            "PPS id out of range: 64"
        ));
        assert!(!is_unstarted(
            c"missing picture in access unit with size %d\n",
            "missing picture in access unit with size 7"
        ));
    }

    #[test]
    fn a_sink_says_when_every_error_read_ahead_is_one_that_a_start_inside_a_stream_gives() {
        let sink = Sink::default();
        assert!(!sink.holds_only_unstarted_reading_ahead());
        sink.push(
            "h264: non-existing PPS 0 referenced".to_owned(),
            true,
            Kind::Unstarted,
        );
        assert!(sink.holds_only_unstarted_reading_ahead());
        sink.push(
            "hevc: missing picture in access unit with size 7".to_owned(),
            true,
            Kind::Error,
        );
        assert!(sink.holds_only_reading_ahead());
        assert!(!sink.holds_only_unstarted_reading_ahead());
        sink.take();
        // The decoder seizurecheck opened logs it for a packet it got.
        sink.push("h264: no frame!".to_owned(), false, Kind::Unstarted);
        assert!(!sink.holds_only_unstarted_reading_ahead());
    }

    #[test]
    fn a_line_about_too_many_pixels_gives_the_size_where_it_has_one() {
        for (line, size) in [
            (
                "Picture size 8000x4000 exceeds specified max pixel count 1000, see the \
                 documentation if you wish to increase it",
                Some((8000, 4000)),
            ),
            (
                "Frame size 8000x4000 exceeds limit 1000",
                Some((8000, 4000)),
            ),
            ("Picture size 0x4000 is invalid", None),
        ] {
            assert_eq!(too_large(line), size, "{line}");
        }
    }

    #[test]
    fn a_sink_forgives_a_message_only_where_it_is_the_only_one_and_harmless() {
        let text = "flv: AMF_DATA_TYPE_STRING parsing failed";
        let sink = Sink::default();
        sink.forgive(text, || panic!("asked with no message"));
        sink.push(text.to_owned(), false, Kind::Error);
        sink.push("flv: Packet mismatch".to_owned(), false, Kind::Error);
        sink.forgive(text, || panic!("asked with another message"));
        assert!(sink.take().is_some());
        sink.push(text.to_owned(), false, Kind::Error);
        sink.forgive(text, || false);
        assert_eq!(sink.take().as_deref(), Some(text));
        sink.push(text.to_owned(), false, Kind::Error);
        sink.forgive(text, || true);
        assert_eq!(sink.take(), None);
    }

    #[test]
    fn a_trace_is_no_error_and_keeps_its_place_among_the_errors() {
        let sink = Sink::default();
        sink.push(
            "h264: slice:1 F mb:0 P frame:13 poc:26/26".to_owned(),
            false,
            Kind::Trace,
        );
        assert_eq!(sink.take(), None);
        assert!(!sink.holds_only_reading_ahead());
        sink.push("h264: mmco:1 4 0".to_owned(), false, Kind::Trace);
        sink.push(
            "h264: mmco: unref short failure".to_owned(),
            false,
            Kind::Error,
        );
        sink.push(
            "h264: slice:1 F mb:0 B frame:14 poc:20/20".to_owned(),
            false,
            Kind::Trace,
        );
        sink.push("h264: no frame!".to_owned(), false, Kind::Error);
        let mut seen = Vec::new();
        sink.sift(|lines| {
            seen = lines
                .iter()
                .map(|&(line, trace)| (line.to_owned(), trace))
                .collect();
            vec![false, false, true, false]
        });
        assert_eq!(
            seen,
            [
                ("h264: mmco:1 4 0".to_owned(), true),
                ("h264: mmco: unref short failure".to_owned(), false),
                ("h264: slice:1 F mb:0 B frame:14 poc:20/20".to_owned(), true),
                ("h264: no frame!".to_owned(), false),
            ]
        );
        // The trace that `sift` said stays goes all the same, and so does the error it forgave.
        assert_eq!(sink.take(), None);
        sink.push(
            "h264: mmco: unref short failure".to_owned(),
            false,
            Kind::Error,
        );
        sink.push("h264: no frame!".to_owned(), false, Kind::Error);
        sink.sift(|_| vec![false, true]);
        assert_eq!(sink.take().as_deref(), Some("h264: no frame!"));
    }
}
