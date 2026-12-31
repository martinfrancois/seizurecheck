//! Whether the memory an analysis needs is there before it starts. The analysis holds several
//! hundred bytes per pixel of the frame for as long as it runs, so a large picture asks for more
//! memory than many machines have, and the system then ends the run with no message. The command
//! compares its estimate from typical video with the memory the process can get and refuses the
//! file when it does not fit, and warns when its estimate for video that flashes over the whole
//! frame does not fit. Both estimates are of the analysis in one pass. With a little more memory
//! than that, the command takes a faster parallel pass with few frames at once, and with much more
//! the full one. Why it works this way:
//! `docs/adr/0337-the-command-refuses-an-analysis-that-needs-more-memory-than-is-available.md` and
//! `docs/adr/0572-the-memory-estimates-are-for-one-pass-and-spare-memory-buys-speed.md` and
//! `docs/adr/0651-a-parallel-pass-with-few-frames-at-once-runs-with-little-more-memory.md`. How the
//! figures were measured:
//! `docs/adr/0576-an-estimate-falls-when-a-change-removes-the-memory-it-was-measured-for.md` and
//! `docs/adr/0652-a-pair-of-close-frames-brings-a-memory-warning-of-its-own.md`. Why the viewing
//! condition counts:
//! `docs/adr/0574-the-memory-estimates-count-the-other-fields-of-a-stated-screen.md`.

use seizurecheck_core::rule_set::{RuleSet, RuleSetId};
use seizurecheck_core::viewing_condition::ViewingCondition;
use seizurecheck_decode::BESIDE_THE_VIDEO;
use sysinfo::{ProcessesToUpdate, System};

use crate::setting_names::SettingNames;

/// Bytes of a megabyte, `MB` in the value of `--memory`.
pub const MEGABYTE: u64 = 1_000_000;

/// Bytes of a gigabyte, `GB` in the value of `--memory` and in every message about memory.
pub const GIGABYTE: u64 = 1_000 * MEGABYTE;

/// Names glibc's threshold for blocks with a mapping of their own, once for the process. A freed
/// frame, luminance or pattern-map buffer then goes back to the system at once. Without a name
/// glibc raises the threshold to as much as 32 MiB when such a buffer is freed, and the arenas of
/// the worker threads keep the buffers of one phase through the next.
///
/// The value is glibc's own default and may not be higher. An arena that gets new memory for a
/// block may trim itself to 128 KiB of spare memory (`M_TOP_PAD`) before it hands the block out. A
/// larger block no longer fits then, glibc refuses it though there is memory, and the program
/// aborts. For a block of the threshold or more glibc makes a mapping instead of getting new memory
/// for an arena. Why: `docs/adr/0701-blocks-from-128-kib-get-a-mapping-of-their-own.md`.
pub fn configure_allocator() {
    #[cfg(all(target_os = "linux", target_env = "gnu"))]
    {
        static CONFIGURED: std::sync::Once = std::sync::Once::new();
        CONFIGURED.call_once(|| {
            const M_MMAP_THRESHOLD: std::ffi::c_int = -3;
            const MMAP_THRESHOLD_BYTES: std::ffi::c_int = 128 * 1024;
            #[expect(
                unsafe_code,
                reason = "declares glibc mallopt, a process-wide allocator tuning function taking two ints"
            )]
            unsafe extern "C" {
                fn mallopt(param: std::ffi::c_int, value: std::ffi::c_int) -> std::ffi::c_int;
            }
            #[expect(
                unsafe_code,
                reason = "mallopt with M_MMAP_THRESHOLD is safe and documented by glibc"
            )]
            unsafe {
                let _ = mallopt(M_MMAP_THRESHOLD, MMAP_THRESHOLD_BYTES);
            }
        });
    }
}

/// Returns freed heap arena pages to the operating system after a heavy analysis phase so later
/// phases (such as parallel pattern replay or report rendering) do not stack their resident set on
/// top of retained Pass-1 arenas.
pub fn reclaim_heap() {
    // mimalloc keeps freed memory until a thread allocates again, and between two phases none may.
    // In a test that checks files with another allocator this finds nothing to give back.
    #[cfg(target_env = "musl")]
    mimalloc::collect(true);
    #[cfg(all(target_os = "linux", target_env = "gnu"))]
    {
        #[expect(
            unsafe_code,
            reason = "declares glibc malloc_trim, a thread-safe advisory function taking no pointers"
        )]
        unsafe extern "C" {
            fn malloc_trim(pad: usize) -> std::ffi::c_int;
        }
        #[expect(
            unsafe_code,
            reason = "malloc_trim(0) is safe to call from any thread at any time and releases free arena pages"
        )]
        unsafe {
            let _ = malloc_trim(0);
        }
    }
}

/// Tells the program's allocator when freed memory may wait and when it goes back to the system at
/// once, if the program said how. While a video is analysed, it may wait only in the first pass of
/// a check that replays the patterns afterwards. An analysis in one pass runs with little more than
/// its estimate, and the replay holds the most memory while many of its buffers come and go, so
/// there it would raise the peak.
/// Why: `docs/adr/0661-the-musl-programs-allocate-with-mimalloc.md`.
pub struct GivesBackAtOnce(Option<fn(bool)>);

impl GivesBackAtOnce {
    /// `set` is [`CheckOptions::give_back_at_once`](crate::CheckOptions::give_back_at_once). `now` is
    /// whether the first pass gives back at once already. What waits goes back first: an analysis that
    /// starts again follows one that may have let memory wait.
    pub fn start(set: Option<fn(bool)>, now: bool) -> Self {
        let this = Self(set);
        this.say(now);
        if set.is_some() {
            reclaim_heap();
        }
        this
    }

    /// Nothing waits from here on until this is dropped. What waits already goes back with the next
    /// [`reclaim_heap`].
    pub fn first_pass_is_over(&self) {
        self.say(true);
    }

    fn say(&self, at_once: bool) {
        if let Some(set) = self.0 {
            set(at_once);
        }
    }
}

impl Drop for GivesBackAtOnce {
    fn drop(&mut self) {
        self.say(false);
    }
}

/// The bytes an analysis holds whatever the size of its pictures: the program, FFmpeg and the
/// decoder's threads. The fingerprint beside the analysis holds three blocks of 1 MiB, and 32 bytes
/// for each MiB of the file (ADR 0503).
const FIXED: u64 = 160 * MEGABYTE;

/// The bytes per pixel that every analysis holds whatever rule sets it checks. A rule set adds
/// its own figure from [`added_per_pixel`].
const SHARED_PER_PIXEL: u64 = 50;

