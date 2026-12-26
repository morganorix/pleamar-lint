//! The same work on many items, on several cores. The whole program shares one limit: it leaves the
//! threads of one core to the rest of the machine, even when a work done in parallel does another one in parallel.
//! A thread that waits for the end of such an inner work keeps its place: at worst, fewer run at once.

use std::cmp::Reverse;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Condvar, LazyLock, Mutex, MutexGuard, OnceLock, PoisonError};
use std::thread::Scope;

/// The real cores, once told by [`use_real_cores`].
static REAL_CORES: OnceLock<usize> = OnceLock::new();

/// How many threads work at once, the first one included: decided at the first work.
static LIMIT: LazyLock<usize> = LazyLock::new(|| {
    // What the system counts: two for a core that runs two threads, fewer under `taskset`.
    let available = std::thread::available_parallelism().map_or(1, usize::from);
    threads_for(REAL_CORES.get().copied().unwrap_or(available), available)
});

/// How many threads may still be added to the first one.
static SPARE: LazyLock<Mutex<usize>> = LazyLock::new(|| Mutex::new(*LIMIT - 1));

/// Told when a thread comes back, or when a work has no item left to share.
static CHANGED: Condvar = Condvar::new();

/// Tells how many real cores there are (one at least), before the first work. Without it, those the system counts.
pub fn use_real_cores(count: usize) {
    // Told again by a second run of the same program: the first answer stays.
    let _ = REAL_CORES.set(count);
}

/// The threads that work at once: all those of the machine but as many as one real core runs, so
/// 6 of 8 on 4 cores of two threads. Up to two threads, both work: one alone would do nothing in parallel.
fn threads_for(real_cores: usize, available: usize) -> usize {
    match available {
        0..=2 => available,
        more => (more - more.div_ceil(real_cores)).clamp(2, more),
    }
}

/// One added thread, given back at its end, even by a panic.
struct Helper;

impl Helper {
    fn hire() -> Option<Self> {
        let mut spare = locked(&SPARE);
        *spare = spare.checked_sub(1)?;
        Some(Self)
    }
}

impl Drop for Helper {
    fn drop(&mut self) {
        *locked(&SPARE) += 1;
        wake_all();
    }
}

/// What a mutex holds. A panic elsewhere leaves it whole: nothing here stops halfway through a change.
fn locked<Held>(mutex: &Mutex<Held>) -> MutexGuard<'_, Held> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Wakes the threads that wait for a place. Under the lock: each one either sees what changed, or already sleeps.
fn wake_all() {
    let _spare = locked(&SPARE);
    CHANGED.notify_all();
}

/// Leaves the other items when one panics: nobody will read what they give, and the thread that waits for a place
/// would wait for the one its own work keeps.
struct Abandon<'work> {
    next: &'work AtomicUsize,
    count: usize,
}

impl Drop for Abandon<'_> {
    fn drop(&mut self) {
        self.next.store(self.count, Ordering::Relaxed);
        wake_all();
    }
}

/// The items left and what the work gave for the others.
struct Work<'items, Item, Output, Run> {
    items: &'items [Item],
    next: AtomicUsize,
    /// A thread sleeps until another work gives a place back.
    awaiting: AtomicBool,
    done: Mutex<Vec<(usize, Output)>>,
    run: Run,
}

impl<Item: Sync, Output: Send, Run: Fn(&Item) -> Output + Sync> Work<'_, Item, Output, Run> {
    /// Takes the items left one by one, with one more thread as soon as there is a place for it.
    fn advance<'scope>(&'scope self, scope: &'scope Scope<'scope, '_>) {
        loop {
            let position = self.next.fetch_add(1, Ordering::Relaxed);
            let Some(item) = self.items.get(position) else { return };
            if position + 1 < self.items.len() {
                self.share(scope);
            } else {
                wake_all();
            }
            let abandon = Abandon { next: &self.next, count: self.items.len() };
            let output = (self.run)(item);
            std::mem::forget(abandon);
            locked(&self.done).push((position, output));
        }
    }

    /// Adds a thread now, or leaves one asleep until a place comes back: an item may last longer than the other works.
    fn share<'scope>(&'scope self, scope: &'scope Scope<'scope, '_>) {
        if let Some(helper) = Helper::hire() {
            scope.spawn(move || {
                let _helper = helper;
                self.advance(scope);
            });
        } else if *LIMIT > 1 && !self.awaiting.swap(true, Ordering::Relaxed) {
            scope.spawn(move || {
                let helper = self.wait();
                self.awaiting.store(false, Ordering::Relaxed);
                if helper.is_some() {
                    self.advance(scope);
                }
            });
        }
    }

    /// The first place given back, unless no item is left before that.
    fn wait(&self) -> Option<Helper> {
        let mut spare = locked(&SPARE);
        while self.next.load(Ordering::Relaxed) < self.items.len() {
            if let Some(left) = spare.checked_sub(1) {
                *spare = left;
                return Some(Helper);
            }
            spare = CHANGED.wait(spare).unwrap_or_else(PoisonError::into_inner);
        }
        None
    }
}

