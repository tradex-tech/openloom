use std::collections::HashMap;
use std::fs::{self, File};
use std::io::{BufReader, Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};

use crate::error::AppError;
use crate::quant::{classify_quant_tier, extract_quant_label};
use crate::types::GgufMetadata;

const GGUF_MAGIC: &[u8; 4] = b"GGUF";

#[derive(Debug, Clone)]
enum MetaValue {
    UInt(u64),
    String(String),
    UIntArrayAvg(u32),
    Ignored,
}

#[derive(Default)]
struct TensorStats {
    non_expert_bytes: u64,
    expert_bytes_total: u64,
    embedding_and_output_bytes: u64,
}

/// Parses a GGUF v2/v3 file header and tensor descriptors without loading weights into RAM.
/// Automatically detects `*-XXXXX-of-YYYYY.gguf` sharded models and accumulates total size.
pub fn parse_gguf_file(path: &Path) -> Result<GgufMetadata, AppError> {
    if !path.exists() {
        return Err(AppError::Io(format!("File not found: {}", path.display())));
    }

    let own_size = fs::metadata(path)?.len();
    let shards = find_matching_shards(path);
    let (total_file_bytes, shard_count) = if shards.len() > 1 {
        let sum: u64 = shards
            .iter()
            .filter_map(|p| fs::metadata(p).ok().map(|m| m.len()))
            .sum();
        (sum.max(own_size), shards.len() as u32)
    } else {
        (own_size, 1)
    };

    let file = File::open(path)?;
    let mut reader = BufReader::with_capacity(64 * 1024, file);
    let mut meta = parse_gguf_reader(
        &mut reader,
        &path.to_string_lossy(),
        total_file_bytes,
        shard_count,
    )?;

    // For sharded models, accumulate tensor descriptor bytes across sibling shards too.
    if shards.len() > 1 {
        let mut total_stats = TensorStats {
            non_expert_bytes: meta.non_expert_bytes,
            expert_bytes_total: meta.expert_bytes_total,
            embedding_and_output_bytes: meta.embedding_and_output_bytes,
        };
        let canonical_self = fs::canonicalize(path).ok();
        for shard in &shards {
            if canonical_self.is_some() && fs::canonicalize(shard).ok() == canonical_self {
                continue;
            }
            if let Ok(f) = File::open(shard) {
                let mut r = BufReader::with_capacity(64 * 1024, f);
                if let Ok(s) = parse_tensor_stats_only(&mut r) {
                    total_stats.non_expert_bytes = total_stats
                        .non_expert_bytes
                        .saturating_add(s.non_expert_bytes);
                    total_stats.expert_bytes_total = total_stats
                        .expert_bytes_total
                        .saturating_add(s.expert_bytes_total);
                    total_stats.embedding_and_output_bytes = total_stats
                        .embedding_and_output_bytes
                        .saturating_add(s.embedding_and_output_bytes);
                }
            }
        }
        apply_tensor_stats(&mut meta, total_stats);
    }

    Ok(meta)
}

