use std::fs;
use std::io::Cursor;
use std::path::{Path, PathBuf};

use base64::engine::general_purpose::STANDARD as BASE64;
use base64::Engine as _;
use image::imageops::FilterType;
use image::{ImageFormat, ImageReader};
use openloom_core::{AppError, StudioOperation};
use uuid::Uuid;

use crate::hardware::current_timestamp_ms;

const INBOX_DIR: &str = "inbox";
const THUMBS_DIR: &str = ".thumbs";
const DEFAULT_THUMB_MAX_DIM: u32 = 384;

const WINDOWS_RESERVED_NAMES: &[&str] = &[
    "CON", "PRN", "AUX", "NUL", "COM1", "COM2", "COM3", "COM4", "COM5", "COM6", "COM7", "COM8",
    "COM9", "LPT1", "LPT2", "LPT3", "LPT4", "LPT5", "LPT6", "LPT7", "LPT8", "LPT9",
];

#[derive(Debug, Clone)]
pub struct SavedImageFile {
    pub file_path: PathBuf,
    pub thumb_path: PathBuf,
    pub width: u32,
    pub height: u32,
    pub file_size_bytes: u64,
    pub mime_type: String,
}

/// Manages Studio physical subdirectories (`inbox/`, `<collection>/`, `.thumbs/`),
/// safe naming, thumbnails, atomic moves, and clipboard Base64 imports.
pub struct StudioStorage;

impl StudioStorage {
    pub fn ensure_layout(root: &Path) -> Result<(PathBuf, PathBuf), AppError> {
        let inbox = root.join(INBOX_DIR);
        let thumbs = root.join(THUMBS_DIR);
        fs::create_dir_all(&inbox)?;
        fs::create_dir_all(&thumbs)?;
        Ok((inbox, thumbs))
    }

    /// Preserves Unicode/Chinese names while removing Windows illegal path characters.
    pub fn sanitize_folder_name(name: &str) -> String {
        let cleaned: String = name
            .chars()
            .filter(|c| !matches!(c, '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*') && !c.is_control())
            .collect();
        let trimmed = cleaned.trim().trim_matches('.').trim();
        if trimmed.is_empty() {
            return "collection".to_string();
        }
        let upper = trimmed.to_ascii_uppercase();
        if WINDOWS_RESERVED_NAMES.contains(&upper.as_str()) {
            return format!("{trimmed}_dir");
        }
        trimmed.to_string()
    }

    pub fn build_asset_filename(operation: StudioOperation, short_id: &str, ext: &str) -> String {
        let ext_clean = ext.trim_start_matches('.').to_ascii_lowercase();
        let ts = current_timestamp_ms();
        let op = operation.as_str();
        let sid: String = short_id
            .chars()
            .filter(|c| c.is_ascii_alphanumeric())
            .take(8)
            .collect();
        format!("{ts}_{op}_{sid}.{ext_clean}")
    }

    pub fn generate_thumbnail(
        source_path: &Path,
        thumbs_dir: &Path,
        asset_id: &str,
        max_dim: u32,
    ) -> Result<PathBuf, AppError> {
        fs::create_dir_all(thumbs_dir)?;
        let img = ImageReader::open(source_path)
            .map_err(|e| AppError::Io(format!("Failed opening image for thumbnail: {e}")))?
            .with_guessed_format()
            .map_err(|e| AppError::InvalidArgument(format!("Unrecognized image format: {e}")))?
            .decode()
            .map_err(|e| AppError::InvalidArgument(format!("Failed decoding image: {e}")))?;

        let thumb = if img.width() > max_dim || img.height() > max_dim {
            img.resize(max_dim, max_dim, FilterType::Triangle)
        } else {
            img
        };

        let out_path = thumbs_dir.join(format!("{asset_id}.png"));
        thumb
            .save_with_format(&out_path, ImageFormat::Png)
            .map_err(|e| AppError::Io(format!("Failed saving thumbnail: {e}")))?;
        Ok(out_path)
    }

