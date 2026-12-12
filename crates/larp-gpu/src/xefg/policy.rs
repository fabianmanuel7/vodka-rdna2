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
