use std::io::Cursor;

use base64::engine::general_purpose::STANDARD as BASE64;
use base64::Engine as _;
use image::codecs::jpeg::JpegEncoder;
use image::imageops::{self, FilterType};
use image::{DynamicImage, GrayImage, ImageFormat, ImageReader, Luma, Rgba, RgbaImage};
use openloom_core::{AppError, OutpaintSpec, QuickEditOps};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RoiRect {
    pub x: u32,
    pub y: u32,
    pub width: u32,
    pub height: u32,
}

/// Decodes a PNG/image Base64 mask (raw Base64 or data URL) into a grayscale mask
/// aligned to `(expected_width, expected_height)`. Uses luminance when opaque,
/// otherwise prefers the alpha channel so transparent brush layers work cleanly.
pub fn decode_mask_base64(
    mask_base64: &str,
    expected_width: u32,
    expected_height: u32,
) -> Result<GrayImage, AppError> {
    let raw = if let Some(rest) = mask_base64.strip_prefix("data:") {
        let Some((_, payload)) = rest.split_once(',') else {
            return Err(AppError::InvalidArgument("Invalid mask data URL".to_string()));
        };
        payload
    } else {
        mask_base64
    };

    let bytes = BASE64
        .decode(raw.trim())
        .map_err(|e| AppError::InvalidArgument(format!("Invalid mask base64: {e}")))?;

    let decoded = ImageReader::new(Cursor::new(&bytes))
        .with_guessed_format()
        .map_err(|e| AppError::InvalidArgument(format!("Unrecognized mask format: {e}")))?
        .decode()
        .map_err(|e| AppError::InvalidArgument(format!("Failed decoding mask image: {e}")))?
        .to_rgba8();

    let resized = if decoded.width() != expected_width || decoded.height() != expected_height {
        imageops::resize(&decoded, expected_width, expected_height, FilterType::Nearest)
    } else {
        decoded
    };

    let has_transparency = resized.pixels().any(|p| p[3] < 250);
    let mask = GrayImage::from_fn(expected_width, expected_height, |x, y| {
        let p = resized.get_pixel(x, y);
        let v = if has_transparency {
            p[3]
        } else {
            // Standard perceived luminance for grayscale/BW masks.
            ((0.299 * p[0] as f32) + (0.587 * p[1] as f32) + (0.114 * p[2] as f32)).round() as u8
        };
        Luma([v])
    });
    Ok(mask)
}

/// Computes an aligned context ROI bounding box around all non-zero mask pixels.
/// Returns `None` if the mask is completely empty.
pub fn compute_mask_roi(
    mask: &GrayImage,
    padding_ratio: f32,
    align: u32,
) -> Option<RoiRect> {
    let img_w = mask.width();
    let img_h = mask.height();
    if img_w == 0 || img_h == 0 {
        return None;
    }

    let mut min_x = img_w;
    let mut min_y = img_h;
    let mut max_x = 0u32;
    let mut max_y = 0u32;
    let mut found = false;

    for (x, y, px) in mask.enumerate_pixels() {
        if px[0] > 0 {
            found = true;
            if x < min_x {
                min_x = x;
            }
            if y < min_y {
                min_y = y;
            }
            if x > max_x {
                max_x = x;
            }
            if y > max_y {
                max_y = y;
            }
        }
    }

    if !found {
        return None;
    }

    let box_w = max_x - min_x + 1;
    let box_h = max_y - min_y + 1;
    let pad_x = ((box_w as f32 * padding_ratio).round() as u32).max(64);
    let pad_y = ((box_h as f32 * padding_ratio).round() as u32).max(64);

    let mut x0 = min_x.saturating_sub(pad_x);
    let mut y0 = min_y.saturating_sub(pad_y);
    let mut x1 = max_x.saturating_add(pad_x + 1).min(img_w);
    let mut y1 = max_y.saturating_add(pad_y + 1).min(img_h);

    let align = align.max(1);
    let mut w = (x1 - x0).max(align).min(img_w);
    let mut h = (y1 - y0).max(align).min(img_h);

    if w < img_w {
        let rem = w % align;
        if rem != 0 {
            let add = align - rem;
            w = (w + add).min(img_w);
        }
    }
    if h < img_h {
        let rem = h % align;
        if rem != 0 {
            let add = align - rem;
            h = (h + add).min(img_h);
        }
    }

    if x0 + w > img_w {
        x0 = img_w - w;
    }
    if y0 + h > img_h {
        y0 = img_h - h;
    }
    x1 = x0 + w;
    y1 = y0 + h;

    Some(RoiRect {
        x: x0,
        y: y0,
        width: x1 - x0,
        height: y1 - y0,
    })
}