/// The bytes per pixel that `rule_set` adds to [`SHARED_PER_PIXEL`] at up to 60 frames per
/// second in typical video.
const fn added_per_pixel(rule_set: RuleSetId) -> u64 {
    match rule_set {
        RuleSetId::ItuRBt1702 => 265,
        RuleSetId::Iso9241_391 => 325,
        RuleSetId::OfcomAnnex1 => 290,
        RuleSetId::Wcag2_3_1 => 115,
        RuleSetId::Trace2024 => 45,
        RuleSetId::NhkJba => 315,
        // A rule set measured by none of the above counts with the most an analysis holds.
        _ => MOST_PER_PIXEL,
    }
}

/// The most bytes per pixel the estimate counts at up to 60 frames per second: all six rule sets
/// on the real clips measured. Rule sets share stages, so a selection counts no more than this,
/// though its figures add up to more.
const MOST_PER_PIXEL: u64 = 1115;

/// The bytes per pixel that `rule_set` adds to [`SHARED_PER_PIXEL`] at up to 60 frames per
/// second in video that flashes over the whole frame, which sets every stage to work.
const fn added_per_pixel_at_most(rule_set: RuleSetId) -> u64 {
    match rule_set {
        RuleSetId::ItuRBt1702 => 450,
        RuleSetId::Iso9241_391 => 565,
        RuleSetId::OfcomAnnex1 => 455,
        RuleSetId::Wcag2_3_1 => 260,
        RuleSetId::Trace2024 => 190,
        RuleSetId::NhkJba => 490,
        _ => MOST_PER_PIXEL_AT_MOST,
    }
}

/// The most bytes per pixel the estimate for video that flashes over the whole frame counts at up
/// to 60 frames per second: all six rule sets on the synthetic clips measured.
const MOST_PER_PIXEL_AT_MOST: u64 = 1460;

/// The bytes per pixel that the second estimate counts above [`MOST_PER_PIXEL_AT_MOST`] once two frames
/// are so close that a rule set can merge their flashes and stops reading the count of another one. The
/// estimates of a few rule sets have room for that, because they add up the figures of each. The
/// measurements are in
/// `docs/adr/0652-a-pair-of-close-frames-brings-a-memory-warning-of-its-own.md`.
const OWN_COUNT_PER_PIXEL: u64 = 265;

/// The bytes per pixel a rule set adds in a run that writes a report. They were measured while each
/// flash map had 1.25 bytes for a pixel. A map has none now, but nearly every estimate would fall by less
/// than the 5% that
/// `docs/adr/0576-an-estimate-falls-when-a-change-removes-the-memory-it-was-measured-for.md`
/// asks for, see `docs/adr/0608-the-map-of-the-flashes-adds-up-the-runs-the-count-starts.md`.
const MAP_PER_PIXEL: u64 = 5;

/// The most bytes per pixel the estimate counts for the reports of all rule sets, measured likewise.
const MOST_MAPS_PER_PIXEL: u64 = 20;

/// The bytes per pixel an analysis of typical video holds more for each frame per second above 60.
const PER_PIXEL_AND_FRAME_PER_SECOND_ABOVE_60: u64 = 4;

/// The bytes per pixel each rule set adds for each frame per second above 60 in video that flashes
/// over the whole frame. The count of a failure past the limit keeps bits for each frame of the last
/// second.
const PER_PIXEL_AND_FRAME_PER_SECOND_ABOVE_60_IN_FLASHING_VIDEO: u64 = 4;

/// The most bytes per pixel the second estimate counts for each frame per second above 60, whatever
/// rule sets are selected. The measurements of both are in
/// `docs/adr/0576-an-estimate-falls-when-a-change-removes-the-memory-it-was-measured-for.md`.
const PER_PIXEL_AND_FRAME_PER_SECOND_ABOVE_60_AT_MOST: u64 = 13;

/// The bytes per pixel of the largest decoded `ProRes` picture: two for each of Y', Cb, Cr and alpha.
/// A picture without alpha, or with less colour detail, has fewer.
const PRORES_PICTURE_PER_PIXEL: u64 = 8;

/// The analysis an estimate is for.
#[derive(Clone, Copy)]
pub struct Planned<'a> {
    /// The size of the pictures in pixels.
    pub width: u32,
    pub height: u32,
    /// The frame rate, when the file states one.
    pub frames_per_second: Option<u64>,
    pub rule_sets: &'a [RuleSet],
    /// Whether it makes flash maps.
    pub maps: bool,
    pub viewing_condition: ViewingCondition,
}

/// The bytes the analysis `planned` holds in typical video, by the figures above.
pub fn needed(planned: &Planned<'_>) -> u64 {
    estimate(
        planned,
        &Figures {
            added: added_per_pixel,
            most: MOST_PER_PIXEL,
            per_frame_per_second_above_60: PER_PIXEL_AND_FRAME_PER_SECOND_ABOVE_60,
        },
    )
}

/// The bytes the same analysis holds at most in the video measured: video that flashes over the
/// whole frame, with no two frames so close that a rule set can merge their flashes.
pub fn needed_at_most(planned: &Planned<'_>) -> u64 {
    estimate(planned, &figures_at_most(planned))
}

/// The same once a rule set stopped reading the count of another one, because of such a pair of frames.
pub fn needed_with_close_frames(planned: &Planned<'_>) -> u64 {
    let figures = figures_at_most(planned);
    // The figures for more than 60 frames per second were measured on video whose frames are all that
    // close, so they have the count in them.
    let counted = figures
        .per_frame_per_second_above_60
        .saturating_mul(above_60(planned));
    estimate(
        planned,
        &Figures {
            most: figures.most + OWN_COUNT_PER_PIXEL.saturating_sub(counted),
            ..figures
        },
    )
}

fn figures_at_most(planned: &Planned<'_>) -> Figures {
    Figures {
        added: added_per_pixel_at_most,
        most: MOST_PER_PIXEL_AT_MOST,
        per_frame_per_second_above_60: PER_PIXEL_AND_FRAME_PER_SECOND_ABOVE_60_IN_FLASHING_VIDEO
            .saturating_mul(planned.rule_sets.len() as u64)
            .min(PER_PIXEL_AND_FRAME_PER_SECOND_ABOVE_60_AT_MOST),
    }
}

/// The frames per second above 60, when the file states a frame rate.
fn above_60(planned: &Planned<'_>) -> u64 {
    planned.frames_per_second.unwrap_or(0).saturating_sub(60)
}

