//! Opt-in single-file prewarm inspired by SousaTrashBin/larp RC5 (f2000215).
//! Use our own translator, cache keys and worker limits, not a separate PSO catalog.
use std::path::{Path, PathBuf};

const MAX_FILE: u64 = 2 << 30; // apps/larp/src/shader.rs

pub(crate) fn archive(game: &Path, setting: Option<&str>) -> Option<PathBuf> {
    if setting.map(str::trim) != Some("1") {
        return None;
    }
    let path = game.join("shaders.rpf");
    let meta = path.symlink_metadata().ok()?;
    (meta.is_file() && (1..=MAX_FILE).contains(&meta.len())).then_some(path)
}

#[derive(Debug, PartialEq)]
pub(crate) enum Next {
    Cancel,
    StillActive,
    Play,
    PlayAfterFailure,
}

pub(crate) fn next(cancelled: bool, child_attached: bool, success: bool) -> Next {
    match (cancelled, child_attached, success) {
        (true, _, _) => Next::Cancel,
        (_, true, _) => Next::StillActive,
        (_, _, false) => Next::PlayAfterFailure,
        _ => Next::Play,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stop_always_wins_even_after_the_shader_process_exits() {
        for success in [true, false] {
            for attached in [true, false] {
                assert_eq!(next(true, attached, success), Next::Cancel);
            }
            assert_eq!(next(false, true, success), Next::StillActive);
        }
        assert_eq!(next(false, false, false), Next::PlayAfterFailure);
        assert_eq!(next(false, false, true), Next::Play);
    }

    #[test]
    fn opt_in_only_for_a_single_regular_archive() {
        let root = std::env::temp_dir().join(format!("vodka-prewarm-test-{}", std::process::id()));
        std::fs::create_dir(&root).unwrap();
        let path = root.join("shaders.rpf");
        assert!(archive(&root, Some("1")).is_none());
        std::fs::create_dir(&path).unwrap();
        assert!(archive(&root, Some("1")).is_none());
        std::fs::remove_dir(&path).unwrap();
        std::fs::write(&path, []).unwrap();
        assert!(archive(&root, Some("1")).is_none());
        std::fs::write(&path, [1]).unwrap();
        for setting in [None, Some(""), Some("0"), Some("off"), Some("yes")] {
            assert!(archive(&root, setting).is_none());
        }
        assert_eq!(archive(&root, Some(" 1 ")).as_ref(), Some(&path));
        std::fs::remove_file(path).unwrap();
        std::fs::remove_dir(root).unwrap();
    }

    #[test]
    fn scanner_limit_matches_the_runtime() {
        assert!(include_str!("../../../../apps/larp/src/shader.rs").contains("const MAX_FILE: u64 = 2 << 30;"));
    }
}