/// Applies separable 2D Gaussian blur feathering to a grayscale mask.
/// Pixels strictly outside the kernel radius around any non-zero mask pixel remain exact `0`.
pub fn feather_mask(mask: &GrayImage, feather_px: u32) -> GrayImage {
    if feather_px == 0 {
        return mask.clone();
    }
    let w = mask.width();
    let h = mask.height();
    let radius = feather_px as i32;
    let sigma = (feather_px as f32 / 2.0).max(1.0);
    let two_sigma_sq = 2.0 * sigma * sigma;

    let mut kernel = Vec::with_capacity((radius * 2 + 1) as usize);
    let mut sum = 0.0f32;
    for i in -radius..=radius {
        let val = (-(i * i) as f32 / two_sigma_sq).exp();
        kernel.push(val);
        sum += val;
    }
    for v in &mut kernel {
        *v /= sum;
    }

    // Horizontal pass.
    let mut temp = vec![0.0f32; (w * h) as usize];
    for y in 0..h {
        let row_off = (y * w) as usize;
        for x in 0..w {
            let mut acc = 0.0f32;
            for (k_idx, &weight) in kernel.iter().enumerate() {
                let sx = (x as i32 + k_idx as i32 - radius).clamp(0, w as i32 - 1) as u32;
                acc += mask.get_pixel(sx, y)[0] as f32 * weight;
            }
            temp[row_off + x as usize] = acc;
        }
    }

    // Vertical pass.
    let mut out = GrayImage::new(w, h);
    for y in 0..h {
        for x in 0..w {
            let mut acc = 0.0f32;
            for (k_idx, &weight) in kernel.iter().enumerate() {
                let sy = (y as i32 + k_idx as i32 - radius).clamp(0, h as i32 - 1) as u32;
                acc += temp[(sy * w + x) as usize] * weight;
            }
            // Threshold sub-0.5 rounding noise to exact 0 to preserve untouched pixels strictly.
            let v = if acc < 0.5 { 0 } else { acc.round().clamp(0.0, 255.0) as u8 };
            out.put_pixel(x, y, Luma([v]));
        }
    }
    out
}