/// Parses GGUF v2/v3 metadata and tensor descriptors from any seekable reader.
pub fn parse_gguf_reader<R: Read + Seek>(
    reader: &mut R,
    file_path: &str,
    total_file_bytes: u64,
    shard_count: u32,
) -> Result<GgufMetadata, AppError> {
    let (version, tensor_count, metadata_kv_count) = read_header(reader)?;
    let mut kv_map: HashMap<String, MetaValue> = HashMap::new();

    for _ in 0..metadata_kv_count {
        let key = read_string(reader)?;
        let value_type = read_u32(reader)?;
        let wanted = is_wanted_key(&key);
        let value = read_or_skip_value(reader, value_type, wanted)?;
        if wanted {
            kv_map.insert(key, value);
        }
    }

    let stats = read_tensor_descriptors(reader, tensor_count)?;

    let architecture = get_string(&kv_map, "general.architecture").unwrap_or_default();
    let general_name = get_string(&kv_map, "general.name");
    let file_type = get_u64(&kv_map, "general.file_type").map(|v| v as u32);

    let block_count = get_u64(&kv_map, &format!("{architecture}.block_count"))
        .unwrap_or(0) as u32;
    let context_length = get_u64(&kv_map, &format!("{architecture}.context_length"))
        .unwrap_or(4096) as u32;
    let embedding_length = get_u64(&kv_map, &format!("{architecture}.embedding_length"))
        .unwrap_or(0) as u32;
    let head_count =
        get_u64(&kv_map, &format!("{architecture}.attention.head_count")).map(|v| v as u32);
    let head_count_kv =
        get_u32_or_avg(&kv_map, &format!("{architecture}.attention.head_count_kv"));

    let fallback_head_dim = match (embedding_length, head_count) {
        (emb, Some(hc)) if emb > 0 && hc > 0 => Some(emb / hc),
        _ => None,
    };
    let key_length = get_u64(&kv_map, &format!("{architecture}.attention.key_length"))
        .map(|v| v as u32)
        .or(fallback_head_dim);
    let value_length = get_u64(&kv_map, &format!("{architecture}.attention.value_length"))
        .map(|v| v as u32)
        .or(fallback_head_dim);

    let expert_count =
        get_u64(&kv_map, &format!("{architecture}.expert_count")).map(|v| v as u32);
    let expert_used_count =
        get_u64(&kv_map, &format!("{architecture}.expert_used_count")).map(|v| v as u32);

    let filename = Path::new(file_path)
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or(file_path);
    let quant_label = extract_quant_label(filename, file_type);
    let quant_quality_tier = classify_quant_tier(&format!("{quant_label} {filename}"));

    let mut meta = GgufMetadata {
        file_path: file_path.to_string(),
        general_name,
        architecture,
        file_type,
        quant_label,
        quant_quality_tier,
        gguf_version: version,
        tensor_count,
        metadata_kv_count,
        block_count,
        context_length,
        embedding_length,
        head_count,
        head_count_kv,
        key_length,
        value_length,
        expert_count,
        expert_used_count,
        is_moe: false,
        total_file_bytes,
        shard_count,
        non_expert_bytes: 0,
        expert_bytes_total: 0,
        embedding_and_output_bytes: 0,
        per_layer_expert_bytes: 0,
        per_layer_total_bytes: 0,
    };

    apply_tensor_stats(&mut meta, stats);
    Ok(meta)
}

fn apply_tensor_stats(meta: &mut GgufMetadata, stats: TensorStats) {
    meta.non_expert_bytes = stats.non_expert_bytes;
    meta.expert_bytes_total = stats.expert_bytes_total;
    meta.embedding_and_output_bytes = stats.embedding_and_output_bytes;
    meta.is_moe = meta.expert_count.unwrap_or(0) > 1 || meta.expert_bytes_total > 0;

    if meta.block_count > 0 {
        let blocks = meta.block_count as u64;
        meta.per_layer_expert_bytes = meta.expert_bytes_total / blocks;
        let tensor_total = meta.non_expert_bytes.saturating_add(meta.expert_bytes_total);
        let base_total = if tensor_total > 0 {
            tensor_total
        } else {
            meta.total_file_bytes
        };
        meta.per_layer_total_bytes =
            base_total.saturating_sub(meta.embedding_and_output_bytes) / blocks;
    }
}

fn parse_tensor_stats_only<R: Read + Seek>(reader: &mut R) -> Result<TensorStats, AppError> {
    let (_version, tensor_count, metadata_kv_count) = read_header(reader)?;
    for _ in 0..metadata_kv_count {
        skip_string(reader)?;
        let value_type = read_u32(reader)?;
        let _ = read_or_skip_value(reader, value_type, false)?;
    }
    read_tensor_descriptors(reader, tensor_count)
}

fn read_header<R: Read>(reader: &mut R) -> Result<(u32, u64, u64), AppError> {
    let mut magic = [0u8; 4];
    reader
        .read_exact(&mut magic)
        .map_err(|e| AppError::GgufInvalid(format!("Failed to read GGUF magic: {e}")))?;
    if &magic != GGUF_MAGIC {
        return Err(AppError::GgufInvalid(
            "File does not start with GGUF magic header".to_string(),
        ));
    }

    let version = read_u32(reader)?;
    if version != 2 && version != 3 {
        return Err(AppError::GgufUnsupportedVersion(version));
    }

    let tensor_count = read_u64(reader)?;
    let metadata_kv_count = read_u64(reader)?;
    Ok((version, tensor_count, metadata_kv_count))
}

