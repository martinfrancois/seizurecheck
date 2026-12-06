//! The memory limit that the complete check gives the flash and pattern tests of the core, taken
//! from the processors and the free memory of the machine. See
//! `docs/adr/0305-the-complete-check-takes-the-test-memory-limit-from-the-machine.md`.

use std::env::VarError;
use std::fs;
use std::num::NonZeroUsize;
use std::path::{Path, PathBuf};
use std::thread;

/// The tests' own limit and the name of the variable that sets another. The rest of the module
/// is the tests' business.
#[allow(
    dead_code,
    reason = "the flash and pattern tests use the functions, this task the constants"
)]
#[path = "../../crates/seizurecheck-core/tests/memory_limit/mod.rs"]
mod memory_limit;

pub use memory_limit::VARIABLE;

/// Megabytes of 1,000,000 bytes, the unit of [`VARIABLE`].
const MEGABYTE: u64 = 1_000_000;

/// The limit per processor: one analysis of a Trace broadcast video at 1920 by 1080, 896 MB by
/// the estimate of the flash tests, so that each processor can run one on a thread of its own.
const MEGABYTES_PER_PROCESSOR: u64 = 900;

/// The share of the free memory the limit may take. Under a limit of 3,600 MB or more the test
/// programs held up to 91% of it at their peak, and a second check that starts at the same
/// moment on the same processors reads the same free memory, so the other half stays free.
const SHARE_OF_FREE_MEMORY: u64 = 2;

/// The largest limit. On 24 processors 9,000 MB was no faster than 7,200 MB and held 0.9 GB
/// more: `docs/adr/0187-the-memory-limit-of-the-test-analyses-can-be-raised-from-the-environment.md`.
const MOST_MEGABYTES: u64 = 7_200;

/// What the limit is worked out from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Machine {
    /// The processors this process may run on.
    pub processors: u64,
    /// The processors of the machine.
    pub all_processors: u64,
    /// The megabytes this process can still get: what the kernel reports as available, or what
    /// is left of a limit on one of its control groups when that is less.
    pub free: u64,
}

/// The limit in megabytes on a machine, or the tests' own limit when the machine's memory is
/// not known. Never above [`MOST_MEGABYTES`], and never below the tests' own limit, which a
/// machine without this task gets too.
///
/// The limit takes of the free memory what the process has of the machine's processors. Checks
/// that run on processors of their own then plan together with no more than is free, however
/// many start at the same moment, as long as none of them is held up by the tests' own limit.
pub fn megabytes(machine: Option<Machine>) -> u64 {
    let default = memory_limit::DEFAULT_BYTES / MEGABYTE;
    let Some(machine) = machine else {
        return default;
    };
    let all_processors = machine.all_processors.max(machine.processors).max(1);
    let share_by_processors = machine.free.saturating_mul(machine.processors) / all_processors;
    machine
        .processors
        .saturating_mul(MEGABYTES_PER_PROCESSOR)
        .min(machine.free / SHARE_OF_FREE_MEMORY)
        .min(share_by_processors)
        .min(MOST_MEGABYTES)
        .max(default)
}

/// The least the tests are counted with beside other work: under a limit of 1.8 GB the pattern
/// program held 2,803 MB at its peak, because an analysis larger than the limit runs alone. See
/// `docs/adr/0305-the-complete-check-takes-the-test-memory-limit-from-the-machine.md`.
const LEAST_PEAK_OF_THE_TESTS: u64 = 3_000;