    pub fn save_image_bytes(
        root: &Path,
        folder_name: Option<&str>,
        asset_id: &str,
        operation: StudioOperation,
        bytes: &[u8],
        ext: &str,
    ) -> Result<SavedImageFile, AppError> {
        let (inbox, thumbs) = Self::ensure_layout(root)?;
        let target_dir = match folder_name {
            Some(f) if !f.trim().is_empty() => {
                let d = root.join(Self::sanitize_folder_name(f));
                fs::create_dir_all(&d)?;
                d
            }
            _ => inbox,
        };

        let reader = ImageReader::new(Cursor::new(bytes))
            .with_guessed_format()
            .map_err(|e| AppError::InvalidArgument(format!("Unrecognized image format: {e}")))?;
        let fmt = reader.format();
        let (width, height) = reader
            .into_dimensions()
            .map_err(|e| AppError::InvalidArgument(format!("Invalid image bytes: {e}")))?;

        let resolved_ext = if !ext.trim().is_empty() {
            ext.trim().trim_start_matches('.').to_ascii_lowercase()
        } else {
            match fmt {
                Some(ImageFormat::Jpeg) => "jpg".to_string(),
                Some(ImageFormat::WebP) => "webp".to_string(),
                _ => "png".to_string(),
            }
        };
        let mime_type = match resolved_ext.as_str() {
            "jpg" | "jpeg" => "image/jpeg",
            "webp" => "image/webp",
            _ => "image/png",
        }
        .to_string();

        let filename = Self::build_asset_filename(operation, asset_id, &resolved_ext);
        let file_path = target_dir.join(filename);
        fs::write(&file_path, bytes)?;
        let thumb_path = Self::generate_thumbnail(&file_path, &thumbs, asset_id, DEFAULT_THUMB_MAX_DIM)?;

        Ok(SavedImageFile {
            file_path,
            thumb_path,
            width,
            height,
            file_size_bytes: bytes.len() as u64,
            mime_type,
        })
    }

    pub fn import_image_from_base64(
        root: &Path,
        folder_name: Option<&str>,
        asset_id: &str,
        data_or_base64: &str,
        mime_type: Option<&str>,
    ) -> Result<SavedImageFile, AppError> {
        let (detected_mime, raw_b64) = if let Some(rest) = data_or_base64.strip_prefix("data:") {
            let Some((meta, payload)) = rest.split_once(',') else {
                return Err(AppError::InvalidArgument("Invalid data URL format".to_string()));
            };
            let mime = meta.split(';').next().unwrap_or("image/png");
            (Some(mime), payload)
        } else {
            (mime_type, data_or_base64)
        };

        let bytes = BASE64
            .decode(raw_b64.trim())
            .map_err(|e| AppError::InvalidArgument(format!("Invalid base64 image payload: {e}")))?;

        let ext = match detected_mime.unwrap_or("image/png") {
            "image/jpeg" | "image/jpg" => "jpg",
            "image/webp" => "webp",
            _ => "png",
        };

        Self::save_image_bytes(
            root,
            folder_name,
            asset_id,
            StudioOperation::Import,
            &bytes,
            ext,
        )
    }