/// Composites an edited ROI image back onto the original full-resolution image using a
/// Gaussian-feathered mask.
///
/// **Invariant**: Every pixel outside `roi` or where `feathered_mask == 0` is copied
/// verbatim (bit-for-bit identical) from `original`.
pub fn composite_roi_feathered(
    original: &RgbaImage,
    edited_roi: &RgbaImage,
    full_mask: &GrayImage,
    roi: RoiRect,
    feather_px: u32,
) -> RgbaImage {
    let fitted_roi = if edited_roi.width() != roi.width || edited_roi.height() != roi.height {
        imageops::resize(edited_roi, roi.width, roi.height, FilterType::Lanczos3)
    } else {
        edited_roi.clone()
    };

    let feathered = feather_mask(full_mask, feather_px);
    let mut out = original.clone();

    let end_x = roi.x.saturating_add(roi.width).min(original.width());
    let end_y = roi.y.saturating_add(roi.height).min(original.height());

    for y in roi.y..end_y {
        for x in roi.x..end_x {
            let alpha_u8 = feathered.get_pixel(x, y)[0];
            if alpha_u8 == 0 {
                // Keep original pixel verbatim (bit-for-bit unchanged).
                continue;
            }
            let new_px = fitted_roi.get_pixel(x - roi.x, y - roi.y);
            if alpha_u8 == 255 {
                out.put_pixel(x, y, *new_px);
            } else {
                let orig_px = original.get_pixel(x, y);
                let a = alpha_u8 as f32 / 255.0;
                let inv = 1.0 - a;
                let r = (new_px[0] as f32 * a + orig_px[0] as f32 * inv).round().clamp(0.0, 255.0) as u8;
                let g = (new_px[1] as f32 * a + orig_px[1] as f32 * inv).round().clamp(0.0, 255.0) as u8;
                let b = (new_px[2] as f32 * a + orig_px[2] as f32 * inv).round().clamp(0.0, 255.0) as u8;
                let al = (new_px[3] as f32 * a + orig_px[3] as f32 * inv).round().clamp(0.0, 255.0) as u8;
                out.put_pixel(x, y, Rgba([r, g, b, al]));
            }
        }
    }
    out
}

/// Builds an expanded canvas initialized with edge-clamped blurred borders and
/// an accompanying outpaint mask (`255` = generate, `0` = preserve original core).
pub fn prepare_outpaint_canvas(
    original: &RgbaImage,
    spec: &OutpaintSpec,
) -> Result<(RgbaImage, GrayImage), AppError> {
    let orig_w = original.width();
    let orig_h = original.height();
    if spec.target_width == 0 || spec.target_height == 0 {
        return Err(AppError::InvalidArgument(
            "Outpaint target dimensions must be greater than zero".to_string(),
        ));
    }
    if spec.offset_x.saturating_add(orig_w) > spec.target_width
        || spec.offset_y.saturating_add(orig_h) > spec.target_height
    {
        return Err(AppError::InvalidArgument(
            "Original image does not fit inside outpaint target canvas at given offsets".to_string(),
        ));
    }

    let mut bg = RgbaImage::from_fn(spec.target_width, spec.target_height, |x, y| {
        let sx = x.saturating_sub(spec.offset_x).min(orig_w.saturating_sub(1));
        let sy = y.saturating_sub(spec.offset_y).min(orig_h.saturating_sub(1));
        *original.get_pixel(sx, sy)
    });
    bg = imageops::blur(&bg, 8.0);
    imageops::overlay(&mut bg, original, spec.offset_x as i64, spec.offset_y as i64);

    let overlap = spec
        .overlap_px
        .min(orig_w / 4)
        .min(orig_h / 4);
    let core_x0 = spec.offset_x + overlap;
    let core_y0 = spec.offset_y + overlap;
    let core_x1 = spec.offset_x + orig_w - overlap;
    let core_y1 = spec.offset_y + orig_h - overlap;

    let mask = GrayImage::from_fn(spec.target_width, spec.target_height, |x, y| {
        if x >= core_x0 && x < core_x1 && y >= core_y0 && y < core_y1 {
            Luma([0])
        } else {
            Luma([255])
        }
    });

    Ok((bg, mask))
}