/// Whether work that holds up to `beside` megabytes fits next to the tests under `tests`, the
/// value of [`VARIABLE`] as `env::var` reads it: the memory the process can still get holds
/// both. The tests count with their limit, or with [`LEAST_PEAK_OF_THE_TESTS`] under a smaller
/// one; an unset limit is the tests' own. Unknown memory and a value the tests refuse leave no
/// room. Unlike [`megabytes`], this plans with all that is free, not half: a check that starts
/// at the same moment may find the same memory free. See
/// `docs/adr/0316-the-real-footage-runs-beside-the-tests-of-the-complete-check.md`.
#[must_use]
pub fn room_beside(
    machine: Option<Machine>,
    tests: &Result<String, VarError>,
    beside: u64,
) -> bool {
    match (machine, counted_for_the_tests(tests)) {
        (Some(machine), Some(tests)) => machine.free >= tests.saturating_add(beside),
        _ => false,
    }
}

/// The megabytes [`room_beside`] counts for the tests under `tests`, or `None` for a value the
/// tests refuse.
fn counted_for_the_tests(tests: &Result<String, VarError>) -> Option<u64> {
    let bytes = match tests {
        Err(VarError::NotPresent) => Some(memory_limit::DEFAULT_BYTES),
        Err(VarError::NotUnicode(_)) => None,
        Ok(value) => memory_limit::bytes_of(value),
    }?;
    Some((bytes / MEGABYTE).max(LEAST_PEAK_OF_THE_TESTS))
}

/// [`room_beside`] on this machine, and the sentence that says what it compared.
pub fn room_on_this_machine(tests: &Result<String, VarError>, beside: u64) -> (bool, String) {
    let machine = this_machine();
    let free = machine.map_or_else(
        || "the memory of this machine is not known".to_owned(),
        |machine| format!("{} MB free", machine.free),
    );
    let value = match tests {
        Ok(value) => format!("{value:?}"),
        Err(VarError::NotPresent) => "unset".to_owned(),
        Err(VarError::NotUnicode(_)) => "not text".to_owned(),
    };
    let counted = counted_for_the_tests(tests).map_or_else(
        || "a limit the tests refuse".to_owned(),
        |megabytes| format!("{megabytes} MB for the tests"),
    );
    (
        room_beside(machine, tests, beside),
        format!("{free}, {VARIABLE} {value}: {counted} and {beside} MB beside"),
    )
}

/// The megabytes `/proc/meminfo` states as `MemAvailable`, in units of 1,024 bytes.
fn available_megabytes(meminfo: &str) -> Option<u64> {
    let kibibytes: u64 = meminfo
        .lines()
        .find_map(|line| line.strip_prefix("MemAvailable:"))?
        .trim()
        .strip_suffix("kB")?
        .trim()
        .parse()
        .ok()?;
    Some(kibibytes.checked_mul(1_024)? / MEGABYTE)
}

/// The megabytes a control group may still take: its limit less what it holds, both in bytes
/// as the kernel writes them. `None` for a group without a limit.
fn left_in_group(limit: &str, held: &str) -> Option<u64> {
    let limit: u64 = limit.trim().parse().ok()?;
    let held: u64 = held.trim().parse().ok()?;
    Some(limit.saturating_sub(held) / MEGABYTE)
}

/// The files with a group's memory limit and with what it holds, in version 2 of the control
/// groups and in version 1.
const GROUP_FILES: [(&str, &str); 2] = [
    ("memory.max", "memory.current"),
    ("memory.limit_in_bytes", "memory.usage_in_bytes"),
];

/// The memory groups a process belongs to, from the text of `/proc/self/cgroup`: the version
/// of the control groups and the group's path. A line is `0::<group>` in version 2 and
/// `<number>:<controllers>:<group>` in version 1.
fn memory_groups(cgroup: &str) -> impl Iterator<Item = (&'static str, &Path)> {
    cgroup.lines().filter_map(|line| {
        let mut fields = line.splitn(3, ':').skip(1);
        let (controllers, group) = (fields.next()?, fields.next()?);
        if controllers.is_empty() {
            Some(("cgroup2", Path::new(group)))
        } else if controllers
            .split(',')
            .any(|controller| controller == "memory")
        {
            Some(("cgroup", Path::new(group)))
        } else {
            None
        }
    })
}

