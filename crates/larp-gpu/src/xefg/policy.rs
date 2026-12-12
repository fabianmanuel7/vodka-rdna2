//! Platform-independent decisions for Intel XeSS-FG 3.0.2 (D3D12).
//! See intel/xess v3.0.2, doc/xess_fg_developer_guide_english.md.

#[derive(Debug, PartialEq, Eq)]
pub struct Failure {
    pub step: &'static str,
    pub code: Option<i32>,
    pub blocked: bool,
}

impl Failure {
    pub fn new(step: &'static str, code: Option<i32>) -> Self {
        Self { step, code, blocked: false }
    }
}

/// Positive XeSS-FG results are warnings, not errors. XeLL is checked separately.
pub fn check(step: &'static str, code: i32) -> Result<(), Failure> {
    if code < 0 { Err(Failure::new(step, Some(code))) } else { Ok(()) }
}

/// Convert the desired total multiplier to a supported number of generated frames.
pub fn negotiate(request: u32, code: i32, supported: u32) -> Result<u32, Failure> {
    check("xefgSwapChainGetProperties", code)?;
    if !(2..=4).contains(&request) || supported == 0 {
        return Err(Failure::new("no supported interpolation count", None));
    }
    Ok((request - 1).min(supported))
}

/// Called only before the first present, after all caller-owned COM references are released.
pub fn rollback(fg: impl FnOnce() -> i32, xell: impl FnOnce() -> i32) -> Result<(), Failure> {
    check("xefgSwapChainDestroy", fg())?;
    let code = xell();
    if code != 0 {
        return Err(Failure::new("xellDestroyContext", Some(code)));
    }
    Ok(())
}

/// Only infer extra frames from the SDK's per-present result, never a user
/// request or the last good multiplier. A reset can present just one frame.
pub fn confirmed_frames(
    present_ok: bool,
    query: i32,
    frame_result: i32,
    enabled: bool,
    frames: u32,
    multiplier: u32,
) -> u32 {
    if !present_ok || query != 0 || frames > multiplier {
        return 0;
    }
    if !enabled || frame_result != 0 { frames.min(1) } else { frames }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;

    #[test]
    fn one_supported_interpolation_means_at_most_two_pictures() {
        for request in 2..=4 {
            assert_eq!(negotiate(request, 0, 1), Ok(1));
        }
    }

    #[test]
    fn unsupported_or_failed_queries_never_force_an_interpolation() {
        for request in 2..=4 {
            assert!(negotiate(request, 0, 0).is_err());
            assert!(negotiate(request, -2, 3).is_err());
        }
        for request in [0, 1, 5, u32::MAX] {
            assert!(negotiate(request, 0, 3).is_err());
        }
    }

    #[test]
    fn intel_capability_does_not_override_the_requested_multiplier() {
        for max in [1, 2, 3, u32::MAX] {
            for request in 2..=4 {
                assert_eq!(negotiate(request, 0, max), Ok((request - 1).min(max)));
            }
        }
    }

    #[test]
    fn warnings_are_not_fatal_but_cannot_invent_capacity() {
        assert_eq!(negotiate(2, 2, 1), Ok(1));
        assert!(negotiate(2, 2, 0).is_err());
        let err = check("XeLL binding", -8).unwrap_err();
        assert_eq!(err.step, "XeLL binding");
        assert_eq!(err.code, Some(-8));
    }

    #[test]
    fn rollback_releases_fg_before_xell() {
        let calls = Cell::new(0);
        let result = rollback(
            || { calls.set(1); 0 },
            || { assert_eq!(calls.get(), 1); calls.set(2); 0 },
        );
        assert!(result.is_ok());
        assert_eq!(calls.get(), 2);
    }

    #[test]
    fn failed_proxy_cleanup_preserves_dependency_and_blocks_fallback() {
        let result = rollback(|| -7, || panic!("XeLL still belongs to FG"));
        assert_eq!(result.unwrap_err().step, "xefgSwapChainDestroy");
        let result = rollback(|| 0, || -8);
        assert_eq!(result.unwrap_err().step, "xellDestroyContext");
    }

    #[test]
    fn alternating_real_and_generated_frames_are_counted_per_present() {
        let frames = [1, 2, 2, 1, 2];
        let extras: u32 = frames.into_iter()
            .map(|n| confirmed_frames(true, 0, 0, true, n, 2).saturating_sub(1))
            .sum();
        assert_eq!(5 + extras, 8);
    }

    #[test]
    fn no_stale_multiplier_for_reset_or_failed_present() {
        assert_eq!(confirmed_frames(false, 0, 0, true, 2, 2), 0);
        for code in [-1, 5] {
            assert_eq!(confirmed_frames(true, code, 0, true, 2, 2), 0);
            assert_eq!(confirmed_frames(true, 0, code, true, 2, 2), 1);
        }
        assert_eq!(confirmed_frames(true, 0, 0, false, 2, 2), 1);
        assert_eq!(confirmed_frames(true, 0, 0, true, 1, 2), 1);
        assert_eq!(confirmed_frames(true, 0, 0, true, 4, 2), 0);
        assert_eq!(confirmed_frames(true, 0, 0, true, 4, 4), 4);
    }
}
