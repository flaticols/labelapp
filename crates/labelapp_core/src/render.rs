use crate::model::{BarcodeSymbology, BlockKind, BorderStyle, LabelDesign, QrEcLevel};
use barcoders::sym::{code39::Code39, code128::Code128, ean13::EAN13};
use ptouch_core::device::{DeviceFlags, DeviceInfo, find_device};
use ptouch_core::tape::find_tape_for_device;
use ptouch_render::bitmap::LabelBitmap;
use ptouch_render::compose::{append_all, cutmark, padding};
use ptouch_render::document::{LabelDocument, LabelElement, TextBox, render_document};
use ptouch_render::image_loader::{ImageLoadOptions, load_image};
use ptouch_render::raster::bitmap_to_raster_lines;
use ptouch_render::text::{DEFAULT_LINE_SPACING, TextAlign, TextRenderer};
use qrcode::{Color as QrColor, QrCode};
use thiserror::Error;

const CAPTION_HEIGHT: u32 = 14;

#[derive(Debug, Error)]
pub enum StripRenderError {
    #[error("No active blocks in label design")]
    EmptyDesign,
    #[error("Render failed: {0}")]
    Render(#[from] ptouch_render::RenderError),
}

#[derive(Debug, Error)]
pub enum PrintRenderError {
    #[error("There are no labels to print")]
    EmptyBatch,
    #[error("Label {label}: {source}")]
    Render {
        label: usize,
        #[source]
        source: StripRenderError,
    },
    #[error("Label {label}: {warnings}")]
    Invalid { label: usize, warnings: String },
}

/// Result of rendering a [`LabelDesign`] into a 1-bit [`LabelBitmap`].
#[derive(Debug, Clone)]
pub struct RenderedLabel {
    pub bitmap: LabelBitmap,
    pub length_mm: f32,
    pub tape_width_mm: u8,
    pub printable_px: u16,
    pub dpi: u16,
    pub max_px: u16,
    pub warnings: Vec<String>,
}

/// Returns the `ptouch-core` device profile for Brother PT-E720BT (`04f9:224a`).
pub fn default_e720bt_device_info() -> DeviceInfo {
    find_device(0x04f9, 0x224a).cloned().unwrap_or(DeviceInfo {
        vid: 0x04f9,
        pid: 0x224a,
        name: "PT-E720BT",
        max_px: 128,
        dpi: 180,
        flags: DeviceFlags::RASTER_PACKBITS
            .union(DeviceFlags::P700_INIT)
            .union(DeviceFlags::HAS_PRECUT),
    })
}

/// Convert a rendered label bitmap into Brother P-Touch raster lines.
pub fn to_raster_lines(rendered: &RenderedLabel) -> Vec<Vec<u8>> {
    bitmap_to_raster_lines(&rendered.bitmap, rendered.max_px)
}

/// Cached strip renderer holding a reusable `cosmic_text::FontSystem` via [`TextRenderer`].
pub struct StripRenderer {
    text_renderer: TextRenderer,
}

impl Default for StripRenderer {
    fn default() -> Self {
        Self::new()
    }
}

impl StripRenderer {
    pub fn new() -> Self {
        Self {
            text_renderer: TextRenderer::new(),
        }
    }

    pub fn mm_to_px(mm: f32, dpi: u16) -> u32 {
        ((mm.max(0.0) * dpi as f32) / 25.4).round() as u32
    }

    pub fn px_to_mm(px: u32, dpi: u16) -> f32 {
        (px as f32 * 25.4) / (dpi.max(1) as f32)
    }

    /// Resolve printable height in pixels for `tape_width_mm` on `device`.
    pub fn printable_pixels(tape_width_mm: u8, device: &DeviceInfo) -> u16 {
        // Use the narrower TZe print areas from Brother's 128-dot P-touch
        // raster reference (§2.3.2) for the D610BT. Keep the full head width
        // for the transfer, so the image stays centered on the tape.
        if (device.vid, device.pid) == (0x04f9, 0x20e1) {
            match tape_width_mm {
                9 => return 50,
                12 => return 70,
                18 => return 112,
                _ => {}
            }
        }
        if let Some(tape) = find_tape_for_device(tape_width_mm, device) {
            tape.pixels.min(device.max_px)
        } else {
            // Fallback proportional calculation for non-standard tape widths.
            let raw = ((tape_width_mm as f32 * device.dpi as f32) / 25.4 * 0.78).round() as u16;
            raw.clamp(16, device.max_px)
        }
    }

