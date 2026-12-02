//! Desktop-published ordinary catalogue snapshots. No source I/O on the read path.

use std::{
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};

const MAX_AGE: Duration = Duration::from_secs(60);

#[derive(Default)]
pub(crate) struct Fence {
    state: Mutex<(u64, usize)>,
    refresh: tokio::sync::watch::Sender<()>,
}

pub(crate) fn production_fence() -> Arc<Fence> {
    static FENCE: std::sync::OnceLock<Arc<Fence>> = std::sync::OnceLock::new();
    FENCE.get_or_init(Arc::default).clone()
}

impl Fence {
    pub(crate) fn begin_mutation(self: &Arc<Self>) -> Mutation {
        if let Ok(mut state) = self.state.lock() {
            state.0 = state.0.saturating_add(1);
            state.1 = state.1.saturating_add(1);
        }
        Mutation(self.clone())
    }

    pub(crate) fn request_refresh(&self) {
        self.refresh.send_replace(());
    }

    fn generation(&self) -> Option<u64> {
        let state = self.state.lock().ok()?;
        (state.1 == 0 && state.0 != u64::MAX).then_some(state.0)
    }
}

pub(crate) struct Mutation(Arc<Fence>);

impl Drop for Mutation {
    fn drop(&mut self) {
        let idle = if let Ok(mut state) = self.0.state.lock() {
            state.1 = state.1.saturating_sub(1);
            state.1 == 0
        } else {
            false
        };
        if idle {
            self.0.request_refresh();
        }
    }
}

pub(crate) struct Snapshot<T> {
    fence: Arc<Fence>,
    published: Mutex<Option<Published<T>>>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) struct Stamp(u64, Instant);

struct Published<T> {
    stamp: Stamp,
    observed: Instant,
    rows: Arc<T>,
}

impl<T> Snapshot<T> {
    pub(crate) fn new(fence: Arc<Fence>) -> Self {
        Self {
            fence,
            published: Mutex::new(None),
        }
    }

    pub(crate) fn generation(&self) -> Option<u64> {
        self.fence.generation()
    }

    pub(crate) fn subscribe_refresh(&self) -> tokio::sync::watch::Receiver<()> {
        self.fence.refresh.subscribe()
    }

    pub(crate) fn read_versioned(&self) -> Option<(Stamp, Arc<T>)> {
        let generation = self.generation()?;
        let state = self.published.lock().ok()?;
        let published = state.as_ref()?;
        if published.stamp.0 != generation || published.observed.elapsed() >= MAX_AGE {
            return None;
        }
        let rows = published.rows.clone();
        let stamp = published.stamp;
        drop(state);
        self.is_current(stamp).then_some((stamp, rows))
    }

    pub(crate) fn is_current(&self, stamp: Stamp) -> bool {
        if self.generation() != Some(stamp.0) {
            return false;
        }
        self.published.lock().ok().is_some_and(|state| {
            state
                .as_ref()
                .is_some_and(|p| p.stamp == stamp && p.observed.elapsed() < MAX_AGE)
        }) && self.generation() == Some(stamp.0)
    }

    #[cfg(test)]
    fn read(&self) -> Option<Arc<T>> {
        self.read_versioned().map(|(_, rows)| rows)
    }

    pub(crate) fn publish_observed(&self, generation: u64, observed: Instant, rows: T) -> bool
    where
        T: PartialEq,
    {
        // Acquire the fence first. A mutation starting after this publication
        // immediately makes its revision unreadable for every grant.
        let Ok(fence) = self.fence.state.lock() else {
            return false;
        };
        if fence.1 != 0
            || fence.0 != generation
            || generation == u64::MAX
            || observed.elapsed() >= MAX_AGE
        {
            return false;
        }
        let Ok(mut state) = self.published.lock() else {
            return false;
        };
        if let Some(previous) = state.as_mut().filter(|value| value.stamp.0 == generation) {
            if observed <= previous.observed {
                return false;
            }
            // A routine scan can renew an unchanged, still-fresh value without
            // changing the version of a response already on a slow connection.
            if previous.observed.elapsed() < MAX_AGE && previous.rows.as_ref() == &rows {
                previous.observed = observed;
                return true;
            }
        }
        *state = Some(Published {
            stamp: Stamp(generation, observed),
            observed,
            rows: Arc::new(rows),
        });
        true
    }

    pub(crate) fn discard(&self) {
        if let Ok(mut state) = self.published.lock() {
            *state = None;
        }
    }