fn read_tensor_descriptors<R: Read + Seek>(
    reader: &mut R,
    tensor_count: u64,
) -> Result<TensorStats, AppError> {
    let mut stats = TensorStats::default();
    for _ in 0..tensor_count {
        let name = read_string(reader)?;
        let n_dims = read_u32(reader)?;
        let mut elem_count: u64 = 1;
        for _ in 0..n_dims {
            let dim = read_u64(reader)?;
            elem_count = elem_count.saturating_mul(dim);
        }
        let ggml_type = read_u32(reader)?;
        // offset (u64) — skip
        skip_bytes(reader, 8)?;

        let byte_size = estimate_tensor_bytes(elem_count, ggml_type);
        let lower = name.to_ascii_lowercase();
        if lower.contains("_exps") || lower.contains(".experts.") {
            stats.expert_bytes_total = stats.expert_bytes_total.saturating_add(byte_size);
        } else {
            stats.non_expert_bytes = stats.non_expert_bytes.saturating_add(byte_size);
        }
        if lower.contains("token_embd")
            || lower == "output.weight"
            || lower == "output_norm.weight"
        {
            stats.embedding_and_output_bytes = stats
                .embedding_and_output_bytes
                .saturating_add(byte_size);
        }
    }
    Ok(stats)
}

fn is_wanted_key(key: &str) -> bool {
    matches!(
        key,
        "general.name" | "general.architecture" | "general.file_type"
    ) || key.ends_with(".block_count")
        || key.ends_with(".context_length")
        || key.ends_with(".embedding_length")
        || key.ends_with(".attention.head_count")
        || key.ends_with(".attention.head_count_kv")
        || key.ends_with(".attention.key_length")
        || key.ends_with(".attention.value_length")
        || key.ends_with(".expert_count")
        || key.ends_with(".expert_used_count")
}

fn read_or_skip_value<R: Read + Seek>(
    reader: &mut R,
    value_type: u32,
    wanted: bool,
) -> Result<MetaValue, AppError> {
    match value_type {
        // UINT8 / INT8 / BOOL
        0 | 1 | 7 => {
            if wanted {
                let mut b = [0u8; 1];
                reader.read_exact(&mut b)?;
                Ok(MetaValue::UInt(b[0] as u64))
            } else {
                skip_bytes(reader, 1)?;
                Ok(MetaValue::Ignored)
            }
        }
        // UINT16 / INT16
        2 | 3 => {
            if wanted {
                let mut b = [0u8; 2];
                reader.read_exact(&mut b)?;
                Ok(MetaValue::UInt(u16::from_le_bytes(b) as u64))
            } else {
                skip_bytes(reader, 2)?;
                Ok(MetaValue::Ignored)
            }
        }
        // UINT32 / INT32
        4 | 5 => {
            if wanted {
                Ok(MetaValue::UInt(read_u32(reader)? as u64))
            } else {
                skip_bytes(reader, 4)?;
                Ok(MetaValue::Ignored)
            }
        }
        // FLOAT32
        6 => {
            skip_bytes(reader, 4)?;
            Ok(MetaValue::Ignored)
        }
        // STRING
        8 => {
            if wanted {
                Ok(MetaValue::String(read_string(reader)?))
            } else {
                skip_string(reader)?;
                Ok(MetaValue::Ignored)
            }
        }
        // ARRAY
        9 => {
            let elem_type = read_u32(reader)?;
            let count = read_u64(reader)?;
            if wanted && matches!(elem_type, 4 | 5) && count > 0 {
                let mut sum: u128 = 0;
                for _ in 0..count {
                    sum += read_u32(reader)? as u128;
                }
                let avg = (sum / count as u128) as u32;
                Ok(MetaValue::UIntArrayAvg(avg))
            } else if elem_type == 8 {
                for _ in 0..count {
                    skip_string(reader)?;
                }
                Ok(MetaValue::Ignored)
            } else if let Some(elem_size) = scalar_type_size(elem_type) {
                skip_bytes(reader, count.saturating_mul(elem_size))?;
                Ok(MetaValue::Ignored)
            } else {
                // Nested array fallback
                for _ in 0..count {
                    let _ = read_or_skip_value(reader, elem_type, false)?;
                }
                Ok(MetaValue::Ignored)
            }
        }
        // UINT64 / INT64
        10 | 11 => {
            if wanted {
                Ok(MetaValue::UInt(read_u64(reader)?))
            } else {
                skip_bytes(reader, 8)?;
                Ok(MetaValue::Ignored)
            }
        }
        // FLOAT64
        12 => {
            skip_bytes(reader, 8)?;
            Ok(MetaValue::Ignored)
        }
        other => Err(AppError::GgufInvalid(format!(
            "Unknown GGUF metadata value type: {other}"
        ))),
    }
}