/// The bytes per pixel one of the two estimates counts with.
struct Figures {
    /// What a rule set adds to [`SHARED_PER_PIXEL`].
    added: fn(RuleSetId) -> u64,
    /// The most for any selection of rule sets.
    most: u64,
    per_frame_per_second_above_60: u64,
}

/// A rule set counts once more for each other field it measures on a stated screen. Those states
/// come on top of what a selection of rule sets holds at `most`, which was measured without them.
fn estimate(planned: &Planned<'_>, figures: &Figures) -> u64 {
    let other_fields = planned
        .rule_sets
        .iter()
        .flat_map(|rule_set| {
            let fields = rule_set
                .luminance_flash
                .area
                .other_fields(planned.viewing_condition);
            fields.into_iter().map(|_| (figures.added)(rule_set.id))
        })
        .fold(0, u64::saturating_add);
    let maps = if planned.maps {
        MAP_PER_PIXEL
            .saturating_mul(planned.rule_sets.len() as u64)
            .min(MOST_MAPS_PER_PIXEL)
    } else {
        0
    };
    let per_pixel = planned
        .rule_sets
        .iter()
        .map(|rule_set| (figures.added)(rule_set.id))
        .fold(SHARED_PER_PIXEL, u64::saturating_add)
        .min(figures.most)
        .saturating_add(other_fields)
        .saturating_add(maps)
        .saturating_add(above_60(planned).saturating_mul(figures.per_frame_per_second_above_60));
    (u64::from(planned.width) * u64::from(planned.height))
        .saturating_mul(per_pixel)
        .saturating_add(FIXED)
}

/// How many times the pixels of the largest picture that can fit a coded picture may have. A decoder
/// counts the whole blocks and the padded rows that a picture is stored in, and a stream can crop its
/// pictures. Why: `docs/adr/0737-a-picture-too-large-for-the-memory-is-refused-before-ffmpeg-decodes-it.md`.
const CODED_PIXELS: u64 = 2;

/// The pixels a coded picture may have however little memory there is. A decoded one of 8 bytes per pixel
/// takes 67 MB, which [`FIXED`] covers.
const ALWAYS_DECODED: u64 = 4096 * 2048;

/// The most pixels a coded picture may have for the analysis `planned`, whatever size that says, to
/// have a chance of the memory `allowed`. A larger one never passes [`fit`], so the decoder need not
/// take memory for it.
pub fn most_pixels(planned: &Planned<'_>, allowed: Allowed) -> u64 {
    let fitting = allowed.bytes().saturating_sub(FIXED) / per_pixel(planned);
    fitting.saturating_mul(CODED_PIXELS).max(ALWAYS_DECODED)
}

/// The memory with which [`most_pixels`] lets a picture beside the video have this many `pixels`.
pub fn needed_beside(planned: &Planned<'_>, pixels: u64) -> u64 {
    pixels
        .div_ceil(CODED_PIXELS * BESIDE_THE_VIDEO)
        .saturating_mul(per_pixel(planned))
        .saturating_add(FIXED)
}

/// The bytes per pixel of [`needed`] before the file says its frame rate. A high one only adds to them.
fn per_pixel(planned: &Planned<'_>) -> u64 {
    let one_pixel = Planned {
        width: 1,
        height: 1,
        frames_per_second: None,
        ..*planned
    };
    needed(&one_pixel) - FIXED
}

/// The bytes of `pictures` decoded pictures of `width` by `height` pixels, which the decoder
/// threads of a file with this `codec` hold beside what the estimates count. The estimates cover the
/// other codecs that decode on several threads, because they were measured with those.
pub fn decoder_pictures(codec: &str, width: u32, height: u32, pictures: usize) -> u64 {
    if codec != "prores" {
        return 0;
    }
    (u64::from(width) * u64::from(height))
        .saturating_mul(PRORES_PICTURE_PER_PIXEL)
        .saturating_mul(pictures as u64)
}

/// How much memory the analysis may take, and who said so.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Allowed {
    /// The user's `--memory`, in bytes.
    Stated(u64),
    /// What the system says is available to this process, in bytes.
    Available(u64),
}

impl Allowed {
    fn bytes(self) -> u64 {
        match self {
            Self::Stated(bytes) | Self::Available(bytes) => bytes,
        }
    }

    /// How much memory there is, as a message says it.
    fn words(self, names: SettingNames) -> String {
        match self {
            Self::Stated(bytes) => {
                format!("{} allows {}", names.memory_limit(), gigabytes_down(bytes))
            }
            Self::Available(bytes) => format!("{} are available", gigabytes_down(bytes)),
        }
    }

    /// How much memory there is, and what to do for a run that needs up to `at_most` bytes.
    pub fn too_little(self, at_most: u64, names: SettingNames) -> String {
        let fewer = names.fewer_rule_sets();
        let remedy = match self {
            Self::Stated(_) => format!(
                "Allow more{}, such as {}, or {fewer}",
                names
                    .memory
                    .map_or_else(String::new, |name| format!(" with {name}")),
                names.memory_limit_of(&enough(at_most))
            ),
            Self::Available(_) => format!(
                "Check the file on a machine with more memory, close other programs, or {fewer}"
            ),
        };
        format!("{}. {remedy}", self.words(names))
    }

    /// What a warning tells the user to do for an analysis that needs up to `at_most` bytes.
    fn remedy(self, at_most: u64, names: SettingNames) -> String {
        match self {
            Self::Stated(_) => format!(
                "raise the memory limit{}, such as {}",
                names
                    .memory
                    .map_or_else(String::new, |name| format!(" and {name} with it")),
                names.memory_limit_of(&enough(at_most))
            ),
            Self::Available(_) => "close other programs".to_owned(),
        }
    }
}

/// The bytes this process may hold in all by what the system says: what it holds already and
/// what it can still get, or only the available memory when `sysinfo` can't find the process.
/// `None` when the system does not say, which `sysinfo` reports as 0.
pub fn available() -> Option<u64> {
    let mut system = System::new().ok()?;
    system.refresh_memory();
    let available = Some(system.available_memory()).filter(|&bytes| bytes > 0)?;
    let process = sysinfo::get_current_pid().ok().and_then(|pid| {
        system.refresh_processes(ProcessesToUpdate::Some(&[pid]), false);
        system.process(pid)
    });
    Some(process.map_or(available, |process| {
        may_hold(
            available,
            process.cgroup_limits().map(|group| group.free_memory),
            process.memory(),
        )
    }))
}