    /// Render a full multi-block label strip into a 1-bit [`RenderedLabel`].
    pub fn render(
        &mut self,
        design: &LabelDesign,
        device: &DeviceInfo,
    ) -> Result<RenderedLabel, StripRenderError> {
        let printable_px = Self::printable_pixels(design.tape.width_mm, device);
        let height = printable_px as u32;
        let dpi = device.dpi;
        let mut warnings = Vec::new();

        let left_px = Self::mm_to_px(design.left_margin_mm, dpi);
        let right_px = Self::mm_to_px(design.right_margin_mm, dpi);
        let gap_px = Self::mm_to_px(design.block_gap_mm, dpi);

        let mut segments: Vec<LabelBitmap> = Vec::new();
        if left_px > 0 {
            segments.push(padding(height, left_px));
        }

        let mut rendered_count = 0usize;
        for block in &design.blocks {
            if !block.enabled {
                continue;
            }
            if rendered_count > 0 && gap_px > 0 {
                segments.push(padding(height, gap_px));
            }
            let bmp = self.render_block(&block.kind, height, dpi, &mut warnings);
            if bmp.width() > 0 {
                segments.push(bmp);
                rendered_count += 1;
            }
        }

        if rendered_count == 0 {
            segments.push(padding(height, Self::mm_to_px(12.0, dpi).max(24)));
            warnings.push("No active content; showing blank tape".to_string());
        }

        if right_px > 0 {
            segments.push(padding(height, right_px));
        }

        let refs: Vec<&LabelBitmap> = segments.iter().collect();
        let mut bitmap = append_all(&refs).unwrap_or_else(|| LabelBitmap::new(24, height));

        if design.border != BorderStyle::None && bitmap.width() >= 6 && bitmap.height() >= 6 {
            apply_border(&mut bitmap, design.border);
        }

        let length_mm = Self::px_to_mm(bitmap.width(), dpi);
        Ok(RenderedLabel {
            bitmap,
            length_mm,
            tape_width_mm: design.tape.width_mm,
            printable_px,
            dpi,
            max_px: device.max_px,
            warnings,
        })
    }

    /// Render every label before submission, rejecting any preview-only fallback.
    pub fn render_print_jobs(
        &mut self,
        labels: &[LabelDesign],
        device: &DeviceInfo,
        copies: u16,
    ) -> Result<Vec<Vec<Vec<u8>>>, PrintRenderError> {
        if labels.is_empty() {
            return Err(PrintRenderError::EmptyBatch);
        }

        let mut jobs = Vec::new();
        for (index, design) in labels.iter().enumerate() {
            let label = index + 1;
            let rendered = self
                .render(design, device)
                .map_err(|source| PrintRenderError::Render { label, source })?;
            if !rendered.warnings.is_empty() {
                return Err(PrintRenderError::Invalid {
                    label,
                    warnings: rendered.warnings.join("; "),
                });
            }
            let lines = to_raster_lines(&rendered);
            jobs.extend(std::iter::repeat_n(lines, usize::from(copies.max(1))));
        }
        Ok(jobs)
    }

    fn render_block(
        &mut self,
        kind: &BlockKind,
        height: u32,
        dpi: u16,
        warnings: &mut Vec<String>,
    ) -> LabelBitmap {
        match kind {
            BlockKind::Text {
                content,
                font_family,
                font_size_px,
                align,
                vertical_margin_px,
                center_vertically,
                invert,
            } => {
                if content.trim().is_empty() {
                    return padding(height, 12);
                }
                let lines: Vec<&str> = content.split('\n').collect();
                let max_margin = height.saturating_sub(4) / 2;
                let margin = (*vertical_margin_px).min(max_margin);
                let align: TextAlign = (*align).into();

                let rendered = if *center_vertically {
                    // Resolve auto-fit against the tape, not the scratch raster.
                    let font_size = font_size_px.unwrap_or_else(|| {
                        let available = height.saturating_sub(2 * margin) as f32;
                        (available / (lines.len() as f32 * DEFAULT_LINE_SPACING)).max(4.0)
                    });
                    rasterize_centered_text(
                        &mut self.text_renderer,
                        &lines,
                        height,
                        font_family,
                        font_size,
                        *vertical_margin_px,
                        align,
                    )
                } else {
                    self.text_renderer.render_text(
                        &lines,
                        height,
                        font_family,
                        *font_size_px,
                        margin,
                        align,
                    )
                };
                match rendered {
                    Ok(bmp) => {
                        let fitted = if bmp.height() == height {
                            bmp
                        } else {
                            bmp.fit_height(height)
                        };
                        if *invert {
                            invert_as_badge(&fitted, 6)
                        } else {
                            fitted
                        }
                    }
                    Err(err) => {
                        warnings.push(format!("Text block: {err}"));
                        padding(height, 16)
                    }
                }
            }
            BlockKind::QrCode {
                data,
                caption,
                ec_level,
                quiet_zone,
            } => self.render_qr_block(
                data,
                caption.trim(),
                *ec_level,
                *quiet_zone,
                height,
                warnings,
            ),
            BlockKind::Barcode {
                data,
                caption,
                symbology,
                module_width_px,
                show_text,
            } => self.render_barcode_block(
                data,
                *symbology,
                *module_width_px,
                show_text.then_some(caption.trim()),
                height,
                warnings,
            ),
            BlockKind::Image {
                path,
                binarize,
                auto_invert,
                scale_pct,
            } => {
                let Some(path) = path else {
                    warnings.push("Image block has no file selected".to_string());
                    return placeholder_box(height, height.min(48));
                };
                let target_h = ((height as f32) * ((*scale_pct).clamp(20, 100) as f32 / 100.0))
                    .round()
                    .max(8.0) as u32;
                let opts = ImageLoadOptions {
                    binarize: (*binarize).into(),
                    target_height: Some(target_h),
                    auto_invert: *auto_invert,
                };
                match load_image(path, &opts) {
                    Ok(bmp) => bmp.fit_height(height),
                    Err(err) => {
                        warnings.push(format!("Image '{}': {err}", path.display()));
                        placeholder_box(height, height.min(48))
                    }
                }
            }
            BlockKind::Spacer { width_mm, cut_mark } => {
                if *cut_mark {
                    let cm = cutmark(height);
                    let extra = Self::mm_to_px(*width_mm, dpi).saturating_sub(cm.width());
                    if extra > 0 {
                        let pad = padding(height, extra / 2);
                        append_all(&[&pad, &cm, &pad]).unwrap_or(cm)
                    } else {
                        cm
                    }
                } else {
                    padding(height, Self::mm_to_px(*width_mm, dpi).max(2))
                }
            }
        }
    }