/// What `run` gives for each of `items`, in their order.
pub fn map_all<Item: Sync, Output: Send>(items: &[Item], run: impl Fn(&Item) -> Output + Sync) -> Vec<Output> {
    let work = Work {
        items,
        next: AtomicUsize::new(0),
        awaiting: AtomicBool::new(false),
        done: Mutex::new(Vec::with_capacity(items.len())),
        run,
    };
    std::thread::scope(|scope| work.advance(scope));
    let mut done = work.done.into_inner().unwrap_or_else(PoisonError::into_inner);
    done.sort_unstable_by_key(|&(position, _)| position);
    done.into_iter().map(|(_, output)| output).collect()
}

/// `items` with their places, that of the greatest `weight` first.
fn longest_first<Item, Weight: Ord>(items: &[Item], weight: impl Fn(&Item) -> Weight) -> Vec<(usize, &Item)> {
    let mut placed: Vec<(usize, &Item)> = items.iter().enumerate().collect();
    placed.sort_by_key(|(_, item)| Reverse(weight(item)));
    placed
}

/// What [`map_all`] gives, begun with the item of the greatest `weight`: begun last, a long one would run alone while the other
/// cores wait.
pub fn map_longest_first<Item: Sync, Output: Send, Weight: Ord>(
    items: &[Item],
    weight: impl Fn(&Item) -> Weight,
    run: impl Fn(&Item) -> Output + Sync,
) -> Vec<Output> {
    let mut done = map_all(&longest_first(items, weight), |&(place, item)| (place, run(item)));
    done.sort_unstable_by_key(|&(place, _)| place);
    done.into_iter().map(|(_, output)| output).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_longest_begins_and_the_outputs_keep_the_order_of_the_items() {
        let items = [1, 3, 2, 3];
        assert_eq!(longest_first(&items, |&item| item), [(1, &3), (3, &3), (2, &2), (0, &1)]);
        assert_eq!(map_longest_first(&items, |&item| item, |item| item * 10), [10, 30, 20, 30]);
    }

    #[test]
    fn outputs_come_in_the_order_of_the_items() {
        let items: Vec<usize> = (0..1000).collect();
        assert_eq!(map_all(&items, |item| item * 2), items.iter().map(|item| item * 2).collect::<Vec<_>>());
        assert_eq!(map_all(&[7], |item| item + 1), [8]);
        assert_eq!(map_all(&[], |item: &usize| *item), [] as [usize; 0]);
    }

    #[test]
    fn the_limit_follows_the_cores_and_the_threads() {
        // (real cores, threads of the machine, threads that work)
        let machines = [
            (1, 1, 1),
            (1, 2, 2),
            (2, 2, 2),
            (2, 4, 2),
            (4, 4, 3),
            (4, 8, 6),
            (6, 12, 10),
            (8, 8, 7),
            (8, 16, 14),
            // Eight cores of two threads and eight of one.
            (16, 24, 22),
            // Fewer threads allowed than there are cores: a container.
            (8, 2, 2),
            (8, 4, 3),
        ];
        for (real_cores, available, working) in machines {
            let found = threads_for(real_cores, available);
            assert_eq!(found, working, "{real_cores} cores, {available} threads");
        }
    }

    #[test]
    fn works_within_works_share_the_limit() {
        let (running, seen) = (Mutex::new(0), Mutex::new(Vec::new()));
        let items = [(); 16];
        map_all(&items, |()| {
            map_all(&items, |()| {
                let now = {
                    let mut running = locked(&running);
                    *running += 1;
                    *running
                };
                locked(&seen).push(now);
                std::thread::sleep(std::time::Duration::from_millis(1));
                *locked(&running) -= 1;
            });
        });
        let seen = locked(&seen);
        assert_eq!(seen.len(), items.len() * items.len());
        assert!(seen.iter().all(|&count| count <= *LIMIT), "too many works at once: {seen:?}");
    }

    #[test]
    fn a_place_given_back_joins_a_work_that_has_begun() {
        // Every place is taken when the work begins, and its first item ends only once another one has begun.
        let taken: Vec<Helper> = std::iter::from_fn(Helper::hire).collect();
        if taken.is_empty() {
            return;
        }
        let taken = Mutex::new(taken);
        let begun = AtomicUsize::new(0);
        let joined = map_all(&[(); 2], |()| {
            begun.fetch_add(1, Ordering::Relaxed);
            locked(&taken).clear();
            let start = std::time::Instant::now();
            while begun.load(Ordering::Relaxed) < 2 && start.elapsed() < std::time::Duration::from_millis(10_000) {
                std::thread::sleep(std::time::Duration::from_millis(1));
            }
            begun.load(Ordering::Relaxed)
        });
        assert_eq!(joined, [2, 2]);
    }

    #[test]
    fn a_panic_within_a_work_leaves_no_thread_waiting() {
        let items = [(); 32];
        let stopped = std::panic::catch_unwind(|| map_all(&items, |()| map_all(&items, |()| panic!("inner"))));
        assert!(stopped.is_err());
    }

    #[test]
    fn a_panic_reaches_the_caller_and_gives_its_threads_back() {
        for _ in 0..2 * *LIMIT {
            let stopped = std::panic::catch_unwind(|| map_all(&[1, 2, 3], |item| assert_ne!(*item, 2)));
            assert!(stopped.is_err());
        }
        // The other tests take threads from the same limit: theirs come back too, a little later.
        let all_back = || *locked(&SPARE) == *LIMIT - 1;
        let start = std::time::Instant::now();
        while !all_back() && start.elapsed() < std::time::Duration::from_millis(10_000) {
            std::thread::sleep(std::time::Duration::from_millis(1));
        }
        assert!(all_back(), "threads not given back");
    }
}