/// The bytes this process may still take, when it may hold `most` in all: what is left of that, and
/// no more than the system has now. `None` when neither is known.
///
/// `most` is a reading from before the file was read. The free memory of a control group is not
/// asked for again here, because it counts the pages of the file that the system keeps and can drop
/// (`docs/adr/0421-read-the-memory-allowance-before-hashing-the-video.md`).
pub fn left(most: Option<u64>) -> Option<u64> {
    reclaim_heap();
    let mut system = System::new().ok();
    let available = system.as_mut().and_then(|system| {
        system.refresh_memory();
        Some(system.available_memory()).filter(|&bytes| bytes > 0)
    });
    let held = system.as_mut().and_then(|system| {
        let pid = sysinfo::get_current_pid().ok()?;
        system.refresh_processes(ProcessesToUpdate::Some(&[pid]), false);
        system.process(pid).map(sysinfo::Process::memory)
    });
    may_still_take(available, most, held.unwrap_or(0))
}

/// The bytes a process that holds `held` may still take when the system has `available` and the
/// process may hold `most` in all.
fn may_still_take(available: Option<u64>, most: Option<u64>, held: u64) -> Option<u64> {
    let of_the_most = most.map(|most| most.saturating_sub(held));
    [available, of_the_most].into_iter().flatten().min()
}

/// The bytes a process that holds `held` may hold in all when the system has `available` and its
/// control groups leave `free_in_group`, if they set a limit. The estimate counts the whole
/// process, including the memory it already holds before reading the input.
fn may_hold(available: u64, free_in_group: Option<u64>, held: u64) -> u64 {
    free_in_group
        .map_or(available, |free| free.min(available))
        .saturating_add(held)
}

/// Whether an analysis fits in the memory it may take.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Fit {
    /// The estimate for video that flashes over the whole frame fits too.
    Enough,
    /// The estimate for typical video fits and the one for video that flashes over the whole
    /// frame does not: the warning to print.
    Perhaps(String),
    /// Not even typical video fits: why the analysis does not start.
    Short(String),
}

/// Whether the analysis `planned` fits in the memory `allowed`.
pub fn fit(planned: &Planned<'_>, allowed: Allowed, names: SettingNames) -> Fit {
    let Planned { width, height, .. } = *planned;
    let has = allowed.words(names);
    let fewer = names.fewer_rule_sets();
    let needed = needed(planned);
    let at_most = needed_at_most(planned);
    if needed > allowed.bytes() {
        return Fit::Short(format!(
            "the analysis of pictures of {width} by {height} pixels needs about {} of memory \
             under the selected rule sets, and {}",
            gigabytes_up(needed),
            // The higher estimate, so that the next run does not ask for more again.
            allowed.too_little(at_most, names)
        ));
    }
    if at_most > allowed.bytes() {
        let remedy = allowed.remedy(at_most, names);
        return Fit::Perhaps(format!(
            "the analysis of pictures of {width} by {height} pixels needs about {} of memory \
             under the selected rule sets, about {} if the video flashes over much of the frame, \
             and {has}. The analysis starts; if memory runs short, the system may end it with no \
             verdict, no report and no message from seizurecheck. To make that less likely, \
             {remedy}, or {fewer}",
            gigabytes_up(needed),
            gigabytes_up(at_most)
        ));
    }
    Fit::Enough
}

/// The warning to print when the file turns out to have two frames so close that the rule set called
/// `merging` stops reading the count of another one, or `None` when the analysis `planned` fits in the
/// memory `allowed` even then, with the `beside` bytes that no estimate counts. For an analysis that
/// [`fit`] let start with no warning. Why the start doesn't warn of it:
/// `docs/adr/0652-a-pair-of-close-frames-brings-a-memory-warning-of-its-own.md`.
pub fn close_frames_warning(
    planned: &Planned<'_>,
    merging: &str,
    beside: u64,
    allowed: Allowed,
    names: SettingNames,
) -> Option<String> {
    let at_most = needed_with_close_frames(planned).saturating_add(beside);
    (at_most > allowed.bytes()).then(|| {
        format!(
            "two frames of the video are so close in time that {merging} needs a count of its own, \
             which takes more memory. The analysis of pictures of {} by {} pixels now needs about \
             {} if the video flashes over much of the frame, and {}. The analysis goes on; if \
             memory runs short, the system may end it with no verdict, no report and no message \
             from seizurecheck. To make that less likely, {}, or {}",
            planned.width,
            planned.height,
            gigabytes_up(at_most),
            allowed.words(names),
            allowed.remedy(at_most, names),
            names.fewer_rule_sets()
        )
    })
}

/// A memory limit that allows `bytes`: whole gigabytes, as they are easy to type.
fn enough(bytes: u64) -> String {
    format!("{}GB", bytes.div_ceil(GIGABYTE))
}

/// `bytes` in gigabytes of 1,000,000,000 bytes, rounded up to a tenth: a need is never shown
/// smaller than it is.
fn gigabytes_up(bytes: u64) -> String {
    tenths(bytes.div_ceil(100 * MEGABYTE))
}

/// `bytes` in gigabytes, rounded down to a tenth: what is there is never shown larger than it is.
fn gigabytes_down(bytes: u64) -> String {
    tenths(bytes / (100 * MEGABYTE))
}

fn tenths(tenths: u64) -> String {
    format!("{}.{} GB", tenths / 10, tenths % 10)
}

#[cfg(test)]
mod tests {
    use seizurecheck_core::rule_set::RuleSet;
    use seizurecheck_core::viewing_condition::{Distance, Length, Screen, ViewingCondition};

    use super::{Allowed, Fit, Planned, decoder_pictures, may_hold, most_pixels};
    use crate::mapping::offered_rule_sets;
    use crate::setting_names::SettingNames;

    /// The names of the command.
    const OPTIONS: SettingNames = SettingNames {
        time_range: Some("--from and --to"),
        memory: Some("--memory"),
        rule_sets: Some("--rule-set"),
    };

    fn only(id: &str) -> Vec<RuleSet> {
        offered_rule_sets()
            .into_iter()
            .filter(|rule_set| rule_set.id.as_str() == id)
            .collect()
    }

