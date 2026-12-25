pub mod chunked;
pub mod downloader;
pub mod preflight;
pub mod rankings;
pub mod scanner;
pub mod search;

use openloom_core::MirrorId;

/// Returns the base URL for a supported mirror.
pub fn mirror_base_url(mirror: MirrorId) -> &'static str {
    match mirror {
        MirrorId::HuggingFace => "https://huggingface.co",
        MirrorId::HfMirror => "https://hf-mirror.com",
        MirrorId::ModelScope => "https://modelscope.cn",
    }
}

/// Builds the direct download URL for a GGUF file in a remote repo across mirrors.
pub fn build_remote_file_url(mirror: MirrorId, repo_id: &str, filename: &str) -> String {
    let encoded_file = filename
        .split('/')
        .map(encode_path_segment)
        .collect::<Vec<_>>()
        .join("/");
    match mirror {
        MirrorId::HuggingFace | MirrorId::HfMirror => {
            format!(
                "{}/{repo_id}/resolve/main/{encoded_file}",
                mirror_base_url(mirror)
            )
        }
        MirrorId::ModelScope => {
            format!(
                "{}/models/{repo_id}/resolve/master/{encoded_file}",
                mirror_base_url(mirror)
            )
        }
    }
}

pub(crate) fn encode_path_segment(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for b in s.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(b as char);
            }
            _ => {
                out.push('%');
                out.push_str(&format!("{b:02X}"));
            }
        }
    }
    out
}

/// Returns `true` if `file_name` is a non-first shard (`*-00002-of-*.gguf`, etc.).
pub(crate) fn is_non_first_shard(file_name: &str) -> bool {
    let Some(stem) = file_name.strip_suffix(".gguf") else {
        return false;
    };
    if stem.len() <= 15 {
        return false;
    }
    let tail = &stem[stem.len() - 15..];
    let bytes = tail.as_bytes();
    if bytes[0] == b'-'
        && bytes[1..6].iter().all(|b| b.is_ascii_digit())
        && &bytes[6..10] == b"-of-"
        && bytes[10..15].iter().all(|b| b.is_ascii_digit())
    {
        let idx_str = &tail[1..6];
        idx_str.parse::<u32>().is_ok_and(|n| n > 1)
    } else {
        false
    }
}

/// Strips `-00001-of-0000N.gguf` returning `(prefix, total_shards)` when sharded.
pub(crate) fn parse_shard_info(file_name: &str) -> Option<(&str, u32, u32)> {
    let stem = file_name.strip_suffix(".gguf")?;
    if stem.len() <= 15 {
        return None;
    }
    let split_idx = stem.len() - 15;
    let tail = &stem[split_idx..];
    let bytes = tail.as_bytes();
    if bytes[0] == b'-'
        && bytes[1..6].iter().all(|b| b.is_ascii_digit())
        && &bytes[6..10] == b"-of-"
        && bytes[10..15].iter().all(|b| b.is_ascii_digit())
    {
        let idx = tail[1..6].parse::<u32>().ok()?;
        let total = tail[10..15].parse::<u32>().ok()?;
        Some((&stem[..split_idx], idx, total))
    } else {
        None
    }
}