    #[cfg(test)]
    fn publish(&self, generation: u64, rows: T) -> bool
    where
        T: PartialEq,
    {
        self.publish_observed(generation, Instant::now(), rows)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{sync::Arc, thread, time::Duration};

    #[test]
    fn cold_cache_does_not_publish_a_false_empty_inventory() {
        let cache = Snapshot::<Vec<u32>>::new(Arc::new(Fence::default()));
        let scan = cache.generation().unwrap();
        assert!(cache.read_versioned().is_none());
        assert!(cache.publish(scan, Vec::new()));
        assert!(cache.read().unwrap().is_empty());
    }

    #[test]
    fn recompute_wakes_after_last_mutation_and_launch_refresh_does_not_revoke_snapshot() {
        let fence = Arc::new(Fence::default());
        let cache = Snapshot::<Vec<u32>>::new(fence.clone());
        let mut refresh = cache.subscribe_refresh();
        assert!(cache.publish(cache.generation().unwrap(), vec![1]));
        fence.request_refresh();
        assert!(refresh.has_changed().unwrap());
        refresh.borrow_and_update();
        assert_eq!(&*cache.read().unwrap(), &[1]);

        let first = fence.begin_mutation();
        let last = fence.begin_mutation();
        assert!(cache.read().is_none());
        drop(first);
        assert!(!refresh.has_changed().unwrap());
        drop(last);
        assert!(refresh.has_changed().unwrap());
        assert!(cache.read().is_none());
        assert!(cache.publish(cache.generation().unwrap(), vec![1, 2]));
        assert_eq!(&*cache.read().unwrap(), &[1, 2]);
    }

    #[test]
    fn identical_reconciliation_does_not_interrupt_a_slow_reply() {
        let cache = Snapshot::<Vec<u32>>::new(Arc::new(Fence::default()));
        let generation = cache.generation().unwrap();
        let first = Instant::now() - Duration::from_secs(10);
        assert!(cache.publish_observed(generation, first, vec![1, 2]));
        let (in_flight, data) = cache.read_versioned().unwrap();
        assert!(cache.publish(generation, vec![1, 2]));
        let (_, refreshed) = cache.read_versioned().unwrap();
        assert!(cache.is_current(in_flight));
        assert!(Arc::ptr_eq(&data, &refreshed));
        let mutation = cache.fence.begin_mutation();
        assert!(!cache.is_current(in_flight));
        drop(mutation);
        assert!(cache.publish(cache.generation().unwrap(), vec![1, 2]));
        assert!(!cache.is_current(in_flight));
    }

    #[test]
    fn old_in_flight_reply_fails_after_reconciliation() {
        let cache = Snapshot::<Vec<u32>>::new(Arc::new(Fence::default()));
        let generation = cache.generation().unwrap();
        let first = Instant::now() - Duration::from_secs(1);
        assert!(cache.publish_observed(generation, first, vec![1]));
        let old = cache.read_versioned().unwrap().0;
        assert!(cache.publish(generation, vec![]));
        assert!(!cache.is_current(old));
        assert!(cache.read().unwrap().is_empty());
    }

    #[test]
    fn over_age_scan_does_not_become_a_new_snapshot() {
        let cache = Snapshot::<Vec<u32>>::new(Arc::new(Fence::default()));
        let scan = cache.generation().unwrap();
        assert!(!cache.publish_observed(scan, Instant::now() - MAX_AGE, vec![1]));
        assert!(cache.read().is_none());
    }

    #[test]
    fn reads_previous_snapshot_without_waiting_for_blocked_desktop_scan() {
        let cache = Arc::new(Snapshot::<Vec<u32>>::new(Arc::new(Fence::default())));
        assert!(cache.read().is_none());
        assert!(cache.publish(cache.generation().unwrap(), vec![1]));
        let (ready, scanning) = std::sync::mpsc::channel();
        let (resume, blocked) = std::sync::mpsc::channel();
        let worker_cache = cache.clone();
        let worker = thread::spawn(move || {
            let generation = worker_cache.generation().unwrap();
            ready.send(()).unwrap();
            blocked.recv_timeout(Duration::from_secs(2)).unwrap();
            worker_cache.publish(generation, vec![2])
        });
        scanning.recv_timeout(Duration::from_secs(2)).unwrap();
        assert_eq!(&*cache.read().unwrap(), &[1]);
        resume.send(()).unwrap();
        assert!(worker.join().unwrap());
        assert_eq!(&*cache.read().unwrap(), &[2]);
    }

    #[test]
    fn in_flight_scan_cannot_restore_invalidated_rows() {
        let cache = Snapshot::<Vec<u32>>::new(Arc::new(Fence::default()));
        let before = cache.generation().unwrap();
        assert!(cache.publish(before, vec![1, 2]));
        let mutation = cache.fence.begin_mutation();
        assert!(cache.generation().is_none());
        assert!(cache.read().is_none());
        assert!(!cache.publish(before, vec![1, 2]));
        drop(mutation);
        assert!(!cache.publish(before, vec![1, 2]));
        assert!(cache.publish(cache.generation().unwrap(), vec![2]));
        assert_eq!(&*cache.read().unwrap(), &[2]);
    }
}
