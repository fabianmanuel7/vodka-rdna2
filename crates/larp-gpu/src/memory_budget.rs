//! Host-side limits for cache writers and pipeline compilation. No D3D12 dependency.

pub(crate) const COMMIT_LOW_BYTES: u64 = 2 << 30;
pub(crate) const THROTTLED_WORKERS: usize = 2;
const QUEUE_CAP: u64 = 256 << 20;
const QUEUE_FLOOR: u64 = 16 << 20;

/// A pagefile may leave ample commit but no RAM. Zero is a valid observation.
pub(crate) fn headroom(sample: Option<(u64, u64)>) -> Option<u64> {
    sample.map(|(physical, commit)| physical.min(commit))
}

/// Budget an eighth of the tighter resource; retain the historical fallback on API failure.
pub(crate) fn queue_cap(headroom: Option<u64>) -> u64 {
    headroom.map_or(QUEUE_CAP, |h| (h / 8).clamp(QUEUE_FLOOR, QUEUE_CAP))
}

/// Offline preparation uses the same low-memory threshold as live bulk compilation.
pub(crate) fn effective_compile_slots(max_threads: usize, headroom: Option<u64>) -> usize {
    let max = max_threads.max(1);
    match headroom {
        Some(bytes) if bytes < COMMIT_LOW_BYTES => max.min(THROTTLED_WORKERS),
        _ => max,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const MIB: u64 = 1 << 20;
    const GIB: u64 = 1 << 30;

    #[test]
    fn queue_cap_tightens_as_headroom_drops() {
        assert_eq!(queue_cap(None), QUEUE_CAP);
        assert_eq!(queue_cap(Some(64 * GIB)), QUEUE_CAP);
        assert_eq!(queue_cap(Some(GIB)), GIB / 8);
        assert_eq!(queue_cap(Some(0)), QUEUE_FLOOR);
        let mut last = 0;
        for headroom in (0..=8 * GIB).step_by(64 * MIB as usize) {
            let cap = queue_cap(Some(headroom));
            assert!(cap >= last && (QUEUE_FLOOR..=QUEUE_CAP).contains(&cap));
            last = cap;
        }
    }

    #[test]
    fn offline_compile_slots_follow_the_bulk_throttle() {
        // Not known, or at the throttle's line and over: every thread.
        assert_eq!(effective_compile_slots(24, None), 24);
        assert_eq!(effective_compile_slots(24, Some(64 * GIB)), 24);
        assert_eq!(effective_compile_slots(24, Some(COMMIT_LOW_BYTES)), 24);
        // Under it: as many as a throttled run keeps compiling.
        assert_eq!(
            effective_compile_slots(24, Some(COMMIT_LOW_BYTES - 1)),
            THROTTLED_WORKERS
        );
        assert_eq!(effective_compile_slots(24, Some(0)), THROTTLED_WORKERS);
        // Never more than asked, never none.
        assert_eq!(effective_compile_slots(1, Some(0)), 1);
        assert_eq!(effective_compile_slots(0, None), 1);
        assert_eq!(effective_compile_slots(0, Some(0)), 1);
    }

    #[test]
    fn failed_sample_and_exhausted_memory_are_distinct() {
        assert_eq!(headroom(None), None);
        for sample in [(0, GIB), (GIB, 0), (0, 0)] {
            let free = headroom(Some(sample));
            assert_eq!(free, Some(0));
            assert_eq!(queue_cap(free), QUEUE_FLOOR);
            assert_eq!(effective_compile_slots(8, free), 2);
        }
    }

    #[test]
    fn a_large_pagefile_does_not_hide_physical_pressure() {
        let commit = 8 * GIB;
        // Former policy used only commit. These are limits, not measured allocations.
        assert_eq!(queue_cap(Some(commit)), 256 * MIB);
        assert_eq!(effective_compile_slots(8, Some(commit)), 8);
        for sample in [(512 * MIB, commit), (commit, 512 * MIB)] {
            let free = headroom(Some(sample));
            assert_eq!(queue_cap(free), 64 * MIB);
            assert_eq!(effective_compile_slots(8, free), 2);
        }
    }

    #[test]
    fn physical_and_commit_limits_are_symmetric_for_small_and_large_pools() {
        // Typical 16/32 GiB worker budgets; decisions depend on free bytes, not installed RAM.
        for workers in [4, 8] {
            for bytes in [1, 128 * MIB, 2 * GIB - 1, 2 * GIB, 4 * GIB, u64::MAX] {
                for sample in [(bytes, u64::MAX), (u64::MAX, bytes)] {
                    let free = headroom(Some(sample));
                    assert_eq!(free, Some(bytes));
                    assert_eq!(
                        effective_compile_slots(workers, free),
                        if bytes < 2 * GIB { 2 } else { workers }
                    );
                    assert_eq!(queue_cap(free), (bytes / 8).clamp(16 * MIB, 256 * MIB));
                }
            }
        }
    }
}