/// Restores sharp original subject pixels back into the center of a generated outpaint canvas
/// with a feathered inner overlap transition so the subject suffers zero quality loss.
pub fn restore_outpaint_center(
    original: &RgbaImage,
    generated: &RgbaImage,
    spec: &OutpaintSpec,
) -> RgbaImage {
    let mut out = if generated.width() != spec.target_width || generated.height() != spec.target_height {
        imageops::resize(generated, spec.target_width, spec.target_height, FilterType::Lanczos3)
    } else {
        generated.clone()
    };

    let orig_w = original.width();
    let orig_h = original.height();
    let overlap = spec.overlap_px.min(orig_w / 4).min(orig_h / 4);

    for oy in 0..orig_h {
        let cy = spec.offset_y + oy;
        if cy >= out.height() {
            continue;
        }
        for ox in 0..orig_w {
            let cx = spec.offset_x + ox;
            if cx >= out.width() {
                continue;
            }
            let dist_x = ox.min(orig_w.saturating_sub(1).saturating_sub(ox));
            let dist_y = oy.min(orig_h.saturating_sub(1).saturating_sub(oy));
            let min_dist = dist_x.min(dist_y);

            let orig_px = original.get_pixel(ox, oy);
            if overlap == 0 || min_dist >= overlap {
                // Inner subject zone stays bit-for-bit identical.
                out.put_pixel(cx, cy, *orig_px);
            } else {
                let gen_px = out.get_pixel(cx, cy);
                let a = (min_dist as f32 / overlap as f32).clamp(0.0, 1.0);
                let inv = 1.0 - a;
                let r = (orig_px[0] as f32 * a + gen_px[0] as f32 * inv).round().clamp(0.0, 255.0) as u8;
                let g = (orig_px[1] as f32 * a + gen_px[1] as f32 * inv).round().clamp(0.0, 255.0) as u8;
                let b = (orig_px[2] as f32 * a + gen_px[2] as f32 * inv).round().clamp(0.0, 255.0) as u8;
                let al = (orig_px[3] as f32 * a + gen_px[3] as f32 * inv).round().clamp(0.0, 255.0) as u8;
                out.put_pixel(cx, cy, Rgba([r, g, b, al]));
            }
        }
    }
    out
}

/// Parses `#RRGGBB` or `RRGGBB` hex string into `[R, G, B]`.
pub fn parse_hex_color(hex: &str) -> Result<[u8; 3], AppError> {
    let clean = hex.trim().trim_start_matches('#');
    if clean.len() != 6 {
        return Err(AppError::InvalidArgument(format!("Invalid hex color: {hex}")));
    }
    let r = u8::from_str_radix(&clean[0..2], 16)
        .map_err(|_| AppError::InvalidArgument(format!("Invalid hex color: {hex}")))?;
    let g = u8::from_str_radix(&clean[2..4], 16)
        .map_err(|_| AppError::InvalidArgument(format!("Invalid hex color: {hex}")))?;
    let b = u8::from_str_radix(&clean[4..6], 16)
        .map_err(|_| AppError::InvalidArgument(format!("Invalid hex color: {hex}")))?;
    Ok([r, g, b])
}