/// A path as `/proc/self/mountinfo` writes it, where a space, a tab, a line end and a backslash
/// stand as a backslash and the three octal digits of the byte.
fn path_in_mountinfo(field: &str) -> PathBuf {
    let mut bytes = Vec::with_capacity(field.len());
    let mut rest = field.as_bytes();
    while let Some((&byte, after)) = rest.split_first() {
        let escaped = (byte == b'\\')
            .then(|| after.get(..3))
            .flatten()
            .and_then(|digits| std::str::from_utf8(digits).ok())
            .and_then(|digits| u8::from_str_radix(digits, 8).ok());
        if let Some(escaped) = escaped {
            bytes.push(escaped);
            rest = &after[3..];
        } else {
            bytes.push(byte);
            rest = after;
        }
    }
    PathBuf::from(String::from_utf8_lossy(&bytes).into_owned())
}

/// The mounted trees of control groups that carry memory limits, from the text of
/// `/proc/self/mountinfo`: the version, the group at the top of the tree and the directory it
/// is mounted at. A line is `<id> <parent> <device> <top> <directory> <options>... - <type>
/// <source> <options of the type>`, and a tree of version 1 names its controllers in the last
/// field.
fn mounted_groups(mountinfo: &str) -> impl Iterator<Item = (&str, PathBuf, PathBuf)> {
    mountinfo.lines().filter_map(|line| {
        let (mount, kind) = line.split_once(" - ")?;
        let mut mount = mount.split(' ').skip(3);
        let (top, directory) = (mount.next()?, mount.next()?);
        let mut kind = kind.split(' ');
        let (version, controllers) = (kind.next()?, kind.nth(1)?);
        let carries_memory = version == "cgroup2"
            || (version == "cgroup" && controllers.split(',').any(|option| option == "memory"));
        carries_memory.then(|| {
            (
                version,
                path_in_mountinfo(top),
                path_in_mountinfo(directory),
            )
        })
    })
}

/// The directories of the control groups whose memory limits bind this process and which it
/// can see: its own group and every group above it, in each mounted tree that holds the group.
fn group_directories(cgroup: &str, mountinfo: &str) -> Vec<PathBuf> {
    let mut directories = Vec::new();
    for (version, group) in memory_groups(cgroup) {
        for (mounted, top, directory) in mounted_groups(mountinfo) {
            let Ok(below_the_top) = group.strip_prefix(&top) else {
                continue;
            };
            if mounted != version {
                continue;
            }
            let own = directory.join(below_the_top);
            directories.extend(
                own.ancestors()
                    .take_while(|above| above.starts_with(&directory))
                    .map(Path::to_path_buf),
            );
        }
    }
    directories
}

/// The processors `/proc/cpuinfo` lists.
fn processors_in(cpuinfo: &str) -> u64 {
    let count = cpuinfo
        .lines()
        .filter(|line| line.starts_with("processor"))
        .count();
    u64::try_from(count).unwrap_or(u64::MAX)
}

/// This machine as far as its files tell. Only Linux has them. Elsewhere the tests keep their
/// own limit.
fn this_machine() -> Option<Machine> {
    let processors = thread::available_parallelism().map_or(1, NonZeroUsize::get);
    let processors = u64::try_from(processors).unwrap_or(u64::MAX);
    let meminfo = fs::read_to_string("/proc/meminfo").ok()?;
    let groups = fs::read_to_string("/proc/self/cgroup").unwrap_or_default();
    // Read as bytes: a mounted directory whose name is no text must not hide the others.
    let mounts = fs::read("/proc/self/mountinfo").unwrap_or_default();
    let left_in_groups = group_directories(&groups, &String::from_utf8_lossy(&mounts))
        .into_iter()
        .flat_map(|directory| {
            GROUP_FILES.map(|(limit, held)| (directory.join(limit), directory.join(held)))
        })
        .filter_map(|(limit, held)| {
            left_in_group(
                &fs::read_to_string(limit).ok()?,
                &fs::read_to_string(held).ok()?,
            )
        });
    Some(Machine {
        processors,
        all_processors: fs::read_to_string("/proc/cpuinfo")
            .map_or(processors, |cpuinfo| processors_in(&cpuinfo)),
        free: left_in_groups
            .chain([available_megabytes(&meminfo)?])
            .min()?,
    })
}

