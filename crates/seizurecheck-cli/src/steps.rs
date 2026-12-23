//! What a caller hears while a check runs.

/// Follows a check. Every method can be called from several threads at once, and does nothing unless
/// the caller writes it. The words are for people: they name a step and not a result, and a release
/// can change them.
pub trait Progress: Sync {
    /// A step without a frame count starts, about `percent` into the whole check.
    fn step(&self, stage: &str, percent: u64) {
        let _ = (stage, percent);
    }

    /// A pass over the frames starts, `total` of them when their number is known. The check is
    /// about `end` percent through when it ends. A pass that runs again says so in its words.
    fn pass(&self, stage: &str, total: Option<u64>, end: u64) {
        let _ = (stage, total, end);
    }

    /// One more frame of the pass is done.
    fn frame(&self) {}

    /// The check goes on, and the user must know `message`, a sentence that names the file.
    fn warn(&self, message: &str) {
        let _ = message;
    }
}

/// Follows nothing, for a caller that waits for the result alone.
#[derive(Debug, Clone, Copy)]
pub struct Silent;

impl Progress for Silent {}