fn scalar_type_size(value_type: u32) -> Option<u64> {
    match value_type {
        0 | 1 | 7 => Some(1),
        2 | 3 => Some(2),
        4..=6 => Some(4),
        10..=12 => Some(8),
        _ => None,
    }
}

fn ggml_type_block_info(ggml_type: u32) -> (u64, u64) {
    // Returns (elements_per_block, bytes_per_block)
    match ggml_type {
        0 => (1, 4),      // F32
        1 => (1, 2),      // F16
        2 => (32, 18),    // Q4_0
        3 => (32, 20),    // Q4_1
        6 => (32, 22),    // Q5_0
        7 => (32, 24),    // Q5_1
        8 => (32, 34),    // Q8_0
        9 => (32, 36),    // Q8_1
        10 => (256, 84),  // Q2_K
        11 => (256, 110), // Q3_K
        12 => (256, 144), // Q4_K
        13 => (256, 176), // Q5_K
        14 => (256, 210), // Q6_K
        15 => (256, 292), // Q8_K
        16 => (256, 66),  // IQ2_XXS
        17 => (256, 74),  // IQ2_XS
        18 => (256, 98),  // IQ3_XXS
        19 => (256, 50),  // IQ1_S
        20 => (32, 18),   // IQ4_NL
        21 => (256, 110), // IQ3_S
        22 => (256, 82),  // IQ2_S
        23 => (256, 136), // IQ4_XS
        24 => (1, 1),     // I8
        25 => (1, 2),     // I16
        26 => (1, 4),     // I32
        27 => (1, 8),     // I64
        28 => (1, 8),     // F64
        29 => (256, 56),  // IQ1_M
        30 => (1, 2),     // BF16
        34 => (256, 54),  // TQ1_0
        35 => (256, 66),  // TQ2_0
        39 => (32, 17),   // MXFP4
        _ => (32, 18),    // Safe 4-bit fallback
    }
}

fn estimate_tensor_bytes(elem_count: u64, ggml_type: u32) -> u64 {
    let (block_elems, type_bytes) = ggml_type_block_info(ggml_type);
    let blocks = elem_count.div_ceil(block_elems);
    blocks.saturating_mul(type_bytes)
}

fn find_matching_shards(path: &Path) -> Vec<PathBuf> {
    let Some(file_name) = path.file_name().and_then(|s| s.to_str()) else {
        return Vec::new();
    };
    let Some(prefix) = shard_prefix(file_name) else {
        return Vec::new();
    };
    let Some(parent) = path.parent() else {
        return Vec::new();
    };
    let Ok(entries) = fs::read_dir(parent) else {
        return Vec::new();
    };

    let mut matched: Vec<PathBuf> = entries
        .filter_map(|e| e.ok())
        .map(|e| e.path())
        .filter(|p| {
            p.file_name()
                .and_then(|s| s.to_str())
                .and_then(shard_prefix)
                .is_some_and(|pref| pref == prefix)
        })
        .collect();
    matched.sort();
    matched
}

/// Extracts `<prefix>` from `<prefix>-00001-of-00004.gguf`.
fn shard_prefix(file_name: &str) -> Option<&str> {
    let stem = file_name.strip_suffix(".gguf")?;
    // Pattern: -XXXXX-of-YYYYY (15 chars)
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
        Some(&stem[..split_idx])
    } else {
        None
    }
}

fn get_string(map: &HashMap<String, MetaValue>, key: &str) -> Option<String> {
    match map.get(key) {
        Some(MetaValue::String(s)) => Some(s.clone()),
        _ => None,
    }
}

fn get_u64(map: &HashMap<String, MetaValue>, key: &str) -> Option<u64> {
    match map.get(key) {
        Some(MetaValue::UInt(v)) => Some(*v),
        _ => None,
    }
}

fn get_u32_or_avg(map: &HashMap<String, MetaValue>, key: &str) -> Option<u32> {
    match map.get(key) {
        Some(MetaValue::UInt(v)) => Some(*v as u32),
        Some(MetaValue::UIntArrayAvg(v)) => Some(*v),
        _ => None,
    }
}

