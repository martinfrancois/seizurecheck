//! Whether the memory an analysis needs is there before it starts. The analysis holds several
//! hundred bytes per pixel of the frame for as long as it runs, so a large picture asks for more
//! memory than many machines have, and the system then ends the run with no message. The command
//! compares its estimate from typical video with the memory the process can get and refuses the
//! file when it does not fit, and warns when its estimate for video that flashes over the whole
//! frame does not fit. Both estimates are of the analysis in one pass. With much more memory
//! than that, the command takes a faster parallel pass that uses more. Why it works this way:
//! `docs/adr/0337-the-command-refuses-an-analysis-that-needs-more-memory-than-is-available.md` and
//! `docs/adr/0572-the-memory-estimates-are-for-one-pass-and-spare-memory-buys-speed.md`. Why the
//! viewing condition counts:
//! `docs/adr/0574-the-memory-estimates-count-the-other-fields-of-a-stated-screen.md`.

use seizurecheck_core::rule_set::{RuleSet, RuleSetId};
use seizurecheck_core::viewing_condition::ViewingCondition;
use sysinfo::{ProcessesToUpdate, System};

use crate::setting_names::SettingNames;

/// Bytes of a megabyte, `MB` in the value of `--memory`.
pub const MEGABYTE: u64 = 1_000_000;

/// Bytes of a gigabyte, `GB` in the value of `--memory` and in every message about memory.
pub const GIGABYTE: u64 = 1_000 * MEGABYTE;

/// Configures the glibc allocator once so multi-megabyte frame, luminance, and pattern-map
/// buffers bypass per-thread arenas via `mmap`/`munmap` instead of triggering glibc's dynamic
/// `M_MMAP_THRESHOLD` ramp-up (which otherwise retains freed 4 to 32 MiB allocations inside
/// worker-thread arenas across analysis phases).
pub fn configure_allocator() {
    #[cfg(all(target_os = "linux", target_env = "gnu"))]
    {
        static CONFIGURED: std::sync::Once = std::sync::Once::new();
        CONFIGURED.call_once(|| {
            const M_TRIM_THRESHOLD: std::ffi::c_int = -1;
            const M_MMAP_THRESHOLD: std::ffi::c_int = -3;
            const MMAP_THRESHOLD_BYTES: std::ffi::c_int = 1024 * 1024;
            const TRIM_THRESHOLD_BYTES: std::ffi::c_int = 128 * 1024;
            #[expect(
                unsafe_code,
                reason = "declares glibc mallopt, a process-wide allocator tuning function taking two ints"
            )]
            unsafe extern "C" {
                fn mallopt(param: std::ffi::c_int, value: std::ffi::c_int) -> std::ffi::c_int;
            }
            #[expect(
                unsafe_code,
                reason = "mallopt with M_MMAP_THRESHOLD and M_TRIM_THRESHOLD is safe and documented by glibc"
            )]
            unsafe {
                let _ = mallopt(M_MMAP_THRESHOLD, MMAP_THRESHOLD_BYTES);
                let _ = mallopt(M_TRIM_THRESHOLD, TRIM_THRESHOLD_BYTES);
            }
        });
    }
}