/// The limit for this machine and the sentence that says where it comes from.
pub fn of_this_machine() -> (u64, String) {
    let machine = this_machine();
    let basis = match machine {
        Some(machine) => format!(
            "{} of {} processors, {} MB free",
            machine.processors, machine.all_processors, machine.free
        ),
        None => "the memory of this machine is not known".to_owned(),
    };
    (megabytes(machine), basis)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A machine on which this process may use every processor.
    fn machine(processors: u64, free: u64) -> Machine {
        Machine {
            processors,
            all_processors: processors,
            free,
        }
    }

    /// The megabytes for a process that may use a part of the processors.
    fn megabytes_on(processors: u64, all_processors: u64, free: u64) -> u64 {
        megabytes(Some(Machine {
            processors,
            all_processors,
            free,
        }))
    }

    #[test]
    fn each_processor_gets_one_broadcast_analysis_when_memory_allows() {
        assert_eq!(megabytes(Some(machine(8, 20_000))), 7_200);
        assert_eq!(megabytes(Some(machine(4, 14_000))), 3_600);
    }

    #[test]
    fn the_limit_takes_at_most_half_of_the_free_memory() {
        assert_eq!(megabytes(Some(machine(24, 12_000))), 6_000);
        assert_eq!(megabytes(Some(machine(8, 14_400))), 7_200);
        assert_eq!(megabytes(Some(machine(8, 14_398))), 7_199);
    }

    #[test]
    fn the_limit_takes_of_the_free_memory_what_it_has_of_the_processors() {
        assert_eq!(megabytes_on(8, 24, 21_600), 7_200);
        assert_eq!(megabytes_on(8, 24, 18_000), 6_000);
        assert_eq!(megabytes_on(4, 24, 21_600), 3_600);
        assert_eq!(megabytes_on(4, 24, 12_000), 2_000);
        assert_eq!(
            megabytes_on(8, 4, 32_000),
            7_200,
            "fewer processors listed than usable"
        );
    }

    #[test]
    fn checks_on_processors_of_their_own_plan_with_no_more_than_is_free() {
        // From 10,800 MB free on, no check on four of 24 processors is held up by the floor.
        for free in [10_800, 12_000, 19_000, 21_600, 24_000, 32_000] {
            assert!(3 * megabytes_on(8, 24, free) <= free, "{free}");
            assert!(6 * megabytes_on(4, 24, free) <= free, "{free}");
            assert!(
                megabytes_on(8, 24, free) + 4 * megabytes_on(4, 24, free) <= free,
                "{free}"
            );
        }
    }

    #[test]
    fn more_processors_and_memory_than_were_ever_faster_do_not_raise_the_limit() {
        assert_eq!(megabytes(Some(machine(24, 20_000))), 7_200);
        assert_eq!(megabytes(Some(machine(9, 64_000))), 7_200);
    }

    #[test]
    fn the_limit_is_never_below_the_tests_own() {
        assert_eq!(megabytes(Some(machine(2, 7_000))), 1_800);
        assert_eq!(megabytes(Some(machine(1, 64_000))), 1_800);
        assert_eq!(megabytes(Some(machine(8, 2_000))), 1_800);
        assert_eq!(megabytes(Some(machine(8, 0))), 1_800);
        assert_eq!(
            megabytes_on(4, 24, 6_000),
            1_800,
            "above its share of what is free"
        );
        assert_eq!(
            megabytes_on(8, 24, 9_000) + 4 * megabytes_on(4, 24, 9_000),
            10_200,
            "together above what is free, because four of the five keep the tests' own limit"
        );
    }

    #[test]
    fn without_known_memory_the_tests_keep_their_own_limit() {
        assert_eq!(megabytes(None), 1_800);
    }

    #[test]
    fn work_runs_beside_the_tests_only_where_the_free_memory_holds_both() {
        let tests = Ok("7200".to_owned());
        assert!(room_beside(Some(machine(8, 13_200)), &tests, 6_000));
        assert!(!room_beside(Some(machine(8, 13_199)), &tests, 6_000));
        assert!(
            !room_beside(None, &tests, 6_000),
            "unknown memory holds nothing"
        );
        assert!(
            !room_beside(Some(machine(8, 0)), &Ok("1".to_owned()), u64::MAX),
            "a sum past the largest number holds no less"
        );
    }

    #[test]
    fn under_a_small_limit_the_tests_count_with_what_they_held_at_their_peak() {
        for tests in [
            Ok("1".to_owned()),
            Ok("1800".to_owned()),
            Err(VarError::NotPresent),
        ] {
            assert!(
                room_beside(Some(machine(8, 9_000)), &tests, 6_000),
                "{tests:?}"
            );
            assert!(
                !room_beside(Some(machine(8, 8_999)), &tests, 6_000),
                "{tests:?}"
            );
        }
    }

    #[test]
    fn a_limit_the_tests_refuse_runs_nothing_beside_them() {
        let largest = u64::MAX.to_string();
        for value in ["", "0", "-1", "7.2", " 7200", "seven", &largest] {
            let tests = Ok(value.to_owned());
            assert!(
                !room_beside(Some(machine(8, u64::MAX)), &tests, 6_000),
                "{tests:?}"
            );
        }
    }

    #[cfg(unix)]
    #[test]
    fn a_limit_that_is_no_text_runs_nothing_beside_the_tests() {
        use std::ffi::OsString;
        use std::os::unix::ffi::OsStringExt;

        let tests = Err(VarError::NotUnicode(OsString::from_vec(vec![0xff])));
        assert!(!room_beside(Some(machine(8, u64::MAX)), &tests, 6_000));
    }

    #[test]
    fn free_memory_is_read_from_the_available_line() {
        let meminfo = "MemTotal:       32173196 kB\nMemFree:          826000 kB\n\
                       MemAvailable:   22853120 kB\nBuffers:               0 kB\n";
        // 22,853,120 units of 1,024 bytes are 23,401,594,880 bytes.
        assert_eq!(available_megabytes(meminfo), Some(23_401));
    }

    #[test]
    fn a_file_without_the_available_line_gives_nothing() {
        assert_eq!(available_megabytes("MemTotal: 32173196 kB\n"), None);
        assert_eq!(available_megabytes(""), None);
    }

    #[test]
    fn an_available_line_that_is_no_number_of_kilobytes_gives_nothing() {
        assert_eq!(available_megabytes("MemAvailable: many kB\n"), None);
        assert_eq!(available_megabytes("MemAvailable: 22853120\n"), None);
        assert_eq!(
            available_megabytes("MemAvailable: 18446744073709551615 kB\n"),
            None
        );
    }

    #[test]
    fn a_control_group_leaves_its_limit_less_what_it_holds() {
        assert_eq!(left_in_group("4294967296\n", "1073741824\n"), Some(3_221));
        assert_eq!(left_in_group("1000000000\n", "2000000000\n"), Some(0));
        assert_eq!(left_in_group("max\n", "1073741824\n"), None, "no limit");
        assert_eq!(left_in_group("4294967296\n", ""), None);
        // Version 1 writes a limit nobody set as a number near the largest.
        assert_eq!(
            left_in_group("9223372036854771712\n", "0\n"),
            Some(9_223_372_036_854)
        );
    }

    /// A line of `/proc/self/mountinfo` for a tree of version 2 with `top` mounted at
    /// `/sys/fs/cgroup`.
    fn version_2(top: &str) -> String {
        format!(
            "43 40 0:32 {top} /sys/fs/cgroup rw,nosuid,relatime shared:12 - cgroup2 cgroup2 \
             rw,nsdelegate\n"
        )
    }

    fn paths<const N: usize>(directories: [&str; N]) -> Vec<PathBuf> {
        directories.map(PathBuf::from).to_vec()
    }

    #[test]
    fn the_groups_of_a_process_are_its_own_and_those_above_it() {
        assert_eq!(
            group_directories("0::/\n", &version_2("/")),
            paths(["/sys/fs/cgroup"]),
            "a container"
        );
        assert_eq!(
            group_directories("0::/ci/job\n", &version_2("/")),
            paths([
                "/sys/fs/cgroup/ci/job",
                "/sys/fs/cgroup/ci",
                "/sys/fs/cgroup"
            ]),
            "a group below the one that is mounted"
        );
    }

    #[test]
    fn a_group_is_looked_up_below_the_group_that_is_mounted() {
        assert_eq!(
            group_directories("0::/ci/job\n", &version_2("/ci")),
            paths(["/sys/fs/cgroup/job", "/sys/fs/cgroup"]),
            "the tree starts at /ci"
        );
        assert_eq!(
            group_directories("0::/other/job\n", &version_2("/ci")),
            paths([]),
            "the tree does not hold the group"
        );
    }

    #[test]
    fn a_tree_mounted_at_a_name_with_a_space_is_found() {
        let mounts = "43 40 0:32 /ci\\040jobs /run/ci\\040groups rw - cgroup2 cgroup2 rw\n";
        assert_eq!(
            group_directories("0::/ci jobs/job\n", mounts),
            paths(["/run/ci groups/job", "/run/ci groups"])
        );
        assert_eq!(
            path_in_mountinfo("/a\\011b\\134c\\04"),
            PathBuf::from("/a\tb\\c\\04"),
            "a tab, a backslash, and a backslash that starts no three digits"
        );
    }

    #[test]
    fn version_1_keeps_its_memory_groups_in_a_tree_of_their_own() {
        let mounts = "30 25 0:26 / /sys/fs/cgroup/cpu,cpuacct rw - cgroup cgroup rw,cpu,cpuacct\n\
                      31 25 0:27 / /sys/fs/cgroup/memory rw,nosuid - cgroup cgroup rw,memory\n\
                      25 20 0:22 / /sys/fs/cgroup ro - tmpfs tmpfs ro,mode=755\n";
        assert_eq!(
            group_directories("11:memory:/docker/abc\n4:cpu,cpuacct:/docker/abc\n", mounts),
            paths([
                "/sys/fs/cgroup/memory/docker/abc",
                "/sys/fs/cgroup/memory/docker",
                "/sys/fs/cgroup/memory"
            ])
        );
        assert_eq!(
            group_directories("0::/docker/abc\n", mounts),
            paths([]),
            "a group of version 2 is in no tree of version 1"
        );
    }

    #[test]
    fn lines_that_name_no_group_or_no_tree_give_nothing() {
        assert_eq!(
            group_directories("not a line\n", &version_2("/")),
            paths([])
        );
        assert_eq!(group_directories("0::/\n", "not a line\n"), paths([]));
        assert_eq!(group_directories("0::/\n", ""), paths([]));
    }

    #[test]
    fn the_processors_of_the_machine_are_counted_from_their_lines() {
        let cpuinfo = "processor\t: 0\nmodel name\t: A\n\nprocessor\t: 1\nmodel name\t: A\n";
        assert_eq!(processors_in(cpuinfo), 2);
        assert_eq!(processors_in(""), 0);
    }

    #[test]
    #[cfg(target_os = "linux")]
    fn this_machine_states_its_processors() {
        let machine = this_machine().expect("Linux states its memory");
        assert!(
            machine.processors >= 1 && machine.all_processors >= machine.processors,
            "{machine:?}"
        );
    }
}