fn read_u32<R: Read>(reader: &mut R) -> Result<u32, AppError> {
    let mut b = [0u8; 4];
    reader.read_exact(&mut b)?;
    Ok(u32::from_le_bytes(b))
}

fn read_u64<R: Read>(reader: &mut R) -> Result<u64, AppError> {
    let mut b = [0u8; 8];
    reader.read_exact(&mut b)?;
    Ok(u64::from_le_bytes(b))
}

fn read_string<R: Read>(reader: &mut R) -> Result<String, AppError> {
    let len = read_u64(reader)? as usize;
    if len > 16 * 1024 * 1024 {
        return Err(AppError::GgufInvalid(format!(
            "GGUF string length exceeds safety limit: {len}"
        )));
    }
    let mut buf = vec![0u8; len];
    reader.read_exact(&mut buf)?;
    Ok(String::from_utf8_lossy(&buf).into_owned())
}

fn skip_string<R: Read + Seek>(reader: &mut R) -> Result<(), AppError> {
    let len = read_u64(reader)?;
    skip_bytes(reader, len)
}

fn skip_bytes<R: Read + Seek>(reader: &mut R, len: u64) -> Result<(), AppError> {
    let offset = i64::try_from(len)
        .map_err(|_| AppError::GgufInvalid("Skip offset overflow".to_string()))?;
    reader.seek(SeekFrom::Current(offset))?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;
    use std::time::Instant;

    fn write_str(buf: &mut Vec<u8>, s: &str) {
        buf.extend_from_slice(&(s.len() as u64).to_le_bytes());
        buf.extend_from_slice(s.as_bytes());
    }

    fn write_kv_str(buf: &mut Vec<u8>, key: &str, val: &str) {
        write_str(buf, key);
        buf.extend_from_slice(&8u32.to_le_bytes());
        write_str(buf, val);
    }

    fn write_kv_u32(buf: &mut Vec<u8>, key: &str, val: u32) {
        write_str(buf, key);
        buf.extend_from_slice(&4u32.to_le_bytes());
        buf.extend_from_slice(&val.to_le_bytes());
    }

    fn write_kv_u32_array(buf: &mut Vec<u8>, key: &str, vals: &[u32]) {
        write_str(buf, key);
        buf.extend_from_slice(&9u32.to_le_bytes()); // ARRAY
        buf.extend_from_slice(&4u32.to_le_bytes()); // UINT32
        buf.extend_from_slice(&(vals.len() as u64).to_le_bytes());
        for v in vals {
            buf.extend_from_slice(&v.to_le_bytes());
        }
    }

    fn write_tensor(buf: &mut Vec<u8>, name: &str, dims: &[u64], ggml_type: u32) {
        write_str(buf, name);
        buf.extend_from_slice(&(dims.len() as u32).to_le_bytes());
        for d in dims {
            buf.extend_from_slice(&d.to_le_bytes());
        }
        buf.extend_from_slice(&ggml_type.to_le_bytes());
        buf.extend_from_slice(&0u64.to_le_bytes());
    }

    fn build_synthetic_gguf(version: u32, is_moe: bool, array_kv_heads: bool) -> Vec<u8> {
        let mut buf = Vec::new();
        buf.extend_from_slice(b"GGUF");
        buf.extend_from_slice(&version.to_le_bytes());
        let tensor_count: u64 = if is_moe { 4 } else { 3 };
        let kv_count: u64 = if is_moe { 9 } else { 7 };
        buf.extend_from_slice(&tensor_count.to_le_bytes());
        buf.extend_from_slice(&kv_count.to_le_bytes());

        write_kv_str(&mut buf, "general.architecture", "qwen3");
        write_kv_str(&mut buf, "general.name", "Synthetic Qwen3");
        write_kv_u32(&mut buf, "qwen3.block_count", 32);
        write_kv_u32(&mut buf, "qwen3.context_length", 32768);
        write_kv_u32(&mut buf, "qwen3.embedding_length", 4096);
        write_kv_u32(&mut buf, "qwen3.attention.head_count", 32);
        if array_kv_heads {
            write_kv_u32_array(&mut buf, "qwen3.attention.head_count_kv", &[8, 8, 8, 8]);
        } else {
            write_kv_u32(&mut buf, "qwen3.attention.head_count_kv", 8);
        }
        if is_moe {
            write_kv_u32(&mut buf, "qwen3.expert_count", 128);
            write_kv_u32(&mut buf, "qwen3.expert_used_count", 8);
        }

        write_tensor(&mut buf, "token_embd.weight", &[4096, 151936], 12); // Q4_K
        write_tensor(&mut buf, "blk.0.attn_q.weight", &[4096, 4096], 12);
        write_tensor(&mut buf, "output.weight", &[4096, 151936], 14); // Q6_K
        if is_moe {
            write_tensor(&mut buf, "blk.0.ffn_gate_exps.weight", &[4096, 1024, 128], 12);
        }
        buf
    }

    #[test]
    fn parses_synthetic_dense_gguf_under_5ms() {
        let data = build_synthetic_gguf(3, false, false);
        let start = Instant::now();
        let meta = parse_gguf_reader(
            &mut Cursor::new(&data),
            "models/Qwen3-8B-Q4_K_M.gguf",
            5_000_000_000,
            1,
        )
        .expect("dense parse should succeed");
        let elapsed_ms = start.elapsed().as_secs_f64() * 1000.0;

        assert!(elapsed_ms < 5.0, "parse took {elapsed_ms:.2} ms");
        assert_eq!(meta.gguf_version, 3);
        assert_eq!(meta.architecture, "qwen3");
        assert_eq!(meta.block_count, 32);
        assert_eq!(meta.head_count_kv, Some(8));
        assert_eq!(meta.key_length, Some(128));
        assert!(!meta.is_moe);
        assert_eq!(meta.expert_bytes_total, 0);
        assert!(meta.non_expert_bytes > 0);
        assert_eq!(meta.quant_label, "Q4_K_M");
    }

    #[test]
    fn parses_synthetic_moe_gguf_v2_with_array_head_count_kv() {
        let data = build_synthetic_gguf(2, true, true);
        let meta = parse_gguf_reader(
            &mut Cursor::new(&data),
            "models/Qwen3-30B-A3B-UD-Q4_K_M.gguf",
            17_500_000_000,
            1,
        )
        .expect("moe parse should succeed");

        assert_eq!(meta.gguf_version, 2);
        assert!(meta.is_moe);
        assert_eq!(meta.expert_count, Some(128));
        assert_eq!(meta.expert_used_count, Some(8));
        assert_eq!(meta.head_count_kv, Some(8));
        assert!(meta.expert_bytes_total > 0);
        assert!(meta.per_layer_expert_bytes > 0);
    }

    #[test]
    fn rejects_unsupported_gguf_version() {
        let mut data = Vec::new();
        data.extend_from_slice(b"GGUF");
        data.extend_from_slice(&1u32.to_le_bytes());
        data.extend_from_slice(&0u64.to_le_bytes());
        data.extend_from_slice(&0u64.to_le_bytes());
        let err = parse_gguf_reader(&mut Cursor::new(&data), "bad.gguf", 100, 1)
            .expect_err("version 1 should fail");
        assert_eq!(err.code(), "ERR_GGUF_UNSUPPORTED_VERSION");
    }

    #[test]
    fn rejects_invalid_magic() {
        let err = parse_gguf_reader(&mut Cursor::new(b"NOPE1234567890123456"), "bad.gguf", 100, 1)
            .expect_err("bad magic should fail");
        assert_eq!(err.code(), "ERR_GGUF_INVALID");
    }

    #[test]
    fn detects_and_sums_sharded_files() {
        let dir = std::env::temp_dir().join(format!("openloom_shard_test_{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();

        let s1_path = dir.join("model-00001-of-00002.gguf");
        let s2_path = dir.join("model-00002-of-00002.gguf");
        let data1 = build_synthetic_gguf(3, false, false);
        let mut data2 = vec![0u8; 4096];
        // Write valid header for shard 2 with 0 kv / 0 tensors
        data2[..4].copy_from_slice(b"GGUF");
        data2[4..8].copy_from_slice(&3u32.to_le_bytes());
        data2[8..16].copy_from_slice(&0u64.to_le_bytes());
        data2[16..24].copy_from_slice(&0u64.to_le_bytes());
        fs::write(&s1_path, &data1).unwrap();
        fs::write(&s2_path, &data2).unwrap();

        let meta = parse_gguf_file(&s1_path).expect("sharded parse should succeed");
        assert_eq!(meta.shard_count, 2);
        assert_eq!(meta.total_file_bytes, (data1.len() + data2.len()) as u64);

        let _ = fs::remove_dir_all(&dir);
    }
}
