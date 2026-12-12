//! Apply a delta only to the exact v0.5.5 RTDistantShadowTrace32_Tiled replacement.
//! DXC v1.8.2505.1: guard the two pairs of committed instance/geometry reads with
//! their existing triangle-hit predicates. Misses take zero inputs at the join.
//! The original shaders are not embedded. Nothing here writes the pack on disk.

use super::{File, ReplacementHash, ReplacementKey, ShaderKind, sha256_matches, validate_dxil};
use std::ffi::OsStr;

pub(super) const KEY: ReplacementKey = (ReplacementHash(0xa1b20bc47e3c9597), "compute");
const INPUT: &str = "2450640c3e8a6a7ff27ff53f2c3a15fdcb5592ee3950d38729d71ef6b7c92db2";
const VIEWS: &str = "60a0ae625445f43508fc832a5c00c06c16f7d4dc029f5a442962a9ff39aa54ae";
const OUTPUT: &str = "8168c1bc1aec39a6396415a19c53a099d37716c822b256a39a09742e2e741258";
const OUTPUT_LEN: usize = 32_896;

pub(super) fn enabled(mode: Option<&OsStr>, uncapped: Option<&str>) -> bool {
    mode.is_none_or(|v| v.to_str().is_some_and(|s| s.trim() == "1"))
        && !uncapped.is_some_and(|s| s.trim() == "1")
}

pub(super) fn stock_views(bytes: &[u8]) -> bool {
    bytes.len() == 548 && sha256_matches(bytes, VIEWS)
}

pub(super) fn select(file: Option<&mut File>, views_ok: bool, enabled: bool) -> Result<(), &'static str> {
    if !enabled {
        return Err("disabled or uncapped views");
    }
    let file = file.ok_or("replacement unavailable")?;
    if !views_ok || file.views.len() != 2 || file.heap || file.interface.is_some()
        || !matches!(file.path.with_extension("interface").try_exists(), Ok(false))
    {
        return Err("unknown or missing sidecar");
    }
    // validate_dxil may have repaired the stock bytes in the loader. In that
    // case the original file was different even if its current SHA now matches.
    if file.digest_set || file.bytes.len() != 30_264 || !sha256_matches(&file.bytes, INPUT) {
        return Err("not the exact stock shader");
    }
    let delta = decode(include_str!("a1b2.hex")).ok_or("invalid delta encoding")?;
    let mut bytes = expand(&file.bytes, &delta, OUTPUT_LEN).ok_or("invalid delta")?;
    if !sha256_matches(&bytes, OUTPUT) {
        return Err("unexpected reconstructed hash");
    }
    let (bindings, repaired) = validate_dxil(&mut bytes, ShaderKind::Compute, "compute")
        .map_err(|_| "invalid reconstructed compute DXIL")?;
    if repaired || bindings != file.bindings {
        return Err("container digest or bindings mismatch");
    }
    // Loader identity and PSO keys see these bytes only after full validation.
    file.bytes = bytes;
    Ok(())
}

fn decode(text: &str) -> Option<Vec<u8>> {
    let mut bytes = Vec::new();
    for line in text.lines() {
        let (pairs, extra) = line.as_bytes().as_chunks::<2>();
        if !extra.is_empty() {
            return None;
        }
        for pair in pairs {
            let high = char::from(pair[0]).to_digit(16)?;
            let low = char::from(pair[1]).to_digit(16)?;
            bytes.push((high * 16 + low) as u8);
        }
    }
    Some(bytes)
}

// Little-endian (source offset, length) u16 pairs; 0xffff means inline literal.
fn expand(original: &[u8], mut delta: &[u8], length: usize) -> Option<Vec<u8>> {
    let mut result = Vec::with_capacity(length);
    while !delta.is_empty() {
        let (header, rest) = delta.split_first_chunk::<4>()?;
        let offset = u16::from_le_bytes([header[0], header[1]]);
        let count = usize::from(u16::from_le_bytes([header[2], header[3]]));
        if count == 0 || count > length - result.len() {
            return None;
        }
        let chunk = if offset == u16::MAX {
            let (literal, tail) = rest.split_at_checked(count)?;
            delta = tail;
            literal
        } else {
            delta = rest;
            original.get(usize::from(offset)..)?.get(..count)?
        };
        result.extend_from_slice(chunk);
    }
    (result.len() == length).then_some(result)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scope_and_opt_out() {
        assert!(enabled(None, None));
        assert!(enabled(Some(OsStr::new("1")), Some("0")));
        for mode in ["0", " off ", "other", ""] {
            assert!(!enabled(Some(OsStr::new(mode)), None));
        }
        assert!(!enabled(None, Some("1")));
        assert!(!stock_views(&[0; 548]));
        assert_eq!(select(None, false, false), Err("disabled or uncapped views"));
    }

    #[test]
    fn exact_delta_and_bounds() {
        let delta = decode(include_str!("a1b2.hex")).unwrap();
        assert!(sha256_matches(&delta, "3d48068c30f4718d87f5dcd739b8e670409be3172639f8e2908db2020d4fd156"));
        assert_eq!(expand(&[0; 30_264], &delta, OUTPUT_LEN).unwrap().len(), OUTPUT_LEN);
        assert_eq!(expand(&[7, 9], &[1, 0, 1, 0, 255, 255, 1, 0, 4], 2), Some(vec![9, 4]));
        for bad in ["0", "01\n2", "g9"] {
            assert_eq!(decode(bad), None);
        }
        for bad in [&[0u8][..], &[0, 0, 0, 0], &[255, 255, 1, 0], &[1, 0, 2, 0], &[0, 0, 3, 0]] {
            assert_eq!(expand(&[7, 9], bad, 2), None);
        }
    }
}