/// Returns freed heap arena pages to the operating system after a heavy analysis phase so later
/// phases (such as parallel pattern replay or report rendering) do not stack their resident set on
/// top of retained Pass-1 arenas.
pub fn reclaim_heap() {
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

/// The bytes an analysis holds whatever the size of its pictures: the program, FFmpeg and the
/// decoder's threads.
const FIXED: u64 = 160 * MEGABYTE;

/// The bytes per pixel that every analysis holds whatever rule sets it checks. A rule set adds
/// its own figure from [`added_per_pixel`].
const SHARED_PER_PIXEL: u64 = 50;

/// The bytes per pixel that `rule_set` adds to [`SHARED_PER_PIXEL`] at up to 60 frames per
/// second in typical video.
const fn added_per_pixel(rule_set: RuleSetId) -> u64 {
    match rule_set {
        RuleSetId::ItuRBt1702 => 255,
        RuleSetId::Iso9241_391 => 315,
        RuleSetId::OfcomAnnex1 => 280,
        RuleSetId::Wcag2_3_1 => 100,
        RuleSetId::Trace2024 => 15,
        RuleSetId::NhkJba => 305,
        // A rule set measured by none of the above counts with the most an analysis holds.
        _ => MOST_PER_PIXEL,
    }
}

/// The most bytes per pixel the estimate counts at up to 60 frames per second: all six rule sets
/// on the real clips measured. Rule sets share stages, so a selection counts no more than this,
/// though its figures add up to more.
const MOST_PER_PIXEL: u64 = 1095;

/// The bytes per pixel that `rule_set` adds to [`SHARED_PER_PIXEL`] at up to 60 frames per
/// second in video that flashes over the whole frame, which sets every stage to work.
const fn added_per_pixel_at_most(rule_set: RuleSetId) -> u64 {
    match rule_set {
        RuleSetId::ItuRBt1702 => 420,
        RuleSetId::Iso9241_391 => 455,
        RuleSetId::OfcomAnnex1 => 475,
        RuleSetId::Wcag2_3_1 => 235,
        RuleSetId::Trace2024 => 125,
        RuleSetId::NhkJba => 465,
        _ => MOST_PER_PIXEL_AT_MOST,
    }
}

/// The most bytes per pixel the estimate for video that flashes over the whole frame counts at up
/// to 60 frames per second: all six rule sets on the synthetic clips measured.
const MOST_PER_PIXEL_AT_MOST: u64 = 1605;

/// The bytes per pixel each rule set adds for its flash map, in a run that writes a report. The
/// measurements are in
/// `docs/adr/0591-a-map-adds-up-the-counted-transitions-of-each-part-of-the-picture.md`.
const MAP_PER_PIXEL: u64 = 15;

/// The most bytes per pixel the estimate counts for the flash maps: rule sets that share a stage
/// share its map.
const MOST_MAPS_PER_PIXEL: u64 = 60;

/// The bytes per pixel an analysis of typical video holds more for each frame per second above 60.
const PER_PIXEL_AND_FRAME_PER_SECOND_ABOVE_60: u64 = 4;

/// The same in video that flashes over the whole frame. The count of a failure past the limit keeps
/// bits for each frame of the last second. The measurements are in
/// `docs/adr/0534-the-estimate-for-flashing-video-has-a-frame-rate-term-of-its-own.md`.
const PER_PIXEL_AND_FRAME_PER_SECOND_ABOVE_60_AT_MOST: u64 = 10;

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
/// whole frame.
pub fn needed_at_most(planned: &Planned<'_>) -> u64 {
    estimate(
        planned,
        &Figures {
            added: added_per_pixel_at_most,
            most: MOST_PER_PIXEL_AT_MOST,
            per_frame_per_second_above_60: PER_PIXEL_AND_FRAME_PER_SECOND_ABOVE_60_AT_MOST,
        },
    )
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
        .saturating_add(
            planned
                .frames_per_second
                .unwrap_or(0)
                .saturating_sub(60)
                .saturating_mul(figures.per_frame_per_second_above_60),
        );
    (u64::from(planned.width) * u64::from(planned.height))
        .saturating_mul(per_pixel)
        .saturating_add(FIXED)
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
    let has = match allowed {
        Allowed::Stated(bytes) => {
            format!("{} allows {}", names.memory_limit(), gigabytes_down(bytes))
        }
        Allowed::Available(bytes) => format!("{} are available", gigabytes_down(bytes)),
    };
    let fewer = names.fewer_rule_sets();
    let needed = needed(planned);
    let at_most = needed_at_most(planned);
    if needed > allowed.bytes() {
        let remedy = match allowed {
            Allowed::Stated(_) => format!(
                "Allow more{}, such as {}, or {fewer}",
                names
                    .memory
                    .map_or_else(String::new, |name| format!(" with {name}")),
                // The higher estimate, so that the next run does not ask for more again.
                names.memory_limit_of(&enough(at_most))
            ),
            Allowed::Available(_) => format!(
                "Check the file on a machine with more memory, close other programs, or {fewer}"
            ),
        };
        return Fit::Short(format!(
            "the analysis of pictures of {width} by {height} pixels needs about {} of memory \
             under the selected rule sets, and {has}. {remedy}",
            gigabytes_up(needed)
        ));
    }
    if at_most > allowed.bytes() {
        let remedy = match allowed {
            Allowed::Stated(_) => format!(
                "raise the memory limit{}, such as {}",
                names
                    .memory
                    .map_or_else(String::new, |name| format!(" and {name} with it")),
                names.memory_limit_of(&enough(at_most))
            ),
            Allowed::Available(_) => "close other programs".to_owned(),
        };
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

    use super::{Allowed, Fit, Planned, decoder_pictures, may_hold};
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
        // 160 MB, and 50 shared and 100 for WCAG on each of 2,073,600 pixels.
        assert_eq!(
            needed(1920, 1080, Some(30), &only("wcag-2-3-1"), false),
            471_040_000
        );
        // 50 + 255 + 280 + 315 + 100 + 15 + 305 = 1,320 bytes per pixel, held to 1,095.
        assert_eq!(
            needed(1920, 1080, Some(60), &offered_rule_sets(), false),
            2_430_592_000
        );
        assert_eq!(
            needed(8000, 8000, None, &offered_rule_sets(), false),
            70_240_000_000
        );
    }

    #[test]
    fn each_rule_set_alone_adds_its_own_figure() {
        // 160 MB, and 50 shared and the rule set's figure on each of 2,073,600 pixels.
        for (id, bytes) in [
            ("itu-r-bt1702", 792_448_000),
            ("ofcom", 844_288_000),
            ("wcag-2-3-1", 471_040_000),
            ("iso-9241-391", 916_864_000),
            ("trace", 294_784_000),
            ("nhk-jba", 896_128_000),
        ] {
            assert_eq!(
                needed(1920, 1080, Some(30), &only(id), false),
                bytes,
                "{id}"
            );
        }
        // 50 + 100 + 15 = 165 bytes per pixel, under the 1,095 that all six are held to.
        let wcag_and_trace = [only("wcag-2-3-1"), only("trace")].concat();
        assert_eq!(
            needed(1920, 1080, Some(30), &wcag_and_trace, false),
            502_144_000
        );
    }

    #[test]
    fn each_frame_per_second_above_60_adds_4_bytes_per_pixel_and_10_in_flashing_video() {
        // 1,095 + 4 * 1 and 1,095 + 4 * 60 bytes on each of 2,073,600 pixels, and 160 MB.
        assert_eq!(
            needed(1920, 1080, Some(61), &offered_rule_sets(), false),
            2_438_886_400
        );
        assert_eq!(
            needed(1920, 1080, Some(120), &offered_rule_sets(), false),
            2_928_256_000
        );
        // 1,605 + 10 * 1 and 1,605 + 10 * 60 bytes.
        assert_eq!(
            needed_at_most(1920, 1080, Some(61), &offered_rule_sets(), false),
            3_508_864_000
        );
        assert_eq!(
            needed_at_most(1920, 1080, Some(120), &offered_rule_sets(), false),
            4_732_288_000
        );
    }

    #[test]
    fn the_flash_maps_add_15_bytes_per_pixel_for_each_rule_set_up_to_60() {
        // 471,040,000 and 750,976,000 bytes without a map, and 15 on each of 2,073,600 pixels.
        let wcag = only("wcag-2-3-1");
        assert_eq!(needed(1920, 1080, Some(30), &wcag, true), 502_144_000);
        assert_eq!(
            needed_at_most(1920, 1080, Some(30), &wcag, true),
            782_080_000
        );
        // 2,430,592,000 bytes without maps, and 60 on each pixel.
        assert_eq!(
            needed(1920, 1080, Some(60), &offered_rule_sets(), true),
            2_555_008_000
        );
    }

    /// The highest peak of each rule set:
    /// `docs/adr/0575-each-rule-set-alone-stays-below-the-second-estimate-at-240-frames-per-second.md`.
    #[test]
    fn the_second_estimate_covers_the_peaks_measured_at_240_frames_per_second() {
        const MEBIBYTE: u64 = 1_048_576;
        for (id, peak) in [
            ("itu-r-bt1702", 1662),
            ("ofcom", 1724),
            ("wcag-2-3-1", 1099),
            ("iso-9241-391", 1531),
            ("trace", 764),
            ("nhk-jba", 1757),
        ] {
            let at_most = needed_at_most(1920, 1080, Some(240), &only(id), true);
            assert!(
                at_most >= peak * MEBIBYTE,
                "{id}: {at_most} under {peak} MiB"
            );
        }
        // All six were measured at 1280 by 720.
        let at_most = needed_at_most(1280, 720, Some(240), &offered_rule_sets(), true);
        assert!(at_most >= 2273 * MEBIBYTE, "{at_most}");
    }

    #[test]
    fn the_estimate_for_video_that_flashes_over_the_whole_frame_has_its_own_figures() {
        // 160 MB, and 50 shared and the rule set's figure on each of 2,073,600 pixels.
        for (id, bytes) in [
            ("itu-r-bt1702", 1_134_592_000),
            ("ofcom", 1_248_640_000),
            ("wcag-2-3-1", 750_976_000),
            ("iso-9241-391", 1_207_168_000),
            ("trace", 522_880_000),
            ("nhk-jba", 1_227_904_000),
        ] {
            assert_eq!(
                needed_at_most(1920, 1080, Some(30), &only(id), false),
                bytes,
                "{id}"
            );
        }
        // 50 + 235 + 125 = 410 bytes per pixel.
        let wcag_and_trace = [only("wcag-2-3-1"), only("trace")].concat();
        assert_eq!(
            needed_at_most(1920, 1080, Some(30), &wcag_and_trace, false),
            1_010_176_000
        );
        // All six are held to 1,605 bytes per pixel.
        assert_eq!(
            needed_at_most(1920, 1080, Some(60), &offered_rule_sets(), false),
            3_488_128_000
        );
        assert_eq!(
            needed_at_most(3840, 2160, Some(60), &offered_rule_sets(), false),
            13_472_512_000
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
        let wcag_and_trace = [only("wcag-2-3-1"), only("trace")].concat();
        for (rule_sets, typical, at_most) in [
            (only("itu-r-bt1702"), 50 + 255, 50 + 420),
            (only("wcag-2-3-1"), 50 + 2 * 100, 50 + 2 * 235),
            (only("trace"), 50 + 3 * 15, 50 + 3 * 125),
            (
                wcag_and_trace,
                50 + 2 * 100 + 3 * 15,
                50 + 2 * 235 + 3 * 125,
            ),
            // The other fields come on top of what all six are held to.
            (
                offered_rule_sets(),
                1095 + 100 + 2 * 15,
                1605 + 235 + 2 * 125,
            ),
        ] {
            assert_per_pixel(&seen(&rule_sets, on_a_stated_screen()), typical, at_most);
        }
    }

    #[test]
    fn a_range_of_distances_counts_every_field_from_both_ends() {
        // WCAG measures two fields from each end and the Trace proposal three.
        for (rule_sets, typical, at_most) in [
            (only("itu-r-bt1702"), 50 + 255, 50 + 420),
            (only("wcag-2-3-1"), 50 + 4 * 100, 50 + 4 * 235),
            (only("trace"), 50 + 6 * 15, 50 + 6 * 125),
            (
                offered_rule_sets(),
                1095 + 3 * 100 + 5 * 15,
                1605 + 3 * 235 + 5 * 125,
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
            1095 + 100 + 2 * 15 + 60,
            1605 + 235 + 2 * 125 + 60,
        );
    }

    #[test]
    fn a_size_shown_at_needs_what_the_default_viewing_condition_needs() {
        let shown_at = ViewingCondition::shown_at(640, 360).expect("a size");

        assert_per_pixel(&seen(&offered_rule_sets(), shown_at), 1095, 1605);
    }

    #[test]
    fn the_warning_and_the_refusal_count_the_fields_of_a_stated_screen() {
        // WCAG alone at 1920 by 1080 needs 678,400,000 bytes on a stated screen, and up to
        // 1,238,272,000.
        let rule_sets = only("wcag-2-3-1");
        let planned = seen(&rule_sets, on_a_stated_screen());
        let at = |bytes| super::fit(&planned, Allowed::Available(bytes), OPTIONS);

        assert!(matches!(at(678_399_999), Fit::Short(_)));
        assert!(matches!(at(678_400_000), Fit::Perhaps(_)));
        assert!(matches!(at(1_238_271_999), Fit::Perhaps(_)));
        assert_eq!(at(1_238_272_000), Fit::Enough);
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
        // WCAG alone at 1920 by 1080 needs 471,040,000 bytes, and up to 750,976,000.
        let rule_sets = only("wcag-2-3-1");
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

        assert!(matches!(at(471_039_999), Fit::Short(_)));
        assert!(matches!(at(471_040_000), Fit::Perhaps(_)));
        assert!(matches!(at(750_975_999), Fit::Perhaps(_)));
        assert_eq!(at(750_976_000), Fit::Enough);
    }

    #[test]
    fn the_refusal_names_the_size_the_need_and_what_is_there() {
        let rule_sets = only("wcag-2-3-1");

        assert_eq!(
            fit(
                1920,
                1080,
                None,
                &rule_sets,
                false,
                Allowed::Stated(471_039_999),
                OPTIONS
            ),
            Fit::Short(
                "the analysis of pictures of 1920 by 1080 pixels needs about 0.5 GB of memory \
                 under the selected rule sets, and --memory allows 0.4 GB. Allow more with \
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
                "the analysis of pictures of 1920 by 1080 pixels needs about 0.5 GB of memory \
                 under the selected rule sets, and 0.1 GB are available. Check the file on a \
                 machine with more memory, close other programs, or select fewer rule sets with \
                 --rule-set"
                    .to_owned()
            )
        );
    }

    #[test]
    fn a_library_caller_reads_no_option_of_the_command() {
        let rule_sets = only("wcag-2-3-1");
        let names = SettingNames::default();
        let fit = |allowed| fit(1920, 1080, None, &rule_sets, false, allowed, names);

        assert_eq!(
            fit(Allowed::Stated(471_039_999)),
            Fit::Short(
                "the analysis of pictures of 1920 by 1080 pixels needs about 0.5 GB of memory \
                 under the selected rule sets, and the memory limit allows 0.4 GB. Allow more, \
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
        let rule_sets = only("wcag-2-3-1");

        assert_eq!(
            fit(
                1920,
                1080,
                None,
                &rule_sets,
                false,
                Allowed::Stated(500_000_000),
                OPTIONS
            ),
            Fit::Perhaps(
                "the analysis of pictures of 1920 by 1080 pixels needs about 0.5 GB of memory \
                 under the selected rule sets, about 0.8 GB if the video flashes over much of the \
                 frame, and --memory allows 0.5 GB. The analysis starts; if memory runs short, \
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
                "the analysis of pictures of 1920 by 1080 pixels needs about 0.5 GB of memory \
                 under the selected rule sets, about 0.8 GB if the video flashes over much of the \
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