    pub fn move_asset_file(
        current_path: &Path,
        root: &Path,
        target_folder_name: Option<&str>,
    ) -> Result<PathBuf, AppError> {
        let (inbox, _) = Self::ensure_layout(root)?;
        let target_dir = match target_folder_name {
            Some(f) if !f.trim().is_empty() => {
                let d = root.join(Self::sanitize_folder_name(f));
                fs::create_dir_all(&d)?;
                d
            }
            _ => inbox,
        };

        let file_name = current_path
            .file_name()
            .ok_or_else(|| AppError::InvalidArgument("Asset path has no file name".to_string()))?;
        let mut dest = target_dir.join(file_name);

        if dest == current_path {
            return Ok(dest);
        }

        if dest.exists() {
            let stem = current_path
                .file_stem()
                .and_then(|s| s.to_str())
                .unwrap_or("asset");
            let ext = current_path
                .extension()
                .and_then(|s| s.to_str())
                .unwrap_or("png");
            let suffix: String = Uuid::new_v4().simple().to_string().chars().take(6).collect();
            dest = target_dir.join(format!("{stem}_{suffix}.{ext}"));
        }

        if fs::rename(current_path, &dest).is_err() {
            fs::copy(current_path, &dest)?;
            fs::remove_file(current_path)?;
        }
        Ok(dest)
    }

    pub fn rename_collection_dir(
        root: &Path,
        old_folder: &str,
        new_folder: &str,
    ) -> Result<PathBuf, AppError> {
        let old_dir = root.join(Self::sanitize_folder_name(old_folder));
        let new_dir = root.join(Self::sanitize_folder_name(new_folder));
        if old_dir == new_dir {
            fs::create_dir_all(&new_dir)?;
            return Ok(new_dir);
        }
        if new_dir.exists() {
            return Err(AppError::InvalidArgument(
                "Target collection folder already exists".to_string(),
            ));
        }
        if old_dir.exists() {
            fs::rename(&old_dir, &new_dir)?;
        } else {
            fs::create_dir_all(&new_dir)?;
        }
        Ok(new_dir)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::{ImageBuffer, Rgba};

    fn make_test_png_bytes(width: u32, height: u32) -> Vec<u8> {
        let img: ImageBuffer<Rgba<u8>, Vec<u8>> =
            ImageBuffer::from_fn(width, height, |x, y| Rgba([(x % 255) as u8, (y % 255) as u8, 128, 255]));
        let mut out = Cursor::new(Vec::new());
        img.write_to(&mut out, ImageFormat::Png).unwrap();
        out.into_inner()
    }

    #[test]
    fn sanitizes_unicode_and_illegal_windows_folder_names() {
        assert_eq!(StudioStorage::sanitize_folder_name("新品海報"), "新品海報");
        assert_eq!(StudioStorage::sanitize_folder_name("a<b>c:d/e\\f|g?h*"), "abcdefgh");
        assert_eq!(StudioStorage::sanitize_folder_name("CON"), "CON_dir");
        assert_eq!(StudioStorage::sanitize_folder_name(" ... "), "collection");
    }

    #[test]
    fn saves_moves_renames_and_imports_base64_with_thumbnails() {
        let root = std::env::temp_dir().join(format!("openloom_studio_storage_test_{}", Uuid::new_v4().simple()));
        let png = make_test_png_bytes(600, 400);

        let saved = StudioStorage::save_image_bytes(&root, None, "asset001", StudioOperation::T2i, &png, "png").unwrap();
        assert!(saved.file_path.exists());
        assert!(saved.thumb_path.exists());
        assert_eq!(saved.width, 600);
        assert_eq!(saved.height, 400);
        assert_eq!(saved.mime_type, "image/png");

        let moved = StudioStorage::move_asset_file(&saved.file_path, &root, Some("簡報配圖")).unwrap();
        assert!(moved.exists());
        assert!(!saved.file_path.exists());
        assert!(moved.to_string_lossy().contains("簡報配圖"));

        let renamed_dir = StudioStorage::rename_collection_dir(&root, "簡報配圖", "新品發布").unwrap();
        assert!(renamed_dir.exists());

        let b64 = format!("data:image/png;base64,{}", BASE64.encode(&png));
        let imported = StudioStorage::import_image_from_base64(&root, Some("新品發布"), "asset002", &b64, None).unwrap();
        assert!(imported.file_path.exists());
        assert!(imported.thumb_path.exists());

        let _ = fs::remove_dir_all(&root);
    }
}
