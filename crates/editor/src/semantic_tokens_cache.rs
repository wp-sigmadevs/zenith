use std::{
    fs,
    path::{Path, PathBuf},
    sync::atomic::{AtomicU64, Ordering},
};

use gpui::{FontStyle, FontWeight, HighlightStyle, Hsla};
use serde::{Deserialize, Serialize};
use util::ResultExt as _;

#[derive(Serialize, Deserialize)]
pub(super) struct CachedHighlightStyle {
    pub color: Option<(f32, f32, f32, f32)>,
    pub background_color: Option<(f32, f32, f32, f32)>,
    pub font_weight: Option<f32>,
    pub font_style: Option<u8>,
}

impl From<HighlightStyle> for CachedHighlightStyle {
    fn from(style: HighlightStyle) -> Self {
        Self {
            color: style.color.map(|c| (c.h, c.s, c.l, c.a)),
            background_color: style.background_color.map(|c| (c.h, c.s, c.l, c.a)),
            font_weight: style.font_weight.map(|w| w.0),
            font_style: style.font_style.map(|s| match s {
                FontStyle::Normal => 0,
                FontStyle::Italic => 1,
                FontStyle::Oblique => 2,
            }),
        }
    }
}

impl From<&CachedHighlightStyle> for HighlightStyle {
    fn from(cached: &CachedHighlightStyle) -> Self {
        let mut style = HighlightStyle::default();
        style.color = cached
            .color
            .map(|(h, s, l, a)| Hsla { h, s, l, a });
        style.background_color = cached
            .background_color
            .map(|(h, s, l, a)| Hsla { h, s, l, a });
        style.font_weight = cached.font_weight.map(FontWeight);
        style.font_style = cached.font_style.map(|s| match s {
            1 => FontStyle::Italic,
            2 => FontStyle::Oblique,
            _ => FontStyle::Normal,
        });
        style
    }
}

#[derive(Serialize, Deserialize)]
pub(super) struct CachedSemanticToken {
    pub start: u32,
    pub end: u32,
    pub style_idx: u32,
    pub precedence: u32,
}

#[derive(Serialize, Deserialize)]
pub(super) struct CachedBufferSemanticTokens {
    pub content_hash: u64,
    pub theme_name: String,
    pub styles: Vec<CachedHighlightStyle>,
    pub tokens: Vec<CachedSemanticToken>,
}

pub(super) fn fnv1a_64(chunks: impl Iterator<Item = impl AsRef<[u8]>>) -> u64 {
    let mut hash: u64 = 0xcbf29ce484222325;
    for chunk in chunks {
        for &byte in chunk.as_ref() {
            hash ^= byte as u64;
            hash = hash.wrapping_mul(0x100000001b3);
        }
    }
    hash
}

pub(super) fn cache_path_for(abs_path: &Path) -> PathBuf {
    let path_hash = fnv1a_64(std::iter::once(abs_path.to_string_lossy().as_bytes()));
    paths::data_dir()
        .join("zenith_semantic_cache")
        .join(format!("{path_hash:016x}.json"))
}

pub(super) fn load_cached_tokens(
    abs_path: &Path,
    content_hash: u64,
    theme_name: &str,
) -> Option<CachedBufferSemanticTokens> {
    let path = cache_path_for(abs_path);
    let bytes = fs::read(path).ok()?;
    let cached: CachedBufferSemanticTokens = serde_json::from_slice(&bytes).ok()?;
    if cached.content_hash == content_hash && cached.theme_name == theme_name {
        Some(cached)
    } else {
        None
    }
}

pub(super) fn save_cached_tokens(abs_path: &Path, cached: &CachedBufferSemanticTokens) {
    write_cache_file(&cache_path_for(abs_path), cached).log_err();
}

/// Writes through a temp file and renames it, so a crash never leaves a half-written cache.
fn write_cache_file(path: &Path, cached: &CachedBufferSemanticTokens) -> anyhow::Result<()> {
    static NEXT_TEMP: AtomicU64 = AtomicU64::new(0);
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let bytes = serde_json::to_vec(cached)?;
    let temp = path.with_extension(format!(
        "{}.{}.tmp",
        std::process::id(),
        NEXT_TEMP.fetch_add(1, Ordering::Relaxed)
    ));
    fs::write(&temp, bytes)?;
    fs::rename(&temp, path).inspect_err(|_| {
        fs::remove_file(&temp).log_err();
    })?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn payload() -> CachedBufferSemanticTokens {
        CachedBufferSemanticTokens {
            content_hash: 7,
            theme_name: "One Dark".into(),
            styles: Vec::new(),
            tokens: vec![CachedSemanticToken {
                start: 3,
                end: 7,
                style_idx: 0,
                precedence: 1,
            }],
        }
    }

    #[test]
    fn writes_atomically_and_leaves_no_temp_file() {
        let dir = std::env::temp_dir().join(format!("zenith-sem-cache-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join("abc.json");
        fs::write(&path, b"stale").unwrap();

        write_cache_file(&path, &payload()).unwrap();

        let cached: CachedBufferSemanticTokens =
            serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
        assert_eq!(cached.content_hash, 7);
        assert_eq!(cached.tokens.len(), 1);
        let leftovers = fs::read_dir(&dir).unwrap().count();
        assert_eq!(leftovers, 1, "only abc.json remains");
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn reports_a_failed_write_instead_of_dropping_it() {
        let dir = std::env::temp_dir().join(format!("zenith-sem-cache-err-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let blocker = dir.join("file");
        fs::write(&blocker, b"x").unwrap();
        // The parent "directory" is a regular file, so create_dir_all must fail loudly.
        assert!(write_cache_file(&blocker.join("abc.json"), &payload()).is_err());
        fs::remove_dir_all(&dir).unwrap();
    }
}