    fn render_barcode_block(
        &mut self,
        data: &str,
        symbology: BarcodeSymbology,
        module_width_px: u8,
        caption: Option<&str>,
        height: u32,
        warnings: &mut Vec<String>,
    ) -> LabelBitmap {
        let trimmed = data.trim();
        if trimmed.is_empty() {
            warnings.push("Barcode block is empty".to_string());
            return padding(height, 16);
        }

        let encoded = match symbology {
            BarcodeSymbology::Code128 => {
                // `barcoders::Code128` expects a start-set prefix; `\u{0181}` selects Code Set B.
                let payload = format!("\u{0181}{trimmed}");
                Code128::new(payload).map(|b| b.encode())
            }
            BarcodeSymbology::Code39 => Code39::new(trimmed.to_uppercase()).map(|b| b.encode()),
            BarcodeSymbology::Ean13 => EAN13::new(trimmed).map(|b| b.encode()),
        };

        let bits = match encoded {
            Ok(bits) => bits,
            Err(err) => {
                warnings.push(format!("{} error: {err}", symbology.label()));
                return placeholder_box(height, 36);
            }
        };

        let mod_w = (module_width_px as u32).clamp(1, 6);
        let quiet = mod_w * 4;
        let symbol_width = (bits.len() as u32) * mod_w + quiet * 2;
        let bar_top = 1;
        let min_bar_bottom = bar_top + 8;

        let custom_caption = caption.filter(|text| !text.is_empty()).and_then(|text| {
            if height < min_bar_bottom + CAPTION_HEIGHT + 2 {
                warnings.push(format!("Barcode caption does not fit on {height} px tape"));
                None
            } else {
                self.render_custom_caption(text, symbol_width, "Barcode", warnings)
            }
        });
        let automatic_caption = caption == Some("") && height >= 46;
        let text_band = if automatic_caption || custom_caption.is_some() {
            CAPTION_HEIGHT
        } else {
            0
        };
        let bar_bottom = height.saturating_sub(text_band + 2).max(min_bar_bottom);
        let width = custom_caption
            .as_ref()
            .map_or(symbol_width, |text| symbol_width.max(text.width()));
        let symbol_x = (width - symbol_width) / 2;

        let mut bmp = LabelBitmap::new(width, height);
        for (i, &bit) in bits.iter().enumerate() {
            if bit == 1 {
                let x0 = symbol_x + quiet + (i as u32) * mod_w;
                for dx in 0..mod_w {
                    for y in bar_top..bar_bottom {
                        bmp.set_pixel(x0 + dx, y, true);
                    }
                }
            }
        }

        if let Some(text) = custom_caption {
            draw_caption(&mut bmp, &text, bar_bottom + 1);
        } else if automatic_caption {
            if let Ok(text) = self.text_renderer.render_text(
                &[trimmed],
                text_band,
                "Menlo",
                Some((text_band as f32) * 0.85),
                0,
                TextAlign::Center,
            ) {
                draw_caption(&mut bmp, &text, bar_bottom + 1);
            }
        }

        bmp
    }