/// Applies pure-Rust quick edits (crop, resize, solid background fill, format/quality encoding).
/// Returns `(encoded_bytes, extension, width, height)`.
pub fn apply_quick_edit(
    source: &RgbaImage,
    ops: &QuickEditOps,
) -> Result<(Vec<u8>, String, u32, u32), AppError> {
    let mut img = source.clone();

    // 1. Optional crop (clamped safely to image bounds).
    if let (Some(cw), Some(ch)) = (ops.crop_width, ops.crop_height) {
        if cw > 0 && ch > 0 {
            let cx = ops.crop_x.unwrap_or(0).min(img.width().saturating_sub(1));
            let cy = ops.crop_y.unwrap_or(0).min(img.height().saturating_sub(1));
            let w = cw.min(img.width() - cx).max(1);
            let h = ch.min(img.height() - cy).max(1);
            img = imageops::crop_imm(&img, cx, cy, w, h).to_image();
        }
    }

    // 2. Optional resize (preserves aspect ratio when only one dimension is provided).
    match (ops.resize_width, ops.resize_height) {
        (Some(rw), Some(rh)) if rw > 0 && rh > 0 => {
            img = imageops::resize(&img, rw, rh, FilterType::Lanczos3);
        }
        (Some(rw), None) if rw > 0 => {
            let ratio = rw as f32 / img.width().max(1) as f32;
            let rh = (img.height() as f32 * ratio).round().max(1.0) as u32;
            img = imageops::resize(&img, rw, rh, FilterType::Lanczos3);
        }
        (None, Some(rh)) if rh > 0 => {
            let ratio = rh as f32 / img.height().max(1) as f32;
            let rw = (img.width() as f32 * ratio).round().max(1.0) as u32;
            img = imageops::resize(&img, rw, rh, FilterType::Lanczos3);
        }
        _ => {}
    }

    // 3. Optional solid background color fill.
    if let Some(hex) = ops.bg_fill_hex.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        let [br, bg, bb] = parse_hex_color(hex)?;
        for px in img.pixels_mut() {
            let a = px[3] as f32 / 255.0;
            let inv = 1.0 - a;
            px[0] = (px[0] as f32 * a + br as f32 * inv).round().clamp(0.0, 255.0) as u8;
            px[1] = (px[1] as f32 * a + bg as f32 * inv).round().clamp(0.0, 255.0) as u8;
            px[2] = (px[2] as f32 * a + bb as f32 * inv).round().clamp(0.0, 255.0) as u8;
            px[3] = 255;
        }
    }

    let out_w = img.width();
    let out_h = img.height();
    let fmt = ops
        .output_format
        .as_deref()
        .unwrap_or("png")
        .trim()
        .to_ascii_lowercase();
    let quality = ops.quality.unwrap_or(90).clamp(1, 100);

    let (bytes, ext) = encode_image_bytes(&img, &fmt, quality)?;
    Ok((bytes, ext, out_w, out_h))
}

