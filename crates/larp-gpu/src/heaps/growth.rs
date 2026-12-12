//! Adapted from skuza-oss/vodka a3afc7a. Serialize misses, not free-list hits.
//! No speculative allocation or extra retained upload heaps on smaller PCs.
use std::sync::{Mutex, OnceLock};

#[derive(Clone, Copy, Default, Debug, PartialEq, Eq)]
pub(crate) enum Growth {
    #[default]
    Ready,
    RetryAfter(u64),
    Unsupported,
}

impl Growth {
    pub(crate) fn allowed(self, now: impl FnOnce() -> u64) -> bool {
        match self {
            Self::Ready => true,
            Self::RetryAfter(deadline) => now() >= deadline,
            Self::Unsupported => false,
        }
    }

    pub(crate) fn failed(&mut self, out_of_memory: bool, now: u64) {
        *self = if out_of_memory && *self != Self::Unsupported {
            Self::RetryAfter(now.saturating_add(1_000))
        } else {
            Self::Unsupported
        };
    }

    pub(crate) fn succeeded(&mut self) {
        // With serialization disabled a late success must not erase a permanent error.
        if *self != Self::Unsupported {
            *self = Self::Ready;
        }
    }
}

pub(crate) fn serialize() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| {
        std::env::var("LARP_HEAP_GROW_ONE")
            .map(|v| v.trim() != "0" && !v.trim().eq_ignore_ascii_case("off"))
            .unwrap_or(true)
    })
}

/// The caller has already missed once. Check again under the per-kind gate
/// before entering the driver; neither closure may retain the pool lock.
#[track_caller]
pub(crate) fn on_miss<T>(gate: &Mutex<()>, enabled: bool, check: impl FnOnce() -> Option<T>, grow: impl FnOnce() -> T) -> T {
    if !enabled {
        return grow();
    }
    let _guard = gate.lock().unwrap_or_else(|e| e.into_inner());
    match check() {
        Some(result) => result,
        None => grow(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn retry_only_after_a_full_second() {
        let mut g = Growth::Ready;
        assert!(g.allowed(|| panic!()));
        g.failed(true, 200);
        assert!(!g.allowed(|| 1199));
        assert!(g.allowed(|| 1200));
        g.failed(true, 1200);
        assert!(!g.allowed(|| 2199));
        g.succeeded();
        assert!(g.allowed(|| panic!()));
        g.failed(true, u64::MAX - 100);
        assert!(!g.allowed(|| u64::MAX - 1));
    }

    #[test]
    fn permanent_errors_survive_late_results() {
        let mut g = Growth::Ready;
        g.failed(false, 0);
        g.failed(true, 1);
        g.succeeded();
        assert!(!g.allowed(|| u64::MAX));
    }

    #[test]
    fn concurrent_misses_share_one_growth_per_kind() {
        use std::sync::{Barrier, atomic::{AtomicUsize, Ordering::SeqCst}};
        let gates = [const { Mutex::new(()) }; 4];
        let calls = [const { AtomicUsize::new(0) }; 4];
        let barrier = Barrier::new(16);
        std::thread::scope(|s| {
            for n in 0..16 {
                let k = n % 4;
                let (gate, count, barrier) = (&gates[k], &calls[k], &barrier);
                s.spawn(move || {
                    barrier.wait();
                    on_miss(gate, true, || (count.load(SeqCst) > 0).then_some(()), || {
                        count.fetch_add(1, SeqCst);
                    });
                });
            }
        });
        assert!(calls.iter().all(|n| n.load(SeqCst) == 1));
    }

    #[test]
    fn retry_can_decline_creation_and_disabled_gate_does_not_wait() {
        let gate = Mutex::new(());
        assert_eq!(on_miss(&gate, true, || Some(None::<u8>), || panic!()), None);
        let _held = gate.lock().unwrap();
        assert_eq!(on_miss(&gate, false, || panic!(), || 4), 4);
    }
}