    fn render_qr_block(
        &mut self,
        data: &str,
        caption: &str,
        ec_level: QrEcLevel,
        quiet_zone: u8,
        height: u32,
        warnings: &mut Vec<String>,
    ) -> LabelBitmap {
        if data.is_empty() {
            warnings.push("QR block is empty".to_string());
            return padding(height, 16);
        }

        let code = match QrCode::with_error_correction_level(data.as_bytes(), ec_level.into()) {
            Ok(c) => c,
            Err(err) => {
                warnings.push(format!("QR encode error: {err}"));
                return placeholder_box(height, height.min(48));
            }
        };

        let modules = code.width() as u32;
        let qz = (quiet_zone as u32).min(4);
        let total_modules = modules + qz * 2;
        // Leave an outer row at each edge and a gap after the QR quiet zone.
        let captioned_height = height.saturating_sub(CAPTION_HEIGHT + 3);
        let caption = if caption.is_empty() {
            None
        } else if total_modules > captioned_height {
            warnings.push(format!(
                "QR caption and quiet zone do not fit on {height} px tape"
            ));
            None
        } else {
            self.render_custom_caption(caption, height, "QR", warnings)
        };
        let (symbol_top, symbol_height) = if caption.is_some() {
            (1, captioned_height)
        } else {
            (0, height)
        };
        let scale = (symbol_height / total_modules).max(1);
        let qr_px = total_modules * scale;

        if qr_px > symbol_height {
            warnings.push(format!(
                "QR code ({modules}×{modules} modules) exceeds tape height ({height} px)"
            ));
        }

        let width = height.max(qr_px.min(height * 2));
        let width = caption
            .as_ref()
            .map_or(width, |text| width.max(text.width()));
        let y_off = symbol_top + symbol_height.saturating_sub(qr_px) / 2;
        let x_off = width.saturating_sub(qr_px) / 2;
        let mut bmp = LabelBitmap::new(width, height);
        let colors = code.to_colors();

        for my in 0..modules {
            for mx in 0..modules {
                if colors[(my * modules + mx) as usize] == QrColor::Dark {
                    let px_x0 = x_off + (mx + qz) * scale;
                    let px_y0 = y_off + (my + qz) * scale;
                    for dy in 0..scale {
                        for dx in 0..scale {
                            bmp.set_pixel(px_x0 + dx, px_y0 + dy, true);
                        }
                    }
                }
            }
        }

        if let Some(text) = caption {
            draw_caption(&mut bmp, &text, height - CAPTION_HEIGHT - 1);
        }
        bmp
    }

