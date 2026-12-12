//! Launcher-only recovery default. Neither the CLI nor the shader pack is changed.
use std::{ffi::OsStr, process::Command};

const KEY: &str = "LARP_SOLAR_COUNT";

fn desktop_rx6600(vendor: u32, description: &str) -> bool {
    if vendor != 0x1002 {
        return false;
    }
    // Navi 23 / gfx1032 and PCI device IDs alone also match other SKUs.
    // Reject suffixes (XT/M/S) rather than guessing from a substring.
    let model = description.split_whitespace().collect::<String>().to_ascii_uppercase();
    matches!(
        model.as_str(),
        "AMDRADEONRX6600" | "AMDRADEON(TM)RX6600" | "RADEONRX6600" | "RX6600"
    )
}

#[cfg(windows)]
fn target() -> bool {
    use windows::Win32::Graphics::Dxgi::{CreateDXGIFactory1, DXGI_ADAPTER_FLAG_SOFTWARE, IDXGIFactory1};

    // Host::new uses D3D12CreateDevice(None): match DXGI adapter zero,
    // not the launcher's high-performance preference on multi-GPU PCs.
    // SAFETY: DXGI creates the factory and fills the adapter descriptor.
    let desc = unsafe {
        CreateDXGIFactory1::<IDXGIFactory1>()
            .and_then(|factory| factory.EnumAdapters1(0))
            .and_then(|adapter| adapter.GetDesc1())
    };
    desc.is_ok_and(|d| {
        d.Flags & DXGI_ADAPTER_FLAG_SOFTWARE.0 as u32 == 0
            && desktop_rx6600(d.VendorId, String::from_utf16_lossy(&d.Description).trim_end_matches('\0'))
    })
}

#[cfg(not(windows))]
fn target() -> bool {
    false
}

fn configure(child: &mut Command, manual: Option<&OsStr>, detect: impl FnOnce() -> bool) {
    // Explicit values pass through via ordinary process inheritance. An empty
    // or malformed value cannot accidentally opt the target into the overlay.
    if manual.and_then(OsStr::to_str).is_some_and(|v| matches!(v.trim(), "0" | "1")) {
        return;
    }
    if detect() {
        child.env(KEY, "0");
    }
}

pub(crate) fn apply(child: &mut Command) {
    configure(child, std::env::var_os(KEY).as_deref(), target);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn amd_desktop_only() {
        for name in ["AMD Radeon RX 6600", "AMD Radeon(TM) RX 6600", " radeon  rx6600 ", "RX 6600"] {
            assert!(desktop_rx6600(0x1002, name), "{name}");
            assert!(!desktop_rx6600(0x10de, name));
        }
        for name in ["", "gfx1032", "AMD Radeon RX 6600 XT", "RX 6600M", "RX 6600 S", "RX6600-XT",
            "AMD Radeon RX 6650 XT", "RX 66000", "AMD Radeon Graphics", "RX 6600 Series"] {
            assert!(!desktop_rx6600(0x1002, name), "{name}");
        }
    }

    #[test]
    fn explicit_override_wins_without_adapter_lookup() {
        for value in ["0", "1", " 1 ", "0\t"] {
            let mut cmd = Command::new("vodka.exe");
            configure(&mut cmd, Some(OsStr::new(value)), || panic!("unnecessary DXGI lookup"));
            assert_eq!(cmd.get_envs().count(), 0);
        }
    }

    #[test]
    fn recovery_is_child_only_and_requires_exact_hardware() {
        for value in [None, Some(""), Some("off"), Some("on"), Some("typo")] {
            let mut cmd = Command::new("vodka.exe");
            configure(&mut cmd, value.map(OsStr::new), || false);
            assert_eq!(cmd.get_envs().count(), 0);
            configure(&mut cmd, value.map(OsStr::new), || true);
            assert_eq!(cmd.get_envs().collect::<Vec<_>>(), [(OsStr::new(KEY), Some(OsStr::new("0")))]);
        }
    }
}