/// Encodes an `RgbaImage` to PNG, JPEG, or WebP bytes.
pub fn encode_image_bytes(
    img: &RgbaImage,
    format: &str,
    quality: u8,
) -> Result<(Vec<u8>, String), AppError> {
    let mut buf = Cursor::new(Vec::new());
    match format {
        "jpg" | "jpeg" => {
            let rgb = DynamicImage::ImageRgba8(img.clone()).to_rgb8();
            let mut enc = JpegEncoder::new_with_quality(&mut buf, quality);
            enc.encode_image(&DynamicImage::ImageRgb8(rgb))
                .map_err(|e| AppError::Internal(format!("JPEG encode failed: {e}")))?;
            Ok((buf.into_inner(), "jpg".to_string()))
        }
        "webp" => {
            img.write_to(&mut buf, ImageFormat::WebP)
                .map_err(|e| AppError::Internal(format!("WebP encode failed: {e}")))?;
            Ok((buf.into_inner(), "webp".to_string()))
        }
        _ => {
            img.write_to(&mut buf, ImageFormat::Png)
                .map_err(|e| AppError::Internal(format!("PNG encode failed: {e}")))?;
            Ok((buf.into_inner(), "png".to_string()))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn composite_preserves_unmasked_pixels_bit_for_bit() {
        let orig = RgbaImage::from_fn(256, 256, |x, y| Rgba([x as u8, y as u8, 40, 255]));
        let mut mask = GrayImage::new(256, 256);
        for y in 100..150 {
            for x in 100..150 {
                mask.put_pixel(x, y, Luma([255]));
            }
        }
        let roi = compute_mask_roi(&mask, 0.3, 16).unwrap();
        let edited_roi = RgbaImage::from_pixel(roi.width, roi.height, Rgba([250, 10, 10, 255]));
        let feather_px = 12;

        let result = composite_roi_feathered(&orig, &edited_roi, &mask, roi, feather_px);
        let feathered = feather_mask(&mask, feather_px);

        let mut saw_blend = false;
        let mut saw_edited = false;
        let mut checked_untouched = 0usize;
        for y in 0..256 {
            for x in 0..256 {
                let fa = feathered.get_pixel(x, y)[0];
                let out_px = result.get_pixel(x, y);
                if fa == 0 || x < roi.x || x >= roi.x + roi.width || y < roi.y || y >= roi.y + roi.height {
                    assert_eq!(out_px, orig.get_pixel(x, y), "untouched pixel drifted at ({x},{y})");
                    checked_untouched += 1;
                } else if fa == 255 {
                    assert_eq!(out_px, &Rgba([250, 10, 10, 255]));
                    saw_edited = true;
                } else {
                    saw_blend = true;
                }
            }
        }
        assert!(checked_untouched > 10_000);
        assert!(saw_edited);
        assert!(saw_blend);
    }

    #[test]
    fn outpaint_canvas_and_center_restoration_keep_subject_exact() {
        let orig = RgbaImage::from_fn(200, 200, |x, y| Rgba([(x % 255) as u8, (y % 255) as u8, 200, 255]));
        let spec = OutpaintSpec {
            target_width: 356,
            target_height: 200,
            offset_x: 78,
            offset_y: 0,
            overlap_px: 16,
        };

        let (canvas, mask) = prepare_outpaint_canvas(&orig, &spec).unwrap();
        assert_eq!(canvas.dimensions(), (356, 200));
        assert_eq!(mask.dimensions(), (356, 200));
        // Outer border is marked for generation.
        assert_eq!(mask.get_pixel(5, 100)[0], 255);
        // Inner core is marked preserve.
        assert_eq!(mask.get_pixel(178, 100)[0], 0);

        // Simulate a generated image that completely altered the entire canvas.
        let fake_gen = RgbaImage::from_pixel(356, 200, Rgba([10, 220, 30, 255]));
        let restored = restore_outpaint_center(&orig, &fake_gen, &spec);

        // Outer border keeps generated pixel.
        assert_eq!(restored.get_pixel(10, 100), &Rgba([10, 220, 30, 255]));
        // Inner subject zone matches original bit-for-bit.
        for oy in 16..184 {
            for ox in 16..184 {
                assert_eq!(
                    restored.get_pixel(spec.offset_x + ox, spec.offset_y + oy),
                    orig.get_pixel(ox, oy)
                );
            }
        }
    }

    #[test]
    fn quick_edit_crop_resize_bg_fill_and_jpeg_encode() {
        let mut src = RgbaImage::from_pixel(120, 80, Rgba([0, 0, 0, 0]));
        for y in 20..60 {
            for x in 20..100 {
                src.put_pixel(x, y, Rgba([20, 40, 60, 255]));
            }
        }

        let ops = QuickEditOps {
            crop_x: Some(10),
            crop_y: Some(10),
            crop_width: Some(100),
            crop_height: Some(60),
            resize_width: Some(50),
            resize_height: None,
            bg_fill_hex: Some("#FFFFFF".to_string()),
            output_format: Some("jpg".to_string()),
            quality: Some(85),
        };

        let (bytes, ext, w, h) = apply_quick_edit(&src, &ops).unwrap();
        assert_eq!(ext, "jpg");
        assert_eq!((w, h), (50, 30));

        let decoded = ImageReader::new(Cursor::new(&bytes))
            .with_guessed_format()
            .unwrap()
            .decode()
            .unwrap()
            .to_rgba8();
        assert_eq!(decoded.dimensions(), (50, 30));
        // Transparent corner filled with white.
        let corner = decoded.get_pixel(0, 0);
        assert!(corner[0] > 245 && corner[1] > 245 && corner[2] > 245);
    }

    #[test]
    fn decode_mask_base64_handles_data_url_and_empty_mask() {
        let mask_img = RgbaImage::from_pixel(64, 64, Rgba([0, 0, 0, 0]));
        let (png, _) = encode_image_bytes(&mask_img, "png", 100).unwrap();
        let data_url = format!("data:image/png;base64,{}", BASE64.encode(&png));
        let decoded = decode_mask_base64(&data_url, 128, 128).unwrap();
        assert_eq!(decoded.dimensions(), (128, 128));
        assert!(compute_mask_roi(&decoded, 0.3, 16).is_none());
    }
}