    /// Pictures of 1920 by 1080 pixels at 30 frames per second without flash maps.
    fn seen(rule_sets: &[RuleSet], viewing_condition: ViewingCondition) -> Planned<'_> {
        Planned {
            width: 1920,
            height: 1080,
            frames_per_second: Some(30),
            rule_sets,
            maps: false,
            viewing_condition,
        }
    }

    fn by_default(
        width: u32,
        height: u32,
        frames_per_second: Option<u64>,
        rule_sets: &[RuleSet],
        maps: bool,
    ) -> Planned<'_> {
        Planned {
            width,
            height,
            frames_per_second,
            maps,
            ..seen(rule_sets, ViewingCondition::Default)
        }
    }

    /// The estimates under the default viewing condition.
    fn needed(
        width: u32,
        height: u32,
        rate: Option<u64>,
        rule_sets: &[RuleSet],
        maps: bool,
    ) -> u64 {
        super::needed(&by_default(width, height, rate, rule_sets, maps))
    }

    fn needed_at_most(
        width: u32,
        height: u32,
        rate: Option<u64>,
        rule_sets: &[RuleSet],
        maps: bool,
    ) -> u64 {
        super::needed_at_most(&by_default(width, height, rate, rule_sets, maps))
    }

    fn fit(
        width: u32,
        height: u32,
        rate: Option<u64>,
        rule_sets: &[RuleSet],
        maps: bool,
        allowed: Allowed,
        names: SettingNames,
    ) -> Fit {
        super::fit(
            &by_default(width, height, rate, rule_sets, maps),
            allowed,
            names,
        )
    }

    #[test]
    fn the_estimate_adds_each_rule_set_to_the_shared_part() {
        // 160 MB, and 50 shared and 115 for WCAG on each of 2,073,600 pixels.
        assert_eq!(
            needed(1920, 1080, Some(30), &only("wcag-2-2-sc-2-3-1"), false),
            502_144_000
        );
        // 50 + 265 + 290 + 325 + 115 + 45 + 315 = 1,405 bytes per pixel, held to 1,115.
        assert_eq!(
            needed(1920, 1080, Some(60), &offered_rule_sets(), false),
            2_472_064_000
        );
        assert_eq!(
            needed(8000, 8000, None, &offered_rule_sets(), false),
            71_520_000_000
        );
    }

    #[test]
    fn each_rule_set_alone_adds_its_own_figure() {
        // 160 MB, and 50 shared and the rule set's figure on each of 2,073,600 pixels.
        for (id, bytes) in [
            ("itu-r-bt1702-3", 813_184_000),
            ("ofcom-2017", 865_024_000),
            ("wcag-2-2-sc-2-3-1", 502_144_000),
            ("iso-9241-391-2016", 937_600_000),
            ("trace-2024", 356_992_000),
            ("nhk-jba-2020", 916_864_000),
        ] {
            assert_eq!(
                needed(1920, 1080, Some(30), &only(id), false),
                bytes,
                "{id}"
            );
        }
        // 50 + 115 + 45 = 210 bytes per pixel, under the 1,115 that all six are held to.
        let wcag_and_trace = [only("wcag-2-2-sc-2-3-1"), only("trace-2024")].concat();
        assert_eq!(
            needed(1920, 1080, Some(30), &wcag_and_trace, false),
            595_456_000
        );
    }

    #[test]
    fn each_frame_per_second_above_60_adds_4_bytes_per_pixel_and_4_to_13_in_flashing_video() {
        // 1,115 + 4 * 1 and 1,115 + 4 * 60 bytes on each of 2,073,600 pixels, and 160 MB.
        assert_eq!(
            needed(1920, 1080, Some(61), &offered_rule_sets(), false),
            2_480_358_400
        );
        assert_eq!(
            needed(1920, 1080, Some(120), &offered_rule_sets(), false),
            2_969_728_000
        );
        // 1,460 + 13 * 1 and 1,460 + 13 * 60 bytes.
        assert_eq!(
            needed_at_most(1920, 1080, Some(61), &offered_rule_sets(), false),
            3_214_412_800
        );
        assert_eq!(
            needed_at_most(1920, 1080, Some(120), &offered_rule_sets(), false),
            4_804_864_000
        );
    }

    #[test]
    fn a_count_of_its_own_adds_265_bytes_per_pixel_to_the_second_estimate_of_all_six() {
        let per_pixel = |rate, rule_sets: &[RuleSet]| {
            let planned = by_default(1000, 1000, rate, rule_sets, false);
            (super::needed_with_close_frames(&planned) - 160_000_000) / 1_000_000
        };
        let all = offered_rule_sets();
        assert_eq!(per_pixel(None, &all), 1725);
        assert_eq!(per_pixel(Some(60), &all), 1725);
        // The 13 bytes for each frame per second above 60 take their place.
        assert_eq!(per_pixel(Some(61), &all), 1725);
        assert_eq!(per_pixel(Some(80), &all), 1725);
        assert_eq!(per_pixel(Some(81), &all), 1460 + 13 * 21);
        assert_eq!(per_pixel(Some(120), &all), 1460 + 13 * 60);
        // The figure of a rule set alone counts everything it holds.
        let iso_and_ofcom = [only("iso-9241-391-2016"), only("ofcom-2017")].concat();
        assert_eq!(per_pixel(Some(60), &iso_and_ofcom), 50 + 565 + 455);
    }

    #[test]
    fn the_warning_of_close_frames_counts_what_the_estimates_leave_out() {
        let all = offered_rule_sets();
        let planned = by_default(1000, 1000, Some(60), &all, false);
        let warns = |beside, bytes| {
            super::close_frames_warning(
                &planned,
                "ISO 9241-391:2016",
                beside,
                Allowed::Stated(bytes),
                OPTIONS,
            )
            .is_some()
        };
        // 160 MB and 1,725 bytes on each of 1,000,000 pixels.
        assert!(warns(0, 1_884_999_999));
        assert!(!warns(0, 1_885_000_000));
        assert!(warns(1, 1_885_000_000));
    }

    #[test]
    fn the_flash_maps_add_5_bytes_per_pixel_for_each_rule_set_up_to_20() {
        // 502,144,000 and 802,816,000 bytes without a map, and 5 on each of 2,073,600 pixels.
        let wcag = only("wcag-2-2-sc-2-3-1");
        assert_eq!(needed(1920, 1080, Some(30), &wcag, true), 512_512_000);
        assert_eq!(
            needed_at_most(1920, 1080, Some(30), &wcag, true),
            813_184_000
        );
        // 2,472,064,000 bytes without maps, and 20 on each pixel.
        assert_eq!(
            needed(1920, 1080, Some(60), &offered_rule_sets(), true),
            2_513_536_000
        );
    }

    /// The decoder may take every picture whose analysis fits, up to 16K, and none that can't fit and has
    /// twice as many pixels.
    #[test]
    fn the_decoder_takes_every_picture_that_fits_and_none_twice_as_large() {
        let all = offered_rule_sets();
        let one = |at: usize| all[at..=at].to_vec();
        let selections = (0..all.len()).map(one).chain([all.clone()]);
        for rule_sets in selections {
            for (width, height) in [(1920, 1080), (7680, 4320), (15360, 8640)] {
                let planned = |factor: u32| Planned {
                    width: width * factor,
                    ..seen_at(width, height, &rule_sets)
                };
                let allowed = Allowed::Stated(super::needed(&planned(1)));
                let most = most_pixels(&planned(1), allowed);
                let pixels = u64::from(width) * u64::from(height);
                assert_eq!(most, (2 * pixels).max(4096 * 2048));
                assert!(!matches!(
                    super::fit(&planned(1), allowed, OPTIONS),
                    Fit::Short(_)
                ));
                assert!(matches!(
                    super::fit(&planned(5), allowed, OPTIONS),
                    Fit::Short(_)
                ));
            }
        }
    }

    #[test]
    fn the_memory_named_for_a_picture_beside_the_video_lets_it_pass() {
        let all = offered_rule_sets();
        let planned = seen_at(1, 1, &all);
        for pixels in [33_554_433, 64_000_000, 64_000_001, 1 << 40] {
            let needed = super::needed_beside(&planned, pixels);
            let most =
                |bytes| most_pixels(&planned, Allowed::Stated(bytes)) * super::BESIDE_THE_VIDEO;
            assert!(most(needed) >= pixels, "{pixels}");
            assert!(
                most(needed - 1) < pixels || most(0) >= pixels - 8,
                "{pixels}"
            );
        }
    }

    #[test]
    fn a_small_picture_is_decoded_however_little_memory_there_is() {
        let all = offered_rule_sets();
        for bytes in [0, 1, 160_000_000, 160_000_001] {
            let planned = seen_at(1920, 1080, &all);
            assert_eq!(most_pixels(&planned, Allowed::Available(bytes)), 8_388_608);
        }
    }

    fn seen_at(width: u32, height: u32, rule_sets: &[RuleSet]) -> Planned<'_> {
        Planned {
            width,
            height,
            ..seen(rule_sets, ViewingCondition::Default)
        }
    }

    /// The highest peaks in typical video and in video that flashes over the whole frame, in bytes per
    /// pixel above the fixed part, with flash maps:
    /// `docs/adr/0576-an-estimate-falls-when-a-change-removes-the-memory-it-was-measured-for.md`. Those of
    /// ITU-R BT.1702-3, WCAG 2.3.1 and ISO 9241-391 in flashing video are later ones. Ofcom, NHK/JBA and
    /// all six rule sets held up to 5% more later too, but their estimates stay. Why:
    /// `docs/adr/0652-a-pair-of-close-frames-brings-a-memory-warning-of-its-own.md`.
    #[test]
    fn each_estimate_is_a_tenth_above_the_highest_peak_measured() {
        let estimated = |peak: u64| (peak * 11).div_ceil(50) * 5;
        for (id, typical, flashing) in [
            ("itu-r-bt1702-3", 288, 458),
            ("ofcom-2017", 312, 461),
            ("wcag-2-2-sc-2-3-1", 153, 282),
            ("iso-9241-391-2016", 343, 561),
            ("nhk-jba-2020", 333, 495),
        ] {
            let rule_set = only(id);
            let planned = Planned {
                maps: true,
                ..seen(&rule_set, ViewingCondition::Default)
            };
            assert_per_pixel(&planned, estimated(typical), estimated(flashing));
        }
        let all = offered_rule_sets();
        let planned = Planned {
            maps: true,
            ..seen(&all, ViewingCondition::Default)
        };
        assert_per_pixel(&planned, estimated(1029), estimated(1344));
        // At 120 frames per second all six held 2,029 bytes.
        let faster = Planned {
            frames_per_second: Some(120),
            ..planned
        };
        let at_most = (super::needed_at_most(&faster) - 160_000_000) / 2_073_600;
        assert!(
            (estimated(2029)..estimated(2029) + 60).contains(&at_most),
            "{at_most}"
        );
    }

    /// The Trace proposal counts its figure once more for each other field, so its figures come from
    /// two viewing conditions.
    #[test]
    fn the_estimates_of_the_trace_proposal_cover_its_peaks_on_a_stated_screen() {
        let per_pixel = |viewing_condition| {
            let rule_set = only("trace-2024");
            let planned = Planned {
                maps: true,
                ..seen(&rule_set, viewing_condition)
            };
            [super::needed(&planned), super::needed_at_most(&planned)]
                .map(|bytes| (bytes - 160_000_000) / 2_073_600)
        };
        // The highest peaks in typical video and in video that flashes over the whole frame.
        for (viewing_condition, typical, flashing) in [
            (ViewingCondition::Default, 73, 220),
            (on_a_stated_screen(), 142, 469),
            (on_a_screen_seen_from_a_range(), 287, 843),
        ] {
            let [first, second] = per_pixel(viewing_condition);
            assert!(first * 10 >= typical * 11, "{first}");
            assert!(second * 10 >= flashing * 11, "{second}");
        }
    }

    /// With 10% on top of its peak at 120 frames per second, one rule set needs at most 3.1.
    #[test]
    fn a_rule_set_adds_4_bytes_for_each_frame_per_second_above_60_and_all_six_13() {
        let more = |rule_sets: &[RuleSet]| {
            let at = |rate| needed_at_most(1000, 1000, Some(rate), rule_sets, false);
            (at(61) - at(60)) / 1_000_000
        };
        let all = offered_rule_sets();
        let added: Vec<u64> = (1..=all.len()).map(|count| more(&all[..count])).collect();
        assert_eq!(added, [4, 8, 12, 13, 13, 13]);
    }

    /// The highest peak of each rule set in the measurements of
    /// `docs/adr/0575-each-rule-set-alone-stays-below-the-second-estimate-at-240-frames-per-second.md`
    /// and `docs/adr/0576-an-estimate-falls-when-a-change-removes-the-memory-it-was-measured-for.md`.
    #[test]
    fn the_second_estimate_covers_the_peaks_measured_at_240_frames_per_second() {
        const MEBIBYTE: u64 = 1_048_576;
        for (id, peak) in [
            ("itu-r-bt1702-3", 1672),
            ("ofcom-2017", 1724),
            ("wcag-2-2-sc-2-3-1", 1099),
            ("iso-9241-391-2016", 1531),
            ("trace-2024", 790),
            ("nhk-jba-2020", 1762),
        ] {
            let at_most = needed_at_most(1920, 1080, Some(240), &only(id), true);
            assert!(
                at_most >= peak * MEBIBYTE,
                "{id}: {at_most} under {peak} MiB"
            );
        }
        // All six were measured at 1280 by 720.
        let at_most = needed_at_most(1280, 720, Some(240), &offered_rule_sets(), true);
        assert!(at_most >= 2308 * MEBIBYTE, "{at_most}");
    }

    #[test]
    fn the_estimate_for_video_that_flashes_over_the_whole_frame_has_its_own_figures() {
        // 160 MB, and 50 shared and the rule set's figure on each of 2,073,600 pixels.
        for (id, bytes) in [
            ("itu-r-bt1702-3", 1_196_800_000),
            ("ofcom-2017", 1_207_168_000),
            ("wcag-2-2-sc-2-3-1", 802_816_000),
            ("iso-9241-391-2016", 1_435_264_000),
            ("trace-2024", 657_664_000),
            ("nhk-jba-2020", 1_279_744_000),
        ] {
            assert_eq!(
                needed_at_most(1920, 1080, Some(30), &only(id), false),
                bytes,
                "{id}"
            );
        }
        // 50 + 260 + 190 = 500 bytes per pixel.
        let wcag_and_trace = [only("wcag-2-2-sc-2-3-1"), only("trace-2024")].concat();
        assert_eq!(
            needed_at_most(1920, 1080, Some(30), &wcag_and_trace, false),
            1_196_800_000
        );
        // All six are held to 1,460 bytes per pixel.
        assert_eq!(
            needed_at_most(1920, 1080, Some(60), &offered_rule_sets(), false),
            3_187_456_000
        );
        assert_eq!(
            needed_at_most(3840, 2160, Some(60), &offered_rule_sets(), false),
            12_269_824_000
        );
    }

    /// The 24 inch screen of 16:9 seen from 711 mm.
    fn on_a_stated_screen() -> ViewingCondition {
        ViewingCondition::stated(Screen::millimetres(509, 286), Length::millimetres(711))
            .expect("a screen and a distance")
    }

    /// The same screen seen from 500 to 711 mm.
    fn on_a_screen_seen_from_a_range() -> ViewingCondition {
        let distance = Distance::Range {
            nearest: Length::millimetres(500),
            farthest: Length::millimetres(711),
        };
        ViewingCondition::stated(Screen::millimetres(509, 286), distance)
            .expect("a screen and a range of distances")
    }

    /// Checks both estimates against bytes per pixel.
    fn assert_per_pixel(planned: &Planned<'_>, typical: u64, at_most: u64) {
        let ids: Vec<&str> = planned
            .rule_sets
            .iter()
            .map(|rule_set| rule_set.id.as_str())
            .collect();
        assert_eq!(
            (super::needed(planned), super::needed_at_most(planned)),
            (
                160_000_000 + 2_073_600 * typical,
                160_000_000 + 2_073_600 * at_most
            ),
            "{ids:?}"
        );
    }

    #[test]
    fn a_stated_screen_counts_each_other_field_of_a_rule_set() {
        // WCAG measures one more field and the Trace proposal two, and each adds the rule set's
        // figure once more. The broadcast rule sets measure the whole frame.
        let wcag_and_trace = [only("wcag-2-2-sc-2-3-1"), only("trace-2024")].concat();
        for (rule_sets, typical, at_most) in [
            (only("itu-r-bt1702-3"), 50 + 265, 50 + 450),
            (only("wcag-2-2-sc-2-3-1"), 50 + 2 * 115, 50 + 2 * 260),
            (only("trace-2024"), 50 + 3 * 45, 50 + 3 * 190),
            (
                wcag_and_trace,
                50 + 2 * 115 + 3 * 45,
                50 + 2 * 260 + 3 * 190,
            ),
            // The other fields come on top of what all six are held to.
            (
                offered_rule_sets(),
                1115 + 115 + 2 * 45,
                1460 + 260 + 2 * 190,
            ),
        ] {
            assert_per_pixel(&seen(&rule_sets, on_a_stated_screen()), typical, at_most);
        }
    }

    #[test]
    fn a_range_of_distances_counts_every_field_from_both_ends() {
        // WCAG measures two fields from each end and the Trace proposal three.
        for (rule_sets, typical, at_most) in [
            (only("itu-r-bt1702-3"), 50 + 265, 50 + 450),
            (only("wcag-2-2-sc-2-3-1"), 50 + 4 * 115, 50 + 4 * 260),
            (only("trace-2024"), 50 + 6 * 45, 50 + 6 * 190),
            (
                offered_rule_sets(),
                1115 + 3 * 115 + 5 * 45,
                1460 + 3 * 260 + 5 * 190,
            ),
        ] {
            let range = on_a_screen_seen_from_a_range();
            assert_per_pixel(&seen(&rule_sets, range), typical, at_most);
        }
    }

    #[test]
    fn the_flash_maps_come_on_top_of_the_other_fields() {
        let rule_sets = offered_rule_sets();
        let planned = Planned {
            maps: true,
            ..seen(&rule_sets, on_a_stated_screen())
        };
        assert_per_pixel(
            &planned,
            1115 + 115 + 2 * 45 + 20,
            1460 + 260 + 2 * 190 + 20,
        );
    }

    #[test]
    fn a_size_shown_at_needs_what_the_default_viewing_condition_needs() {
        let shown_at = ViewingCondition::shown_at(640, 360).expect("a size");

        assert_per_pixel(&seen(&offered_rule_sets(), shown_at), 1115, 1460);
    }

    #[test]
    fn the_warning_and_the_refusal_count_the_fields_of_a_stated_screen() {
        // WCAG alone at 1920 by 1080 needs 740,608,000 bytes on a stated screen, and up to
        // 1,341,952,000.
        let rule_sets = only("wcag-2-2-sc-2-3-1");
        let planned = seen(&rule_sets, on_a_stated_screen());
        let at = |bytes| super::fit(&planned, Allowed::Available(bytes), OPTIONS);

        assert!(matches!(at(740_607_999), Fit::Short(_)));
        assert!(matches!(at(740_608_000), Fit::Perhaps(_)));
        assert!(matches!(at(1_341_951_999), Fit::Perhaps(_)));
        assert_eq!(at(1_341_952_000), Fit::Enough);
    }

    #[test]
    fn the_pictures_of_the_decoder_threads_count_8_bytes_per_pixel_for_prores_only() {
        // 8 bytes on each of 2,073,600 pixels, 5 times.
        assert_eq!(decoder_pictures("prores", 1920, 1080, 5), 82_944_000);
        assert_eq!(decoder_pictures("prores", 1920, 1080, 0), 0);
        assert_eq!(decoder_pictures("h264", 1920, 1080, 5), 0);
        assert_eq!(
            decoder_pictures("prores", u32::MAX, u32::MAX, usize::MAX),
            u64::MAX
        );
    }

    #[test]
    fn an_analysis_starts_when_typical_video_fits_and_warns_when_flashing_video_may_not() {
        // WCAG alone at 1920 by 1080 needs 502,144,000 bytes, and up to 802,816,000.
        let rule_sets = only("wcag-2-2-sc-2-3-1");
        let at = |bytes| {
            fit(
                1920,
                1080,
                None,
                &rule_sets,
                false,
                Allowed::Available(bytes),
                OPTIONS,
            )
        };

        assert!(matches!(at(502_143_999), Fit::Short(_)));
        assert!(matches!(at(502_144_000), Fit::Perhaps(_)));
        assert!(matches!(at(802_815_999), Fit::Perhaps(_)));
        assert_eq!(at(802_816_000), Fit::Enough);
    }

    #[test]
    fn the_refusal_names_the_size_the_need_and_what_is_there() {
        let rule_sets = only("wcag-2-2-sc-2-3-1");

        assert_eq!(
            fit(
                1920,
                1080,
                None,
                &rule_sets,
                false,
                Allowed::Stated(502_143_999),
                OPTIONS
            ),
            Fit::Short(
                "the analysis of pictures of 1920 by 1080 pixels needs about 0.6 GB of memory \
                 under the selected rule sets, and --memory allows 0.5 GB. Allow more with \
                 --memory, such as --memory 1GB, or select fewer rule sets with --rule-set"
                    .to_owned()
            )
        );
        assert_eq!(
            fit(
                1920,
                1080,
                None,
                &rule_sets,
                false,
                Allowed::Available(100_000_000),
                OPTIONS
            ),
            Fit::Short(
                "the analysis of pictures of 1920 by 1080 pixels needs about 0.6 GB of memory \
                 under the selected rule sets, and 0.1 GB are available. Check the file on a \
                 machine with more memory, close other programs, or select fewer rule sets with \
                 --rule-set"
                    .to_owned()
            )
        );
    }

    #[test]
    fn a_library_caller_reads_no_option_of_the_command() {
        let rule_sets = only("wcag-2-2-sc-2-3-1");
        let names = SettingNames::default();
        let fit = |allowed| fit(1920, 1080, None, &rule_sets, false, allowed, names);

        assert_eq!(
            fit(Allowed::Stated(502_143_999)),
            Fit::Short(
                "the analysis of pictures of 1920 by 1080 pixels needs about 0.6 GB of memory \
                 under the selected rule sets, and the memory limit allows 0.5 GB. Allow more, \
                 such as 1GB, or select fewer rule sets"
                    .to_owned()
            )
        );
        for allowed in [
            Allowed::Available(100_000_000),
            Allowed::Available(600_000_000),
            Allowed::Stated(500_000_000),
        ] {
            let (Fit::Short(words) | Fit::Perhaps(words)) = fit(allowed) else {
                panic!("{allowed:?} is enough");
            };
            assert!(!words.contains("--"), "{words}");
        }
    }

    #[test]
    fn the_warning_names_both_needs_what_is_there_and_that_the_system_can_end_the_run() {
        let rule_sets = only("wcag-2-2-sc-2-3-1");

        assert_eq!(
            fit(
                1920,
                1080,
                None,
                &rule_sets,
                false,
                Allowed::Stated(600_000_000),
                OPTIONS
            ),
            Fit::Perhaps(
                "the analysis of pictures of 1920 by 1080 pixels needs about 0.6 GB of memory \
                 under the selected rule sets, about 0.9 GB if the video flashes over much of the \
                 frame, and --memory allows 0.6 GB. The analysis starts; if memory runs short, \
                 the system may end it with no verdict, no report and no message from \
                 seizurecheck. To make that less likely, raise the memory limit and --memory \
                 with it, such as --memory 1GB, or select fewer rule sets with --rule-set"
                    .to_owned()
            )
        );
        assert_eq!(
            fit(
                1920,
                1080,
                None,
                &rule_sets,
                false,
                Allowed::Available(600_000_000),
                OPTIONS
            ),
            Fit::Perhaps(
                "the analysis of pictures of 1920 by 1080 pixels needs about 0.6 GB of memory \
                 under the selected rule sets, about 0.9 GB if the video flashes over much of the \
                 frame, and 0.6 GB are available. The analysis starts; if memory runs short, the \
                 system may end it with no verdict, no report and no message from seizurecheck. To \
                 make that less likely, close other programs, or select fewer rule sets with \
                 --rule-set"
                    .to_owned()
            )
        );
    }

    #[test]
    fn a_process_may_still_take_what_the_system_has_and_its_allowance_leaves() {
        assert_eq!(super::may_still_take(Some(900), None, 300), Some(900));
        assert_eq!(
            super::may_still_take(Some(900), Some(1_000), 300),
            Some(700)
        );
        assert_eq!(
            super::may_still_take(Some(900), Some(5_000), 300),
            Some(900)
        );
        assert_eq!(super::may_still_take(Some(900), Some(200), 300), Some(0));
        // A system that says nothing does not lift the allowance.
        assert_eq!(super::may_still_take(None, Some(1_000), 300), Some(700));
        assert_eq!(super::may_still_take(None, None, 300), None);
    }

    #[test]
    fn a_process_may_hold_what_it_holds_and_the_least_it_can_still_get() {
        // Without a limit of a control group, what the system has.
        assert_eq!(may_hold(8_000_000_000, None, 200_000_000), 8_200_000_000);
        // A control group that leaves less, or nothing.
        assert_eq!(
            may_hold(8_000_000_000, Some(3_000_000_000), 200_000_000),
            3_200_000_000
        );
        assert_eq!(may_hold(8_000_000_000, Some(0), 200_000_000), 200_000_000);
        // A control group that leaves more than the system has.
        assert_eq!(
            may_hold(2_000_000_000, Some(3_000_000_000), 0),
            2_000_000_000
        );
        assert_eq!(may_hold(u64::MAX, None, 1), u64::MAX);
    }

    #[test]
    fn the_memory_of_this_machine_is_known_on_linux() {
        if cfg!(target_os = "linux") {
            assert!(super::available().is_some_and(|bytes| bytes > 0));
        }
    }

    #[test]
    fn allocator_configuration_and_heap_reclaim_succeed() {
        super::configure_allocator();
        let big = vec![1_u8; 4 * 1024 * 1024];
        assert_eq!(big[0], 1);
        drop(big);
        super::reclaim_heap();
    }
}
