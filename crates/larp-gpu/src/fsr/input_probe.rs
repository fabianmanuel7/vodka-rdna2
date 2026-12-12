//! Host-side FSR dispatch observations. No texture inspection or GPU commands.
//! Bits 0..6 are color, depth, motion, exposure, reactive, composition, output.
#[derive(Clone, Copy, Default, Debug, Eq, PartialEq)]
pub(super) struct Status {
    pub named: u8,
    pub host: u8,
    pub alias_requested: u8,
    pub alias_failed: u8,
    pub reset: bool,
    pub invalid_exposure: bool,
    pub invalid_time: bool,
    pub invalid_jitter: bool,
    pub invalid_scale: bool,
    pub result: Option<u32>,
}

impl Status {
    pub fn surface(&mut self, index: usize, named: bool, host: bool, alias: Option<bool>) {
        self.named |= u8::from(named) << index;
        self.host |= u8::from(host) << index;
        self.alias_requested |= u8::from(alias.is_some()) << index;
        self.alias_failed |= u8::from(alias == Some(false)) << index;
    }

    pub fn scalars(&mut self, exposure: f32, time: f32, jitter: [f32; 2], scale: [f32; 2]) {
        self.invalid_exposure = !exposure.is_finite() || exposure <= 0.0;
        self.invalid_time = !time.is_finite() || time <= 0.0;
        self.invalid_jitter = !jitter.into_iter().all(f32::is_finite);
        self.invalid_scale = !scale.into_iter().all(f32::is_finite);
    }

    fn suspect(self) -> bool {
        self.named & !self.host != 0 || self.alias_failed != 0 || self.invalid_exposure
            || self.invalid_time || self.invalid_jitter || self.invalid_scale || self.result != Some(0)
    }
}

/// Bound expected and suspicious transitions separately. A flurry of resets
/// must not silence a later alias failure. Count dispatch attempts, not presents.
#[derive(Default)]
pub(super) struct Probe {
    last: Option<Status>,
    serial: u64,
    emitted: [u8; 2],
}

impl Probe {
    pub fn observe(&mut self, status: Status) -> Option<u64> {
        self.serial = self.serial.saturating_add(1);
        if self.last.replace(status) == Some(status) {
            return None;
        }
        let count = &mut self.emitted[usize::from(status.suspect())];
        if *count >= 16 {
            return None;
        }
        *count += 1;
        Some(self.serial)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn normal() -> Status {
        Status { named: 0x47, host: 0x47, result: Some(0), ..Status::default() }
    }

    #[test]
    fn optional_not_named_is_not_a_lost_mask() {
        for named in 0u8..128 {
            for host in 0u8..128 {
                let mut s = Status { result: Some(0), ..Status::default() };
                for i in 0..7 {
                    s.surface(i, named & (1 << i) != 0, host & (1 << i) != 0, None);
                }
                assert_eq!((s.named, s.host, s.suspect()), (named, host, named & !host != 0));
            }
        }
    }

    #[test]
    fn ready_or_absent_alias_is_not_a_failed_copy() {
        for i in 0..6 {
            for alias in [None, Some(true), Some(false)] {
                let mut s = normal();
                s.surface(i, true, true, alias);
                assert_eq!(s.alias_requested, if alias.is_some() { 1 << i } else { 0 });
                assert_eq!(s.alias_failed, if alias == Some(false) { 1 << i } else { 0 });
                assert_eq!(s.suspect(), alias == Some(false));
            }
        }
    }

    #[test]
    fn temporal_scalars_are_observed_not_clamped() {
        let mut s = normal();
        s.scalars(1.0, 16.0, [0.0, -0.375], [-960.0, 544.0]);
        assert!(!s.suspect());
        s.scalars(0.0, -1.0, [0.0, f32::NAN], [f32::INFINITY, 1.0]);
        assert!(s.invalid_exposure && s.invalid_time && s.invalid_jitter && s.invalid_scale);
        s.scalars(f32::NAN, f32::INFINITY, [0.0; 2], [1.0; 2]);
        assert!(s.invalid_exposure && s.invalid_time && !s.invalid_jitter && !s.invalid_scale);
    }

    #[test]
    fn transitions_are_bounded_without_losing_first_fault_after_resets() {
        let mut probe = Probe::default();
        let mut s = normal();
        assert_eq!(probe.observe(s), Some(1));
        assert_eq!(probe.observe(s), None);
        for n in 0..100 {
            s.reset = !s.reset;
            assert_eq!(probe.observe(s).is_some(), n < 15);
        }
        s.alias_failed = 1 << 2;
        assert_eq!(probe.observe(s), Some(103));
        for n in 0..100 {
            s.result = if n % 2 == 0 { None } else { Some(1) };
            assert_eq!(probe.observe(s).is_some(), n < 15);
        }
    }
}
