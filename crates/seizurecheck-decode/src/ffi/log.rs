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
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, Once, PoisonError};

use ffmpeg_sys_next as sys;

use crate::mpeg_start_codes::{LOG_FORMAT, Logged, StartCode};

/// The error messages of one file, and the start codes its MPEG video decoder logged.
#[derive(Debug, Default)]
pub(crate) struct Sink {
    messages: Mutex<Vec<Message>>,
    start_codes: Mutex<Logged>,
}

/// An error message of one file.
#[derive(Debug)]
struct Message {
    text: String,
    /// Whether one of FFmpeg's own decoders for a video stream logged it. They decode the first
    /// pictures while a file opens, to learn the size of the video.
    read_ahead: bool,
}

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
    pub(crate) fn take(&self) -> Option<String> {
        let mut messages = self.messages.lock().unwrap_or_else(PoisonError::into_inner);
        if messages.is_empty() {
            return None;
        }
        let texts: Vec<String> = messages.drain(..).map(|message| message.text).collect();
        Some(texts.join("; "))
    }

    /// Removes the messages where every one of them is `text` and `harmless` holds, which is
    /// asked only then.
    pub(crate) fn forgive(&self, text: &str, harmless: impl FnOnce() -> bool) {
        let mut messages = self.messages.lock().unwrap_or_else(PoisonError::into_inner);
        if !messages.is_empty() && messages.iter().all(|message| message.text == text) && harmless()
        {
            messages.clear();
        }
    }

    /// Whether messages wait and FFmpeg's own video decoders logged every one of them.
    pub(crate) fn holds_only_reading_ahead(&self) -> bool {
        let messages = self.messages.lock().unwrap_or_else(PoisonError::into_inner);
        !messages.is_empty() && messages.iter().all(|message| message.read_ahead)
    }

    fn push(&self, text: String, read_ahead: bool) {
        self.messages
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push(Message { text, read_ahead });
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
    let is_start_code =
        (level & 0xff) == sys::AV_LOG_DEBUG && unsafe { CStr::from_ptr(format) } == LOG_FORMAT;
    let is_warning = level >= 0 && (level & 0xff) == sys::AV_LOG_WARNING;
    let traced = tracing();
    if !is_error && !is_start_code && !is_warning && !traced {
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
    if text.is_empty() || (!is_error && !is_start_code && !missing) {
        return;
    }
    // SAFETY: `context` is what FFmpeg passed, see the function's contract.
    let (sink, read_ahead) = match unsafe { destination_of(context) } {
        // A missing feature counts only where a decoder for the video logged it.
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
    let message = match name {
        Some(name) => format!("{name}: {text}"),
        None => text,
    };
    // SAFETY: a pointer from a decoder context outlives the context, because the file that owns
    // both drops the decoder first. `Sink::within` borrows the sink while its pointer is in
    // `ENTERED`. Only that call holds `Restore`, so nested calls restore the previous pointer
    // in reverse order on return or unwind, before each borrow ends.
    if let Some(sink) = unsafe { sink.as_ref() } {
        sink.push(message, read_ahead);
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
        sink.push("mpeg2video: Invalid frame dimensions 0x0.".to_owned(), true);
        assert!(sink.holds_only_reading_ahead());
        sink.push("mpegts: Packet corrupt".to_owned(), false);
        assert!(!sink.holds_only_reading_ahead());
        assert_eq!(
            sink.take().as_deref(),
            Some("mpeg2video: Invalid frame dimensions 0x0.; mpegts: Packet corrupt")
        );
        assert!(!sink.holds_only_reading_ahead());
    }

    #[test]
    fn a_sink_forgives_a_message_only_where_it_is_the_only_one_and_harmless() {
        let text = "flv: AMF_DATA_TYPE_STRING parsing failed";
        let sink = Sink::default();
        sink.forgive(text, || panic!("asked with no message"));
        sink.push(text.to_owned(), false);
        sink.push("flv: Packet mismatch".to_owned(), false);
        sink.forgive(text, || panic!("asked with another message"));
        assert!(sink.take().is_some());
        sink.push(text.to_owned(), false);
        sink.forgive(text, || false);
        assert_eq!(sink.take().as_deref(), Some(text));
        sink.push(text.to_owned(), false);
        sink.forgive(text, || true);
        assert_eq!(sink.take(), None);
    }
}
