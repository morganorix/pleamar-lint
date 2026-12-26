//! The real cores of the machine. A core that runs two threads counts as two for the system.

use crate::core::parallel::use_real_cores;
use std::collections::BTreeSet;
use std::fs;

/// The real cores this program may use; none when the system does not tell (only Linux does).
fn real_cores() -> Option<usize> {
    let status = fs::read_to_string("/proc/self/status").ok()?;
    let allowed = status.lines().find_map(|line| line.strip_prefix("Cpus_allowed_list:"))?;
    count(allowed, |thread| {
        fs::read_to_string(format!("/sys/devices/system/cpu/cpu{thread}/topology/thread_siblings_list")).ok()
    })
}

/// Makes the work done in parallel leave one real core to the rest of the machine.
pub(crate) fn spare_a_core() {
    if let Some(count) = real_cores() {
        use_real_cores(count);
    }
}

/// The cores behind the threads of `allowed` (`0-3,8`): `siblings` gives the threads of the same core, and
/// nothing for a thread that is off, which the system may still list.
fn count(allowed: &str, siblings: impl Fn(usize) -> Option<String>) -> Option<usize> {
    let mut cores = BTreeSet::new();
    for range in allowed.trim().split(',') {
        let (first, last) = range.split_once('-').unwrap_or((range, range));
        for thread in first.parse().ok()?..=last.parse().ok()? {
            cores.extend(siblings(thread));
        }
    }
    Some(cores.len()).filter(|&found| found > 0)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Four cores of two threads: 0 and 4 are the same one.
    fn four_cores(thread: usize) -> Option<String> {
        (thread < 8).then(|| format!("{},{}\n", thread % 4, thread % 4 + 4))
    }

    #[test]
    fn two_threads_of_a_core_count_once() {
        let counts = ["\t0-7\n", "0-3", "0,4", "0-1,4-6", "3"].map(|allowed| count(allowed, four_cores));
        assert_eq!(counts, [4, 4, 1, 3, 1].map(Some));
    }

    #[test]
    fn what_the_system_does_not_tell_is_not_guessed() {
        assert_eq!(["", "x", "0-", "8-9"].map(|allowed| count(allowed, four_cores)), [None; 4]);
    }

    #[test]
    fn a_thread_that_is_off_is_not_counted() {
        assert_eq!(count("0-15", four_cores), Some(4));
    }
}