    fn render_custom_caption(
        &mut self,
        caption: &str,
        width: u32,
        symbol: &str,
        warnings: &mut Vec<String>,
    ) -> Option<LabelBitmap> {
        match rasterize_caption(&mut self.text_renderer, caption, width) {
            Ok(text) => Some(text),
            Err(err) => {
                warnings.push(format!("{symbol} caption: {err}"));
                None
            }
        }
    }
}

fn rasterize_centered_text(
    renderer: &mut TextRenderer,
    lines: &[&str],
    height: u32,
    font_family: &str,
    font_size: f32,
    margin: u32,
    align: TextAlign,
) -> Result<LabelBitmap, ptouch_render::RenderError> {
    use ptouch_render::RenderError;

    let no_fit =
        || RenderError::Layout("text does not fit with the requested vertical margins".into());
    let available = height.saturating_sub(margin.saturating_mul(2));
    if available == 0 {
        return Err(no_fit());
    }
    if !font_size.is_finite() || font_size <= 0.0 {
        return Err(RenderError::Text(
            "font size must be positive and finite".into(),
        ));
    }

    // Keep the legacy line metrics, but allow glyphs to overhang the line boxes
    // on either side. Reject excessive layouts before allocating the scratch raster.
    let line_height = (font_size * DEFAULT_LINE_SPACING).ceil();
    let layout_height = (lines.len() as f32 * line_height) as u32;
    if layout_height > 4 * height {
        return Err(RenderError::Layout(
            "text layout is too tall for the tape".into(),
        ));
    }
    let scratch_height = layout_height + 2 * height.max(line_height as u32);
    let scratch = renderer.render_text(
        lines,
        scratch_height,
        font_family,
        Some(font_size),
        0,
        align,
    )?;
    let ink = scratch.trim_vertical();
    if ink.height() > available
        || row_has_ink(&scratch, 0)
        || row_has_ink(&scratch, scratch_height - 1)
    {
        return Err(no_fit());
    }
    Ok(ink.fit_height(height))
}

fn row_has_ink(bitmap: &LabelBitmap, y: u32) -> bool {
    (0..bitmap.width()).any(|x| bitmap.get_pixel(x, y))
}

fn rasterize_caption(
    renderer: &mut TextRenderer,
    text: &str,
    width: u32,
) -> Result<LabelBitmap, ptouch_render::RenderError> {
    use ptouch_render::RenderError;

    // Unlike render_text, boxed layout reports the full unwrapped glyph bounds
    // even if the frame is too small. Fit the frame to those bounds before blitting.
    const DPI: u16 = 72; // One point equals one raster pixel.
    let mm_per_px = 25.4 / f64::from(DPI);
    let mut doc = LabelDocument {
        version: 2,
        tape_width_mm: 6,
        dpi: DPI,
        font_name: "Menlo".to_string(),
        font_margin: 0,
        flip_h: false,
        flip_v: false,
        elements: vec![LabelElement::Text {
            content: text.to_string(),
            font_size: Some(CAPTION_HEIGHT as f32 * 0.85),
            text_box: Some(TextBox {
                width_mm: f64::from(width) * mm_per_px,
                height_mm: f64::from(CAPTION_HEIGHT) * mm_per_px,
                ..TextBox::default()
            }),
            align: TextAlign::Center,
            rotation: 0.0,
            flip_h: false,
            flip_v: false,
        }],
    };
    let mut frame_width = width;
    loop {
        let rendered = render_document(&doc, CAPTION_HEIGHT, DPI, renderer)?;
        let [[left, top], _, [right, bottom], _] = rendered.content_bounds[0].corners;
        let ink_width = (right - left) as u32;
        if bottom - top > CAPTION_HEIGHT as f32 {
            return Err(RenderError::Layout(
                "text does not fit in the caption band".into(),
            ));
        }
        if ink_width > frame_width {
            let LabelElement::Text {
                text_box: Some(frame),
                ..
            } = &mut doc.elements[0]
            else {
                unreachable!("caption document contains a single text box");
            };
            frame_width = ink_width;
            frame.width_mm = f64::from(ink_width) * mm_per_px;
            continue;
        }
        let bitmap = rendered.bitmap.expect("caption document has a text box");
        if let Some(diagnostic) = rendered.diagnostics.into_iter().next() {
            return Err(RenderError::Layout(diagnostic));
        }
        if !bitmap.data().iter().any(|&byte| byte != 0) {
            return Err(RenderError::Text("no visible text".into()));
        }
        let mut tight = LabelBitmap::new(ink_width, CAPTION_HEIGHT);
        for y in 0..CAPTION_HEIGHT {
            for x in 0..ink_width {
                tight.set_pixel(x, y, bitmap.get_pixel(left as u32 + x, y));
            }
        }
        return Ok(tight);
    }
}

fn draw_caption(bmp: &mut LabelBitmap, caption: &LabelBitmap, top: u32) {
    let left = bmp.width().saturating_sub(caption.width()) / 2;
    for y in 0..caption.height().min(bmp.height().saturating_sub(top)) {
        for x in 0..caption.width().min(bmp.width().saturating_sub(left)) {
            if caption.get_pixel(x, y) {
                bmp.set_pixel(left + x, top + y, true);
            }
        }
    }
}

fn invert_as_badge(src: &LabelBitmap, pad_x: u32) -> LabelBitmap {
    let w = src.width() + pad_x * 2;
    let h = src.height();
    let mut out = LabelBitmap::new(w, h);
    for y in 0..h {
        for x in 0..w {
            let corner = (x == 0 || x + 1 == w) && (y == 0 || y + 1 == h);
            if corner {
                continue;
            }
            let src_ink = if x >= pad_x && x < pad_x + src.width() {
                src.get_pixel(x - pad_x, y)
            } else {
                false
            };
            out.set_pixel(x, y, !src_ink);
        }
    }
    out
}

fn placeholder_box(height: u32, width: u32) -> LabelBitmap {
    let w = width.max(12);
    let mut bmp = LabelBitmap::new(w, height);
    for x in 0..w {
        bmp.set_pixel(x, 0, true);
        bmp.set_pixel(x, height - 1, true);
    }
    for y in 0..height {
        bmp.set_pixel(0, y, true);
        bmp.set_pixel(w - 1, y, true);
    }
    bmp
}

fn apply_border(bmp: &mut LabelBitmap, style: BorderStyle) {
    let w = bmp.width();
    let h = bmp.height();
    if w < 4 || h < 4 {
        return;
    }

    match style {
        BorderStyle::None => {}
        BorderStyle::Solid => {
            for x in 0..w {
                bmp.set_pixel(x, 0, true);
                bmp.set_pixel(x, h - 1, true);
            }
            for y in 0..h {
                bmp.set_pixel(0, y, true);
                bmp.set_pixel(w - 1, y, true);
            }
        }
        BorderStyle::Rounded => {
            for x in 2..(w - 2) {
                bmp.set_pixel(x, 0, true);
                bmp.set_pixel(x, h - 1, true);
            }
            for y in 2..(h - 2) {
                bmp.set_pixel(0, y, true);
                bmp.set_pixel(w - 1, y, true);
            }
            for (cx, cy) in [(1, 1), (w - 2, 1), (1, h - 2), (w - 2, h - 2)] {
                bmp.set_pixel(cx, cy, true);
            }
        }
        BorderStyle::Dashed => {
            for x in 0..w {
                if (x / 4) % 2 == 0 {
                    bmp.set_pixel(x, 0, true);
                    bmp.set_pixel(x, h - 1, true);
                }
            }
            for y in 0..h {
                if (y / 4) % 2 == 0 {
                    bmp.set_pixel(0, y, true);
                    bmp.set_pixel(w - 1, y, true);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{BlockTextAlign, LabelBlock};

    #[test]
    fn d610bt_fits_text_to_tape_and_centers_it_on_the_full_head() {
        let device = find_device(0x04f9, 0x20e1).unwrap();
        let mut renderer = StripRenderer::new();
        let mut design = LabelDesign::default();
        for (width, height) in [(4, 24), (6, 32), (9, 50), (12, 70), (18, 112), (24, 128)] {
            design.tape.width_mm = width;
            let preview = renderer.render(&design, device).unwrap();
            assert_eq!(preview.bitmap.height(), height);
            let jobs = renderer
                .render_print_jobs(std::slice::from_ref(&design), device, 1)
                .unwrap();
            assert_eq!(jobs[0], to_raster_lines(&preview));
            let offset = (128 - height) / 2;
            let mask = (u128::MAX >> (128 - height)) << offset;
            let mut ink = 0;
            for column in &jobs[0] {
                ink |= u128::from_be_bytes(column.as_slice().try_into().unwrap());
            }
            assert_ne!(ink, 0);
            assert_eq!(ink & !mask, 0);
        }
    }

    #[test]
    fn renders_multi_block_strip_and_raster_lines_for_e720bt() {
        let mut renderer = StripRenderer::new();
        let dev = default_e720bt_device_info();
        let mut design = LabelDesign::default();
        design.border = BorderStyle::Rounded;
        design.blocks.push(LabelBlock::new(
            2,
            BlockKind::Spacer {
                width_mm: 2.0,
                cut_mark: true,
            },
        ));
        design.blocks.push(LabelBlock::new(
            3,
            BlockKind::QrCode {
                data: "PT-E720BT".to_string(),
                caption: String::new(),
                ec_level: QrEcLevel::M,
                quiet_zone: 1,
            },
        ));
        design.blocks.push(LabelBlock::new(
            4,
            BlockKind::Barcode {
                data: "ABC-123".to_string(),
                caption: String::new(),
                symbology: BarcodeSymbology::Code128,
                module_width_px: 2,
                show_text: true,
            },
        ));

        let rendered = renderer.render(&design, &dev).expect("render label");
        assert_eq!(rendered.dpi, 180);
        assert_eq!(rendered.max_px, 128);
        assert_eq!(rendered.printable_px, 76);
        assert_eq!(rendered.bitmap.height(), 76);
        assert!(rendered.bitmap.width() > 80);

        let lines = to_raster_lines(&rendered);
        assert_eq!(lines.len(), rendered.bitmap.width() as usize);
        assert_eq!(lines[0].len(), 16); // 128 / 8 bytes per raster column
    }

    #[test]
    fn print_preflight_rejects_an_invalid_barcode_on_a_later_batch_page() {
        let mut renderer = StripRenderer::new();
        let device = default_e720bt_device_info();
        let mut design = LabelDesign::default();
        design.blocks[0].kind = BlockKind::Barcode {
            data: "123456123456".to_string(),
            caption: String::new(),
            symbology: BarcodeSymbology::Ean13,
            module_width_px: 2,
            show_text: false,
        };
        let mut invalid = design.clone();
        if let BlockKind::Barcode { data, .. } = &mut invalid.blocks[0].kind {
            *data = "INVALID".to_string();
        }

        let preview = renderer.render(&invalid, &device).unwrap();
        assert!(!preview.warnings.is_empty());

        let jobs = renderer
            .render_print_jobs(std::slice::from_ref(&design), &device, 2)
            .unwrap();
        assert_eq!(jobs.len(), 2);
        assert_eq!(jobs[0], jobs[1]);

        let error = renderer
            .render_print_jobs(&[design, invalid], &device, 1)
            .unwrap_err();
        assert!(
            matches!(error, PrintRenderError::Invalid { label: 2, warnings }
            if warnings.contains("EAN-13"))
        );
    }

    fn assert_centered_ink(bitmap: &LabelBitmap, min_margin: u32) {
        let ink_rows = (0..bitmap.height()).filter(|&y| row_has_ink(bitmap, y));
        let top = ink_rows.clone().next().expect("visible glyphs");
        let bottom = bitmap.height() - 1 - ink_rows.last().unwrap();
        assert!(top.abs_diff(bottom) <= 1, "top: {top}, bottom: {bottom}");
        assert!(top.min(bottom) >= min_margin);
    }

    #[test]
    fn centers_manual_and_auto_fit_ink_without_changing_glyphs_or_width() {
        let mut renderer = StripRenderer::new();
        let mut warnings = Vec::new();
        let height = 76;
        let margin = 6;
        let content = "Long line\npg";
        let font = "Helvetica";
        for size in [Some(19.5), None] {
            let mut kind = BlockKind::Text {
                content: content.into(),
                font_family: font.into(),
                font_size_px: size,
                align: BlockTextAlign::Right,
                vertical_margin_px: margin,
                center_vertically: false,
                invert: false,
            };
            let legacy = renderer.render_block(&kind, height, 180, &mut warnings);
            let expected = renderer
                .text_renderer
                .render_text(
                    &["Long line", "pg"],
                    height,
                    font,
                    size,
                    margin,
                    TextAlign::Right,
                )
                .unwrap();
            assert_eq!(legacy, expected);

            if let BlockKind::Text {
                center_vertically, ..
            } = &mut kind
            {
                *center_vertically = true;
            }
            let centered = renderer.render_block(&kind, height, 180, &mut warnings);
            assert!(warnings.is_empty(), "{warnings:?}");
            assert_eq!(centered.height(), height);
            assert_centered_ink(&centered, margin);
            assert_eq!(centered.trim_vertical(), legacy.trim_vertical());
        }
    }

    #[test]
    fn centered_text_keeps_glyphs_beyond_the_legacy_raster() {
        let mut renderer = StripRenderer::new();
        let mut warnings = Vec::new();
        let kind = BlockKind::Text {
            content: "\n\npg".into(),
            font_family: "Helvetica".into(),
            font_size_px: Some(24.0),
            align: BlockTextAlign::Left,
            vertical_margin_px: 2,
            center_vertically: true,
            invert: false,
        };
        // The blank leading lines put the glyphs below the original 42 px raster.
        let full = renderer
            .text_renderer
            .render_text(
                &["", "", "pg"],
                128,
                "Helvetica",
                Some(24.0),
                2,
                TextAlign::Left,
            )
            .unwrap();
        let centered = renderer.render_block(&kind, 42, 180, &mut warnings);
        assert!(warnings.is_empty(), "{warnings:?}");
        assert_centered_ink(&centered, 2);
        assert_eq!(centered.trim_vertical(), full.trim_vertical());
    }

    #[test]
    fn centered_manual_text_that_cannot_fit_blocks_printing() {
        let mut renderer = StripRenderer::new();
        let device = default_e720bt_device_info();
        let mut design = LabelDesign::default();
        design.tape.width_mm = 12;
        design.blocks[0].kind = BlockKind::Text {
            content: "Ag\npq".into(),
            font_family: "Helvetica".into(),
            font_size_px: Some(28.0),
            align: BlockTextAlign::Left,
            vertical_margin_px: 20,
            center_vertically: true,
            invert: false,
        };

        let preview = renderer.render(&design, &device).unwrap();
        assert!(
            preview
                .warnings
                .iter()
                .any(|w| w.contains("vertical margins"))
        );
        let error = renderer
            .render_print_jobs(&[design], &device, 1)
            .unwrap_err();
        assert!(
            matches!(error, PrintRenderError::Invalid { label: 1, warnings }
            if warnings.contains("vertical margins"))
        );
    }

    #[test]
    fn qr_caption_widens_raster_without_entering_the_quiet_zone() {
        let mut renderer = StripRenderer::new();
        let mut warnings = Vec::new();
        let height = 76;
        let plain = renderer.render_qr_block("ABC", "", QrEcLevel::M, 4, height, &mut warnings);
        let captioned = renderer.render_qr_block(
            "ABC",
            "Printed QR caption only",
            QrEcLevel::M,
            4,
            height,
            &mut warnings,
        );
        assert!(warnings.is_empty(), "{warnings:?}");
        assert_eq!(captioned.height(), height);
        assert!(captioned.width() > plain.width());

        // The 21-module symbol and four-module quiet zone use two pixels per module
        // in both layouts. Compare every pixel of the symbol, including the quiet zone.
        let qr_px = (21 + 2 * 4) * 2;
        let plain_y = (height - qr_px) / 2;
        let captioned_y = 1;
        let plain_x = (plain.width() - qr_px) / 2;
        let captioned_x = (captioned.width() - qr_px) / 2;
        for y in 0..qr_px {
            for x in 0..qr_px {
                assert_eq!(
                    captioned.get_pixel(captioned_x + x, captioned_y + y),
                    plain.get_pixel(plain_x + x, plain_y + y),
                    "QR symbol or quiet zone changed at ({x}, {y})"
                );
            }
        }
        let caption_top = height - CAPTION_HEIGHT - 1;
        assert!((captioned_y + qr_px..caption_top).all(|y| !row_has_ink(&captioned, y)));
        assert!((caption_top..height - 1).any(|y| row_has_ink(&captioned, y)));
    }

    #[test]
    fn barcode_caption_replaces_automatic_text_without_changing_bars() {
        let mut renderer = StripRenderer::new();
        let mut warnings = Vec::new();
        let mut render = |caption| {
            renderer.render_barcode_block(
                "123456123456",
                BarcodeSymbology::Ean13,
                1,
                caption,
                76,
                &mut warnings,
            )
        };
        let automatic = render(Some(""));
        let captioned = render(Some("Custom EAN caption, not encoded"));
        let hidden = render(None);
        assert!(warnings.is_empty(), "{warnings:?}");
        assert!(captioned.width() > automatic.width());
        assert_eq!(captioned.height(), automatic.height());

        let symbol_x = (captioned.width() - automatic.width()) / 2;
        let bar_bottom = 76 - CAPTION_HEIGHT - 2;
        for y in 0..bar_bottom + 1 {
            for x in 0..captioned.width() {
                let expected = x
                    .checked_sub(symbol_x)
                    .is_some_and(|x| automatic.get_pixel(x, y));
                assert_eq!(captioned.get_pixel(x, y), expected, "bar pixel ({x}, {y})");
            }
        }
        assert!((bar_bottom + 1..75).any(|y| row_has_ink(&captioned, y)));
        assert!((bar_bottom + 1..75).any(|y| row_has_ink(&automatic, y)));

        let mut kind = BlockKind::Barcode {
            data: "123456123456".to_string(),
            caption: "Custom EAN caption, not encoded".to_string(),
            symbology: BarcodeSymbology::Ean13,
            module_width_px: 1,
            show_text: false,
        };
        assert_eq!(renderer.render_block(&kind, 76, 180, &mut warnings), hidden);
        if let BlockKind::Barcode { show_text, .. } = &mut kind {
            *show_text = true;
        }
        assert_eq!(
            renderer.render_block(&kind, 76, 180, &mut warnings),
            captioned
        );
    }

    #[test]
    fn print_preflight_rejects_explicit_captions_that_do_not_fit() {
        let mut renderer = StripRenderer::new();
        let device = default_e720bt_device_info();
        let mut design = LabelDesign::default();
        for (tape_width, kind, expected) in [
            (
                4,
                BlockKind::QrCode {
                    data: "ABC".to_string(),
                    caption: "Caption".to_string(),
                    ec_level: QrEcLevel::M,
                    quiet_zone: 1,
                },
                "QR caption",
            ),
            (
                4,
                BlockKind::Barcode {
                    data: "ABC".to_string(),
                    caption: "Caption".to_string(),
                    symbology: BarcodeSymbology::Code128,
                    module_width_px: 2,
                    show_text: true,
                },
                "Barcode caption",
            ),
            (
                12,
                BlockKind::QrCode {
                    data: "ABC".to_string(),
                    caption: "Too\nmany\ncaption\nlines".to_string(),
                    ec_level: QrEcLevel::M,
                    quiet_zone: 4,
                },
                "QR caption",
            ),
        ] {
            design.tape.width_mm = tape_width;
            design.blocks[0].kind = kind;
            let preview = renderer.render(&design, &device).unwrap();
            assert!(preview.warnings.iter().any(|w| w.contains(expected)));
            let error = renderer
                .render_print_jobs(std::slice::from_ref(&design), &device, 1)
                .unwrap_err();
            assert!(
                matches!(error, PrintRenderError::Invalid { label: 1, warnings }
                if warnings.contains(expected))
            );
        }
    }

    #[test]
    fn renders_24mm_tape_with_128_printable_pixels() {
        let mut renderer = StripRenderer::new();
        let dev = default_e720bt_device_info();
        let mut design = LabelDesign::default();
        design.tape.width_mm = 24;
        design.blocks[0].kind = BlockKind::Text {
            content: "24MM\nTAPE".to_string(),
            font_family: "Helvetica".to_string(),
            font_size_px: None,
            align: BlockTextAlign::Left,
            vertical_margin_px: 2,
            center_vertically: false,
            invert: true,
        };

        let rendered = renderer.render(&design, &dev).expect("render 24mm");
        assert_eq!(rendered.printable_px, 128);
        assert_eq!(rendered.bitmap.height(), 128);
    }
}
