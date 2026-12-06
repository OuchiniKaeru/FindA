//! 内容検索用のテキスト抽出。バイナリ・巨大ファイルは読み取らない。

use std::path::Path;

use crate::errors::Result;

/// 先頭 8KB に NUL があればバイナリとみなし、UTF-8 テキストのみ抽出する。
/// 読み取り不能・サイズ超過・非 UTF-8 の場合は `None` を返す（検索対象外）。
pub fn extract_text(path: &Path, max_bytes: u64) -> Result<Option<String>> {
    let metadata = match std::fs::metadata(path) {
        Ok(metadata) => metadata,
        Err(_) => return Ok(None),
    };
    if !metadata.is_file() || metadata.len() > max_bytes {
        return Ok(None);
    }
    let bytes = match std::fs::read(path) {
        Ok(bytes) => bytes,
        Err(_) => return Ok(None),
    };
    if bytes.iter().take(8192).any(|byte| *byte == 0) {
        return Ok(None);
    }
    Ok(String::from_utf8(bytes).ok())
}

/// 内容検索の候補かどうか。拡張子 allowlist または無拡張子なら対象。
pub fn is_text_candidate(path: &Path, extensions: &[String]) -> bool {
    match path.extension().and_then(|extension| extension.to_str()) {
        Some(extension) => extensions
            .iter()
            .any(|candidate| candidate.eq_ignore_ascii_case(extension)),
        None => true,
    }
}

/// 一致箇所の前後 radius 文字を切り出す（LIKE フォールバック / Live 用）。
pub fn make_snippet(content: &str, needle: &str, radius: usize) -> Option<String> {
    let lower = content.to_lowercase();
    let target = needle.to_lowercase();
    if target.is_empty() {
        return None;
    }
    let at = lower.find(&target)?;
    let start = content.floor_char_boundary(at.saturating_sub(radius));
    let end = content.ceil_char_boundary((at + target.len() + radius).min(content.len()));
    let mut snippet = String::new();
    if start > 0 {
        snippet.push('…');
    }
    snippet.push_str(&content[start..end]);
    if end < content.len() {
        snippet.push('…');
    }
    Some(snippet)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extracts_utf8_text_and_skips_binary() {
        let dir = tempfile::tempdir().unwrap();
        let text = dir.path().join("a.md");
        std::fs::write(&text, b"hello content").unwrap();
        let binary = dir.path().join("a.bin");
        std::fs::write(&binary, [0u8, 1, 2, 3]).unwrap();

        assert_eq!(
            extract_text(&text, 1024).unwrap().as_deref(),
            Some("hello content")
        );
        assert_eq!(extract_text(&binary, 1024).unwrap(), None);
    }

    #[test]
    fn respects_size_limit() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("big.txt");
        std::fs::write(&path, vec![b'a'; 2048]).unwrap();
        assert_eq!(extract_text(&path, 1024).unwrap(), None);
    }

    #[test]
    fn skips_invalid_utf8() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("bad.txt");
        std::fs::write(&path, [0xFF, 0xFE, 0xFD]).unwrap();
        assert_eq!(extract_text(&path, 1024).unwrap(), None);
    }

    #[test]
    fn extension_candidate() {
        let extensions = vec!["md".to_string(), "txt".to_string()];
        assert!(is_text_candidate(Path::new("a.MD"), &extensions));
        assert!(is_text_candidate(Path::new("LICENSE"), &extensions));
        assert!(!is_text_candidate(Path::new("a.pdf"), &extensions));
    }

    #[test]
    fn snippet_with_japanese() {
        let content = "これは日本語の内容検索テストです。";
        let snippet = make_snippet(content, "内容", 4).unwrap();
        assert!(snippet.contains("内容"));
        assert!(snippet.contains('…'));
    }
}
